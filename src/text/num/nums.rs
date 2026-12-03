use super::S3NumWriter;
use crate::text::s3::{S3Reader, S3Writer, S3WriterInfo};
use crate::text::str_reader::{PeakableReadExt, StrReadWraper};
use crate::text::str_writer::WriteExt;

#[derive(Clone)]
pub struct S3NumsWriter {
    buf: Vec<u8>,
    s3_once: u64,
    len: u8,
    zeroed: bool,
}

impl S3NumsWriter {
    #[inline(always)]
    pub fn new(num_len: u8, zeroed: bool) -> S3NumsWriter {
        Self {
            buf: Vec::with_capacity(num_len as usize),
            s3_once: 10u64.pow(num_len as u32),
            len: num_len,
            zeroed,
        }
    }
}

impl S3WriterInfo for S3NumsWriter {
    fn bits_once(&self) -> u8 {
        (self.s3_once.ilog2() + 1) as u8
    }

    fn s3_once(&self) -> u64 {
        self.s3_once
    }
}

impl<W: WriteExt> S3Writer<W> for S3NumsWriter {
    type Error = std::io::Error;

    /// # Panics
    /// * if `self.s3_once() <= x`
    fn write(&mut self, mut x: u64, w: &mut W) -> Result<(), Self::Error> {
        debug_assert!(x < self.s3_once());

        self.buf.clear();
        for _ in 0..self.len {
            let num = (x % 10) as u8;
            x /= 10;
            self.buf.push(num);
        }

        let mut display_zero = self.zeroed;
        for x in self.buf.drain(..).rev() {
            let is_zero = x == 0;
            display_zero |= !is_zero;

            if display_zero || !is_zero {
                S3NumWriter::new_display_zero().write_u8(w, x)?;
            }
        }

        if !display_zero {
            S3NumWriter::new_display_zero().write_u8(w, 0)?;
        }

        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct S3NumsReader {
    s3_once: u64,
    len: u8,
    is_reverse: bool,
    is_zeroed: bool,
}

impl S3NumsReader {
    #[inline(always)]
    pub fn new(num_len: u8, is_reverse: bool, is_zeroed: bool) -> Self {
        debug_assert!(0 < num_len && num_len < 19);
        Self {
            s3_once: 10u64.pow(num_len as u32),
            len: num_len,
            is_reverse,
            is_zeroed,
        }
    }

    #[inline(always)]
    pub fn num_len(&self) -> u8 {
        self.len
    }
}

impl S3WriterInfo for S3NumsReader {
    fn bits_once(&self) -> u8 {
        (self.s3_once.ilog2() + 1) as u8
    }

    fn s3_once(&self) -> u64 {
        self.s3_once
    }
}

impl<R: PeakableReadExt + ?Sized> S3Reader<R> for S3NumsReader {
    type Error = std::io::Error;

    fn read(&mut self, r: &mut R) -> Result<u64, Self::Error> {
        let mut once = false;
        let mut ret = 0u64;
        let mut shift = 1;
        let mut cur_len = self.len;
        loop {
            let c = r.peak_char()?;
            match c {
                Some('0'..='9') => {
                    r.read_char()?;
                    once = true;
                    let num = (c.unwrap() as u8 - b'0') as u64;
                    if self.is_reverse {
                        ret += num * shift;
                        shift *= 10;
                    } else {
                        ret = ret * 10 + num;
                    }
                    cur_len -= 1;
                    if cur_len == 0 {
                        return Ok(ret)
                    }
                }
                Some(_) | None if !once => {
                    return Err(std::io::Error::other("S3NumsReader: empty number"))
                }
                Some(_) | None => {
                    if self.is_reverse && !self.is_zeroed {
                        ret *= 10u64.pow(cur_len as u32)
                    }
                    return Ok(ret)
                }
            }
        }
    }
}

impl<R: std::io::Read + ?Sized> S3Reader<StrReadWraper<R>> for S3NumsReader {
    type Error = std::io::Error;

    fn read(&mut self, r: &mut StrReadWraper<R>) -> Result<u64, Self::Error> {
        let mut cur_len = self.len;
        let str = r.read_while(
            |c: char| {
                if cur_len == 0 {
                    false
                } else {
                    cur_len -= 1;
                    c.is_ascii_digit()
                }
            },
            true,
        )?;

        if str.is_empty() {
            return Err(std::io::Error::other("S3NumsReader: empty number"))
        }

        self.read(&mut str.as_bytes())
    }
}

impl S3Reader<&[u8]> for S3NumsReader {
    type Error = std::io::Error;

    fn read(&mut self, r_bstr0: &mut &[u8]) -> Result<u64, Self::Error> {
        let r_bstr = *r_bstr0;
        let bstr_len = r_bstr.len().min(self.len as usize);
        let r_bstr = &r_bstr[..bstr_len];

        let mut shift = 1;
        let mut ret = 0u64;
        for x in r_bstr.iter().map(|&c| c - b'0') {
            let num = x as u64;
            if self.is_reverse {
                ret += num * shift;
                shift *= 10;
            } else {
                ret = ret * 10 + num;
            }
        }

        if self.is_reverse && !self.is_zeroed {
            ret *= 10u64.pow(self.len as u32 - r_bstr.len() as u32)
        }

        *r_bstr0 = &r_bstr0[bstr_len..];
        Ok(ret)
    }
}

#[cfg(test)]
mod tests {
    use crate::text::str_writer::WriterFmt;

    use super::*;

    #[test]
    fn test_num_s3_read_u8() {
        let mut r = S3NumsReader::new(3, false, false);
        let mut nums = "123.45".as_bytes();
        assert_eq!(Some(123), r.read(&mut nums).ok());
        assert_eq!(".45".as_bytes(), nums);
    }

    #[test]
    fn test_num_s3_writer() {
        let nums = vec![257, 739, 25, 100, 10, 0, 1, 2, 9];

        let mut wr = S3NumsWriter::new(3, false);
        let mut zeroed_wr = S3NumsWriter::new(3, true);

        let str = String::with_capacity(10);
        let mut str = WriterFmt::new(str);

        for num in nums {
            str.clear();
            wr.write(num, &mut str).unwrap();
            assert_eq!(str.as_ref(), &format!("{num}"));

            str.clear();
            zeroed_wr.write(num, &mut str).unwrap();
            assert_eq!(str.as_ref(), &format!("{num:03}"));
        }
    }
}
