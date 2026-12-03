//! Keyed keystreams (CSPRNG) for the filler, whitening and hider randomness.
//!
//! - `keystream`: `Keystream` trait (a continuous byte stream), `RngStream` (over a `rand::Rng`),
//!   `Seed`, `StreamId` (+ ids by purpose), `random_seed`;
//! - `registry`: `KeystreamKind` (id, name, ctor), `KeystreamRegistry` (built-in ChaCha8/12/20,
//!   ChaCha20 by default, user kinds).

mod keystream;
mod registry;

#[cfg(test)]
mod tests;

pub use keystream::{
    DATA_STREAM, HIDER_STREAM, Keystream, RngStream, Seed, StreamId, random_seed,
};
pub use registry::{KeystreamCtor, KeystreamKind, KeystreamRegistry};
