use std::ops::ControlFlow;

use rand::{Rng, RngCore};

use super::*;
use crate::payload::{Filler, PayloadDst, PayloadSrc, ZeroFiller};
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
            *byte = (*byte & !mask) | src.fill_bits(self.bits) as u8;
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
    fn to_params(&self) -> ParamBytes {
        let mut params = ParamBytes::default();
        params[0] = self.bits;
        params
    }

    fn from_params(params: &ParamBytes) -> Result<Self> {
        match params[0] {
            bits @ 1..=8 => Ok(Self { bits }),
            _ => Err(Error::InvalidHeader("toy bits")),
        }
    }
}

const HEADER_METHOD: ToyLsb = ToyLsb { bits: 1 };
const HEADER_SLOTS: usize = 16 * 8;

struct OnesFiller;
impl Filler for OnesFiller {
    fn bits(&mut self, n: u8) -> u64 {
        u64::MAX.unbounded_shr(64 - n as u32)
    }
}

fn hide_all(
    data: &[u8],
    bits: u8,
    carriers: &mut [Vec<u8>],
    filler: &mut dyn Filler,
) -> Result<()> {
    let method = ToyLsb { bits };
    let mut s = HideSession::new(
        &PlainHeader,
        HEADER_METHOD,
        method,
        MsgType::File,
        data.len() as u64,
    )?;
    let mut r = data;
    let mut src = PayloadSrc::new(&mut r, filler);
    for c in carriers {
        if s.next(&mut src, &(), c)?.is_break() {
            break
        }
    }
    s.finish(&mut src)
}

fn reveal_all(carriers: &[Vec<u8>]) -> Result<(Vec<u8>, MsgType)> {
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    let mut s = RevealSession::new(PlainHeader, HEADER_METHOD);
    for c in carriers {
        if s.next(&mut dst, &(), c)?.is_break() {
            break
        }
    }
    let ty = s.finish(dst)?;
    Ok((out, ty))
}

fn rand_bytes(rng: &mut impl RngCore, n: usize) -> Vec<u8> {
    let mut v = vec![0; n];
    rng.fill_bytes(&mut v);
    v
}

#[test]
fn test_plain_header_roundtrip() {
    let data =
        HeaderData { len: 0x0123_4567_89AB_CDEF, ty: MsgType::Txt, params: [7; 7] };
    let mut bytes = vec![0; PlainHeader.size_bytes()];
    PlainHeader.encode(&data, &mut bytes);
    assert_eq!(PlainHeader.decode(&bytes).unwrap(), data);

    bytes[8] = 0;
    assert!(matches!(PlainHeader.decode(&bytes), Err(Error::InvalidMsgTypeByte(0))));
    assert!(matches!(PlainHeader.decode(&bytes[1..]), Err(Error::InvalidHeader(_))));
}

#[test]
fn test_session_random_roundtrip() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let bits = rng.random_range(1..=8);
        let len = rng.random_range(0..200);
        let data = rand_bytes(&mut rng, len);
        let mut carriers = vec![];
        for i in 0..rng.random_range(1..6) {
            let min = if i == 0 { HEADER_SLOTS } else { 0 };
            let len = rng.random_range(min..min + 300);
            carriers.push(rand_bytes(&mut rng, len));
        }
        let orig = carriers.clone();
        let slots = carriers.iter().map(Vec::len).sum::<usize>() - HEADER_SLOTS;

        let res = hide_all(&data, bits, &mut carriers, &mut ZeroFiller);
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

        let (out, ty) = reveal_all(&carriers).unwrap();
        assert_eq!(out, data);
        assert_eq!(ty, MsgType::File);
    }
}

#[test]
fn test_session_segments_in_one_carrier() {
    let data = b"segment";
    let mut carriers = vec![vec![0; HEADER_SLOTS + data.len() * 8 / 3 + 10]];
    hide_all(data, 3, &mut carriers, &mut OnesFiller).unwrap();

    let c = &carriers[0];
    let data_end = HEADER_SLOTS + (data.len() * 8).div_ceil(3);
    assert!(c[..HEADER_SLOTS].iter().all(|b| *b <= 1), "header uses 1 bit per slot");
    // 56 bits = 18 chunks + 2 bits ('t' high bits: 0b01) + 1 filler bit.
    assert_eq!(c[data_end - 1], 0b101, "the last chunk is filled up");
    assert!(c[data_end..].iter().all(|b| *b == 0b111), "the rest is filled");

    assert_eq!(reveal_all(&carriers).unwrap().0, data);
}

#[test]
fn test_session_empty_payload() {
    let mut carriers = vec![vec![0; HEADER_SLOTS], vec![0; 4]];
    hide_all(&[], 4, &mut carriers, &mut ZeroFiller).unwrap();
    assert_eq!(reveal_all(&carriers).unwrap().0, b"");
}

#[test]
fn test_session_header_does_not_fit() {
    let mut carriers = vec![vec![0; HEADER_SLOTS - 1], vec![0; 1000]];
    let res = hide_all(b"x", 4, &mut carriers, &mut ZeroFiller);
    assert!(matches!(res, Err(Error::HeaderDoesNotFit)));
    assert!(matches!(reveal_all(&carriers), Err(Error::UnreadedHeader)));
}

#[test]
fn test_session_unfull_reveal() {
    let data = [0xA5; 40];
    let mut carriers = vec![vec![0; HEADER_SLOTS + 40], vec![0; 100]];
    hide_all(&data, 4, &mut carriers, &mut ZeroFiller).unwrap();
    let res = reveal_all(&carriers[..1]);
    assert!(matches!(res, Err(Error::UnfullResult(20))), "{res:?}");
}

#[test]
fn test_session_len_mismatch() {
    let method = ToyLsb { bits: 2 };
    let mut s =
        HideSession::new(&PlainHeader, HEADER_METHOD, method, MsgType::Txt, 5).unwrap();
    let mut r: &[u8] = b"abc";
    let mut filler = ZeroFiller;
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let res = s.next(&mut src, &(), &mut [0; 1000]);
    assert!(matches!(res, Err(Error::PayloadLenMismatch)));
}
