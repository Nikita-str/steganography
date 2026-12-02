use std::ops::ControlFlow;

use image::RgbImage;

use crate::payload::{PayloadDst, PayloadSrc};
use crate::prelude::*;
use crate::stego::{Cursor, HideReport, Hider, MethodParams, ParamBytes, Revealer};

/// A channel changes by `±d` (`d` = `bits` payload bits) in a random direction (forced near
/// `0` / `255`); reveal by `|cover - stego|`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delta {
    bits: u8,
}

impl Delta {
    pub const HEADER_BITS: u8 = 1;

    pub fn new(bits: u8) -> Result<Self> {
        if !(1..=MAX_BIT_PER_CHAN).contains(&bits) {
            return Err(Error::InvalidBits(bits))
        }
        Ok(Self { bits })
    }

    /// The method for the header segment.
    pub fn header() -> Self {
        Self { bits: Self::HEADER_BITS }
    }

    pub fn bits(&self) -> u8 {
        self.bits
    }

    #[inline(always)]
    fn shift(v: u8, d: u8, up: bool) -> u8 {
        let (can_up, can_down) = (v <= u8::MAX - d, v >= d);
        if can_up && (up || !can_down) { v + d } else { v - d }
    }
}

impl Hider for Delta {
    type Cover = ();
    type Stego = RgbImage;

    fn capacity_bits(&self, _: &(), stego: &RgbImage, cur: &Cursor) -> Option<u64> {
        Some((stego.len() as u64).saturating_sub(cur.slot) * self.bits as u64)
    }

    fn hide(
        &self,
        _: &(),
        stego: &mut RgbImage,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        let start = src.bits_taken();
        let (mut dirs, mut dirs_left) = (0u64, 0u8);
        for chan in stego.get_mut(cur.slot as usize..).unwrap_or_default() {
            let Some(d) = src.take_slot(self.bits)? else { break };
            cur.slot += 1;
            if dirs_left == 0 {
                (dirs, dirs_left) = (src.fill_bits(64), 64);
            }
            *chan = Self::shift(*chan, d as u8, dirs & 1 != 0);
            (dirs, dirs_left) = (dirs >> 1, dirs_left - 1);
        }
        Ok(HideReport { bits: src.bits_taken() - start })
    }
}

impl Revealer for Delta {
    type Cover = RgbImage;
    type Stego = RgbImage;

    fn reveal(
        &self,
        cover: &RgbImage,
        stego: &RgbImage,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        if cover.dimensions() != stego.dimensions() {
            let ((w0, h0), (w1, h1)) = (cover.dimensions(), stego.dimensions());
            return Err(Error::ImageInconsistentSize(w0, h0, w1, h1))
        }
        let start = cur.slot as usize;
        let pairs = cover.get(start..).unwrap_or_default().iter();
        for (a, b) in pairs.zip(stego.get(start..).unwrap_or_default()) {
            cur.slot += 1;
            if dst.put(a.abs_diff(*b) as u64, self.bits)?.is_break() {
                return Ok(ControlFlow::Break(()))
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

impl MethodParams for Delta {
    fn to_params(&self) -> ParamBytes {
        let mut params = ParamBytes::default();
        params[0] = self.bits;
        params
    }

    fn from_params(params: &ParamBytes) -> Result<Self> {
        if params[1..].iter().any(|b| *b != 0) {
            return Err(Error::InvalidHeader("unused Delta params are not zero"))
        }
        Self::new(params[0])
    }
}
