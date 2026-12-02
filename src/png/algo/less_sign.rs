use std::ops::ControlFlow;

use image::RgbImage;

use crate::payload::{PayloadDst, PayloadSrc, low_mask};
use crate::prelude::*;
use crate::stego::{Cursor, HideReport, Hider, MethodParams, ParamBytes, Revealer};

/// LSB replacement: a slot is a channel, or a pixel in the gray mode (the pixel becomes gray).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LessSign {
    bits: u8,
    gray: bool,
}

impl LessSign {
    pub const HEADER_BITS: u8 = 1;
    /// Pixels checked by `detect_gray`.
    pub const GRAY_CHECK_PIXELS: usize = 256;

    pub fn new(bits: u8, gray: bool) -> Result<Self> {
        if !(1..=MAX_BIT_PER_CHAN).contains(&bits) {
            return Err(Error::InvalidBits(bits))
        }
        Ok(Self { bits, gray })
    }

    /// The method for the header segment.
    pub fn header(gray: bool) -> Self {
        Self { bits: Self::HEADER_BITS, gray }
    }

    pub fn bits(&self) -> u8 {
        self.bits
    }

    pub fn gray(&self) -> bool {
        self.gray
    }

    /// The gray mode makes every pixel gray, so the first pixels are enough.
    pub fn detect_gray(img: &RgbImage) -> bool {
        let is_gray = |p: &image::Rgb<u8>| p.0[0] == p.0[1] && p.0[0] == p.0[2];
        img.pixels().take(Self::GRAY_CHECK_PIXELS).all(is_gray)
    }

    const fn slot_len<const GRAY: bool>() -> usize {
        if GRAY { 3 } else { 1 }
    }

    fn keep_mask(&self) -> u8 {
        !(low_mask(self.bits) as u8)
    }

    fn slots_from<const GRAY: bool>(img: &mut RgbImage, slot: u64) -> &mut [u8] {
        let start = slot as usize * Self::slot_len::<GRAY>();
        img.get_mut(start..).unwrap_or_default()
    }

    #[inline(always)]
    fn put_slot<const GRAY: bool>(slot: &mut [u8], low: u8, keep: u8) {
        if GRAY {
            let [r, g, b] = [slot[0], slot[1], slot[2]].map(u16::from);
            // grayscale coefs: 299 587 114 ~ (12 23 5) / 40
            let gray = ((12 * r + 23 * g + 5 * b) / 40) as u8;
            slot.fill(gray & keep | low);
        } else {
            slot[0] = slot[0] & keep | low;
        }
    }

    fn hide_slots<const GRAY: bool>(
        &self,
        img: &mut RgbImage,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<()> {
        let (n, keep) = (self.bits, self.keep_mask());
        let slots = Self::slots_from::<GRAY>(img, cur.slot);
        for slot in slots.chunks_exact_mut(Self::slot_len::<GRAY>()) {
            let (bits, real) = src.take(n)?;
            if real == 0 {
                break
            }
            let low = if real < n {
                bits | (src.fill_bits(n - real) << real)
            } else {
                bits
            };
            Self::put_slot::<GRAY>(slot, low as u8, keep);
            cur.slot += 1;
            if real < n {
                break
            }
        }
        Ok(())
    }

    fn fill_slots<const GRAY: bool>(
        &self,
        img: &mut RgbImage,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) {
        let (n, keep) = (self.bits, self.keep_mask());
        let slots = Self::slots_from::<GRAY>(img, cur.slot);
        for slot in slots.chunks_exact_mut(Self::slot_len::<GRAY>()) {
            Self::put_slot::<GRAY>(slot, src.fill_bits(n) as u8, keep);
            cur.slot += 1;
        }
    }

    fn reveal_slots<const GRAY: bool>(
        &self,
        img: &RgbImage,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        let (n, mask) = (self.bits, !self.keep_mask());
        let start = cur.slot as usize * Self::slot_len::<GRAY>();
        let slots = img.get(start..).unwrap_or_default();
        for slot in slots.chunks_exact(Self::slot_len::<GRAY>()) {
            cur.slot += 1;
            if dst.put((slot[0] & mask) as u64, n)?.is_break() {
                return Ok(ControlFlow::Break(()))
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

impl Hider for LessSign {
    type Cover = ();
    type Stego = RgbImage;

    fn capacity_bits(&self, _: &(), stego: &RgbImage, cur: &Cursor) -> Option<u64> {
        let slots = stego.len() as u64 / if self.gray { 3 } else { 1 };
        Some(slots.saturating_sub(cur.slot) * self.bits as u64)
    }

    fn hide(
        &self,
        _: &(),
        stego: &mut RgbImage,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        let start = src.bits_taken();
        match self.gray {
            true => self.hide_slots::<true>(stego, cur, src)?,
            false => self.hide_slots::<false>(stego, cur, src)?,
        }
        Ok(HideReport { bits: src.bits_taken() - start })
    }

    fn fill_rest(
        &self,
        _: &(),
        stego: &mut RgbImage,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<()> {
        match self.gray {
            true => self.fill_slots::<true>(stego, cur, src),
            false => self.fill_slots::<false>(stego, cur, src),
        }
        Ok(())
    }
}

impl Revealer for LessSign {
    type Cover = ();
    type Stego = RgbImage;

    fn reveal(
        &self,
        _: &(),
        stego: &RgbImage,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        match self.gray {
            true => self.reveal_slots::<true>(stego, cur, dst),
            false => self.reveal_slots::<false>(stego, cur, dst),
        }
    }
}

impl MethodParams for LessSign {
    fn to_params(&self) -> ParamBytes {
        let mut params = ParamBytes::default();
        params[0] = self.bits | ((self.gray as u8) << 7);
        params
    }

    fn from_params(params: &ParamBytes) -> Result<Self> {
        if params[1..].iter().any(|b| *b != 0) {
            return Err(Error::InvalidHeader("unused LessSign params are not zero"))
        }
        Self::new(params[0] & 0x7F, params[0] >> 7 != 0)
    }

    fn same_slot_unit(&self, other: &Self) -> bool {
        self.gray == other.gray
    }
}
