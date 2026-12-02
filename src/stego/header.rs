use crate::stego::{METHOD_PARAMS_LEN, ParamBytes};
use crate::{Error, MsgType, Result};

/// Header content: what the reader needs for the following data segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderData {
    /// Payload length in bytes.
    pub len: u64,
    pub ty: MsgType,
    pub params: ParamBytes,
}

/// A header type (plain, multi-recipient slots, user types, ...); its params live in `self`.
/// A header has a fixed size per type, so the reader knows how much to read.
pub trait Header {
    fn size_bytes(&self) -> usize;
    /// `out.len() == self.size_bytes()`.
    fn encode(&self, data: &HeaderData, out: &mut [u8]);
    fn decode(&self, bytes: &[u8]) -> Result<HeaderData>;
}

/// Temporary (phase 1) plain header: `len: u64 LE`, `ty: u8`, method params.
pub struct PlainHeader;

impl PlainHeader {
    const SIZE: usize = 8 + 1 + METHOD_PARAMS_LEN;
}

impl Header for PlainHeader {
    fn size_bytes(&self) -> usize {
        Self::SIZE
    }

    fn encode(&self, data: &HeaderData, out: &mut [u8]) {
        debug_assert_eq!(out.len(), Self::SIZE);
        out[..8].copy_from_slice(&data.len.to_le_bytes());
        out[8] = data.ty as u8;
        out[9..].copy_from_slice(&data.params);
    }

    fn decode(&self, bytes: &[u8]) -> Result<HeaderData> {
        let Ok(bytes) = <&[u8; Self::SIZE]>::try_from(bytes) else {
            return Err(Error::InvalidHeader("wrong plain header size"))
        };
        let len = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let ty =
            MsgType::try_from_u8(bytes[8]).ok_or(Error::InvalidMsgTypeByte(bytes[8]))?;
        let params = bytes[9..].try_into().unwrap();
        Ok(HeaderData { len, ty, params })
    }
}
