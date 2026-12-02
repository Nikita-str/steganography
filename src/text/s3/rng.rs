use super::S3BitBuf;
use rand::{Rng, RngCore};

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

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug)]
pub struct RngBuf {
    buf: S3BitBuf,
}
impl RngBuf {
    pub fn new<R: RngMinimal>(rng: &mut R) -> Self {
        let buf = S3BitBuf {
            lower_bits: rng.r64(),
            upper_bits: rng.r64(),
            bit_rest: S3BitBuf::FULL_SIZE,
        };
        Self { buf }
    }

    #[inline]
    pub fn fill<R: RngMinimal + ?Sized>(&mut self, rng: &mut R) {
        if self.buf.bit_rest >= S3BitBuf::HALF_SIZE {
            return
        }

        let r_bits = rng.r64();
        self.buf.fill(r_bits, S3BitBuf::HALF_SIZE);
    }

    #[inline]
    pub fn r_bits(&mut self, n: u8) -> u64 {
        self.buf.take_bits(n)
    }

    #[inline]
    pub fn concat(&mut self, bits: u64, bits_n: u8, more_n: u8) -> u64 {
        bits | (self.r_bits(more_n) << bits_n)
    }
}

// TODO: test RngBuf
