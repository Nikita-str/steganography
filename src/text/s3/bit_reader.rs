use super::{RngBuf, RngMinimal, S3BitBufReader, S3WriterInfo};
use std::io::Read as ReadIO;

pub struct S3BitReader {
    buf: S3BitBufReader,
    rng_buf: RngBuf,
    bits_to_write: u64,
    max_written_value: u64,
    total_bits_to_write: u8,
    eof_stream: bool,
}

impl S3BitReader {
    pub fn new<R: ReadIO, Rng: RngMinimal>(
        r: &mut R,
        rng: &mut Rng,
    ) -> Result<Self, std::io::Error> {
        Ok(Self {
            buf: S3BitBufReader::new(r)?,
            rng_buf: RngBuf::new(rng),
            bits_to_write: 0,
            max_written_value: 0,
            total_bits_to_write: 0,
            eof_stream: false,
        })
    }

    pub fn need_fill(&self) -> bool {
        self.max_written_value == 0
    }

    pub fn is_eof(&self) -> bool {
        self.eof_stream
    }

    pub fn take_bits_from_writer<W: S3WriterInfo + ?Sized>(&mut self, s3w: &W) -> u64 {
        self.take_bits(s3w.s3_once(), s3w.bits_once())
    }

    /// # Panic
    /// * if `self.need_fill()`
    pub fn take_bits(&mut self, s3: u64, n: u8) -> u64 {
        if self.max_written_value == 0 {
            panic!("S3BitReader: Need fill! (call `fill` & test if by `need_fill`)")
        }

        //TODO: test `after_bit_len` with s3 = [3, 7] & with s3 = [2, 2, 2] & with s3 = [4, 4]
        //MAYBE: there needed `written_after - 1`
        let after_bit_len;
        if let Some(written_after) = self.max_written_value.checked_mul(s3) {
            after_bit_len = 64 - written_after.leading_zeros() as u8;
            self.max_written_value = written_after;

            if after_bit_len > self.total_bits_to_write {
                self.max_written_value = 0;
            }
        } else {
            let written_after = self.max_written_value as u128 * s3 as u128;
            after_bit_len = 128 - written_after.leading_zeros() as u8;
            self.max_written_value = 0;
        }

        if self.total_bits_to_write >= after_bit_len {
            let bits = self.bits_to_write % s3;
            self.bits_to_write /= s3;
            bits
        } else {
            debug_assert!(self.max_written_value == 0);

            let delta = after_bit_len - self.total_bits_to_write;
            debug_assert!(delta > 0);
            let delta = delta - 1;
            let bits_wo_rand = self.bits_to_write;
            let mut bits = self.rng_buf.concat(bits_wo_rand, n - delta, delta);

            if bits >= s3 {
                bits ^= 1 << (n - 1);
                debug_assert!(bits < s3);
            }

            bits
        }
    }

    pub fn fill_buf<R: ReadIO + ?Sized>(
        &mut self,
        r: &mut R,
    ) -> Result<(), std::io::Error> {
        self.buf.fill(r)
    }

    pub fn fill_rng<R: RngMinimal + ?Sized>(&mut self, rng: &mut R) {
        self.rng_buf.fill(rng)
    }

    pub fn fill(&mut self, chunk_sz: u8) -> bool {
        debug_assert!(chunk_sz <= 64);

        if self.max_written_value != 0 {
            return false
        }

        let (mut bits, real_sz) = self.buf.try_take_bits(chunk_sz);
        if real_sz != chunk_sz {
            assert!(
                self.buf.is_reader_eof(),
                "seems like you forget to fill readder buffer"
            );
            debug_assert!(chunk_sz > real_sz);

            // only for an empty source: otherwise EOF is found earlier by `check_eof`
            if real_sz == 0 {
                self.eof_stream = true;
                return false
            }

            bits = self.rng_buf.concat(bits, real_sz, chunk_sz - real_sz);
        }

        self.bits_to_write = bits;
        self.total_bits_to_write = chunk_sz;
        self.max_written_value = 1;
        true
    }

    /// Looks ahead after the current chunk is fully taken, so the stream ends
    /// right after the last data chunk (without an extra fully fake chunk).
    pub fn check_eof<R: ReadIO + ?Sized>(
        &mut self,
        r: &mut R,
    ) -> Result<bool, std::io::Error> {
        if !self.eof_stream && self.need_fill() {
            self.buf.fill(r)?;
            self.eof_stream = self.buf.is_eof();
        }
        Ok(self.eof_stream)
    }
}

// TODO: test `S3BitReader::take_bits`
// TODO: more tests for Reader
