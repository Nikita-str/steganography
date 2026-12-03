//! S3 stands for state space size, e.g. 3 bits have S3 = 8,
//! `HH:MM` [00:00 ..= 23:59] has S3 = 24 * 60 = 1440.
//!
//! - `traits`: `S3WriterInfo`, `S3Writer`, `S3WriterRand` (+ `S3WriterRandWrap`), `S3Reader`;
//! - `rng`: `RngMinimal` (`ThreadRng`, `dyn Filler` impls), `FillerRng` (`dyn RngMinimal` over
//!   a `Filler`);
//! - `digits`: `S3DigitSrc` / `S3DigitDst` (payload bits ↔ mixed-radix digits);
//! - `bytes_pair`: `S3HiderBytesPair` / `S3RevealerBytesPair` (pull mode: `HiddenByteReader` /
//!   `HiddenByteWriter` impls).

mod bytes_pair;
mod digits;
mod rng;
mod traits;

pub use bytes_pair::{S3HiderBytesPair, S3RevealerBytesPair};
pub use digits::{S3DigitDst, S3DigitSrc};
pub use rng::{FillerRng, RngMinimal};
pub use traits::{S3Reader, S3Writer, S3WriterInfo, S3WriterRand, S3WriterRandWrap};
