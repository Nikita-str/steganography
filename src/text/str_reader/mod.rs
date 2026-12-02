//! - `peakable`: `PeakableReadExt` (peek / read bytes, UTF-8 chars, numbers, strings);
//! - `read_wraper`: `ReadWraper` (ring-buffered reader with peek; impls `PeakableReadExt`, `io::Read`);
//! - `str_read_wraper`: `StrReadWraper` (`ReadWraper` + reusable `String` buffer);
//! - here: `Result`, `HiddenByteReader`.

mod peakable;
mod read_wraper;
mod str_read_wraper;

pub use peakable::PeakableReadExt;
pub use read_wraper::ReadWraper;
pub use str_read_wraper::StrReadWraper;

pub type Result<T> = std::io::Result<T>;

pub trait HiddenByteReader {
    fn is_eof(&self) -> bool;

    /// Can return some zeros on the end of `u64` on EOF
    ///
    /// `max_s3` is escluded
    fn get_s3_bytes(&mut self, max_s3: u64) -> std::io::Result<u64>;

    /// Should preventing returning of zeros on the EOF
    ///
    /// `max_s3` is escluded
    fn get_s3_bytes_rng_padding<Rng>(
        &mut self,
        max_s3: u64,
        rng: &mut Rng,
    ) -> std::io::Result<u64>
    where
        Rng: crate::text::s3::RngMinimal;
}
