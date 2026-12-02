#[derive(Debug)]
pub struct S3BitBufReader {
    buf: S3BitBuf,
    reader_eof: bool,
}

impl S3BitBufReader {
    pub fn new<R: std::io::Read>(r: &mut R) -> Result<Self, std::io::Error> {
        const BUF_SZ: usize = 8 * 2;
        let mut byte_buf = [0u8; BUF_SZ];
        let mut bytes_readed = 0;

        loop {
            let readed = r.read(&mut byte_buf[bytes_readed..])?;
            bytes_readed += readed;
            if readed == 0 {
                break
            }
            if bytes_readed == BUF_SZ {
                break
            }
        }

        macro_rules! part {
            ($buf:ident, [$($parts:literal)+]) => {
                [$($buf[$parts],)+]
            };
        }

        let buf = S3BitBuf::new(
            u64::from_le_bytes(part![byte_buf, [0 1 2 3 4 5 6 7]]),
            u64::from_le_bytes(part![byte_buf, [8 9 10 11 12 13 14 15]]),
            bytes_readed as u8 * 8,
        );

        Ok(Self { buf, reader_eof: bytes_readed < BUF_SZ })
    }

    #[inline]
    pub fn fill<R: std::io::Read + ?Sized>(
        &mut self,
        r: &mut R,
    ) -> Result<(), std::io::Error> {
        if self.reader_eof {
            return Ok(())
        }
        if self.buf.has_u64() {
            return Ok(())
        }

        let mut byte_buf = [0u8; 8];
        let mut bytes_readed = 0;

        loop {
            let readed = r.read(&mut byte_buf[bytes_readed..])?;
            bytes_readed += readed;
            if readed == 0 {
                break
            }
            if bytes_readed == 8 {
                break
            }
        }

        let bits = u64::from_le_bytes(byte_buf);
        self.buf.fill(bits, bytes_readed as u8 * 8);

        self.reader_eof = bytes_readed != 8;

        Ok(())
    }

    #[inline]
    pub fn try_take_bits(&mut self, n: u8) -> (u64, u8) {
        self.buf.try_take_bits(n)
    }

    pub fn is_reader_eof(&self) -> bool {
        self.reader_eof
    }
    pub fn is_eof(&self) -> bool {
        self.reader_eof && self.buf.bit_rest == 0
    }
}

#[derive(Debug)]
pub struct S3BitBuf {
    lower_bits: u64,
    upper_bits: u64,
    bit_rest: u8,
}

impl S3BitBuf {
    const HALF_SIZE: u8 = 64;
    const FULL_SIZE: u8 = Self::HALF_SIZE * 2;

    const MASK: u64 = !0;

    pub fn new(lower_bits: u64, upper_bits: u64, bit_rest: u8) -> Self {
        debug_assert!(bit_rest <= Self::FULL_SIZE);
        Self { lower_bits, upper_bits, bit_rest }
    }

    pub fn new_empty() -> Self {
        Self::new(0, 0, 0)
    }

    pub fn new_full(lower_bits: u64, upper_bits: u64) -> Self {
        Self::new(lower_bits, upper_bits, Self::FULL_SIZE)
    }

    #[inline(always)]
    pub fn bit_rest(&self) -> u8 {
        self.bit_rest
    }

    #[inline(always)]
    pub fn has_u64(&self) -> bool {
        self.bit_rest >= Self::HALF_SIZE
    }

    #[inline]
    pub fn fill_u64(&mut self, bits: u64) {
        self.fill(bits, Self::HALF_SIZE);
    }

    #[inline]
    pub fn fill_trimed(&mut self, bits: u64, n: u8) {
        let bits = bits & (Self::MASK >> (64 - n));
        self.fill(bits, n);
    }

    #[inline]
    pub fn fill(&mut self, bits: u64, n: u8) {
        if Self::FULL_SIZE < self.bit_rest + n {
            return
        }

        let bits_lower_part = bits.unbounded_shl(self.bit_rest as u32);
        let bits_upper_part =
            bits.unbounded_shr((S3BitBuf::HALF_SIZE - self.bit_rest) as u32);

        self.lower_bits |= bits_lower_part;
        self.upper_bits |= bits_upper_part;

        self.bit_rest += n;
    }

    #[inline]
    pub fn try_take_bits(&mut self, n: u8) -> (u64, u8) {
        if self.bit_rest < n {
            let ret = self.lower_bits;
            let n_ret = self.bit_rest;

            self.lower_bits = 0;
            self.bit_rest = 0;

            (ret, n_ret)
        } else {
            (self.take_bits(n), n)
        }
    }

    #[inline]
    pub fn take_bits(&mut self, n: u8) -> u64 {
        debug_assert!(self.bit_rest >= n);
        if n == 0 {
            return 0
        }

        let mask = Self::MASK >> (64 - n);
        let ret = self.lower_bits & mask;

        let upper = self.upper_bits & mask;
        self.upper_bits = self.upper_bits.unbounded_shr(n as u32);
        self.lower_bits = self.lower_bits.unbounded_shr(n as u32);
        self.lower_bits |= upper << (64 - n);

        self.bit_rest -= n;

        ret
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bit_buf() {
        struct Reader {
            vec: Vec<u8>,
            ptr: usize,
        }
        impl std::io::Read for Reader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if buf.is_empty() {
                    return Ok(0)
                }

                let vec_sz = self.vec.len();
                let rest = vec_sz - self.ptr;
                let sz = if rest <= buf.len() {
                    rest.min(3)
                } else {
                    buf.len().min(3)
                };

                buf[..sz].copy_from_slice(&self.vec[self.ptr..self.ptr + sz]);

                self.ptr += sz;

                Ok(sz)
            }
        }

        let mut reader = Reader {
            vec: vec![
                0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x11, 0x0F, 0x01, 0x2A, 0x2B, 0x2C, 0x2D,
                0x2E, 0x2F, 0x21, 0x22, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x55, 0x77,
                0x30, 0x31, 0x32, 0x33, 0x34,
            ],
            ptr: 0,
        };

        let mut buf = S3BitBufReader::new(&mut reader).unwrap();
        assert_eq!(buf.try_take_bits(8), (0x0A, 8));
        assert_eq!(buf.try_take_bits(7 * 8), (0x01_0F_11_0E_0D_0C_0B, 7 * 8));

        buf.fill(&mut reader).unwrap();
        assert_eq!(buf.try_take_bits(64), (0x2221_2F2E_2D2C_2B2A, 64));
        assert!(!buf.is_reader_eof());

        buf.fill(&mut reader).unwrap();
        assert_eq!(buf.try_take_bits(64), (0x7755_5F5E_5D5C_5B5A, 64));
        assert!(!buf.is_reader_eof());

        buf.fill(&mut reader).unwrap();
        buf.fill(&mut reader).unwrap();
        assert!(!buf.is_eof());
        assert!(buf.is_reader_eof());
        assert_eq!(buf.try_take_bits(64), (0x0000_0034_3332_3130, 8 * 5));
        assert!(buf.is_eof());
        buf.fill(&mut reader).unwrap();
        buf.fill(&mut reader).unwrap();
        assert!(buf.is_eof());
        assert!(buf.is_reader_eof());

        assert_eq!(buf.try_take_bits(8), (0x0, 0));
    }
}
