//! A chunk of `n <= 64` payload bits `x` is written as mixed-radix digits: while `max >= r` the
//! digit is `x % r` (then `x /= r`, `max /= r`, `max` starts at `2^n - 1`); the digit with
//! `max < r` is the last one of the chunk. Its range above `max` is not data, so it gets a random
//! multiple of `max + 1` (the reader takes `d % (max + 1)`): every value `< r` can appear.
//! Both sides track `max`, so the chunk ends at the same digit.

use std::io::Result;

use super::RngMinimal;
use crate::payload::{PayloadSrc, low_mask};

/// Hide side: payload bits → digits.
#[derive(Debug, Default)]
pub struct S3DigitSrc {
    x: u64,
    max: u64,
    open: bool,
}

impl S3DigitSrc {
    #[inline(always)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens a chunk of `1..=64` bits (filler above the payload at its end).
    /// # Returns
    /// `false` (nothing is opened) if no payload bits are left.
    pub fn open(&mut self, n: u8, src: &mut PayloadSrc) -> Result<bool> {
        debug_assert!(!self.open && (1..=64).contains(&n));
        let Some(x) = src.take_slot(n)? else { return Ok(false) };
        (self.x, self.max, self.open) = (x, low_mask(n), true);
        Ok(true)
    }

    /// The next digit `< r` (`r > 1`) of the open chunk; closes it after its last digit.
    #[inline]
    pub fn digit(&mut self, r: u64, src: &mut PayloadSrc) -> u64 {
        debug_assert!(self.open && r > 1);
        if self.max >= r {
            let d = self.x % r;
            (self.x, self.max) = (self.x / r, self.max / r);
            return d
        }
        self.open = false;
        let span = self.max + 1;
        let count = (r - 1 - self.x) / span + 1;
        if count == 1 {
            return self.x
        }
        self.x + span * src.filler().r64_range_excl(0..count)
    }
}

/// Reveal side: digits → payload bits.
#[derive(Debug, Default)]
pub struct S3DigitDst {
    x: u64,
    mul: u64,
    max: u64,
    n: u8,
    open: bool,
}

impl S3DigitDst {
    #[inline(always)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens a chunk of `1..=64` bits.
    pub fn open(&mut self, n: u8) {
        debug_assert!(!self.open && (1..=64).contains(&n));
        (self.x, self.mul, self.max, self.n, self.open) = (0, 1, low_mask(n), n, true);
    }

