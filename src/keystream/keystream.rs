use rand::Rng;

pub type Seed = [u8; 32];
/// Separates the streams of one seed by purpose (ChaCha stream id).
pub type StreamId = u64;

/// The data segment: the whitening mask and the padding after the payload.
pub const DATA_STREAM: StreamId = 0;
/// The hider randomness (directions, ties, channel order, fake values).
pub const HIDER_STREAM: StreamId = 1;

/// From the thread rng (a CSPRNG seeded by the OS).
pub fn random_seed() -> Seed {
    let mut seed = [0; 32];
    rand::rng().fill_bytes(&mut seed);
    seed
}

/// Keystream of a CSPRNG: a continuous byte stream, so the bytes do not depend on how the
/// reads are split; the same seed and stream id give the same bytes.
pub trait Keystream {
    fn fill_stream(&mut self, buf: &mut [u8]);

    /// The next 8 bytes, LE.
    fn next_word(&mut self) -> u64 {
        let mut word = [0; 8];
        self.fill_stream(&mut word);
        u64::from_le_bytes(word)
    }

    /// `buf ^= keystream`.
    fn xor(&mut self, buf: &mut [u8]) {
        let mut ks = [0; 64];
        for chunk in buf.chunks_mut(ks.len()) {
            let ks = &mut ks[..chunk.len()];
            self.fill_stream(ks);
            chunk.iter_mut().zip(ks.iter()).for_each(|(b, k)| *b ^= k);
        }
    }
}

impl Keystream for Box<dyn Keystream + '_> {
    #[inline]
    fn fill_stream(&mut self, buf: &mut [u8]) {
        (**self).fill_stream(buf);
    }

    #[inline]
    fn next_word(&mut self) -> u64 {
        (**self).next_word()
    }

    #[inline]
    fn xor(&mut self, buf: &mut [u8]) {
        (**self).xor(buf);
    }
}

/// Four ChaCha blocks (the internal buffer of the ChaCha rngs).
const BUF: usize = 256;

/// `Keystream` over a `rand::Rng`. `Rng::fill_bytes` may drop the rest of a partially used
/// word, so the rng is read only by whole `BUF`-byte blocks.
pub struct RngStream<R> {
    rng: R,
    buf: [u8; BUF],
    pos: usize,
}

impl<R: Rng> RngStream<R> {
    pub fn new(rng: R) -> Self {
        Self { rng, buf: [0; BUF], pos: BUF }
    }
}

impl<R: Rng> Keystream for RngStream<R> {
    fn fill_stream(&mut self, mut buf: &mut [u8]) {
        let k = buf.len().min(BUF - self.pos);
        buf[..k].copy_from_slice(&self.buf[self.pos..self.pos + k]);
        (self.pos, buf) = (self.pos + k, &mut buf[k..]);
        if buf.is_empty() {
            return
        }

        let direct = buf.len() / BUF * BUF;
        self.rng.fill_bytes(&mut buf[..direct]);
        let rest = &mut buf[direct..];
        if !rest.is_empty() {
            self.rng.fill_bytes(&mut self.buf);
            rest.copy_from_slice(&self.buf[..rest.len()]);
            self.pos = rest.len();
        }
    }

    #[inline]
    fn next_word(&mut self) -> u64 {
        let mut word = [0; 8];
        match self.buf.get(self.pos..self.pos + 8) {
            Some(bytes) => {
                word.copy_from_slice(bytes);
                self.pos += 8;
            }
            None => self.fill_stream(&mut word),
        }
        u64::from_le_bytes(word)
    }
}
