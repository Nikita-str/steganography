//! Keyed keystreams (CSPRNG) for the filler, whitening and hider randomness.
//!
//! - `keystream`: `Keystream` trait (a continuous byte stream), `RngStream` (over a `rand::Rng`),
//!   `Seed`, `StreamId`;
//! - `registry`: `KeystreamKind` (id, name, ctor), `KeystreamRegistry` (built-in ChaCha8/12/20,
//!   ChaCha20 by default, user kinds).

mod keystream;
mod registry;

#[cfg(test)]
mod tests;

pub use keystream::{Keystream, RngStream, Seed, StreamId};
pub use registry::{KeystreamCtor, KeystreamKind, KeystreamRegistry};
