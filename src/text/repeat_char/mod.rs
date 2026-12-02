//! RepeatChar: modifies a given text. A slot is a chunk of `bit_freq` chars of the cover:
//! bit `1` inserts a typo after a random char of the chunk (a repeat of it, or `a` / `b` when
//! the next char is the same), bit `0` keeps the chunk. End marker: two typos in one chunk.

use std::fmt;
use std::io::Write;
use std::marker::PhantomData;
use std::ops::ControlFlow;
use std::str::Chars;

use crate::payload::{Filler, PayloadDst, PayloadSrc, RandPool};
use crate::prelude::*;
use crate::stego::{Cursor, HideReport, Hider, MethodParams, ParamBytes, Revealer};

#[cfg(test)]
mod tests;

pub const MIN_BIT_FREQ: u16 = 5;

pub trait RepeatTypo {
    /// The char inserted between `cur` and `next`; must differ from `next`.
    fn next_typo(&self, cur: char, next: char) -> char;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatConstTypo {
    a: char,
    b: char,
}
impl RepeatConstTypo {
    /// # panic
    /// * if `a == b`
    pub fn new(a: char, b: char) -> Self {
        assert_ne!(a, b);
        Self { a, b }
    }
}
impl Default for RepeatConstTypo {
    fn default() -> Self {
        Self { a: ' ', b: '.' }
    }
}
impl RepeatTypo for RepeatConstTypo {
    fn next_typo(&self, cur: char, next: char) -> char {
        if cur != next {
            cur
        } else if self.a == next {
            self.b
        } else {
            self.a
        }
    }
}

/// Hide: cover `str`, stego `W` (the hider writes the text from its cursor on).
/// Reveal: cover `str`, stego `str` (`W` is not used).
pub struct RepeatChar<T = RepeatConstTypo, W: ?Sized = dyn Write> {
    bit_freq: u16,
    typo: T,
    _stego: PhantomData<fn(&mut W)>,
}

impl<T: Clone, W: ?Sized> Clone for RepeatChar<T, W> {
    fn clone(&self) -> Self {
        Self {
            bit_freq: self.bit_freq,
            typo: self.typo.clone(),
            _stego: PhantomData,
        }
    }
}
impl<T: Copy, W: ?Sized> Copy for RepeatChar<T, W> {}
impl<T: PartialEq, W: ?Sized> PartialEq for RepeatChar<T, W> {
    fn eq(&self, other: &Self) -> bool {
        self.bit_freq == other.bit_freq && self.typo == other.typo
    }
}
impl<T: Eq, W: ?Sized> Eq for RepeatChar<T, W> {}
impl<T: fmt::Debug, W: ?Sized> fmt::Debug for RepeatChar<T, W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut f = f.debug_struct("RepeatChar");
        f.field("bit_freq", &self.bit_freq).field("typo", &self.typo).finish()
    }
}

impl<T, W: ?Sized> RepeatChar<T, W> {
    pub fn new(bit_freq: u16, typo: T) -> Result<Self> {
        if bit_freq < MIN_BIT_FREQ {
            return Err(Error::TooSmallBitFreq(bit_freq))
        }
        Ok(Self { bit_freq, typo, _stego: PhantomData })
    }

    pub fn bit_freq(&self) -> u16 {
        self.bit_freq
    }

    fn capacity(&self, cover: &str, cur: &Cursor) -> u64 {
        let chunks = cover.chars().count() as u64 / self.bit_freq as u64;
        chunks.saturating_sub(cur.slot)
    }

    fn rest_from<'s>(&self, cover: &'s str, cur: &Cursor) -> &'s str {
        let mut chars = cover.chars();
        let n = cur.slot.saturating_mul(self.bit_freq as u64);
        for _ in 0..n {
            if chars.next().is_none() {
                break
            }
        }
        chars.as_str()
    }

    /// `None` if `s` has less than `bit_freq` chars.
    fn split_chunk<'s>(&self, s: &'s str) -> Option<(&'s str, &'s str)> {
        let mut chars = s.chars();
        for _ in 0..self.bit_freq {
            chars.next()?;
        }
        Some(s.split_at(s.len() - chars.as_str().len()))
    }

    /// `None`: the stego (or the chunk) ended, or the end marker.
    fn read_chunk(&self, cover: &mut Chars, stego: &mut Chars) -> Result<Option<bool>> {
        let mut bit = false;
        for _ in 0..self.bit_freq {
            let Some(b) = stego.next() else { return Ok(None) };
            let Some(a) = cover.next() else {
                return Err(Error::InconsistentInitText)
            };
            if a != b {
                if bit {
                    return Ok(None)
                }
                bit = true;
                stego.next();
            }
        }
        Ok(Some(bit))
    }

    /// No-header mode: reveals until the end marker (or the text end) into `w`.
    pub fn reveal_all(&self, cover: &str, stego: &str, w: &mut dyn Write) -> Result<()> {
        let mut dst = PayloadDst::new(w);
        // no limit: the carrier end or the end marker
        let _ = self.reveal(cover, stego, &mut Cursor::default(), &mut dst)?;
        let (_, tail_n) = dst.finish()?;
        if tail_n != 0 {
            return Err(Error::IncompleteByte)
        }
        Ok(())
    }
}

