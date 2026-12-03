use crate::payload::low_mask;

/// A bit sequence in the payload order (the low bit of a byte goes first).
pub struct BitSeq {
    /// Bits past `len` are zero.
    words: Vec<u64>,
    len: u64,
}

impl BitSeq {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let words = bytes
            .chunks(8)
            .map(|c| {
                let mut word = [0; 8];
                word[..c.len()].copy_from_slice(c);
                u64::from_le_bytes(word)
            })
            .collect();
        Self { words, len: bytes.len() as u64 * 8 }
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn bit(&self, i: u64) -> bool {
        debug_assert!(i < self.len);
        self.words[(i / 64) as usize] >> (i % 64) & 1 != 0
    }

    pub fn ones(&self) -> u64 {
        self.words.iter().map(|w| w.count_ones() as u64).sum()
    }

    pub fn ones_ratio(&self) -> f64 {
        self.ones() as f64 / self.len as f64
    }

    /// Ones ratio of each bit index in a `width`-bit slot (e.g. the value bits of a chunk).
    pub fn slot_ones_ratio(&self, width: u8) -> Vec<f64> {
        let (width, slots) = (width as u64, self.len / width as u64);
        (0..width)
            .map(|k| {
                let ones = (0..slots).filter(|s| self.bit(s * width + k)).count();
                ones as f64 / slots as f64
            })
            .collect()
    }

    /// Ones in each whole block of `block` bits: `Binomial(block, 1/2)` for random bits.
    pub fn block_ones(&self, block: u64) -> Vec<u64> {
        (0..self.len / block)
            .map(|b| self.ones_in(b * block, block))
            .collect()
    }

    /// `r(lag) = 1 - 2 P(b[i] != b[i + lag])` for `lag` in `1..=max_lag`. Random bits:
    /// `|r| ~ 1 / sqrt(len)`; a period `p` gives `r(p) = 1`, a constant bit every `p` bits gives
    /// a peak at `p`.
    pub fn autocorr(&self, max_lag: u64) -> Vec<f64> {
        (1..=max_lag.min(self.len.saturating_sub(1)))
            .map(|lag| {
                let n = self.len - lag;
                let diff: u64 = (0..n)
                    .step_by(64)
                    .map(|i| {
                        let x = self.word_at(i) ^ self.word_at(i + lag);
                        (x & low_mask((n - i).min(64) as u8)).count_ones() as u64
                    })
                    .sum();
                1.0 - 2.0 * diff as f64 / n as f64
            })
            .collect()
    }

    /// The worst deviation from random bits in sigmas: the ones ratio and `autocorr(max_lag)`.
    pub fn max_sigma(&self, max_lag: u64) -> f64 {
        let n = self.len as f64;
        let ones = (self.ones() as f64 - n / 2.0).abs() / (n.sqrt() / 2.0);
        let corr = self.autocorr(max_lag).into_iter().enumerate();
        let corr = corr.map(|(i, r)| r.abs() * (n - 1.0 - i as f64).sqrt());
        corr.fold(ones, f64::max)
    }

    /// 64 bits from `i` (zeros past the end).
    fn word_at(&self, i: u64) -> u64 {
        let (w, s) = ((i / 64) as usize, (i % 64) as u32);
        let lo = self.words.get(w).map_or(0, |x| x >> s);
        let hi = match s {
            0 => 0,
            _ => self.words.get(w + 1).map_or(0, |x| x << (64 - s)),
        };
        lo | hi
    }

    fn ones_in(&self, start: u64, n: u64) -> u64 {
        (0..n)
            .step_by(64)
            .map(|i| {
                let word = self.word_at(start + i) & low_mask((n - i).min(64) as u8);
                word.count_ones() as u64
            })
            .sum()
    }
}
