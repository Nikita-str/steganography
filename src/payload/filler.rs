use super::low_mask;
use crate::keystream::{
    HIDER_STREAM, Keystream, KeystreamKind, KeystreamRegistry, Seed, StreamId,
    random_seed,
};

/// Source of bits: the padding, the whitening keystream or the hider randomness.
pub trait Filler {
    /// `n <= 64`; the bits above `n` are zero. The calls form one continuous bit stream
    /// (whitening relies on it); `fill` may skip the bits buffered by `bits`.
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

/// Filler bits from a keystream, taken by `u64` words.
pub struct StreamFiller<K> {
    ks: K,
    word: u64,
    rest: u8,
}
impl<K: Keystream> StreamFiller<K> {
    pub fn new(ks: K) -> Self {
        Self { ks, word: 0, rest: 0 }
    }
}
impl StreamFiller<Box<dyn Keystream>> {
    /// Unkeyed: a random seed, nothing to share with the revealer (the hider randomness).
    pub fn os_seeded(kind: &KeystreamKind) -> Self {
        Self::keyed(kind, &random_seed(), HIDER_STREAM)
    }

    /// `seed` from a `Kdf`, so the revealer can repeat the stream (e.g. `DATA_STREAM`).
    pub fn keyed(kind: &KeystreamKind, seed: &Seed, stream: StreamId) -> Self {
        Self::new(kind.stream(seed, stream))
    }
}
impl Default for StreamFiller<Box<dyn Keystream>> {
    fn default() -> Self {
        Self::os_seeded(&KeystreamRegistry::DEFAULT)
    }
}
impl<K: Keystream> Filler for StreamFiller<K> {
    #[inline]
    fn bits(&mut self, n: u8) -> u64 {
        debug_assert!(n <= 64);
        if n <= self.rest {
            let ret = self.word & low_mask(n);
            self.word = self.word.unbounded_shr(n as u32);
            self.rest -= n;
            return ret
        }

        let next = self.ks.next_word();
        let need = n - self.rest;
        let ret = (self.word | next.unbounded_shl(self.rest as u32)) & low_mask(n);
        self.word = next.unbounded_shr(need as u32);
        self.rest = 64 - need;
        ret
    }

    fn fill(&mut self, buf: &mut [u8]) {
        self.ks.fill_stream(buf);
    }
}
