use super::S3NumWriter;
use crate::text::s3::{S3Writer, S3WriterInfo};
use crate::text::str_writer::WriteExt;

#[derive(Clone, Copy)]
pub struct S3RevNumsWriter {
    s3_once: u64,
    len: u8,
    zeroed: bool,
    allow_empty: bool,
}

impl S3RevNumsWriter {
    #[inline(always)]
    pub fn new(num_len: u8, zeroed: bool) -> S3RevNumsWriter {
        Self {
            s3_once: 10u64.pow(num_len as u32),
            len: num_len,
            zeroed,
            allow_empty: false,
        }
    }

    #[inline(always)]
    pub fn num_len(&self) -> u8 {
        self.len
    }

    #[inline(always)]
    pub fn set_zeroed(&mut self, zeroed: bool) {
        self.zeroed = zeroed;
    }

    #[inline(always)]
    pub fn set_allow_empty(&mut self, allow_empty: bool) {
        self.allow_empty = allow_empty;
    }
}

impl S3WriterInfo for S3RevNumsWriter {
    fn bits_once(&self) -> u8 {
        (self.s3_once.ilog2() + 1) as u8
    }

    fn s3_once(&self) -> u64 {
        self.s3_once
    }
}

impl<W: WriteExt> S3Writer<W> for S3RevNumsWriter {
    type Error = std::io::Error;

    /// # Panics
    /// * if `self.s3_once() <= x`
    fn write(&mut self, mut x: u64, w: &mut W) -> Result<(), Self::Error> {
        debug_assert!(x < self.s3_once());

        let mut display_zero = self.zeroed;
        for _ in 0..self.len {
            let num = (x % 10) as u8;
            x /= 10;

            let is_zero = num == 0;
            display_zero |= !is_zero;

            if display_zero || !is_zero {
                S3NumWriter::new_display_zero().write_u8(w, num)?;
            }
        }

        if !self.allow_empty && !display_zero {
            S3NumWriter::new_display_zero().write_u8(w, 0)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::S3NumsReader;
    use crate::text::s3::S3Reader;
    use crate::text::str_reader::{ReadWraper, StrReadWraper};
    use crate::text::str_writer::WriterFmt;

    use super::*;

    #[test]
    fn test_num_s3_write_read() {
        let nums = vec![0, 1, 2, 6, 12, 32, 568, 1234, 2345, 4567, 20, 600, 1020, 120];

        // let num = 0b_010_1010_1101;
        for num in nums {
            let mut w = S3RevNumsWriter::new(4, false);

            let str = String::with_capacity(10);
            let mut str = WriterFmt::new(str);

            str.clear();
            w.write(num, &mut str).unwrap();

            let w = str.take_inner();

            let mut str_r = ReadWraper::new_std(w.as_bytes());
            let mut r = S3NumsReader::new(4, true, false);
            assert_eq!(Some(num), r.read(&mut str_r).ok());

            let mut str_r = StrReadWraper::new_std(w.as_bytes());
            let mut r = S3NumsReader::new(4, true, false);
            assert_eq!(Some(num), r.read(&mut str_r).ok());
        }
    }

    #[test]
    fn test_num_s3_writer_rev() {
        let nums = vec![257, 739, 25, 100, 10, 0, 1, 2, 9];

        let expect_wr = vec!["752", "937", "520", "1", "10", "0", "100", "200", "900"];
        let expect_zeroed =
            vec!["752", "937", "520", "001", "010", "000", "100", "200", "900"];

        let mut wr = S3RevNumsWriter::new(3, false);
        let mut zeroed_wr = S3RevNumsWriter::new(3, true);

        let str = String::with_capacity(10);
        let mut str = WriterFmt::new(str);

        for (i, num) in nums.into_iter().enumerate() {
            str.clear();
            wr.write(num, &mut str).unwrap();
            assert_eq!(str.as_ref(), &expect_wr[i]);

            str.clear();
            zeroed_wr.write(num, &mut str).unwrap();
            assert_eq!(str.as_ref(), &expect_zeroed[i]);
        }

        let mut wr = S3RevNumsWriter::new(4, false);
        str.clear();
        wr.write(20, &mut str).unwrap();
        assert_eq!(str.as_ref(), "200");

        str.clear();
        wr.write(120, &mut str).unwrap();
        assert_eq!(str.as_ref(), "210");

        str.clear();
        wr.write(1230, &mut str).unwrap();
        assert_eq!(str.as_ref(), "321");
    }
}
