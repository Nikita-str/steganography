use chacha20::{ChaCha8Rng, ChaCha12Rng, ChaCha20Rng};
use rand::{Rng, SeedableRng};

use super::{Keystream, RngStream, Seed, StreamId};
use crate::{Error, Result};

pub type KeystreamCtor = fn(&Seed, StreamId) -> Box<dyn Keystream>;

/// A keystream generator: `id` is stored in headers, `name` is for settings / CLI.
#[derive(Clone, Copy, Debug)]
pub struct KeystreamKind {
    pub id: u8,
    pub name: &'static str,
    pub ctor: KeystreamCtor,
}

impl KeystreamKind {
    pub fn stream(&self, seed: &Seed, stream: StreamId) -> Box<dyn Keystream> {
        (self.ctor)(seed, stream)
    }
}

/// Built-in generators and the ones registered by the user. Received data may select only
/// an id from here.
pub struct KeystreamRegistry {
    custom: Vec<KeystreamKind>,
}

impl KeystreamRegistry {
    pub const CHACHA8: KeystreamKind = KeystreamKind {
        id: 0,
        name: "chacha8",
        ctor: |seed, stream| chacha(seed, stream, ChaCha8Rng::set_stream),
    };
    pub const CHACHA12: KeystreamKind = KeystreamKind {
        id: 1,
        name: "chacha12",
        ctor: |seed, stream| chacha(seed, stream, ChaCha12Rng::set_stream),
    };
    pub const CHACHA20: KeystreamKind = KeystreamKind {
        id: 2,
        name: "chacha20",
        ctor: |seed, stream| chacha(seed, stream, ChaCha20Rng::set_stream),
    };
    pub const BUILTIN: [KeystreamKind; 3] =
        [Self::CHACHA8, Self::CHACHA12, Self::CHACHA20];
    pub const DEFAULT: KeystreamKind = Self::CHACHA20;

    pub fn new() -> Self {
        Self { custom: Vec::new() }
    }

    /// The id and the name must not be taken (built-ins included).
    pub fn register(&mut self, kind: KeystreamKind) -> Result<()> {
        if self.kinds().any(|k| k.id == kind.id || k.name == kind.name) {
            return Err(Error::KeystreamTaken { id: kind.id, name: kind.name })
        }
        self.custom.push(kind);
        Ok(())
    }

    pub fn by_id(&self, id: u8) -> Result<&KeystreamKind> {
        self.kinds().find(|k| k.id == id).ok_or(Error::UnknownKeystreamId(id))
    }

    pub fn by_name(&self, name: &str) -> Result<&KeystreamKind> {
        self.kinds()
            .find(|k| k.name == name)
            .ok_or_else(|| Error::UnknownKeystreamName(name.to_owned()))
    }

    pub fn kinds(&self) -> impl Iterator<Item = &KeystreamKind> {
        let builtin: &'static [KeystreamKind] = &Self::BUILTIN;
        builtin.iter().chain(&self.custom)
    }
}

fn chacha<R>(
    seed: &Seed,
    stream: StreamId,
    set_stream: fn(&mut R, u64),
) -> Box<dyn Keystream>
where
    R: Rng + SeedableRng<Seed = Seed> + 'static,
{
    let mut rng = R::from_seed(*seed);
    set_stream(&mut rng, stream);
    Box::new(RngStream::new(rng))
}
