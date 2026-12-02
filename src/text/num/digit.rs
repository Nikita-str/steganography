use crate::text::s3::{S3Writer, S3WriterInfo};
use crate::text::str_writer::WriteExt;

#[derive(Clone, Copy)]
pub struct S3NumWriter<const IS_ZERO_DISPLAY: bool> {}

impl S3NumWriter<true> {
    #[inline(always)]
    pub fn new_display_zero() -> S3NumWriter<true> {
        Self {}
    }
}
impl S3NumWriter<false> {
    #[inline(always)]
    pub fn new_non_display_zero() -> S3NumWriter<false> {
        Self {}
    }
}

impl<const IS_ZERO_DISPLAY: bool> S3NumWriter<IS_ZERO_DISPLAY> {
    #[inline]
    pub fn write_u8<W: WriteExt>(
        &mut self,
        w: &mut W,
        x: u8,
    ) -> Result<(), std::io::Error> {
        debug_assert!(x < 10);

        if !IS_ZERO_DISPLAY && x == 0 {
            return Ok(())
        }

        w.write_char((b'0' + x) as char)
    }
}

impl<const IS_ZERO_DISPLAY: bool> S3WriterInfo for S3NumWriter<IS_ZERO_DISPLAY> {
    fn bits_once(&self) -> u8 {
        4 // ceil(log2(10))
    }

    fn s3_once(&self) -> u64 {
        10
    }
}

impl<W: WriteExt, const IS_ZERO_DISPLAY: bool> S3Writer<W>
    for S3NumWriter<IS_ZERO_DISPLAY>
{
    type Error = std::io::Error;

    /// # Panics
    /// * if `self.s3_once() <= x`
    fn write(&mut self, x: u64, w: &mut W) -> Result<(), Self::Error> {
        debug_assert!(x < self.s3_once());
        self.write_u8(w, x as u8)
    }
}
