//! Headers: the params of the following steganography (`ARCHITECTURE.md`, "Header and framing").
//!
//! - `varint`: prefix varint (1/2/3/4/8 bytes);
//! - `codec`: `HeaderWriter` / `HeaderReader`;
//! - `header`: `Header` trait (variable size), `HeaderData`, `Decoded`;
//! - `main_header`: `MainHeader`;
//! - `sink`: `HeaderSink` (reveal: raises the `PayloadDst` limit while the header is read).

mod codec;
mod header;
mod main_header;
mod sink;
pub mod varint;

#[cfg(test)]
mod tests;

pub use codec::{HeaderBytes, HeaderReader, HeaderWriter};
pub use header::{Decoded, Header, HeaderData};
pub use main_header::MainHeader;
pub(crate) use sink::HeaderSink;
