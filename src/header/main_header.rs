use crate::header::{Header, HeaderData, HeaderReader, HeaderWriter, varint};
use crate::stego::METHOD_PARAMS_LEN;
use crate::{Error, MsgType, Result};

/// The main header: `flags: u8`, `len_bits: varint`, `[ty: u8]` (flag `HAS_TYPE`), method
/// params. Plain until the header whitening.
#[derive(Debug, Clone, Copy, Default)]
pub struct MainHeader;

impl MainHeader {
    const HAS_TYPE: u8 = 1;
    const MAX_SIZE: usize = 1 + varint::MAX_SIZE + 1 + METHOD_PARAMS_LEN;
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
        let params = r.array()?;
        Ok(HeaderData { len_bits, ty, params })
    }
}
