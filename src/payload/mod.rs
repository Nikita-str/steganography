//! Payload bit stream shared by all methods (LE bit order: the low bit of a byte goes first).
//!
//! - `src`: `PayloadSrc` (hide: bytes -> bits, filler after EOF);
//! - `dst`: `PayloadDst` (reveal: bits -> bytes, optional bit limit);
//! - `filler`: `Filler`, `StreamFiller`, `ZeroFiller`.

mod dst;
mod filler;
mod src;

#[cfg(test)]
mod tests;

pub use dst::PayloadDst;
pub use filler::{Filler, StreamFiller, ZeroFiller};
pub use src::{PayloadSrc, RandPool};

/// Mask of the low `n` bits, `n <= 64`.
#[inline(always)]
pub(crate) fn low_mask(n: u8) -> u64 {
    u64::MAX.unbounded_shr(64 - n as u32)
}
