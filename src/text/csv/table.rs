use std::borrow::Cow;
use std::cell::{RefCell, RefMut};
use std::io::{BufRead, Read, Write};
use std::ops::ControlFlow;

use super::{CsvHeaderReader, CsvHeaderWriter, CsvSepInfo};
use crate::payload::{Filler, PayloadDst, PayloadSrc};
use crate::prelude::*;
use crate::stego::{Cursor, HideReport, Hider, MethodParams, ParamBytes, Revealer};
use crate::text::s3::{
    FillerRng, S3DigitDst, S3DigitSrc, S3Reader, S3WriterInfo, S3WriterRand,
};
use crate::text::s3_rw_ty::{S3CtorsRW, S3Signature, S3Text, S3Type, S3TypeWriter};
use crate::text::str_reader::{PeakableReadExt, StrReadWraper};
use crate::text::str_writer::WriteExt;

/// S3 cover text as CSV: a header line, then records until the payload ends (the last one is
/// completed by fake values). A slot is a field: `cur.slot % columns` is its column, so a
/// segment may end inside a record. A chunk may continue in the next record.
/// Hide: cover `()`, stego `W`. Reveal: cover `()`, stego `str` (or `reveal_all` over `Read`).
pub struct S3Csv<W> {
    sig: S3Signature,
    ctors: S3CtorsRW<W>,
    header: CsvHeaderWriter,
    header_r: CsvHeaderReader,
    sep: CsvSepInfo,
    /// `s3` of each column.
    radices: Vec<u64>,
    /// Payload bits of a chunk that starts at each column.
    chunk_bits: Vec<u8>,
    /// Kept between the `hide` calls of a carrier: stateful fields (the `Id` prefix) go on.
    writers: RefCell<Vec<S3TypeWriter<W>>>,
}

/// `floor(log2)` of the product of the radices from each column on (cyclic, a chunk may continue
/// in the next record) while it fits `u64`; `0` if all radices are `1`.
fn chunk_plan(radices: &[u64]) -> Vec<u8> {
    let n = radices.len();
    // each cycle has a radix `>= 2` (or the product stays `1`), so 64 cycles overflow
    let cycle = || radices.iter().cycle().take(64 * n);
    let bits = |start| {
        let mut prod = 1u64;
        for &r in cycle().skip(start) {
            let Some(p) = prod.checked_mul(r) else { break };
            prod = p;
        }
        prod.ilog2() as u8
    };
    (0..n).map(bits).collect()
}

impl<W> S3Csv<W> {
    pub fn new(ctors: S3CtorsRW<W>, sep: CsvSepInfo) -> Result<Self> {
        if sep.end.is_empty() {
            return Err(Error::InvalidS3Schema("empty line end"))
        }
        Ok(Self {
            sig: S3Signature::new(),
            ctors,
            header: CsvHeaderWriter::new(),
            header_r: CsvHeaderReader::new(),
            sep,
            radices: vec![],
            chunk_bits: vec![],
            writers: RefCell::new(vec![]),
        })
    }

    /// # Panics
    /// * if `ty` is a `Dyn` / `DynTxtVariation` with an id unknown to the ctors
    pub fn add_column(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        ty: S3Type,
    ) -> Result<()> {
        let radix = ty.to_dyn_writer(&self.ctors).s3_once();
        if radix == 0 {
            return Err(Error::InvalidS3Schema("a column without values (s3 = 0)"))
        }
        self.header.add_name(name);
        self.header_r.add_column();
        self.sig.add_s3_type(ty);
        self.radices.push(radix);
        self.chunk_bits = chunk_plan(&self.radices);
        Ok(())
    }

    pub fn columns(&self) -> usize {
        self.radices.len()
    }

