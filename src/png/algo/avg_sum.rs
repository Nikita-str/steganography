use std::cmp::Ordering;
use std::ops::ControlFlow;

use image::RgbImage;

use crate::payload::{PayloadDst, PayloadSrc, RandPool};
use crate::prelude::*;
use crate::stego::{Cursor, HideReport, Hider, MethodParams, ParamBytes, Revealer};

/// The sum of `chunk_size` channels `% 2^bits` = `bits` payload bits.
/// Hide takes the smaller shift (up or down, random on a tie) and spreads it by `±1` over the
/// channels of the chunk in a random order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvgSum {
    bits: u8,
    chunk_size: u8,
}

impl AvgSum {
    pub const MAX_BITS: u8 = 6;
    pub const MAX_CHUNK_SIZE: u8 = 64;
    pub const HEADER_BITS: u8 = 4;
    pub const HEADER_CHUNK_SIZE: u8 = 8;

    pub fn new(bits: u8, chunk_size: u8) -> Result<Self> {
        let valid = (1..=Self::MAX_BITS).contains(&bits)
            && (1..=Self::MAX_CHUNK_SIZE).contains(&chunk_size);
        if !valid {
            return Err(Error::InvalidAvgSumParams { bits, chunk_size })
        }
        Ok(Self { bits, chunk_size })
    }

    /// The method for the header segment.
    pub fn header() -> Self {
        Self { bits: Self::HEADER_BITS, chunk_size: Self::HEADER_CHUNK_SIZE }
    }

    pub fn bits(&self) -> u8 {
        self.bits
    }

    pub fn chunk_size(&self) -> u8 {
        self.chunk_size
    }

    fn rem_mask(&self) -> u16 {
        (1 << self.bits) - 1
    }

    fn chunk_sum(chunk: &[u8]) -> u16 {
        chunk.iter().map(|x| *x as u16).sum()
    }

    /// `(sum ± m) % 2^bits == value`; returns `(m, up)`.
    fn choose_shift(
        &self,
        chunk: &[u8],
        value: u16,
        rnd: &mut RandPool,
        src: &mut PayloadSrc,
    ) -> (u16, bool) {
        let sum = Self::chunk_sum(chunk);
        let up_m = value.wrapping_sub(sum) & self.rem_mask();
        if up_m == 0 {
            return (0, true)
        }
        let down_m = (self.rem_mask() + 1) - up_m;
        let up = match up_m.cmp(&down_m) {
            Ordering::Less => true,
            Ordering::Greater => false,
            Ordering::Equal => rnd.bits(1, src) != 0,
        };
        let room_up = u8::MAX as u16 * chunk.len() as u16 - sum;
        // One of the directions always fits: `room_up + sum >= 255 >= 2^bits`.
        let up = if up { up_m <= room_up } else { down_m > sum };
        (if up { up_m } else { down_m }, up)
    }

    /// `±1` per channel in a random order, cycling while `m > 0`. The caller checks the room.
    fn spread(
        chunk: &mut [u8],
        mut m: u16,
        up: bool,
        rnd: &mut RandPool,
        src: &mut PayloadSrc,
    ) {
        if m == 0 {
            return
        }
        let n = chunk.len();
        let mut order: [u8; Self::MAX_CHUNK_SIZE as usize] =
            std::array::from_fn(|i| i as u8);
        let (bound, step) = if up { (u8::MAX, 1) } else { (0, u8::MAX) };
        let mut first_pass = true;
        while m > 0 {
            for i in 0..n {
                if first_pass {
                    let j = i + rnd.below(n - i, src);
                    order.swap(i, j);
                }
                let x = &mut chunk[order[i] as usize];
                if *x != bound {
                    *x = x.wrapping_add(step);
                    m -= 1;
                    if m == 0 {
                        return
                    }
                }
            }
            first_pass = false;
        }
    }
}

impl Hider for AvgSum {
    type Cover = ();
    type Stego = RgbImage;

    fn capacity_bits(&self, _: &(), stego: &RgbImage, cur: &Cursor) -> Option<u64> {
        let chans = (stego.len() as u64).saturating_sub(cur.slot);
        Some(chans / self.chunk_size as u64 * self.bits as u64)
    }

    fn hide(
        &self,
        _: &(),
        stego: &mut RgbImage,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        let start = src.bits_taken();
        let mut rnd = RandPool::default();
        let chans = stego.get_mut(cur.slot as usize..).unwrap_or_default();
        for chunk in chans.chunks_exact_mut(self.chunk_size as usize) {
            let Some(value) = src.take_slot(self.bits)? else { break };
            cur.slot += self.chunk_size as u64;
            let (m, up) = self.choose_shift(chunk, value as u16, &mut rnd, src);
            Self::spread(chunk, m, up, &mut rnd, src);
        }
        Ok(HideReport { bits: src.bits_taken() - start })
    }
}

impl Revealer for AvgSum {
    type Cover = ();
    type Stego = RgbImage;

    fn reveal(
        &self,
        _: &(),
        stego: &RgbImage,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        let chans = stego.get(cur.slot as usize..).unwrap_or_default();
        for chunk in chans.chunks_exact(self.chunk_size as usize) {
            cur.slot += self.chunk_size as u64;
            let value = Self::chunk_sum(chunk) & self.rem_mask();
            if dst.put(value as u64, self.bits)?.is_break() {
                return Ok(ControlFlow::Break(()))
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

impl MethodParams for AvgSum {
    fn to_params(&self) -> ParamBytes {
        let mut params = ParamBytes::default();
        params[0] = self.bits;
        params[1] = self.chunk_size;
        params
    }

    fn from_params(params: &ParamBytes) -> Result<Self> {
        if params[2..].iter().any(|b| *b != 0) {
            return Err(Error::InvalidHeader("unused AvgSum params are not zero"))
        }
        Self::new(params[0], params[1])
    }
}
