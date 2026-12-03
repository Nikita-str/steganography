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

/// Hide side of the pull mode (a field takes digits one by one).
pub trait HiddenByteReader {
    /// No payload is left.
    fn is_eof(&mut self) -> std::io::Result<bool>;

    /// The next digit `< max_s3`; random after EOF.
    fn get_s3_bytes(&mut self, max_s3: u64) -> std::io::Result<u64>;
}