    /// Share of the text capacity (`Σ log2(s3)` of the fields) taken by the payload in the long
    /// run (the cycle of the chunk plan); `0` with no capacity.
    pub fn efficiency(&self) -> f64 {
        if self.check().is_err() {
            return 0.0
        }
        // the chunk starts are a function of the previous start: after `columns` chunks the
        // start is inside the cycle
        let mut col = 0;
        for _ in 0..self.radices.len() {
            col = self.chunk_span(col).0;
        }
        let (start, mut bits, mut cap) = (col, 0u64, 0.0);
        loop {
            let (next, n, c) = self.chunk_span(col);
            (col, bits, cap) = (next, bits + n as u64, cap + c);
            if col == start {
                return bits as f64 / cap
            }
        }
    }

    /// The chunk at `col` (as `hide` opens it): `(the column after it, payload bits, Σ log2(s3)
    /// of its fields)`. Needs `check`.
    fn chunk_span(&self, mut col: usize) -> (usize, u8, f64) {
        let c = self.radices.len();
        while self.radices[col] == 1 {
            col = (col + 1) % c;
        }
        let n = self.chunk_bits[col];
        // the digit with `max < r` is the last one: `2^n - 1 < r_1 * ... * r_j`
        let (mut prod, mut cap) = (1u128, 0.0);
        while prod < 1 << n {
            prod *= self.radices[col] as u128;
            cap += (self.radices[col] as f64).log2();
            col = (col + 1) % c;
        }
        (col, n, cap)
    }

    /// No-header mode: reveals until the text ends; the output ends with random bytes (the
    /// padding of the last chunk and the fake values), the length needs a header.
    pub fn reveal_all(&self, stego: &mut dyn Read, w: &mut dyn Write) -> Result<()> {
        let mut r = StrReadWraper::new_std(stego);
        let mut dst = PayloadDst::new(w);
        let _ = self.reveal_from(&mut r, &mut Cursor::default(), &mut dst)?;
        dst.finish()?;
        Ok(())
    }

    fn check(&self) -> Result<()> {
        if self.chunk_bits.iter().all(|n| *n == 0) {
            return Err(Error::InvalidS3Schema("no capacity (no column with s3 > 1)"))
        }
        Ok(())
    }

    fn col(&self, slot: u64) -> usize {
        (slot % self.radices.len() as u64) as usize
    }

    /// Re-reads the fields before `cur` (no random access in a text).
    fn reveal_from(
        &self,
        r: &mut S3Text<'_>,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        self.check()?;
        if PeakableReadExt::is_eof(r.wrap_mut())? {
            return Ok(ControlFlow::Continue(()))
        }
        self.header_r.read_header(r.wrap_mut(), &self.sep)?;

        // per call: the readers are not shared between the reveals
        let mut readers: Vec<_> = self.sig.iter_readers(&self.ctors).collect();
        let mut digits = S3DigitDst::default();
        let last_col = self.radices.len() - 1;
        for slot in 0.. {
            let col = self.col(slot);
            if col == 0 && PeakableReadExt::is_eof(r.wrap_mut())? {
                return Ok(ControlFlow::Continue(()))
            }
            if col != 0 {
                r.wrap_mut().read_char_expect(self.sep.sep, false)?;
            }
            let (d, radix) = (readers[col].read(r)?, self.radices[col]);
            if d >= radix {
                return Err(Error::ErrorIO(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("S3Csv: value {d} of column {col} is out of s3 {radix}"),
                )))
            }
            if col == last_col {
                r.wrap_mut().read_str_expect(&self.sep.end, true)?;
            }
            if slot < cur.slot {
                continue
            }
            cur.slot = slot + 1;
            if radix == 1 {
                continue
            }
            if !digits.is_open() {
                digits.open(self.chunk_bits[col]);
            }
            if let Some((bits, n)) = digits.digit(d, radix) {
                if dst.put(bits, n)?.is_break() {
                    return Ok(ControlFlow::Break(()))
                }
            }
        }
        unreachable!()
    }
}

impl<W: WriteExt> S3Csv<W> {
    /// No-header mode: the whole `msg` (the reveal output has a random tail, see `reveal_all`).
    pub fn hide_all(
        &self,
        msg: &mut dyn BufRead,
        stego: &mut W,
        filler: &mut dyn Filler,
    ) -> Result<()> {
        let (mut cur, mut src) = (Cursor::default(), PayloadSrc::new(msg, filler));
        self.hide(&(), stego, &mut cur, &mut src)?;
        self.fill_rest(&(), stego, &mut cur, &mut src)
    }

