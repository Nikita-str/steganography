use std::io::{BufRead, Read};
use std::ops::ControlFlow;

use rand::{Rng, RngExt};

use super::*;
use crate::keystream::{DATA_STREAM, Keystream, KeystreamRegistry, random_seed};

/// `BufRead` that returns 1..=3 bytes per `fill_buf`.
struct Chunked<'a> {
    data: &'a [u8],
    pos: usize,
}
impl Read for Chunked<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.fill_buf()?.read(buf)?;
        self.consume(n);
        Ok(n)
    }
}
impl BufRead for Chunked<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        let end = (self.pos + 1 + self.pos % 3).min(self.data.len());
        Ok(&self.data[self.pos..end])
    }
    fn consume(&mut self, amt: usize) {
        self.pos += amt;
    }
}

struct OnesFiller;
impl Filler for OnesFiller {
    fn bits(&mut self, n: u8) -> u64 {
        low_mask(n)
    }
}

fn rand_bytes(rng: &mut impl Rng, n: usize) -> Vec<u8> {
    let mut v = vec![0; n];
    rng.fill_bytes(&mut v);
    v
}

/// Takes random `n` (from `ns`) until EOF, puts every chunk into `PayloadDst`.
fn roundtrip(
    data: &[u8],
    r: &mut dyn BufRead,
    ns: impl Fn(&mut rand::rngs::ThreadRng) -> u8,
) {
    let mut rng = rand::rng();
    let mut filler = ZeroFiller;
    let mut src = PayloadSrc::new(r, &mut filler);
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    loop {
        let n = ns(&mut rng);
        let (bits, real) = src.take(n).unwrap();
        assert!(real == n || src.is_eof().unwrap());
        assert_eq!(bits & !low_mask(real), 0, "bits above `real` must be zero");
        let _ = dst.put(bits, real).unwrap();
        if src.is_eof().unwrap() {
            break
        }
    }
    assert_eq!(src.bits_taken(), data.len() as u64 * 8);
    assert_eq!(dst.finish().unwrap(), (0, 0));
    assert_eq!(out, data);
}

#[test]
fn test_payload_roundtrip_random() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let len = rng.random_range(0..300);
        let data = rand_bytes(&mut rng, len);
        roundtrip(&data, &mut &data[..], |rng| rng.random_range(0..=64));
        roundtrip(&data, &mut Chunked { data: &data, pos: 0 }, |rng| {
            rng.random_range(1..=64)
        });
        let mut one_byte = std::io::BufReader::with_capacity(1, &data[..]);
        roundtrip(&data, &mut one_byte, |rng| rng.random_range(1..=64));
    }
}

#[test]
fn test_payload_fixed_n() {
    let mut rng = rand::rng();
    let data = rand_bytes(&mut rng, 1000);
    for n in [1, 2, 3, 4, 7, 8, 9, 63, 64] {
        roundtrip(&data, &mut &data[..], |_| n);
        roundtrip(&data, &mut Chunked { data: &data, pos: 0 }, |_| n);
    }
}

#[test]
fn test_payload_src_eof() {
    let mut filler = ZeroFiller;
    let mut empty: &[u8] = &[];
    let mut src = PayloadSrc::new(&mut empty, &mut filler);
    assert!(src.is_eof().unwrap());
    assert_eq!(src.take(8).unwrap(), (0, 0));

    let data = [0xAB, 0xCD];
    let mut r = &data[..];
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    assert!(!src.is_eof().unwrap());
    assert_eq!(src.take(12).unwrap(), (0xDAB, 12));
    assert!(!src.is_eof().unwrap());
    assert_eq!(src.bits_buffered(), 4);
    assert_eq!(src.take(64).unwrap(), (0xC, 4));
    assert!(src.is_eof().unwrap());
    assert_eq!(src.take(1).unwrap(), (0, 0));
}

#[test]
fn test_payload_take_or_fill() {
    let data = [0b1010_0101];
    let mut r = &data[..];
    let mut filler = OnesFiller;
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    assert_eq!(src.take_or_fill(4).unwrap(), 0b0101);
    assert_eq!(src.take_or_fill(10).unwrap(), 0b11_1111_1010);
    assert_eq!(src.take_or_fill(64).unwrap(), u64::MAX);
    assert_eq!(src.take_or_fill(0).unwrap(), 0);
    assert_eq!(src.pad_bits(3), 0b111);
    assert_eq!(src.rand_bits(3), 0b111);
}

