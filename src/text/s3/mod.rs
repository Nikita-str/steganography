//! S3 stands for state space size, e.g. 3 bits have S3 = 8,
//! `HH:MM` [00:00 ..= 23:59] has S3 = 24 * 60 = 1440.
//!
//! - `traits`: `S3WriterInfo`, `S3Writer`, `S3WriterRand` (+ `S3WriterRandWrap`), `S3Reader`;
//! - `rng`: `RngMinimal` (+ `ThreadRng` impl), `RngBuf` (random padding bits);
//! - `bit_buf`: `S3BitBuf` (128-bit buffer), `S3BitBufReader` (bytes -> bits);
//! - `bit_reader`: `S3BitReader` (hide: chunk -> digits);
//! - `bit_writer`: `S3BitWriter` (reveal: digits -> chunk);
//! - `full`: `S3Full` (hide driver), `S3FullReader` (reveal driver);
//! - `bytes_pair`: `S3HiderBytesPair` / `S3RevealerBytesPair` (`HiddenByteReader` /
//!   `HiddenByteWriter` impls).

mod bit_buf;
mod bit_reader;
mod bit_writer;
mod bytes_pair;
mod full;
mod rng;
mod traits;

pub use bit_buf::{S3BitBuf, S3BitBufReader};
pub use bit_reader::S3BitReader;
pub use bit_writer::S3BitWriter;
pub use bytes_pair::{S3HiderBytesPair, S3RevealerBytesPair};
pub use full::{S3FillResult, S3Full, S3FullReader};
pub use rng::{RngBuf, RngMinimal};
pub use traits::{
    S3ChunkWriter, S3Reader, S3Writer, S3WriterInfo, S3WriterRand, S3WriterRandWrap,
};
