//! Pull mode: a field takes digits one by one, the radix of the next digit is known only when
//! it is taken (`txt_unique_set`). A chunk is one digit of `floor(log2(radix))` bits.

use super::{RngMinimal, S3DigitDst, S3DigitSrc};
use crate::payload::{PayloadDst, PayloadSrc};
use crate::text::str_reader::HiddenByteReader;
use crate::text::str_writer::HiddenByteWriter;

/// `s3 == 0` means that there is no possible value at all
fn check_max_s3(max_s3: u64) -> std::io::Result<()> {
    if max_s3 == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "max_s3 must be positive",
        ))
    }
    Ok(())
}

pub struct S3HiderBytesPair<'a, 'p> {
    digits: S3DigitSrc,
    src: &'a mut PayloadSrc<'p>,
}

impl<'a, 'p> S3HiderBytesPair<'a, 'p> {
    pub fn new(src: &'a mut PayloadSrc<'p>) -> Self {
        Self { digits: S3DigitSrc::default(), src }
    }
}

impl HiddenByteReader for S3HiderBytesPair<'_, '_> {
    fn is_eof(&mut self) -> std::io::Result<bool> {
        Ok(!self.digits.is_open() && self.src.is_eof()?)
    }

    fn get_s3_bytes(&mut self, max_s3: u64) -> std::io::Result<u64> {
        check_max_s3(max_s3)?;
        if max_s3 == 1 {
            return Ok(0)
        }
        let n = max_s3.ilog2() as u8;
        if !self.digits.is_open() && !self.digits.open(n, self.src)? {
            return Ok(self.src.filler().r64_range_excl(0..max_s3))
        }
        Ok(self.digits.digit(max_s3, self.src))
    }
}

/// Inverse of `S3HiderBytesPair`.
pub struct S3RevealerBytesPair<'a, 'p> {
    digits: S3DigitDst,
    dst: &'a mut PayloadDst<'p>,
}

impl<'a, 'p> S3RevealerBytesPair<'a, 'p> {
    pub fn new(dst: &'a mut PayloadDst<'p>) -> Self {
        Self { digits: S3DigitDst::default(), dst }
    }
}

impl HiddenByteWriter for S3RevealerBytesPair<'_, '_> {
    fn write_s3_bytes(&mut self, max_s3: u64, s3: u64) -> std::io::Result<()> {
        check_max_s3(max_s3)?;
        if s3 >= max_s3 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "s3 value is out of range",
            ))
        }
        if max_s3 == 1 {
            return Ok(())
        }
        if !self.digits.is_open() {
            self.digits.open(max_s3.ilog2() as u8);
        }
        if let Some((bits, n)) = self.digits.digit(s3, max_s3) {
            // the limit (if any) is the caller's stop rule
            let _ = self.dst.put(bits, n)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::RngFiller;

    #[test]
    fn test_zero_s3_is_err() {
        let data = [1u8; 4];
        let mut filler = RngFiller::new(rand::rng());
        let mut bytes = &data[..];
        let mut src = PayloadSrc::new(&mut bytes, &mut filler);
        let mut pair = S3HiderBytesPair::new(&mut src);

        assert!(pair.get_s3_bytes(0).is_err());
        assert_eq!(pair.get_s3_bytes(1).unwrap(), 0);
    }

    #[test]
    fn test_pull_roundtrip() {
        use rand::RngExt;
        let mut rng = rand::rng();
        for _ in 0..300 {
            let data: Vec<u8> =
                (0..rng.random_range(0..40)).map(|_| rng.random()).collect();
            let mut filler = RngFiller::new(rand::rng());
            let mut r = &data[..];
            let mut src = PayloadSrc::new(&mut r, &mut filler);
            let mut pair = S3HiderBytesPair::new(&mut src);
            let mut digits = vec![];
            while !pair.is_eof().unwrap() {
                let radix = match rng.random_range(0..3) {
                    0 => rng.random_range(1..10),
                    1 => rng.random_range(1..1 << 20),
                    _ => rng.random_range(1..=u64::MAX),
                };
                digits.push((pair.get_s3_bytes(radix).unwrap(), radix));
            }

            let mut out = vec![];
            let mut dst = PayloadDst::new(&mut out);
            let mut pair = S3RevealerBytesPair::new(&mut dst);
            for (d, radix) in digits {
                pair.write_s3_bytes(radix, d).unwrap();
            }
            dst.finish().unwrap();
            assert_eq!(&out[..data.len()], &data[..]);
        }
    }
}
