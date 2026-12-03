use std::path::PathBuf;

use super::{Argon2Kdf, Kdf, SecretFile, SecretSource};
use crate::Error;
use crate::keystream::{DATA_STREAM, KeystreamRegistry};
use crate::payload::{Filler, StreamFiller};

const SALT: &[u8] = b"stego/test/salt";

fn fast(secret: &[u8], salt: &[u8]) -> [u8; 32] {
    Argon2Kdf::FAST.derive(secret, salt).unwrap()
}

#[test]
fn test_argon2_deterministic() {
    let seed = fast(b"secret", SALT);
    assert_eq!(seed, fast(b"secret", SALT));
    assert_ne!(seed, fast(b"secreT", SALT));
    assert_ne!(seed, fast(b"secret", b"stego/test/salT"));
    assert_ne!(seed, fast(b"", SALT));

    let other = Argon2Kdf::new(64, 2, 2).unwrap();
    assert_ne!(seed, other.derive(b"secret", SALT).unwrap());
    assert_eq!(other.derive(b"x", SALT).unwrap(), other.derive(b"x", SALT).unwrap());
}

#[test]
fn test_argon2_errors() {
    let short = &SALT[..Argon2Kdf::MIN_SALT_LEN - 1];
    assert!(matches!(Argon2Kdf::FAST.derive(b"secret", short), Err(Error::Kdf(_))));
    assert!(
        Argon2Kdf::FAST
            .derive(b"secret", &SALT[..Argon2Kdf::MIN_SALT_LEN])
            .is_ok()
    );

    for (m, t, p) in [(0, 1, 1), (7, 1, 1), (8, 0, 1), (8, 1, 0), (15, 1, 2)] {
        assert!(matches!(Argon2Kdf::new(m, t, p), Err(Error::Kdf(_))), "{m} {t} {p}");
    }
    let kdf = Argon2Kdf::new(16, 1, 2).unwrap();
    assert_eq!((kdf.m_kib(), kdf.t(), kdf.p()), (16, 1, 2));
}

#[test]
fn test_presets_valid() {
    for kdf in [
        Argon2Kdf::FAST,
        Argon2Kdf::MODERATE,
        Argon2Kdf::PRE_STRONG,
        Argon2Kdf::STRONG,
        Argon2Kdf::DEFAULT,
    ] {
        assert!(Argon2Kdf::new(kdf.m_kib(), kdf.t(), kdf.p()).is_ok());
    }
}

#[test]
fn test_secret_sources() {
    let kdf = Argon2Kdf::FAST;
    let seed = fast(b"pass", SALT);
    let srcs: [&dyn SecretSource; 4] =
        [&"pass", &b"pass", &"pass".to_owned(), &vec![b'p', b'a', b's', b's']];
    for src in srcs {
        assert_eq!(kdf.derive_from(src, SALT).unwrap(), seed);
    }

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let bytes = std::fs::read(&path).unwrap();
    let file = SecretFile(path);
    assert_eq!(file.secret().unwrap().as_ref(), &bytes[..]);
    assert_eq!(kdf.derive_from(&file, SALT).unwrap(), fast(&bytes, SALT));

    let missing =
        SecretFile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("no_such_file"));
    assert!(matches!(kdf.derive_from(&missing, SALT), Err(Error::ErrorIO(_))));
}

#[test]
fn test_keyed_filler() {
    let kind = KeystreamRegistry::DEFAULT;
    let words = |seed| {
        let mut filler = StreamFiller::keyed(&kind, &seed, DATA_STREAM);
        (0..64).map(|_| filler.bits(64)).collect::<Vec<_>>()
    };
    let seed = fast(b"secret", SALT);
    assert_eq!(words(seed), words(seed));
    assert_ne!(words(seed), words(fast(b"secret2", SALT)));
}
