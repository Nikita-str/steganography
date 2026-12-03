use rand::{Rng, RngExt};

use super::{Keystream, KeystreamKind, KeystreamRegistry, Seed};
use crate::Error;

fn bytes(kind: &KeystreamKind, seed: &Seed, stream: u64, n: usize) -> Vec<u8> {
    let mut buf = vec![0; n];
    kind.stream(seed, stream).fill_stream(&mut buf);
    buf
}

fn rand_seed() -> Seed {
    let mut seed = [0; 32];
    rand::rng().fill_bytes(&mut seed);
    seed
}

#[test]
fn test_keystream_deterministic() {
    let seed = rand_seed();
    let mut other = seed;
    other[31] ^= 1;
    for kind in &KeystreamRegistry::BUILTIN {
        let a = bytes(kind, &seed, 7, 300);
        assert_eq!(a, bytes(kind, &seed, 7, 300), "{}", kind.name);
        assert_ne!(a, bytes(kind, &seed, 8, 300), "{}: stream", kind.name);
        assert_ne!(a, bytes(kind, &other, 7, 300), "{}: seed", kind.name);
    }
    let a = bytes(&KeystreamRegistry::CHACHA8, &seed, 7, 64);
    assert_ne!(a, bytes(&KeystreamRegistry::CHACHA20, &seed, 7, 64));
}

#[test]
fn test_keystream_split_reads() {
    let seed = rand_seed();
    let kind = KeystreamRegistry::DEFAULT;
    let whole = bytes(&kind, &seed, 1, 2000);
    let mut rng = rand::rng();
    for _ in 0..50 {
        let mut ks = kind.stream(&seed, 1);
        let mut parts = vec![0; whole.len()];
        let mut at = 0;
        while at < parts.len() {
            if rng.random_bool(0.3) && at + 8 <= parts.len() {
                parts[at..at + 8].copy_from_slice(&ks.next_word().to_le_bytes());
                at += 8;
                continue
            }
            let n = rng.random_range(0..=600).min(parts.len() - at);
            ks.fill_stream(&mut parts[at..at + n]);
            at += n;
        }
        assert_eq!(whole, parts);
    }
}

#[test]
fn test_keystream_xor() {
    let seed = rand_seed();
    let kind = KeystreamRegistry::DEFAULT;
    let mut data = vec![0; 150];
    rand::rng().fill_bytes(&mut data);

    let mut zeros = vec![0; 150];
    kind.stream(&seed, 3).xor(&mut zeros);
    assert_eq!(zeros, bytes(&kind, &seed, 3, 150));

    let mut buf = data.clone();
    kind.stream(&seed, 3).xor(&mut buf);
    assert_ne!(buf, data);
    kind.stream(&seed, 3).xor(&mut buf);
    assert_eq!(buf, data);
}

#[test]
fn test_registry_lookup() {
    let reg = KeystreamRegistry::new();
    for kind in &KeystreamRegistry::BUILTIN {
        assert_eq!(reg.by_id(kind.id).unwrap().name, kind.name);
        assert_eq!(reg.by_name(kind.name).unwrap().id, kind.id);
    }
    assert_eq!(reg.by_name("chacha20").unwrap().id, KeystreamRegistry::DEFAULT.id);
    assert!(matches!(reg.by_id(200), Err(Error::UnknownKeystreamId(200))));
    assert!(matches!(reg.by_name("aes"), Err(Error::UnknownKeystreamName(_))));
}

struct Zeros;
impl Keystream for Zeros {
    fn fill_stream(&mut self, buf: &mut [u8]) {
        buf.fill(0);
    }
}

#[test]
fn test_registry_custom() {
    let mut reg = KeystreamRegistry::new();
    let zeros = KeystreamKind { id: 200, name: "zeros", ctor: |_, _| Box::new(Zeros) };
    reg.register(zeros).unwrap();
    let kind = reg.by_name("zeros").unwrap();
    assert_eq!(kind.id, 200);
    assert_eq!(bytes(kind, &[1; 32], 0, 16), vec![0; 16]);

    let taken_id = KeystreamKind { name: "other", ..zeros };
    let taken_name = KeystreamKind { id: 201, ..KeystreamRegistry::CHACHA8 };
    for kind in [zeros, taken_id, taken_name] {
        assert!(matches!(reg.register(kind), Err(Error::KeystreamTaken { .. })));
    }
    assert_eq!(reg.kinds().count(), KeystreamRegistry::BUILTIN.len() + 1);
}
