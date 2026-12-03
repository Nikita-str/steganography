use argon2::{Algorithm, Argon2, Params, Version};

use super::SecretSource;
use crate::keystream::Seed;
use crate::{Error, Result};

/// Secret bytes → keystream seed. Deterministic; `salt` separates the uses of one secret.
pub trait Kdf {
    fn derive(&self, secret: &[u8], salt: &[u8]) -> Result<Seed>;

    fn derive_from(&self, src: &dyn SecretSource, salt: &[u8]) -> Result<Seed> {
        self.derive(&src.secret()?, salt)
    }
}

/// Argon2id (v0x13). `p` (lanes) is a part of the output, not a thread count: with the
/// `kdf-parallel` feature the lanes run in threads, the output is the same.
#[derive(Clone, Debug)]
pub struct Argon2Kdf {
    params: Params,
}

const OUT_LEN: Option<usize> = Some(size_of::<Seed>());

impl Argon2Kdf {
    /// For a random secret (key file, DH secret): no stretching needed.
    pub const FAST: Self = Self::preset(8, 4, 1);
    /// RFC 9106, the second recommended option: 64 MiB, 3 passes, 4 lanes.
    pub const MODERATE: Self = Self::preset(64 << 10, 3, 4);
    /// 128 MiB, 20 passes, 4 lanes (~1 s on a core).
    pub const PRE_STRONG: Self = Self::preset(128 << 10, 20, 4);
    /// 1 GiB, 10 passes, 4 lanes (~5 s on a core): a header search / a key from public context.
    pub const STRONG: Self = Self::preset(1 << 20, 10, 4);
    pub const DEFAULT: Self = Self::PRE_STRONG;
    pub const MIN_SALT_LEN: usize = argon2::MIN_SALT_LEN;

    /// `m_kib`: memory in KiB (`>= 8 * p`), `t`: passes, `p`: lanes.
    pub fn new(m_kib: u32, t: u32, p: u32) -> Result<Self> {
        let params = Params::new(m_kib, t, p, OUT_LEN).map_err(kdf_err)?;
        Ok(Self { params })
    }

    const fn preset(m_kib: u32, t: u32, p: u32) -> Self {
        match Params::new(m_kib, t, p, OUT_LEN) {
            Ok(params) => Self { params },
            Err(_) => panic!("invalid Argon2 preset"),
        }
    }

    pub fn m_kib(&self) -> u32 {
        self.params.m_cost()
    }

    pub fn t(&self) -> u32 {
        self.params.t_cost()
    }

    pub fn p(&self) -> u32 {
        self.params.p_cost()
    }
}

impl Kdf for Argon2Kdf {
    /// `salt` is at least `MIN_SALT_LEN` bytes.
    fn derive(&self, secret: &[u8], salt: &[u8]) -> Result<Seed> {
        let mut seed = Seed::default();
        Argon2::new(Algorithm::Argon2id, Version::V0x13, self.params.clone())
            .hash_password_into(secret, salt, &mut seed)
            .map_err(kdf_err)?;
        Ok(seed)
    }
}

fn kdf_err(err: argon2::Error) -> Error {
    Error::Kdf(err.to_string())
}
