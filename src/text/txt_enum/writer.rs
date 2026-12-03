use super::TxtVariation;
use super::variation::s3_bits;
use crate::text::s3::{RngMinimal, S3WriterInfo, S3WriterRand};
use crate::text::str_writer::WriteExt;

pub struct TxtVariationWriter {
    inner: TxtVariation,
    ratio: u32,
}

impl TxtVariationWriter {
    pub fn new(inner: TxtVariation) -> Self {
        let s3 = inner.s3();
        let real_s3 = inner.variation_amount();

        Self { inner, ratio: real_s3.div_ceil(s3) }
    }
    pub fn into_inner(self) -> TxtVariation {
        self.inner
    }
}

impl S3WriterInfo for TxtVariationWriter {
    fn bits_once(&self) -> u8 {
        s3_bits(self.s3_once())
    }

    fn s3_once(&self) -> u64 {
        self.inner.s3() as u64
    }
}

impl<W: WriteExt> S3WriterRand<W> for TxtVariationWriter {
    type Error = std::io::Error;

    /// # Panics
    /// * if `self.s3_once() <= x`
    fn write(
        &mut self,
        mut x: u64,
        w: &mut W,
        rng: &mut dyn RngMinimal,
    ) -> Result<(), Self::Error> {
        debug_assert!(x < self.s3_once());

        if self.ratio != 1 {
            let k = rng.r64_range_excl(0..self.ratio as u64);
            let mut x2 = x + self.inner.s3() as u64 * k;

            if x2 >= self.inner.variation_amount() as u64 {
                x2 -= self.inner.s3() as u64;
            }
            debug_assert!(x2 < self.inner.variation_amount() as u64);

            x = x2
        }

        let Some(key) = self.inner.find_str(x as u32) else {
            return Err(std::io::Error::other(format!("No key for {x} value?!")))
        };

        w.write_str(key)
    }
}
