use std::ops::ControlFlow;

use crate::payload::{Filler, PayloadDst, PayloadSrc};
use crate::stego::{Cursor, Header, HeaderData, Hider, MethodParams, Revealer};
use crate::{Error, MsgType, Result};

fn len_bits(len: u64) -> Result<u64> {
    len.checked_mul(8)
        .ok_or(Error::InvalidHeader("too big payload length"))
}

/// Hide over a sequence of carriers: the header segment, then the data segment.
/// The caller loops over the covers (and opens / saves them):
/// `for c in covers { if s.next(src, ..)?.is_break() { break } }; s.finish(src)`.
/// The header must fit into the first carrier.
pub struct HideSession<H> {
    header_method: H,
    method: H,
    /// The encoded header until it is written. A buffer: the header size comes from its type.
    header: Option<Vec<u8>>,
    len_bits: u64,
}

impl<H: Hider + MethodParams> HideSession<H> {
    /// `len`: payload length in bytes, exactly what the `src` of `next` holds.
    pub fn new(
        header: &dyn Header,
        header_method: H,
        method: H,
        ty: MsgType,
        len: u64,
    ) -> Result<Self> {
        if !method.same_slot_unit(&header_method) {
            return Err(Error::SlotUnitMismatch)
        }
        let data = HeaderData { len, ty, params: method.to_params() };
        let mut bytes = vec![0; header.size_bytes()];
        header.encode(&data, &mut bytes);
        Ok(Self {
            header_method,
            method,
            header: Some(bytes),
            len_bits: len_bits(len)?,
        })
    }

    /// `Break`: the whole payload is hidden (the rest of this carrier is filled).
    pub fn next(
        &mut self,
        src: &mut PayloadSrc,
        cover: &H::Cover,
        stego: &mut H::Stego,
    ) -> Result<ControlFlow<()>> {
        let mut cur = Cursor::default();
        if let Some(bytes) = self.header.take() {
            self.hide_header(&bytes, cover, stego, &mut cur, src.rng())?;
        }
        self.method.hide(cover, stego, &mut cur, src)?;
        if !src.is_eof()? {
            return Ok(ControlFlow::Continue(()))
        }
        if src.bits_taken() != self.len_bits {
            return Err(Error::PayloadLenMismatch)
        }
        self.method.fill_rest(cover, stego, &mut cur, src)?;
        Ok(ControlFlow::Break(()))
    }

    /// Checks that the whole payload is hidden.
    pub fn finish(&self, src: &mut PayloadSrc) -> Result<()> {
        if self.header.is_some() {
            return Err(Error::HeaderDoesNotFit)
        }
        if !src.is_eof()? {
            let bits_left = self.len_bits.saturating_sub(src.bits_taken());
            return Err(Error::CapacityExceeded { bits_left })
        }
        Ok(())
    }

    fn hide_header(
        &self,
        bytes: &[u8],
        cover: &H::Cover,
        stego: &mut H::Stego,
        cur: &mut Cursor,
        rng: &mut dyn Filler,
    ) -> Result<()> {
        let need = bytes.len() as u64 * 8;
        let cap = self.header_method.capacity_bits(cover, stego, cur);
        if cap.is_some_and(|cap| cap < need) {
            return Err(Error::HeaderDoesNotFit)
        }
        let mut r = bytes;
        // Plain: the padding comes from `rng`, so the data keystream stays aligned.
        let mut src = PayloadSrc::new(&mut r, rng);
        self.header_method.hide(cover, stego, cur, &mut src)?;
        if !src.is_eof()? {
            return Err(Error::HeaderDoesNotFit)
        }
        Ok(())
    }
}

struct DataSegment<R> {
    method: R,
    ty: MsgType,
    len_bits: u64,
    /// `dst.bits_put()` before the data.
    start: u64,
}

/// Reveal counterpart of `HideSession`; the data method is built from the header params.
pub struct RevealSession<Hd, R> {
    header: Hd,
    header_method: R,
    data: Option<DataSegment<R>>,
}

impl<Hd: Header, R: Revealer + MethodParams> RevealSession<Hd, R> {
    pub fn new(header: Hd, header_method: R) -> Self {
        Self { header, header_method, data: None }
    }

    /// `Break`: the whole payload is revealed.
    pub fn next(
        &mut self,
        dst: &mut PayloadDst,
        cover: &R::Cover,
        stego: &R::Stego,
    ) -> Result<ControlFlow<()>> {
        let mut cur = Cursor::default();
        let data = match &mut self.data {
            Some(data) => data,
            None => {
                let header = reveal_header(
                    &self.header,
                    &self.header_method,
                    cover,
                    stego,
                    &mut cur,
                )?;
                let len_bits = len_bits(header.len)?;
                dst.set_limit(len_bits);
                let method = self.header_method.with_params(&header.params)?;
                if !method.same_slot_unit(&self.header_method) {
                    return Err(Error::SlotUnitMismatch)
                }
                let start = dst.bits_put();
                self.data
                    .insert(DataSegment { method, ty: header.ty, len_bits, start })
            }
        };
        if data.len_bits == dst.bits_put() - data.start {
            return Ok(ControlFlow::Break(()))
        }
        data.method.reveal(cover, stego, &mut cur, dst)
    }

    /// Flushes `dst` and checks that the whole payload is revealed.
    pub fn finish(self, dst: PayloadDst) -> Result<MsgType> {
        let Some(data) = self.data else {
            return Err(Error::UnreadedHeader)
        };
        let got = dst.bits_put() - data.start;
        dst.finish()?;
        if got < data.len_bits {
            return Err(Error::UnfullResult(((data.len_bits - got) / 8) as usize))
        }
        Ok(data.ty)
    }
}

/// Reads the header segment from `cur` (left at the header end).
pub(crate) fn reveal_header<R: Revealer>(
    header: &dyn Header,
    method: &R,
    cover: &R::Cover,
    stego: &R::Stego,
    cur: &mut Cursor,
) -> Result<HeaderData> {
    let size = header.size_bytes();
    // A buffer: the header size comes from its type.
    let mut bytes = Vec::with_capacity(size);
    let mut dst = PayloadDst::new(&mut bytes);
    dst.set_limit(size as u64 * 8);
    let flow = method.reveal(cover, stego, cur, &mut dst)?;
    dst.finish()?;
    if flow.is_continue() || bytes.len() != size {
        return Err(Error::UnreadedHeader)
    }
    header.decode(&bytes)
}
