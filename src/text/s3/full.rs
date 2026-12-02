use super::{RngMinimal, S3BitReader, S3BitWriter, S3Reader, S3WriterRand};
use crate::text::str_reader::{ReadWraper, StrReadWraper};
use crate::text::str_writer::WriteExt;
use std::io::{Read as ReadIO, Write as WriteIO};

pub struct S3Full<'x, R: ?Sized, W: ?Sized, Rng: ?Sized> {
    r: &'x mut R,
    w: &'x mut W,
    rng: &'x mut Rng,
    bit_r: S3BitReader,
    chunk_sz: Option<u8>,
}

#[must_use]
pub struct S3FillResult {
    pub eof_stream: bool,
    pub need_chunk: bool,
}

impl<'x, R: ReadIO, W: WriteExt, Rng: RngMinimal> S3Full<'x, R, W, Rng> {
    pub fn new(
        r: &'x mut R,
        w: &'x mut W,
        rng: &'x mut Rng,
    ) -> Result<Self, std::io::Error> {
        Ok(Self { bit_r: S3BitReader::new(r, rng)?, r, w, rng, chunk_sz: None })
    }

    #[inline(always)]
    pub fn writer_mut(&mut self) -> &mut W {
        self.w
    }

    #[inline(always)]
    pub fn is_eof_stream(&self) -> bool {
        self.bit_r.is_eof()
    }

    #[inline(always)]
    pub fn is_need_chunk(&self) -> bool {
        self.chunk_sz.is_none()
    }

    /// # Panics
    /// * if `self.is_need_chunk()`
    #[inline(always)]
    pub fn set_next_chunk(&mut self, chunk_sz: u8) {
        assert!(self.is_need_chunk());
        self.chunk_sz = Some(chunk_sz)
    }

    pub fn write_s3<S3W>(
        &mut self,
        s3w: &mut S3W,
        fake: bool,
    ) -> Result<bool, std::io::Error>
    where
        S3W: S3WriterRand<W, Rng, Error = std::io::Error> + ?Sized,
    {
        self.bit_r.fill_buf(self.r)?;
        self.bit_r.fill_rng(self.rng);

        if let Some(chunk_sz) = self.chunk_sz {
            if self.bit_r.fill(chunk_sz) {
                self.chunk_sz = None;
            }
        } else {
            // if !self.bit_r.is_eof() {
            //     return Err(std::io::Error::other("You cannot fill while chunk is needed!"));
            // }
        }

        if self.bit_r.is_eof() {
            s3w.write_fake(self.w, self.rng)?;
            return Ok(true)
        }

        if fake {
            s3w.write_fake(self.w, self.rng)?;
            return Ok(false)
        }

        let was_written = s3w.write_full(&mut self.bit_r, self.w, self.rng)?;
        debug_assert!(was_written);
        self.bit_r.check_eof(self.r)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct S3FullReader<'x, R, W: ?Sized> {
    r: &'x mut StrReadWraper<R>,
    w: &'x mut W,
    bit_w: S3BitWriter,
    chunk_sz: Option<u8>,
}

impl<'x, R: ReadIO, W: WriteIO> S3FullReader<'x, R, W> {
    pub fn new(r: &'x mut StrReadWraper<R>, w: &'x mut W) -> Self {
        Self { bit_w: S3BitWriter::new(), r, w, chunk_sz: None }
    }

    #[inline(always)]
    pub fn str_reader_mut(&mut self) -> &mut StrReadWraper<R> {
        self.r
    }

    #[inline(always)]
    pub fn reader_mut(&mut self) -> &mut ReadWraper<R> {
        self.r.wrap_mut()
    }

    #[inline(always)]
    pub fn is_eof_stream(&self) -> bool {
        self.bit_w.is_eof()
    }

    #[inline(always)]
    pub fn is_need_chunk(&self) -> bool {
        self.chunk_sz.is_none()
    }

    /// # Panics
    /// * if `self.is_need_chunk()`
    #[inline(always)]
    pub fn set_next_chunk(&mut self, chunk_sz: u8) {
        assert!(self.is_need_chunk());
        self.chunk_sz = Some(chunk_sz)
    }

    pub fn read_s3<S3R>(
        &mut self,
        s3r: &mut S3R,
        fake: bool,
    ) -> Result<bool, std::io::Error>
    where
        S3R: S3Reader<StrReadWraper<R>, Error = std::io::Error> + ?Sized,
    {
        if self.bit_w.is_eof() {
            return Ok(true)
        }

        if let Some(chunk_sz) = self.chunk_sz {
            if self.bit_w.set_chunk_size(chunk_sz) {
                self.chunk_sz = None;
            }
        } else {
            // if !self.bit_r.is_eof() {
            //     return Err(std::io::Error::other("You cannot fill while chunk is needed!"));
            // }
        }

        let mut try_fill = false;
        let mut is_eof = false;
        if self.r.wrap_mut().peak(0)?.is_none() {
            try_fill = true;
            is_eof = true;
        }

        if !is_eof {
            if fake {
                s3r.read_fake(self.r)?;
            } else {
                let was_readed = s3r.read_full(&mut self.bit_w, self.r)?;
                debug_assert!(was_readed);
                try_fill = true;
            }
        }

        if try_fill && self.bit_w.has_chunk() {
            if let Some(bytes) = self.bit_w.try_take_chunk() {
                self.w.write_all(&bytes.to_le_bytes())?;
            }
        }

        if is_eof || self.r.wrap_mut().is_eof() {
            let (bytes, bits) = self.bit_w.take_on_eof();

            let bytes = &bytes.to_le_bytes() as &[u8];
            let bytes = &bytes[..bits as usize / 8];
            self.w.write_all(bytes)?;

            return Ok(true)
        }

        Ok(false)
    }
}