    /// Feeds the digit `d < r` (`r > 1`).
    /// # Returns
    /// `(bits, n)` when the chunk is complete.
    #[inline]
    pub fn digit(&mut self, d: u64, r: u64) -> Option<(u64, u8)> {
        debug_assert!(self.open && d < r && r > 1);
        if self.max >= r {
            self.x += d * self.mul;
            (self.mul, self.max) = (self.mul * r, self.max / r);
            return None
        }
        self.open = false;
        // the mask: garbage digits must not set the bits above `n`
        let x = self.x.wrapping_add(d % (self.max + 1) * self.mul);
        Some((x & low_mask(self.n), self.n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::{PayloadDst, RngFiller};
    use rand::RngExt;

    /// Digits of `chunks` (the bits and the radices of each one) → bits.
    fn roundtrip(data: &[u8], chunks: &[(u8, &[u64])]) {
        let mut filler = RngFiller::new(rand::rng());
        let mut r = data;
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        let (mut digits, mut hide) = (S3DigitSrc::default(), vec![]);
        let mut hidden = 0;
        for &(n, radices) in chunks {
            if !digits.open(n, &mut src).unwrap() {
                break
            }
            hidden += 1;
            for &r in radices {
                assert!(digits.is_open(), "the chunk ended early: n={n}, {radices:?}");
                let d = digits.digit(r, &mut src);
                assert!(d < r);
                hide.push((d, r));
            }
            assert!(!digits.is_open(), "the chunk did not end: n={n}, {radices:?}");
        }

        let mut out = vec![];
        let mut dst = PayloadDst::new(&mut out);
        let mut digits = S3DigitDst::default();
        let mut hide = hide.into_iter();
        for &(n, radices) in &chunks[..hidden] {
            digits.open(n);
            let mut done = None;
            for (d, r) in hide.by_ref().take(radices.len()) {
                done = digits.digit(d, r);
            }
            let (bits, got_n) = done.unwrap();
            assert_eq!(got_n, n);
            let _ = dst.put(bits, n).unwrap();
        }
        dst.finish().unwrap();
        assert_eq!(&out[..data.len()], data, "{chunks:?}");
    }

    /// The chunk bits for `radices`: `floor(log2(product))`.
    fn bits_of(radices: &[u64]) -> u8 {
        radices.iter().product::<u64>().ilog2() as u8
    }

    #[test]
    fn test_digits_fixed() {
        let cases: &[&[u64]] = &[
            &[2],
            &[3],
            &[3, 7],
            &[2, 2, 2],
            &[4, 4],
            &[7, 3, 5],
            &[1 << 63],
            &[(1 << 63) + 1],
            &[u64::MAX],
            &[3, u64::MAX / 3],
            &[10u64.pow(18), 10],
        ];
        let mut rng = rand::rng();
        for radices in cases {
            let n = bits_of(radices);
            for _ in 0..50 {
                let data: Vec<u8> =
                    (0..n as usize * 3 / 8).map(|_| rng.random()).collect();
                let chunks = vec![(n, *radices); 3];
                roundtrip(&data, &chunks);
            }
        }
        // a chunk bigger than the product needs: the radix range bounds the last digit only
        roundtrip(&[0xFF; 8], &[(64, &[u64::MAX, u64::MAX])]);
        roundtrip(&[0xFF; 8], &[(64, &[2; 64])]);
    }

    #[test]
    fn test_digits_random() {
        let mut rng = rand::rng();
        for _ in 0..3000 {
            let mut chunks = vec![];
            for _ in 0..rng.random_range(1..5) {
                let mut radices = vec![];
                let mut prod = 1u64;
                loop {
                    let r = match rng.random_range(0..4) {
                        0 => rng.random_range(2..10),
                        1 => rng.random_range(2..100_000),
                        2 => rng.random_range(2..1 << 40),
                        _ => rng.random_range(2..=u64::MAX),
                    };
                    let Some(p) = prod.checked_mul(r) else { break };
                    prod = p;
                    radices.push(r);
                }
                if radices.is_empty() {
                    continue
                }
                chunks.push((bits_of(&radices), radices));
            }
            let bits: usize = chunks.iter().map(|(n, _)| *n as usize).sum();
            let data: Vec<u8> = (0..bits / 8).map(|_| rng.random()).collect();
            let chunks: Vec<_> = chunks.iter().map(|(n, r)| (*n, &r[..])).collect();
            roundtrip(&data, &chunks);
        }
    }

    /// The last digit is not limited by `max`: e.g. 2 bits in a radix 7 digit reach 4..7 too.
    #[test]
    fn test_digits_last_covers_radix() {
        let mut filler = RngFiller::new(rand::rng());
        let mut rng = rand::rng();
        let mut seen = [false; 7];
        for _ in 0..1000 {
            let data = [rng.random::<u8>()];
            let mut r = &data[..];
            let mut src = PayloadSrc::new(&mut r, &mut filler);
            let mut digits = S3DigitSrc::default();
            assert!(digits.open(2, &mut src).unwrap());
            seen[digits.digit(7, &mut src) as usize] = true;
        }
        assert!(seen.iter().all(|x| *x), "{seen:?}");
    }

    #[test]
    fn test_digits_eof() {
        let mut filler = RngFiller::new(rand::rng());
        let mut r: &[u8] = &[];
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        assert!(!S3DigitSrc::default().open(8, &mut src).unwrap());
    }

    #[test]
    fn test_digits_garbage_last() {
        // `d % (max + 1)` keeps a garbage last digit inside `n` bits
        let mut digits = S3DigitDst::default();
        digits.open(3);
        assert_eq!(digits.digit(2, 3), None);
        let (bits, n) = digits.digit(u64::MAX - 1, u64::MAX).unwrap();
        assert_eq!(n, 3);
        assert!(bits < 8);
    }
}
