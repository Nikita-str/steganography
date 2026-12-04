use std::ops::ControlFlow;

use rand::{Rng, RngExt};

use super::*;
use crate::header::{Header, HeaderData, HeaderReader, HeaderWriter, MainHeader};
use crate::keystream::{DATA_STREAM, Keystream, KeystreamRegistry, Seed, random_seed};
use crate::payload::{Filler, PayloadDst, PayloadSrc, StreamFiller, ZeroFiller};
use crate::{Error, MsgType, Result};

/// Toy LSB: a slot is a byte, it holds `bits` low bits.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ToyLsb {
    bits: u8,
}
impl ToyLsb {
    fn mask(self) -> u8 {
        ((1u16 << self.bits) - 1) as u8
    }
}

impl Hider for ToyLsb {
    type Cover = ();
    type Stego = [u8];

    fn capacity_bits(&self, _: &(), stego: &[u8], cur: &Cursor) -> Option<u64> {
        Some((stego.len() as u64).saturating_sub(cur.slot) * self.bits as u64)
    }

    fn hide(
        &self,
        _: &(),
        stego: &mut [u8],
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        let start = src.bits_taken();
        let mask = self.mask();
        for byte in &mut stego[cur.slot as usize..] {
            if src.is_eof()? {
                break
            }
            *byte = (*byte & !mask) | src.take_or_fill(self.bits)? as u8;
            cur.slot += 1;
        }
        Ok(HideReport { bits: src.bits_taken() - start })
    }

    fn fill_rest(
        &self,
        _: &(),
        stego: &mut [u8],
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<()> {
        let mask = self.mask();
        for byte in &mut stego[cur.slot as usize..] {
            *byte = (*byte & !mask) | src.pad_bits(self.bits) as u8;
        }
        cur.slot = stego.len() as u64;
        Ok(())
    }
}

impl Revealer for ToyLsb {
    type Cover = ();
    type Stego = [u8];