/// Takes random `n` (hider draws between them) through a whitened src into plain bytes, then
/// back through a plain src (other `n`) into a whitened dst.
fn whitened_roundtrip(rng: &mut impl Rng, data: &[u8]) {
    let (kind, seed) = (KeystreamRegistry::DEFAULT, random_seed());
    let mut ks_bytes = vec![0; data.len() + 8];
    kind.stream(&seed, DATA_STREAM).fill_stream(&mut ks_bytes);
    let keyed = || StreamFiller::keyed(&kind, &seed, DATA_STREAM);

    let (mut r, mut ks, mut hider) = (data, keyed(), OnesFiller);
    let mut src = PayloadSrc::new(&mut r, &mut hider).with_whitening(&mut ks);
    let mut white = vec![];
    let mut dst = PayloadDst::new(&mut white);
    while !src.is_eof().unwrap() {
        let (bits, real) = src.take(rng.random_range(1..=64)).unwrap();
        let _ = dst.put(bits, real).unwrap();
        src.rand_bits(rng.random_range(0..=64));
    }
    assert_eq!(dst.finish().unwrap(), (0, 0));
    let expect: Vec<_> = data.iter().zip(&ks_bytes).map(|(d, k)| d ^ k).collect();
    assert_eq!(white, expect, "payload ^ keystream");
    let pad = u64::from_le_bytes(ks_bytes[data.len()..].try_into().unwrap());
    assert_eq!(src.take_or_fill(64).unwrap(), pad, "padding = zeros ^ keystream");

    let (mut r, mut zero, mut ks) = (&white[..], ZeroFiller, keyed());
    let mut src = PayloadSrc::new(&mut r, &mut zero);
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out).with_whitening(&mut ks);
    while !src.is_eof().unwrap() {
        let (bits, real) = src.take(rng.random_range(1..=64)).unwrap();
        let _ = dst.put(bits, real).unwrap();
    }
    dst.finish().unwrap();
    assert_eq!(out, data);
}

#[test]
fn test_payload_whitened_random() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let len = rng.random_range(0..300);
        let mut data = rand_bytes(&mut rng, len);
        if rng.random() {
            data.fill(0);
        }
        whitened_roundtrip(&mut rng, &data);
    }
}

#[test]
fn test_filler_default_fill() {
    for len in [0, 1, 7, 8, 9, 23] {
        let mut buf = vec![0; len];
        OnesFiller.fill(&mut buf);
        assert!(buf.iter().all(|b| *b == u8::MAX), "len {len}");
    }
}

/// One `PayloadSrc` through several "parts" with odd bit boundaries.
#[test]
fn test_payload_src_parts() {
    let mut rng = rand::rng();
    let data = rand_bytes(&mut rng, 500);
    let mut r = &data[..];
    let mut filler = ZeroFiller;
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    for part_bits in [13u64, 1, 777, 64, 3] {
        let mut left = part_bits;
        while left > 0 {
            let n = left.min(5) as u8;
            let (bits, real) = src.take(n).unwrap();
            let _ = dst.put(bits, real).unwrap();
            left -= n as u64;
        }
    }
    while !src.is_eof().unwrap() {
        let (bits, real) = src.take(3).unwrap();
        let _ = dst.put(bits, real).unwrap();
    }
    dst.finish().unwrap();
    assert_eq!(out, data);
}

#[test]
fn test_payload_dst_limit() {
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    dst.set_limit(20);
    assert_eq!(dst.put(0xFFFF, 16).unwrap(), ControlFlow::Continue(()));
    assert_eq!(dst.put(0b1111_0011, 8).unwrap(), ControlFlow::Break(()));
    assert_eq!(dst.bits_put(), 20);
    assert_eq!(dst.put(0xFF, 8).unwrap(), ControlFlow::Break(()));
    assert_eq!(dst.bits_put(), 20);

    dst.set_limit(4);
    assert_eq!(dst.put(0b1010, 4).unwrap(), ControlFlow::Break(()));
    assert_eq!(dst.finish().unwrap(), (0, 0));
    assert_eq!(out, [0xFF, 0xFF, 0b1010_0011]);
}

