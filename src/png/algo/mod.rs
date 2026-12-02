//! PNG methods: `*Hider` / `*Revealer` pairs.
//!
//! - `common`: `hide_imgs` / `reveal_imgs` (sessions over image files), old `hider_loop`;
//! - `delta`: `DeltaHider` / `DeltaRevealer`;
//! - `avg_sum`: `AvgSumHider` / `AvgSumRevealer` (+ `AvgSumChunkReader`);
//! - `less_sign`: `LessSign` (`Hider` / `Revealer`);
//! - `tests`: hide -> reveal roundtrips with pinned output checksums.

mod avg_sum;
mod common;
mod delta;
mod less_sign;

#[cfg(test)]
mod tests;

pub use avg_sum::{AvgSumHider, AvgSumRevealer};
pub use common::{hide_imgs, reveal_imgs};
pub use delta::{DeltaHider, DeltaRevealer};
pub use less_sign::LessSign;
