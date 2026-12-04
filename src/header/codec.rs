use crate::header::varint;
use crate::{Error, Result};

#[derive(Debug, Default)]
pub struct HeaderWriter {
    /// A buffer: the header size depends on the data.
    bytes: Vec<u8>,
}

impl HeaderWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.bytes.extend_from_slice(v);
    }

    pub fn varint(&mut self, v: u64) -> Result<()> {
        varint::write(v, &mut self.bytes)
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Reads a header prefix; a read past its end records how many bytes are needed, so a decoder
/// written once also tells the reveal how much to read.
#[derive(Debug)]
pub struct HeaderReader<'a> {
    bytes: &'a [u8],
    pos: usize,
    need: Option<usize>,
}

impl<'a> HeaderReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0, need: None }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Total bytes needed after a read past the end.
    pub fn need(&self) -> Option<usize> {
        self.need
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos + n;
        let Some(out) = self.bytes.get(self.pos..end) else {
            self.need = Some(end);
            return Err(Error::InvalidHeader("truncated header"))
        };
        self.pos = end;
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().unwrap())
    }

    pub fn varint(&mut self) -> Result<u64> {
        let first = self.u8()?;
        self.pos -= 1;
        varint::read(self.take(varint::size_by_first(first))?)
    }
}