    fn reveal(
        &self,
        _: &(),
        stego: &[u8],
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        let mask = self.mask();
        for byte in &stego[cur.slot as usize..] {
            cur.slot += 1;
            if dst.put((byte & mask) as u64, self.bits)?.is_break() {
                return Ok(ControlFlow::Break(()))
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

impl MethodParams for ToyLsb {
    fn write_params(&self, w: &mut HeaderWriter) -> Result<()> {
        w.u8(self.bits);
        Ok(())
    }

    fn read_params(r: &mut HeaderReader) -> Result<Self> {
        match r.u8()? {
            bits @ 1..=8 => Ok(Self { bits }),
            _ => Err(Error::InvalidHeader("toy bits")),
        }
    }
}

const HEADER_METHOD: ToyLsb = ToyLsb { bits: 1 };

/// Header slots of `HEADER_METHOD` for `len` payload bytes.
fn header_slots(len: usize) -> usize {
    let data = HeaderData {
        len_bits: len as u64 * 8,
        ty: Some(MsgType::File),
        params: HEADER_METHOD.to_params().unwrap(),
    };
    MainHeader.to_bytes(&data).unwrap().len() * 8
}

struct OnesFiller;
impl Filler for OnesFiller {
    fn bits(&mut self, n: u8) -> u64 {
        u64::MAX.unbounded_shr(64 - n as u32)
    }
}

fn keyed(seed: &Seed) -> StreamFiller<Box<dyn Keystream>> {
    StreamFiller::keyed(&KeystreamRegistry::DEFAULT, seed, DATA_STREAM)
}

/// `white`: the data segment is whitened by this seed.
fn hide_all(
    data: &[u8],
    bits: u8,
    carriers: &mut [Vec<u8>],
    filler: &mut dyn Filler,
    white: Option<&Seed>,
) -> Result<()> {
    hide_all_with(HEADER_METHOD, data, bits, carriers, filler, white)
}

fn hide_all_with(
    header_method: ToyLsb,
    data: &[u8],
    bits: u8,
    carriers: &mut [Vec<u8>],
    filler: &mut dyn Filler,
    white: Option<&Seed>,
) -> Result<()> {
    let method = ToyLsb { bits };
    let len = data.len() as u64;
    let mut s = HideSession::new(&MainHeader, header_method, method, MsgType::File, len)?;
    let mut r = data;
    let mut ks = white.map(keyed);
    let mut src = PayloadSrc::new(&mut r, filler);
    if let Some(ks) = &mut ks {
        src = src.with_whitening(ks);
    }
    for c in carriers {
        if s.next(&mut src, &(), c)?.is_break() {
            break
        }
    }
    s.finish(&mut src)
}

fn reveal_all(
    carriers: &[Vec<u8>],
    white: Option<&Seed>,
) -> Result<(Vec<u8>, Option<MsgType>)> {
    reveal_all_with(HEADER_METHOD, carriers, white)
}

fn reveal_all_with(
    header_method: ToyLsb,
    carriers: &[Vec<u8>],
    white: Option<&Seed>,
) -> Result<(Vec<u8>, Option<MsgType>)> {
    let (mut out, mut ks) = (vec![], white.map(keyed));
    let mut dst = PayloadDst::new(&mut out);
    if let Some(ks) = &mut ks {
        dst = dst.with_whitening(ks);
    }
    let mut s = RevealSession::new(MainHeader, header_method);
    for c in carriers {
        if s.next(&mut dst, &(), c)?.is_break() {
            break
        }
    }
    let ty = s.finish(dst)?;
    Ok((out, ty))
}

fn rand_bytes(rng: &mut impl Rng, n: usize) -> Vec<u8> {
    let mut v = vec![0; n];
    rng.fill_bytes(&mut v);
    v
}

#[test]
fn test_session_random_roundtrip() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let bits = rng.random_range(1..=8);
        let len = rng.random_range(0..200);
        let data = rand_bytes(&mut rng, len);
        let header_slots = header_slots(len);
        let mut carriers = vec![];
        for i in 0..rng.random_range(1..6) {
            let min = if i == 0 { header_slots } else { 0 };
            let len = rng.random_range(min..min + 300);
            carriers.push(rand_bytes(&mut rng, len));
        }
        let orig = carriers.clone();
        let slots = carriers.iter().map(Vec::len).sum::<usize>() - header_slots;

        let seed = random_seed();
        let white = rng.random::<bool>().then_some(&seed);
        let res = hide_all(&data, bits, &mut carriers, &mut ZeroFiller, white);
        if data.len() * 8 > slots * bits as usize {
            let Err(Error::CapacityExceeded { bits_left }) = res else {
                panic!("{res:?}")
            };
            assert!(bits_left > 0);
            continue
        }
        res.unwrap();
        let high = !ToyLsb { bits }.mask();
        for (c, o) in carriers.iter().zip(&orig) {
            assert!(c.iter().zip(o).all(|(c, o)| c & high == o & high));
        }

        let (out, ty) = reveal_all(&carriers, white).unwrap();
        assert_eq!(out, data);
        assert_eq!(ty, Some(MsgType::File));
    }
}

#[test]
fn test_session_segments_in_one_carrier() {
    let data = b"segment";
    let header_slots = header_slots(data.len());
    let mut carriers = vec![vec![0; header_slots + data.len() * 8 / 3 + 10]];
    hide_all(data, 3, &mut carriers, &mut OnesFiller, None).unwrap();

    let c = &carriers[0];
    let data_end = header_slots + (data.len() * 8).div_ceil(3);
    assert!(c[..header_slots].iter().all(|b| *b <= 1), "header uses 1 bit per slot");
    // 56 bits = 18 chunks + 2 bits ('t' high bits: 0b01) + 1 filler bit.
    assert_eq!(c[data_end - 1], 0b101, "the last chunk is filled up");
    assert!(c[data_end..].iter().all(|b| *b == 0b111), "the rest is filled");

    assert_eq!(reveal_all(&carriers, None).unwrap().0, data);
}

/// Zero data: the data area is the keystream, the padding goes on with it; the header is plain.
#[test]
fn test_session_whitened() {
    let (seed, data) = (random_seed(), [0u8; 60]);
    let hs = header_slots(data.len());
    let carriers = || vec![vec![0; hs + 50], vec![0; 30]];
    let mut white = carriers();
    hide_all(&data, 8, &mut white, &mut OnesFiller, Some(&seed)).unwrap();
    let mut plain = carriers();
    hide_all(&data, 8, &mut plain, &mut OnesFiller, None).unwrap();
    assert_eq!(white[0][..hs], plain[0][..hs], "plain header");

    let mut ks = vec![0; 80];
    KeystreamRegistry::DEFAULT
        .stream(&seed, DATA_STREAM)
        .fill_stream(&mut ks);
    assert_eq!(white[0][hs..], ks[..50]);
    assert_eq!(white[1][..], ks[50..]);

    assert_eq!(reveal_all(&white, Some(&seed)).unwrap().0, data);
    assert_ne!(reveal_all(&white, None).unwrap().0, data);
    assert_ne!(reveal_all(&white, Some(&random_seed())).unwrap().0, data);
}

#[test]
fn test_session_empty_payload() {
    let mut carriers = vec![vec![0; header_slots(0)], vec![0; 4]];
    hide_all(&[], 4, &mut carriers, &mut ZeroFiller, None).unwrap();
    assert_eq!(reveal_all(&carriers, None).unwrap().0, b"");
}

#[test]
fn test_session_header_does_not_fit() {
    let mut carriers = vec![vec![0; header_slots(1) - 1], vec![0; 1000]];
    let res = hide_all(b"x", 4, &mut carriers, &mut ZeroFiller, None);
    assert!(matches!(res, Err(Error::HeaderDoesNotFit)));
    let short = [vec![0; 8 * 2]];
    assert!(matches!(reveal_all(&short, None), Err(Error::UnreadedHeader)));
}

#[test]
fn test_session_unfull_reveal() {
    let data = [0xA5; 40];
    let mut carriers = vec![vec![0; header_slots(data.len()) + 40], vec![0; 100]];
    hide_all(&data, 4, &mut carriers, &mut ZeroFiller, None).unwrap();
    let res = reveal_all(&carriers[..1], None);
    assert!(matches!(res, Err(Error::UnfullResult(20))), "{res:?}");
}

#[test]
fn test_session_len_mismatch() {
    let method = ToyLsb { bits: 2 };
    let mut s =
        HideSession::new(&MainHeader, HEADER_METHOD, method, MsgType::Txt, 5).unwrap();
    let mut r: &[u8] = b"abc";
    let mut filler = ZeroFiller;
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let res = s.next(&mut src, &(), &mut [0; 1000]);
    assert!(matches!(res, Err(Error::PayloadLenMismatch)));
}

/// The header ends inside a slot of the header method (3 bits per slot): one `reveal` with a
/// growing limit keeps the bits of that slot, the data starts at the next slot.
#[test]
fn test_session_header_ends_mid_slot() {
    let mut rng = rand::rng();
    for _ in 0..200 {
        let header_method = ToyLsb { bits: rng.random_range(1..=8) };
        let bits = rng.random_range(1..=8);
        let n = rng.random_range(0..300);
        let data = rand_bytes(&mut rng, n);
        let header_bits = header_slots(data.len());
        let header_end = header_bits.div_ceil(header_method.bits as usize);
        let len = header_end + (data.len() * 8).div_ceil(bits as usize);
        let len = len + rng.random_range(0..5);
        let mut carriers = vec![rand_bytes(&mut rng, len)];
        hide_all_with(header_method, &data, bits, &mut carriers, &mut ZeroFiller, None)
            .unwrap();
        let (out, ty) = reveal_all_with(header_method, &carriers, None).unwrap();
        assert_eq!(out, data);
        assert_eq!(ty, Some(MsgType::File));
    }
}

#[test]
fn test_session_no_msg_type() {
    let data = b"untyped";
    let mut carriers = vec![vec![0; 200]];
    let method = ToyLsb { bits: 2 };
    let mut s = HideSession::new(&MainHeader, HEADER_METHOD, method, None, 7).unwrap();
    let (mut r, mut filler) = (&data[..], ZeroFiller);
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    assert!(s.next(&mut src, &(), &mut carriers[0]).unwrap().is_break());
    assert_eq!(reveal_all(&carriers, None).unwrap(), (data.to_vec(), None));
}

/// A garbage header fails early: unknown flags in the first byte.
#[test]
fn test_session_invalid_header() {
    let mut carriers = vec![vec![1; 200]];
    let res = reveal_all(&carriers, None);
    assert!(matches!(res, Err(Error::InvalidHeader(_))), "{res:?}");
    carriers[0][..8].fill(0);
    carriers[0][8] = 1; // len_bits: all ones (the 8-byte class), not whole bytes
    let res = reveal_all(&carriers, None);
    assert!(res.is_err(), "{res:?}");
}
