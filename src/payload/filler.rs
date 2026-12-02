use rand::RngCore;

use super::low_mask;

/// Source of bits for the cover area without payload.
pub trait Filler {
    /// `n <= 64`; the bits above `n` are zero.
    fn bits(&mut self, n: u8) -> u64;

    /// One call for a known amount of filler bits; override if the source fills faster.
    fn fill(&mut self, buf: &mut [u8]) {
        let mut words = buf.chunks_exact_mut(8);
        for word in &mut words {
            word.copy_from_slice(&self.bits(64).to_le_bytes());
        }
        let rest = words.into_remainder();
        if !rest.is_empty() {
            let word = self.bits(rest.len() as u8 * 8).to_le_bytes();
            rest.copy_from_slice(&word[..rest.len()]);
        }
    }
}

pub struct ZeroFiller;
impl Filler for ZeroFiller {
    #[inline(always)]
    fn bits(&mut self, _n: u8) -> u64 {
        0
    }

    fn fill(&mut self, buf: &mut [u8]) {
        buf.fill(0);
    }
}

/// Random bits from `rng`, taken by `u64` words.
pub struct RngFiller<R> {
    rng: R,
    word: u64,
    rest: u8,
}
impl<R: RngCore> RngFiller<R> {
    pub fn new(rng: R) -> Self {
        Self { rng, word: 0, rest: 0 }
    }
}
impl<R: RngCore> Filler for RngFiller<R> {
    #[inline]
    fn bits(&mut self, n: u8) -> u64 {
        debug_assert!(n <= 64);
        if n <= self.rest {
            let ret = self.word & low_mask(n);
            self.word = self.word.unbounded_shr(n as u32);
            self.rest -= n;
            return ret
        }

        let next = self.rng.next_u64();
        let need = n - self.rest;
        let ret = (self.word | next.unbounded_shl(self.rest as u32)) & low_mask(n);
        self.word = next.unbounded_shr(need as u32);
        self.rest = 64 - need;
        ret
    }

    fn fill(&mut self, buf: &mut [u8]) {
        self.rng.fill_bytes(buf);
    }
}
