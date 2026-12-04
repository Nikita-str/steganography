use crate::header::{HeaderBytes, HeaderReader, HeaderWriter};
use crate::stego::ParamBytes;
use crate::{Error, MsgType, Result};

const TOO_LONG: Error = Error::InvalidHeader("the header is longer than its max size");

/// Header content: what the reader needs for the following data segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderData {
    /// Payload length in bits.
    pub len_bits: u64,
    pub ty: Option<MsgType>,
    pub params: ParamBytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    /// Total bytes needed (more than the prefix has).
    Need(usize),
    Done(HeaderData),
}

/// A header type (main, multi-recipient slots, user types, ...); its params live in `self`.
/// The size is variable: the reveal reads while `decode` reads past the end of the prefix.
pub trait Header {
    fn max_size(&self) -> usize;
    fn encode(&self, data: &HeaderData, w: &mut HeaderWriter) -> Result<()>;
    /// Reads only through `r`.
    fn decode(&self, r: &mut HeaderReader) -> Result<HeaderData>;

    fn to_bytes(&self, data: &HeaderData) -> Result<HeaderBytes> {
        let mut w = HeaderWriter::new();
        self.encode(data, &mut w)?;
        if w.len() > self.max_size() {
            return Err(TOO_LONG)
        }
        Ok(w.into_bytes())
    }

    fn decode_prefix(&self, prefix: &[u8]) -> Result<Decoded> {
        let mut r = HeaderReader::new(prefix);
        match self.decode(&mut r) {
            Ok(_) if r.pos() < prefix.len() => {
                Err(Error::InvalidHeader("trailing header bytes"))
            }
            Ok(data) => Ok(Decoded::Done(data)),
            Err(err) => match r.need() {
                Some(n) if n > self.max_size() => Err(TOO_LONG),
                Some(n) => Ok(Decoded::Need(n)),
                None => Err(err),
            },
        }
    }
}
