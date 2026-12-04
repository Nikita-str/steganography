//! Prefix varint, LSB-first: the class prefix is in the low bits of the first byte, so it is
//! read first.
//!
//! | Prefix | Value | Bytes |
//! |---|---|---|
//! | `0` | u7 | 1 |
//! | `10` | u14 | 2 |
//! | `110` | u21 | 3 |
//! | `1110` | u28 | 4 |
//! | `1111` | u60 | 8 |
//!
//! The encoding is canonical: a non-minimal form is an `Err`.

use crate::{Error, Result};

pub const MAX: u64 = (1 << 60) - 1;
pub const MAX_SIZE: usize = 8;

/// Encoded size of `v`; `None` if `v > MAX`.
pub fn size(v: u64) -> Option<usize> {
    Some(match v {
        0..0x80 => 1,
        0x80..0x4000 => 2,
        0x4000..0x20_0000 => 3,
        0x20_0000..0x1000_0000 => 4,
        0x1000_0000..=MAX => 8,
        _ => return None,
    })
}

/// Encoded size by the first byte.
pub fn size_by_first(first: u8) -> usize {
    match first.trailing_ones() {
        k @ 0..=3 => k as usize + 1,
        _ => MAX_SIZE,
    }
}

/// `(shift, prefix)` of the class of `size` bytes.
fn class(size: usize) -> (u32, u64) {
    let ones = if size == MAX_SIZE { 4 } else { size as u32 - 1 };
    ((size as u32).min(4), (1 << ones) - 1)
}

/// Writes `v` to the start of `out`.
/// # Return
/// The encoded size.
pub fn write(v: u64, out: &mut [u8; MAX_SIZE]) -> Result<usize> {
    let n = size(v).ok_or(Error::InvalidHeader("varint value is too big"))?;
    let (shift, prefix) = class(n);
    *out = ((v << shift) | prefix).to_le_bytes();
    Ok(n)
}

/// `bytes.len() == size_by_first(bytes[0])`.
pub fn read(bytes: &[u8]) -> Result<u64> {
    let n = bytes.len();
    debug_assert!(n > 0 && n == size_by_first(bytes[0]));
    let mut word = [0; 8];
    word[..n].copy_from_slice(bytes);
    let v = u64::from_le_bytes(word) >> class(n).0;
    if size(v) != Some(n) {
        return Err(Error::InvalidHeader("non-minimal varint"))
    }
    Ok(v)
}
