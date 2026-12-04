use std::io::{self, Write};

use crate::Error;
use crate::header::{Decoded, Header, HeaderData};
use crate::payload::GrowSink;

/// Collects a header on reveal and tells `PayloadDst` how many bits are still needed.
pub(crate) struct HeaderSink<'h> {
    header: &'h dyn Header,
    /// A buffer: the header size is known only while it is read.
    bytes: Vec<u8>,
    pub data: Option<HeaderData>,
    /// The error behind the `io::Error` of `more`.
    pub err: Option<Error>,
}

impl<'h> HeaderSink<'h> {
    pub fn new(header: &'h dyn Header) -> Self {
        let bytes = Vec::with_capacity(header.max_size());
        Self { header, bytes, data: None, err: None }
    }
}

impl Write for HeaderSink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl GrowSink for HeaderSink<'_> {
    fn more(&mut self) -> io::Result<u64> {
        match self.header.decode_prefix(&self.bytes) {
            Ok(Decoded::Need(n)) => Ok((n - self.bytes.len()) as u64 * 8),
            Ok(Decoded::Done(data)) => {
                self.data = Some(data);
                Ok(0)
            }
            Err(err) => {
                self.err = Some(err);
                Err(io::Error::other("invalid header"))
            }
        }
    }
}
