//! Key derivation: secret bytes (`SecretSource`) → keystream `Seed` (`Kdf`).
//!
//! - `kdf`: `Kdf` trait, `Argon2Kdf` (Argon2id, cost presets);
//! - `secret`: `SecretSource` (bytes / str, `SecretFile`: a key file or any file read as bytes).

mod kdf;
mod secret;

#[cfg(test)]
mod tests;

pub use kdf::{Argon2Kdf, Kdf};
pub use secret::{SecretFile, SecretSource};
