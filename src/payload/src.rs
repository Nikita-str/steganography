use std::io::{BufRead, ErrorKind, Result};

use super::{Filler, low_mask};

/// Hide side: payload bytes → bits. One object goes through all parts / segments,
/// so a part does not have to end on a byte boundary.
pub struct PayloadSrc<'a> {
    r: &'a mut dyn BufRead,
    filler: &'a mut dyn Filler,
    /// The low `rest` bits are not taken yet; the bits above them are zero.
    word: u64,
    rest: u8,
    bytes_read: u64,
    reader_eof: bool,
}

impl<'a> PayloadSrc<'a> {
    pub fn new(r: &'a mut dyn BufRead, filler: &'a mut dyn Filler) -> Self {
        Self {
            r,
            filler,
            word: 0,
            rest: 0,
            bytes_read: 0,
            reader_eof: false,
        }
    }

    /// Takes up to `n <= 64` payload bits.
    /// # Return
    /// `(bits, real)`: `real < n` only at EOF; the bits above `real` are zero.
    #[inline]
    pub fn take(&mut self, n: u8) -> Result<(u64, u8)> {
        debug_assert!(n <= 64);
        if n <= self.rest {
            let bits = self.word & low_mask(n);
            self.word = self.word.unbounded_shr(n as u32);
            self.rest -= n;
            return Ok((bits, n))
        }
        self.take_next_word(n)
    }

    /// Takes `n <= 64` bits: payload bits low, filler bits above them (after EOF).
    #[inline]
    pub fn take_or_fill(&mut self, n: u8) -> Result<u64> {
        let (bits, real) = self.take(n)?;
        if real == n {
            return Ok(bits)
        }
        Ok(bits | (self.filler.bits(n - real) << real))
    }

    /// `take_or_fill` for one slot of `n > 0` bits: `None` if no payload bits are left.
    #[inline]
    pub fn take_slot(&mut self, n: u8) -> Result<Option<u64>> {
        let (bits, real) = self.take(n)?;
        if real == 0 {
            return Ok(None)
        }
        if real == n {
            return Ok(Some(bits))
        }
        Ok(Some(bits | (self.filler.bits(n - real) << real)))
    }

    /// Filler bits; also the hider's randomness (directions, channel choice).
    #[inline]
    pub fn fill_bits(&mut self, n: u8) -> u64 {
        self.filler.bits(n)
    }

    /// Filler bytes for a known amount of randomness: one `dyn` call.
    #[inline]
    pub fn fill(&mut self, buf: &mut [u8]) {
        self.filler.fill(buf)
    }

    pub fn filler(&mut self) -> &mut dyn Filler {
        self.filler
    }

    /// Looks ahead: `true` if no payload bits are left.
    pub fn is_eof(&mut self) -> Result<bool> {
        if self.rest == 0 && !self.reader_eof {
            (self.word, self.rest) = self.read_word()?;
        }
        Ok(self.rest == 0)
    }

    pub fn bits_taken(&self) -> u64 {
        self.bytes_read * 8 - self.rest as u64
    }

    /// Bits already read from the reader but not taken yet (state to continue in another session).
    pub fn bits_buffered(&self) -> u8 {
        self.rest
    }

    /// `n > rest`: the rest of the current word + the low bits of the next one.
    #[inline(never)]
    fn take_next_word(&mut self, n: u8) -> Result<(u64, u8)> {
        let (low, low_n) = (self.word, self.rest);
        let (next, next_n) = self.read_word()?;
        let high_n = (n - low_n).min(next_n);
        let bits = low | ((next & low_mask(high_n)) << low_n);
        self.word = next.unbounded_shr(high_n as u32);
        self.rest = next_n - high_n;
        Ok((bits, low_n + high_n))
    }

    /// Up to 8 bytes as `(word, bit count)`; less only at EOF.
    fn read_word(&mut self) -> Result<(u64, u8)> {
        let mut word = [0u8; 8];
        let mut n = 0;
        while n < 8 && !self.reader_eof {
            let bytes = match self.r.fill_buf() {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if bytes.is_empty() {
                self.reader_eof = true;
                break
            }
            let k = bytes.len().min(8 - n);
            word[n..n + k].copy_from_slice(&bytes[..k]);
            self.r.consume(k);
            n += k;
        }
        self.bytes_read += n as u64;
        Ok((u64::from_le_bytes(word), n as u8 * 8))
    }
}

/// Random bits from the filler of a `PayloadSrc`: one `dyn` call per `RandPool::BYTES`.
pub struct RandPool {
    buf: [u8; Self::BYTES],
    pos: usize,
    word: u64,
    left: u8,
}

impl Default for RandPool {
    fn default() -> Self {
        Self { buf: [0; Self::BYTES], pos: Self::BYTES, word: 0, left: 0 }
    }
}

impl RandPool {
    const BYTES: usize = 64;

    /// `n <= 64` bits; the rest of a word shorter than `n` is dropped.
    #[inline]
    pub fn bits(&mut self, n: u8, src: &mut PayloadSrc) -> u64 {
        if self.left < n {
            self.next_word(src);
        }
        let ret = self.word & low_mask(n);
        (self.word, self.left) = (self.word.unbounded_shr(n as u32), self.left - n);
        ret
    }

    /// Uniform in `0..k` for `k <= 2^16` (bias `<= k / 2^16`).
    #[inline]
    pub fn below(&mut self, k: usize, src: &mut PayloadSrc) -> usize {
        ((self.bits(16, src) * k as u64) >> 16) as usize
    }

    #[inline]
    fn next_word(&mut self, src: &mut PayloadSrc) {
        if self.pos == Self::BYTES {
            src.fill(&mut self.buf);
            self.pos = 0;
        }
        let word = self.buf[self.pos..self.pos + 8].try_into().unwrap();
        (self.word, self.left) = (u64::from_le_bytes(word), 64);
        self.pos += 8;
    }
}
