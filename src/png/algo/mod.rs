//! PNG methods: `*Hider` / `*Revealer` pairs.
//!
//! - `common`: `PathsPair`, `paths_pair!`, `hider_loop` (hide over several images);
//! - `delta`: `DeltaHider` / `DeltaRevealer`;
//! - `avg_sum`: `AvgSumHider` / `AvgSumRevealer` (+ `AvgSumChunkReader`);
//! - `less_sign`: `LessSignHider` / `LessSignRevealer` (+ `LessSignHiderWriter`);
//! - `tests`: hide -> reveal roundtrips with pinned output checksums.

#[macro_use]
mod common;
mod avg_sum;
mod delta;
mod less_sign;

#[cfg(test)]
mod tests;

pub use avg_sum::{AvgSumHider, AvgSumRevealer};
pub use delta::{DeltaHider, DeltaRevealer};
pub use less_sign::{LessSignHider, LessSignRevealer};