    /// The writers from the carrier start are new ones.
    fn writers(&self, cur: &Cursor) -> RefMut<'_, Vec<S3TypeWriter<W>>> {
        let mut writers = self.writers.borrow_mut();
        if cur.slot == 0 || writers.len() != self.radices.len() {
            writers.clear();
            writers.extend(self.sig.iter_writers(&self.ctors));
        }
        writers
    }

    /// `None`: a fake value.
    fn write_field(
        &self,
        writer: &mut S3TypeWriter<W>,
        x: Option<u64>,
        w: &mut W,
        cur: &mut Cursor,
        filler: &mut dyn Filler,
    ) -> std::io::Result<()> {
        let col = self.col(cur.slot);
        if cur.slot == 0 {
            self.header.write_header(w, &self.sep)?;
        } else if col != 0 {
            w.write_char(self.sep.sep)?;
        }
        let rng = &mut FillerRng(filler);
        match x {
            Some(x) => writer.write(x, w, rng)?,
            None => writer.write_fake(w, rng)?,
        }
        if col == self.radices.len() - 1 {
            w.write_str(&self.sep.end)?;
        }
        cur.slot += 1;
        Ok(())
    }
}

impl<W: WriteExt> Hider for S3Csv<W> {
    type Cover = ();
    type Stego = W;

    fn capacity_bits(&self, _: &(), _: &W, _: &Cursor) -> Option<u64> {
        None
    }

    /// Stops right after the chunk with the last payload bits (inside a record).
    fn hide(
        &self,
        _: &(),
        w: &mut W,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        self.check()?;
        let start = src.bits_taken();
        let mut writers = self.writers(cur);
        let mut digits = S3DigitSrc::default();
        while digits.is_open() || !src.is_eof()? {
            let col = self.col(cur.slot);
            let radix = self.radices[col];
            let x = if radix == 1 {
                0
            } else {
                if !digits.is_open() {
                    let opened = digits.open(self.chunk_bits[col], src)?;
                    debug_assert!(opened);
                }
                digits.digit(radix, src)
            };
            self.write_field(&mut writers[col], Some(x), w, cur, src.filler())?;
        }
        Ok(HideReport { bits: src.bits_taken() - start })
    }

    /// Completes the record by fake values (or writes the header + one fake record).
    fn fill_rest(
        &self,
        _: &(),
        w: &mut W,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<()> {
        self.check()?;
        let mut writers = self.writers(cur);
        while cur.slot == 0 || self.col(cur.slot) != 0 {
            let col = self.col(cur.slot);
            self.write_field(&mut writers[col], None, w, cur, src.filler())?;
        }
        Ok(())
    }
}

impl<W> Revealer for S3Csv<W> {
    type Cover = ();
    type Stego = str;

    fn reveal(
        &self,
        _: &(),
        stego: &str,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        let mut r = StrReadWraper::new_std(stego.as_bytes());
        self.reveal_from(&mut r, cur, dst)
    }
}

/// The schema does not fit the params: the data method is the header one (`with_params`), so
/// both segments must be the same `S3Csv`.
impl<W> MethodParams for &S3Csv<W> {
    fn to_params(&self) -> ParamBytes {
        ParamBytes::default()
    }

    fn from_params(_: &ParamBytes) -> Result<Self> {
        Err(Error::InvalidS3Schema(
            "the params do not hold the schema, use `with_params`",
        ))
    }

    fn with_params(&self, params: &ParamBytes) -> Result<Self> {
        if params.iter().any(|b| *b != 0) {
            return Err(Error::InvalidHeader("unused S3Csv params are not zero"))
        }
        Ok(*self)
    }

    fn same_slot_unit(&self, other: &Self) -> bool {
        std::ptr::eq(*self, *other)
    }
}
