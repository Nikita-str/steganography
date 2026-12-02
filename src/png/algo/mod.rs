//! PNG methods over `stego::Hider` / `Revealer` (slot = channel, or gray pixel in LessSign).
//!
//! - `common`: `hide_imgs` / `reveal_imgs` / `reveal_imgs_with_covers` (sessions over files);
//! - `delta`: `Delta` (`±d` in a random direction, reveal needs the initial images);
//! - `avg_sum`: `AvgSum` (chunk sum `% 2^bits`);
//! - `less_sign`: `LessSign` (LSB replacement, color / gray);
//! - `tests`: hide -> reveal roundtrips (files, random in memory, `tests/imgs`).

mod avg_sum;
mod common;
mod delta;
mod less_sign;

#[cfg(test)]
mod tests;

pub use avg_sum::AvgSum;
pub use common::{hide_imgs, reveal_imgs, reveal_imgs_with_covers};
pub use delta::Delta;
pub use less_sign::LessSign;
