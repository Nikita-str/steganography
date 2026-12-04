use crate::header::{Header, HeaderData, HeaderReader, HeaderWriter, varint};
use crate::stego::ParamBytes;
use crate::{Error, MsgType, Result};

/// The main header: `flags: u8`, `len_bits: varint`, `[ty: u8]` (flag `HAS_TYPE`),
/// `params_len: varint`, method params. Plain until the header whitening.
#[derive(Debug, Clone, Copy, Default)]
pub struct MainHeader;

impl MainHeader {
    pub const MAX_PARAMS_LEN: usize = 255;
    const HAS_TYPE: u8 = 1;
    const MAX_SIZE: usize = 1 + varint::MAX_SIZE + 1 + 2 + Self::MAX_PARAMS_LEN;
    const LONG_PARAMS: Error = Error::InvalidHeader("method params are too long");
}

impl Header for MainHeader {
    fn max_size(&self) -> usize {
        Self::MAX_SIZE
    }

    fn encode(&self, data: &HeaderData, w: &mut HeaderWriter) -> Result<()> {
        w.u8(if data.ty.is_some() { Self::HAS_TYPE } else { 0 });
        w.varint(data.len_bits)?;
        if let Some(ty) = data.ty {
            w.u8(ty as u8);
        }
        if data.params.len() > Self::MAX_PARAMS_LEN {
            return Err(Self::LONG_PARAMS)
        }
        w.varint(data.params.len() as u64)?;
        w.bytes(&data.params);
        Ok(())
    }

    fn decode(&self, r: &mut HeaderReader) -> Result<HeaderData> {
        let flags = r.u8()?;
        if flags & !Self::HAS_TYPE != 0 {
            return Err(Error::InvalidHeader("unknown header flags"))
        }
        let len_bits = r.varint()?;
        let ty = match flags & Self::HAS_TYPE {
            0 => None,
            _ => {
                let b = r.u8()?;
                Some(MsgType::try_from_u8(b).ok_or(Error::InvalidMsgTypeByte(b))?)
            }
        };
        let params_len = r.varint()?;
        if params_len > Self::MAX_PARAMS_LEN as u64 {
            return Err(Self::LONG_PARAMS)
        }
        let params = ParamBytes::from_slice(r.take(params_len as usize)?);
        Ok(HeaderData { len_bits, ty, params })
    }
}
