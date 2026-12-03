use super::RngMinimal;

pub trait S3WriterInfo {
    /// How many bits are needed to write once?
    fn bits_once(&self) -> u8;

    /// The number of distinct values (the radix of the field digit).
    fn s3_once(&self) -> u64;
}

pub trait S3Writer<W>: S3WriterInfo {
    type Error;

    fn write(&mut self, x: u64, w: &mut W) -> Result<(), Self::Error>;
}

/// A writer with randomness (variations of the text); `rng` is the hider randomness (the payload
/// filler in `S3Csv`).
pub trait S3WriterRand<W>: S3WriterInfo {
    type Error;

    fn write(
        &mut self,
        x: u64,
        w: &mut W,
        rng: &mut dyn RngMinimal,
    ) -> Result<(), Self::Error>;

    /// A random value without data.
    fn write_fake(
        &mut self,
        w: &mut W,
        rng: &mut dyn RngMinimal,
    ) -> Result<(), Self::Error> {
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

impl<W, Err, T: S3Writer<W, Error = Err>> S3WriterRand<W> for S3WriterRandWrap<T> {
    type Error = Err;

    fn write(
        &mut self,
        x: u64,
        w: &mut W,
        _: &mut dyn RngMinimal,
    ) -> Result<(), Self::Error> {
        S3Writer::write(&mut self.0, x, w)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub trait S3Reader<R: ?Sized>: S3WriterInfo {
    type Error;

    fn read(&mut self, r: &mut R) -> Result<u64, Self::Error>;
}
