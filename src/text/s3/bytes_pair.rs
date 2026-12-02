use super::{RngMinimal, S3BitReader, S3BitWriter};
use crate::text::str_reader::HiddenByteReader;
use crate::text::str_writer::HiddenByteWriter;
use std::io::{Read as ReadIO, Write as WriteIO};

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

pub struct S3HiderBytesPair<'a, R> {
    pub bit_r: &'a mut S3BitReader,
    pub r: &'a mut R,
}
impl<'a, R: ReadIO> S3HiderBytesPair<'a, R> {
    fn fill(&mut self, max_s3: u64) -> std::io::Result<()> {
        if self.is_eof() {
            return Ok(())
        }

        self.bit_r.fill_buf(self.r)?;
        let bits = 64 - (max_s3 - 1).leading_zeros();
        self.bit_r.fill(bits as u8);
        Ok(())
    }

    fn take_bits(&mut self, max_s3: u64) -> u64 {
        let bits = 64 - (max_s3 - 1).leading_zeros();
        self.bit_r.take_bits(max_s3, bits as u8)
    }
}

impl<'a, R: ReadIO> HiddenByteReader for S3HiderBytesPair<'a, R> {
    fn is_eof(&self) -> bool {
        self.bit_r.is_eof()
    }

    fn get_s3_bytes(&mut self, max_s3: u64) -> std::io::Result<u64> {
        check_max_s3(max_s3)?;
        self.fill(max_s3)?;
        if self.is_eof() {
            return Ok(0)
        }

        Ok(self.take_bits(max_s3))
    }

    fn get_s3_bytes_rng_padding<Rng>(
        &mut self,
        max_s3: u64,
        rng: &mut Rng,
    ) -> std::io::Result<u64>
    where
        Rng: RngMinimal,
    {
        check_max_s3(max_s3)?;
        self.bit_r.fill_rng(rng);
        self.fill(max_s3)?;

        if self.is_eof() {
            Ok(rng.r64() % max_s3)
        } else {
            Ok(self.take_bits(max_s3))
        }
    }
}

/// Inverse of `S3HiderBytesPair`; call `finish` after the last value.
pub struct S3RevealerBytesPair<'a, W: ?Sized> {
    pub bit_w: &'a mut S3BitWriter,
    pub w: &'a mut W,
}

impl<'a, W: WriteIO + ?Sized> S3RevealerBytesPair<'a, W> {
    pub fn finish(&mut self) -> std::io::Result<()> {
        if !self.bit_w.need_fill() {
            self.bit_w.flush_chunk();
        }
        while let Some(bytes) = self.bit_w.try_take_chunk() {
            self.w.write_all(&bytes.to_le_bytes())?;
        }
        let (bytes, bits) = self.bit_w.take_on_eof();
        self.w.write_all(&bytes.to_le_bytes()[..bits as usize / 8])
    }
}

impl<'a, W: WriteIO + ?Sized> HiddenByteWriter for S3RevealerBytesPair<'a, W> {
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

        if self.bit_w.need_fill() {
            let bits = 64 - (max_s3 - 1).leading_zeros();
            self.bit_w.set_chunk_size(bits as u8);
        }
        self.bit_w.write_s3(s3, max_s3);

        if let Some(bytes) = self.bit_w.try_take_chunk() {
            self.w.write_all(&bytes.to_le_bytes())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zero_s3_is_err() {
        let data = [1u8; 4];
        let mut rng = rand::rng();
        let mut bytes = &data[..];
        let mut bit_r = S3BitReader::new(&mut bytes, &mut rng).unwrap();
        let mut pair = S3HiderBytesPair { bit_r: &mut bit_r, r: &mut bytes };

        assert!(pair.get_s3_bytes(0).is_err());
        assert!(pair.get_s3_bytes_rng_padding(0, &mut rng).is_err());
        assert_eq!(pair.get_s3_bytes(1).unwrap(), 0);
    }
}
