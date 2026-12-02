use super::S3BitBuf;

pub struct S3BitWriter {
    buf: S3BitBuf,
    bits_read: u64,
    max_read_value: u64,
    chunk_sz: u8,
    is_eof: bool,
}

impl S3BitWriter {
    pub fn new() -> Self {
        Self {
            buf: S3BitBuf { lower_bits: 0, upper_bits: 0, bit_rest: 0 },
            bits_read: 0,
            max_read_value: 0,
            chunk_sz: 0,
            is_eof: false,
        }
    }

    pub fn need_fill(&self) -> bool {
        self.max_read_value == 0
    }

    pub fn is_eof(&self) -> bool {
        self.is_eof
    }

    /// # Panic
    /// * if `self.need_fill()`
    pub fn write_s3(&mut self, s3_value: u64, s3: u64) {
        if self.need_fill() {
            panic!("S3BitWriter: Need fill! (call `fill` & test if by `need_fill`)")
        }

        let read_after = self.max_read_value as u128 * s3 as u128;
        let after_bit_len = 128 - read_after.leading_zeros() as u8;

        let mut s3_value = s3_value;
        if self.chunk_sz < after_bit_len {
            // mirror of `S3BitReader::take_bits`: only the low `keep` bits are data
            let delta = after_bit_len - self.chunk_sz;
            let n = 64 - (s3 - 1).leading_zeros() as u8;
            let keep = n.saturating_sub(delta - 1);
            s3_value &= u64::MAX.unbounded_shr(64 - keep as u32);
        }
        self.bits_read = self
            .bits_read
            .wrapping_add(self.max_read_value.wrapping_mul(s3_value));
        self.max_read_value = read_after as u64;

        //TODO: test `<` with s3 = [3, 7] & with s3 = [2, 2, 2] & with s3 = [4, 4]
        if self.chunk_sz < after_bit_len {
            self.buf.fill_trimed(self.bits_read, self.chunk_sz);
            self.max_read_value = 0;
            self.bits_read = 0;
            self.chunk_sz = 0;
        }
    }

    /// Pushes a partially read chunk (the values stream ended inside it).
    pub fn flush_chunk(&mut self) {
        if self.chunk_sz != 0 {
            self.buf.fill_trimed(self.bits_read, self.chunk_sz);
        }
        self.max_read_value = 0;
        self.bits_read = 0;
        self.chunk_sz = 0;
    }

    pub fn set_chunk_size(&mut self, chunk_sz: u8) -> bool {
        debug_assert!(chunk_sz <= 64);

        if !self.need_fill() {
            return false
        }

        self.bits_read = 0;
        self.max_read_value = 1;
        self.chunk_sz = chunk_sz;
        true
    }

    #[inline(always)]
    pub fn has_chunk(&self) -> bool {
        !self.is_eof && self.buf.bit_rest >= 64
    }

    #[inline(always)]
    pub fn try_take_chunk(&mut self) -> Option<u64> {
        self.has_chunk().then(|| self.buf.take_bits(64))
    }

    /// # Paincs
    /// * if `self.has_chunk()`
    /// # Returns
    /// `(rest_bits, amount_of_bits)`
    pub fn take_on_eof(&mut self) -> (u64, u8) {
        let rest = self.buf.bit_rest;
        let is_eof = self.is_eof;
        self.is_eof = true;

        if is_eof || rest == 0 {
            return (0, 0)
        }

        if rest > 64 {
            panic!("You cannot `take_on_eof` when there still is a full chunk");
        }

        // if rest % 8 != 0 {
        //     panic!("You cannot `take_on_eof` with not an integer number of bytes");
        // }

        (self.buf.take_bits(rest), rest)
    }
}
