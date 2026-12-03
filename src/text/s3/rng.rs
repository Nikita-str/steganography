use rand::{Rng, RngCore};

use crate::payload::Filler;

pub trait RngMinimal {
    fn r8(&mut self) -> u8;
    fn r32(&mut self) -> u32;
    fn r64(&mut self) -> u64;

    fn r8_range(&mut self, range: std::ops::RangeInclusive<u8>) -> u8;
    fn r64_range_excl(&mut self, range: std::ops::Range<u64>) -> u64;

    /// Return random value in '0'..='9'
    fn r_char_num(&mut self) -> char {
        (self.r8_range(0..=9) + b'0') as char
    }
}

impl RngMinimal for rand::rngs::ThreadRng {
    fn r8(&mut self) -> u8 {
        self.next_u32() as u8
    }

    fn r32(&mut self) -> u32 {
        self.next_u32()
    }

    fn r64(&mut self) -> u64 {
        self.next_u64()
    }

    fn r8_range(&mut self, range: std::ops::RangeInclusive<u8>) -> u8 {
        self.random_range(range)
    }

    fn r64_range_excl(&mut self, range: std::ops::Range<u64>) -> u64 {
        self.random_range(range)
    }
}

impl RngMinimal for dyn Filler + '_ {
    fn r8(&mut self) -> u8 {
        self.bits(8) as u8
    }

    fn r32(&mut self) -> u32 {
        self.bits(32) as u32
    }

    fn r64(&mut self) -> u64 {
        self.bits(64)
    }

    fn r8_range(&mut self, range: std::ops::RangeInclusive<u8>) -> u8 {
        let (lo, hi) = (*range.start(), *range.end());
        lo + self.r64_range_excl(0..(hi - lo) as u64 + 1) as u8
    }

    /// Multiply-shift, the bias is `<= len / 2^32` (`len / 2^64` for `len > 2^16`).
    fn r64_range_excl(&mut self, range: std::ops::Range<u64>) -> u64 {
        let len = range.end - range.start;
        debug_assert!(len > 0);
        let x = if len <= 1 << 16 {
            (self.bits(32) * len) >> 32
        } else {
            ((self.bits(64) as u128 * len as u128) >> 64) as u64
        };
        range.start + x
    }
}

/// `dyn RngMinimal` over the payload filler.
pub struct FillerRng<'a>(pub &'a mut dyn Filler);

impl RngMinimal for FillerRng<'_> {
    fn r8(&mut self) -> u8 {
        self.0.r8()
    }

    fn r32(&mut self) -> u32 {
        self.0.r32()
    }

    fn r64(&mut self) -> u64 {
        self.0.r64()
    }

    fn r8_range(&mut self, range: std::ops::RangeInclusive<u8>) -> u8 {
        self.0.r8_range(range)
    }

    fn r64_range_excl(&mut self, range: std::ops::Range<u64>) -> u64 {
        self.0.r64_range_excl(range)
    }
}
