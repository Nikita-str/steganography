use std::io::{Result, Write};
use std::ops::ControlFlow;

use super::{Filler, low_mask};

/// A writer that extends the `PayloadDst` limit when it is reached (a variable size header).
pub(crate) trait GrowSink: Write {
    /// Bits to add to the limit (all whole bytes are written before); `0` = stop.
    fn more(&mut self) -> Result<u64>;
}

enum Out<'a> {
    Plain(&'a mut dyn Write),
    Grow(&'a mut dyn GrowSink),
}

impl Out<'_> {
    #[inline(always)]
    fn writer(&mut self) -> &mut dyn Write {
        match self {
            Out::Plain(w) => &mut **w,
            Out::Grow(w) => &mut **w,
        }
    }
}

/// Reveal side: payload bits → bytes, collected in a `u64` word.
pub struct PayloadDst<'a> {
    w: Out<'a>,
    /// The hider's whitening keystream: XORed back.
    white: Option<&'a mut dyn Filler>,
    word: u64,
    word_n: u8,
    bytes_written: u64,
    /// Bits left until the limit; `u64::MAX` = no limit.
    left: u64,
}

impl<'a> PayloadDst<'a> {
    pub fn new(w: &'a mut dyn Write) -> Self {
        Self::with_out(Out::Plain(w))
    }

    /// The limit grows by `sink.more()` each time it is reached.
    pub(crate) fn growing(sink: &'a mut dyn GrowSink) -> Self {
        Self::with_out(Out::Grow(sink))
    }

    fn with_out(w: Out<'a>) -> Self {
        Self {
            w,
            white: None,
            word: 0,
            word_n: 0,
            bytes_written: 0,
            left: u64::MAX,
        }
    }

    /// The keystream of `PayloadSrc::with_whitening`.
    pub fn with_whitening(mut self, keystream: &'a mut dyn Filler) -> Self {
        debug_assert_eq!(self.bits_put(), 0);
        self.white = Some(keystream);
        self
    }

    /// Stop after `bits` more bits: `put` returns `Break` on reaching it (unless it grows).
    pub fn set_limit(&mut self, bits: u64) {
        self.left = bits;
    }

    /// Bits left until the limit; `u64::MAX` = no limit.
    pub fn bits_left(&self) -> u64 {
        self.left
    }

    pub fn bits_put(&self) -> u64 {
        self.bytes_written * 8 + self.word_n as u64
    }

    /// Puts `n <= 64` bits (the bits above `n` must be zero); the bits past the limit are dropped.
    #[inline]
    pub fn put(&mut self, bits: u64, n: u8) -> Result<ControlFlow<()>> {
        debug_assert!(n <= 64 && bits & !low_mask(n) == 0);
        if (n as u64) < self.left {
            self.left -= n as u64;
            self.push(bits, n)?;
            return Ok(ControlFlow::Continue(()))
        }
        self.put_at_limit(bits, n)
    }

    /// `n >= left`: puts `left` bits, then the rest while the limit grows.
    #[cold]
    fn put_at_limit(&mut self, mut bits: u64, mut n: u8) -> Result<ControlFlow<()>> {
        loop {
            let k = self.left as u8;
            self.push(bits & low_mask(k), k)?;
            (bits, n) = (bits.unbounded_shr(k as u32), n - k);
            self.left = self.more()?;
            if self.left == 0 {
                return Ok(ControlFlow::Break(()))
            }
            if (n as u64) < self.left {
                self.left -= n as u64;
                self.push(bits, n)?;
                return Ok(ControlFlow::Continue(()))
            }
        }
    }

    /// Writes the whole bytes to the grow sink and asks it for more bits.
    fn more(&mut self) -> Result<u64> {
        let Out::Grow(sink) = &mut self.w else { return Ok(0) };
        let bytes = self.word_n / 8;
        sink.write_all(&self.word.to_le_bytes()[..bytes as usize])?;
        self.word = self.word.unbounded_shr(bytes as u32 * 8);
        self.word_n -= bytes * 8;
        self.bytes_written += bytes as u64;
        sink.more()
    }

    /// `put` of `bits`-bit slot values (each `< 2^bits`), up to 64 bits per call; no value is
    /// taken past the limit, so the caller's cursor stays exact.
    /// # Return
    /// `(flow, values taken)`; `Continue` = `values` ended.
    #[inline]
    pub fn put_values(
        &mut self,
        mut values: impl Iterator<Item = u64>,
        bits: u8,
    ) -> Result<(ControlFlow<()>, u64)> {
        debug_assert!((1..=64).contains(&bits));
        let (bits, per_word) = (bits as u64, 64 / bits as u64);
        let mut taken = 0;
        loop {
            let n = per_word.min(self.left.div_ceil(bits));
            let (mut word, mut got) = (0, 0);
            while got < n {
                let Some(v) = values.next() else { break };
                word |= v << (got * bits);
                got += 1;
            }
            taken += got;
            if (got > 0 || n == 0) && self.put(word, (got * bits) as u8)?.is_break() {
                return Ok((ControlFlow::Break(()), taken))
            }
            if got < n {
                return Ok((ControlFlow::Continue(()), taken))
            }
        }
    }

    /// Writes the whole bytes and flushes.
    /// # Return
    /// The tail that does not form a byte: `(bits, n < 8)`.
    pub fn finish(mut self) -> Result<(u64, u8)> {
        let bytes = (self.word_n / 8) as usize;
        let w = self.w.writer();
        w.write_all(&self.word.to_le_bytes()[..bytes])?;
        w.flush()?;
        let tail_n = self.word_n % 8;
        Ok((self.word.unbounded_shr(bytes as u32 * 8), tail_n))
    }

    #[inline(always)]
    fn push(&mut self, mut bits: u64, n: u8) -> Result<()> {
        if let Some(ks) = &mut self.white {
            bits ^= ks.bits(n);
        }
        let free = 64 - self.word_n;
        if n < free {
            self.word |= bits << self.word_n;
            self.word_n += n;
            return Ok(())
        }
        self.word |= bits.unbounded_shl(self.word_n as u32);
        self.w.writer().write_all(&self.word.to_le_bytes())?;
        self.bytes_written += 8;
        self.word = bits.unbounded_shr(free as u32);
        self.word_n = n - free;
        Ok(())
    }
}