impl<T: RepeatTypo, W: Write + ?Sized> RepeatChar<T, W> {
    /// No-header mode: the whole `msg`, then the end marker.
    pub fn hide_all(
        &self,
        cover: &str,
        msg: &[u8],
        stego: &mut W,
        filler: &mut dyn Filler,
    ) -> Result<()> {
        let mut cur = Cursor::default();
        let (need, cap) = (msg.len() as u64 * 8, self.capacity(cover, &cur));
        if cap < need {
            return Err(Error::CapacityExceeded { bits_left: need - cap })
        }
        let mut r = msg;
        let mut src = PayloadSrc::new(&mut r, filler);
        self.hide(cover, stego, &mut cur, &mut src)?;
        self.fill_rest(cover, stego, &mut cur, &mut src)?;
        stego.flush()?;
        Ok(())
    }

    /// Writes `chunk` with a typo after each char index in `after` (sorted, `< bit_freq - 1`).
    fn write_typos(&self, chunk: &str, after: &[usize], w: &mut W) -> Result<()> {
        let mut chars = chunk.char_indices();
        let (mut done, mut skipped) = (0, 0);
        for &p in after {
            let (_, cur) = chars.nth(p - skipped).unwrap();
            let (next_i, next) = chars.clone().next().unwrap();
            skipped = p + 1;
            w.write_all(&chunk.as_bytes()[done..next_i])?;
            let mut buf = [0; 4];
            w.write_all(self.typo.next_typo(cur, next).encode_utf8(&mut buf).as_bytes())?;
            done = next_i;
        }
        w.write_all(&chunk.as_bytes()[done..])?;
        Ok(())
    }
}

impl<T: RepeatTypo, W: Write + ?Sized> Hider for RepeatChar<T, W> {
    type Cover = str;
    type Stego = W;

    fn capacity_bits(&self, cover: &str, _: &Self::Stego, cur: &Cursor) -> Option<u64> {
        Some(self.capacity(cover, cur))
    }

    /// At the carrier end also writes the tail shorter than a chunk.
    fn hide(
        &self,
        cover: &str,
        stego: &mut Self::Stego,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        let start = src.bits_taken();
        let mut rnd = RandPool::default();
        let mut rest = self.rest_from(cover, cur);
        loop {
            let Some((chunk, tail)) = self.split_chunk(rest) else {
                if !rest.is_empty() {
                    stego.write_all(rest.as_bytes())?;
                    cur.slot += 1;
                }
                break
            };
            let Some(bit) = src.take_slot(1)? else { break };
            if bit == 0 {
                stego.write_all(chunk.as_bytes())?;
            } else {
                let at = rnd.below(self.bit_freq as usize - 1, src);
                self.write_typos(chunk, &[at], stego)?;
            }
            cur.slot += 1;
            rest = tail;
        }
        Ok(HideReport { bits: src.bits_taken() - start })
    }

    /// The end marker in the next chunk (if it is whole), then the rest of the text as is.
    fn fill_rest(
        &self,
        cover: &str,
        stego: &mut Self::Stego,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<()> {
        let mut rest = self.rest_from(cover, cur);
        if let Some((chunk, tail)) = self.split_chunk(rest) {
            let last = self.bit_freq as usize - 2;
            let at = RandPool::default().below(last, src);
            self.write_typos(chunk, &[at, last], stego)?;
            rest = tail;
            cur.slot += 1;
        }
        stego.write_all(rest.as_bytes())?;
        cur.slot += rest.chars().count().div_ceil(self.bit_freq as usize) as u64;
        Ok(())
    }
}

impl<T, W: ?Sized> Revealer for RepeatChar<T, W> {
    type Cover = str;
    type Stego = str;

    /// Re-reads the chunks before `cur`: a `1` chunk is one char longer in the stego.
    /// The end marker ends the carrier.
    fn reveal(
        &self,
        cover: &str,
        stego: &str,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        let (mut c, mut s) = (cover.chars(), stego.chars());
        let mut slot = 0;
        while let Some(bit) = self.read_chunk(&mut c, &mut s)? {
            slot += 1;
            if slot <= cur.slot {
                continue
            }
            cur.slot = slot;
            if dst.put(bit as u64, 1)?.is_break() {
                return Ok(ControlFlow::Break(()))
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

/// The slot is `bit_freq` chars, so all segments of a carrier need the same `bit_freq`.
impl<T: Default, W: ?Sized> MethodParams for RepeatChar<T, W> {
    fn to_params(&self) -> ParamBytes {
        let mut params = ParamBytes::default();
        params[..2].copy_from_slice(&self.bit_freq.to_le_bytes());
        params
    }

    fn from_params(params: &ParamBytes) -> Result<Self> {
        if params[2..].iter().any(|b| *b != 0) {
            return Err(Error::InvalidHeader("unused RepeatChar params are not zero"))
        }
        Self::new(u16::from_le_bytes([params[0], params[1]]), T::default())
    }

    fn same_slot_unit(&self, other: &Self) -> bool {
        self.bit_freq == other.bit_freq
    }
}
