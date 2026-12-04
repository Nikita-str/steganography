//! Stego statistics for tests and plots (a simple steganalysis view).
//!
//! - `bits`: `BitSeq` (ones ratio, per slot bit, per block, autocorrelation, sigma check);
//! - `stream`: `raw_stream` (the bits a method reads from a carrier), `value_hist`,
//!   `plane_ones`.

mod bits;
mod stream;

#[cfg(test)]
mod tests;

pub use bits::BitSeq;
pub use stream::{plane_ones, raw_stream, value_hist};