/// `put_values` == one `put` per value until `Break`; the taken count stops at the limit.
#[test]
fn test_payload_dst_put_values() {
    let mut rng = rand::rng();
    for _ in 0..2000 {
        let bits = rng.random_range(1..=64u8);
        let values: Vec<u64> = (0..rng.random_range(0..300))
            .map(|_| rng.next_u64() & low_mask(bits))
            .collect();
        let limit = match rng.random_range(0..4) {
            0 => None,
            1 => Some(0),
            _ => Some(rng.random_range(0..=values.len() as u64 * bits as u64 + 70)),
        };

        let (mut got, mut expect) = (vec![], vec![]);
        let mut dst = PayloadDst::new(&mut got);
        let mut ref_dst = PayloadDst::new(&mut expect);
        if let Some(limit) = limit {
            dst.set_limit(limit);
            ref_dst.set_limit(limit);
        }
        let (flow, taken) = dst.put_values(values.iter().copied(), bits).unwrap();

        let (mut ref_flow, mut ref_taken) = (ControlFlow::Continue(()), 0);
        if limit == Some(0) {
            ref_flow = ref_dst.put(0, 0).unwrap();
        }
        for v in &values {
            if ref_flow.is_break() {
                break
            }
            ref_taken += 1;
            ref_flow = ref_dst.put(*v, bits).unwrap();
        }
        let ctx = format!("bits {bits}, len {}, limit {limit:?}", values.len());
        assert_eq!((flow, taken), (ref_flow, ref_taken), "{ctx}");
        assert_eq!(dst.finish().unwrap(), ref_dst.finish().unwrap(), "{ctx}");
        assert_eq!(got, expect, "{ctx}");
    }
}

#[test]
fn test_payload_dst_tail() {
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    let _ = dst.put(u64::MAX, 64).unwrap();
    let _ = dst.put(0b101_1100_1010, 11).unwrap();
    assert_eq!(dst.finish().unwrap(), (0b101, 3));
    assert_eq!(out, [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0b1100_1010]);
}

#[test]
fn test_stream_filler_bits_follow_keystream() {
    let (seed, kind) = (random_seed(), KeystreamRegistry::DEFAULT);
    let ks = kind.stream(&seed, DATA_STREAM);
    let (mut filler, mut same) =
        (StreamFiller::new(ks), StreamFiller::new(kind.stream(&seed, DATA_STREAM)));
    let mut bytes = vec![0; 4096];
    kind.stream(&seed, DATA_STREAM).fill_stream(&mut bytes);

    let mut rng = rand::rng();
    let mut at = 0usize;
    while at + 64 <= bytes.len() * 8 {
        let n = rng.random_range(0..=64);
        let bits = filler.bits(n);
        assert_eq!(bits, same.bits(n));
        for i in 0..n as usize {
            let bit = (bytes[(at + i) / 8] >> ((at + i) % 8)) & 1;
            assert_eq!((bits >> i) & 1, bit as u64, "bit {}", at + i);
        }
        at += n as usize;
    }
}

#[test]
fn test_stream_filler() {
    let mut rng = rand::rng();
    let mut filler = StreamFiller::default();
    let mut ones = 0u64;
    let mut total = 0u64;
    for _ in 0..20_000 {
        let n = rng.random_range(0..=64);
        let bits = filler.bits(n);
        assert_eq!(bits & !low_mask(n), 0);
        ones += bits.count_ones() as u64;
        total += n as u64;
    }
    let ratio = ones as f64 / total as f64;
    assert!((0.49..0.51).contains(&ratio), "ones ratio {ratio}");
}

/// Grows the limit by `steps` (bits), records the bytes seen at each `more`.
struct StepSink {
    bytes: Vec<u8>,
    steps: std::vec::IntoIter<u64>,
    seen: Vec<usize>,
}
impl std::io::Write for StepSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl GrowSink for StepSink {
    fn more(&mut self) -> std::io::Result<u64> {
        self.seen.push(self.bytes.len());
        Ok(self.steps.next().unwrap_or(0))
    }
}

/// A put across the limit keeps its bits past it while the limit grows; `more` sees all the
/// whole bytes before it.
#[test]
fn test_dst_growing_limit() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let steps: Vec<u64> = (0..rng.random_range(0..5))
            .map(|_| rng.random_range(1..20) * 8)
            .collect();
        let mut ends = vec![1];
        for s in &steps {
            ends.push(ends.last().unwrap() + *s as usize / 8);
        }
        let total = *ends.last().unwrap();
        let mut data = vec![0; total + 20];
        rng.fill_bytes(&mut data);

        let steps = steps.into_iter();
        let mut sink = StepSink { bytes: vec![], steps, seen: vec![] };
        let mut dst = PayloadDst::growing(&mut sink);
        dst.set_limit(8);
        let (mut r, mut filler) = (&data[..], ZeroFiller);
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        loop {
            let n = rng.random_range(1..=64);
            let (bits, _) = src.take(n).unwrap();
            if dst.put(bits, n).unwrap().is_break() {
                break
            }
        }
        assert_eq!(dst.bits_put(), total as u64 * 8);
        dst.finish().unwrap();
        assert_eq!(sink.bytes, data[..total]);
        assert_eq!(sink.seen, ends);
    }
}
