use rand::RngExt;

use super::*;
use crate::stego::ParamBytes;
use crate::{Error, MsgType, Result};

fn varint_bytes(v: u64) -> Result<Vec<u8>> {
    let mut buf = [0; varint::MAX_SIZE];
    let n = varint::write(v, &mut buf)?;
    Ok(buf[..n].to_vec())
}

#[test]
fn test_varint_bounds() {
    let cases = [
        (0, 1),
        (0x7F, 1),
        (0x80, 2),
        (0x3FFF, 2),
        (0x4000, 3),
        (0x1F_FFFF, 3),
        (0x20_0000, 4),
        (0x0FFF_FFFF, 4),
        (0x1000_0000, 8),
        (varint::MAX, 8),
    ];
    for (v, size) in cases {
        let bytes = varint_bytes(v).unwrap();
        assert_eq!(bytes.len(), size, "{v:#x}");
        assert_eq!(varint::size_by_first(bytes[0]), size);
        assert_eq!(varint::read(&bytes).unwrap(), v);
    }
    assert!(varint_bytes(varint::MAX + 1).is_err());
    assert_eq!(varint_bytes(0x80).unwrap(), [0b01, 0x02], "prefix `10` in the low bits");
}

#[test]
fn test_varint_random() {
    let mut rng = rand::rng();
    for _ in 0..10_000 {
        let v = rng.random::<u64>() >> rng.random_range(4..64);
        let bytes = varint_bytes(v).unwrap();
        assert_eq!(varint::size(v), Some(bytes.len()));
        assert_eq!(HeaderReader::new(&bytes).varint().unwrap(), v);
    }
}

#[test]
fn test_varint_non_minimal() {
    // 5 in the 2-byte class.
    assert!(matches!(varint::read(&[(5 << 2) | 0b01, 0]), Err(Error::InvalidHeader(_))));
    // 0x80 in the 8-byte class.
    let bytes = ((0x80u64 << 4) | 0b1111).to_le_bytes();
    assert!(matches!(varint::read(&bytes), Err(Error::InvalidHeader(_))));
}

#[test]
fn test_reader_need() {
    let bytes = varint_bytes(0x4000).unwrap();
    let mut r = HeaderReader::new(&bytes[..1]);
    assert!(r.varint().is_err());
    assert_eq!(r.need(), Some(3));
    let mut r = HeaderReader::new(&[]);
    assert!(r.array::<4>().is_err());
    assert_eq!(r.need(), Some(4));
}

fn data(len_bits: u64, ty: Option<MsgType>) -> HeaderData {
    HeaderData { len_bits, ty, params: ParamBytes::from_slice(&[1, 2, 3]) }
}

/// Every proper prefix asks for more (and only up to the real size), the whole one decodes.
fn check_prefixes(header: &dyn Header, data: &HeaderData) {
    let bytes = header.to_bytes(data).unwrap();
    assert!(bytes.len() <= header.max_size());
    let mut len = 0;
    let mut stages = 0;
    loop {
        match header.decode_prefix(&bytes[..len]).unwrap() {
            Decoded::Need(n) => {
                assert!(len < n && n <= bytes.len(), "{len} -> {n}");
                len = n;
                stages += 1;
            }
            Decoded::Done(got) => {
                assert_eq!(len, bytes.len());
                assert_eq!(&got, data);
                break
            }
        }
    }
    assert!(stages > 1);
}

#[test]
fn test_main_header_roundtrip() {
    let mut rng = rand::rng();
    for ty in [None, Some(MsgType::Txt), Some(MsgType::File)] {
        for len_bits in [0, 0x7F, 0x80, varint::MAX, rng.random_range(0..1 << 40)] {
            check_prefixes(&MainHeader, &data(len_bits, ty));
        }
    }
    let size = |d| MainHeader.to_bytes(&d).unwrap().len();
    assert_eq!(size(data(0, None)), 6);
    assert_eq!(size(data(0x80, Some(MsgType::File))), 8);
    let mut d = data(varint::MAX, Some(MsgType::File));
    for len in [0, 127, 128, MainHeader::MAX_PARAMS_LEN] {
        d.params = (0..len).map(|i| i as u8).collect();
        check_prefixes(&MainHeader, &d);
    }
    assert_eq!(size(d.clone()), MainHeader.max_size());
    d.params.push(0);
    assert!(MainHeader.to_bytes(&d).is_err());
}

#[test]
fn test_main_header_invalid() {
    let mut bytes = MainHeader.to_bytes(&data(8, Some(MsgType::Txt))).unwrap();
    bytes[2] = 0;
    assert!(matches!(
        MainHeader.decode_prefix(&bytes),
        Err(Error::InvalidMsgTypeByte(0))
    ));
    assert!(matches!(MainHeader.decode_prefix(&[0x80]), Err(Error::InvalidHeader(_))));
    bytes[2] = MsgType::Txt as u8;
    bytes.push(0);
    assert!(matches!(MainHeader.decode_prefix(&bytes), Err(Error::InvalidHeader(_))));
    assert!(MainHeader.to_bytes(&data(varint::MAX + 1, None)).is_err());
}

/// A user header with a variable part: `pad: varint`, `pad` bytes, then the main header.
struct Padded {
    pad: usize,
    max_pad: usize,
}
impl Header for Padded {
    fn max_size(&self) -> usize {
        varint::MAX_SIZE + self.max_pad + MainHeader.max_size()
    }

    fn encode(&self, data: &HeaderData, w: &mut HeaderWriter) -> Result<()> {
        w.varint(self.pad as u64)?;
        w.bytes(&vec![0xAB; self.pad]);
        MainHeader.encode(data, w)
    }

    fn decode(&self, r: &mut HeaderReader) -> Result<HeaderData> {
        let pad = r.varint()? as usize;
        r.take(pad)?;
        MainHeader.decode(r)
    }
}

#[test]
fn test_user_header() {
    let d = data(77 * 8, Some(MsgType::File));
    for pad in [0, 1, 127, 128, 200] {
        check_prefixes(&Padded { pad, max_pad: 200 }, &d);
    }
    let pad = 2 * MainHeader.max_size();
    let big = Padded { pad, max_pad: pad };
    let small = Padded { pad, max_pad: 10 };
    assert!(small.to_bytes(&d).is_err());
    let bytes = big.to_bytes(&d).unwrap();
    assert!(matches!(small.decode_prefix(&bytes[..2]), Err(Error::InvalidHeader(_))));
    assert!(matches!(big.decode_prefix(&bytes[..2]), Ok(Decoded::Need(_))));
}
