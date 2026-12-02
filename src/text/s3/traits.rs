use super::{RngMinimal, S3BitReader, S3BitWriter};

pub trait S3WriterInfo {
    /// For big and random sized writes
    /// # Returns
    /// u32: how many bits we will write?
    /// `s3_once` (must be cleared before call): the max writen value
    fn s3_long_pair_once(
        &self,
        s3_once: &mut Vec<u64>,
        _rnd: &mut dyn RngMinimal,
    ) -> u32 {
        let (bits, s3_once_u64) = self.bits_s3_pair_once();
        s3_once.push(s3_once_u64);
        bits as u32
    }

    /// Returns the result of `(bits_once(), s3_once())`
    fn bits_s3_pair_once(&self) -> (u8, u64) {
        (self.bits_once(), self.s3_once())
    }

    /// How many bits are needed to write once?
    fn bits_once(&self) -> u8;

    /// How many S3 are needed to write once?
    fn s3_once(&self) -> u64;
}

pub trait S3Writer<W>: S3WriterInfo {
    type Error;

    /// # Return
    /// * Was something written?
    fn write_full(
        &mut self,
        reader: &mut S3BitReader,
        w: &mut W,
    ) -> Result<bool, Self::Error> {
        if reader.need_fill() {
            Ok(false)
        } else {
            let bits = reader.take_bits_from_writer(self);
            self.write(bits, w)?;
            Ok(true)
        }
    }

    fn write(&mut self, x: u64, w: &mut W) -> Result<(), Self::Error>;
}

pub trait S3WriterRand<W, Rng>: S3WriterInfo {
    type Error;

    /// # Return
    /// * Was something written?
    fn write_full(
        &mut self,
        reader: &mut S3BitReader,
        w: &mut W,
        rng: &mut Rng,
    ) -> Result<bool, Self::Error> {
        if reader.need_fill() {
            Ok(false)
        } else {
            let bits = reader.take_bits_from_writer(self);
            self.write(bits, w, rng)?;
            Ok(true)
        }
    }

    fn write(&mut self, x: u64, w: &mut W, rng: &mut Rng) -> Result<(), Self::Error>;

    fn write_fake(&mut self, w: &mut W, rng: &mut Rng) -> Result<(), Self::Error>
    where
        Rng: RngMinimal,
    {
        let x = rng.r64_range_excl(0..self.s3_once());
        self.write(x, w, rng)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct S3WriterRandWrap<T>(pub T);

impl<T: S3WriterInfo> S3WriterInfo for S3WriterRandWrap<T> {
    fn bits_once(&self) -> u8 {
        self.0.bits_once()
    }

    fn s3_once(&self) -> u64 {
        self.0.s3_once()
    }
}

impl<W, Rng, Err, T: S3Writer<W, Error = Err>> S3WriterRand<W, Rng>
    for S3WriterRandWrap<T>
{
    type Error = Err;

    fn write(&mut self, x: u64, w: &mut W, _: &mut Rng) -> Result<(), Self::Error> {
        S3Writer::write(&mut self.0, x, w)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub trait S3ChunkWriter {}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub trait S3Reader<R>: S3WriterInfo {
    type Error;

    /// # Return
    /// * Was something read?
    fn read_full(
        &mut self,
        writer: &mut S3BitWriter,
        r: &mut R,
    ) -> Result<bool, Self::Error> {
        if writer.need_fill() {
            Ok(false)
        } else {
            let s3 = self.s3_once();
            let s3_value = self.read(r)?;
            writer.write_s3(s3_value, s3);
            Ok(true)
        }
    }

    fn read(&mut self, r: &mut R) -> Result<u64, Self::Error>;

    fn read_fake(&mut self, r: &mut R) -> Result<(), Self::Error> {
        self.read(r)?;
        Ok(())
    }
}
