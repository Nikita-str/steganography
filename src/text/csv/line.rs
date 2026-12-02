use super::CsvSepInfo;
use crate::text::s3::{RngMinimal, S3Full, S3FullReader, S3WriterInfo};
use crate::text::s3_rw_ty::{S3TypeReader, S3TypeWriter};
use crate::text::str_reader::PeakableReadExt;
use crate::text::str_writer::WriteExt;

pub type CsvLineWriter<W, Rng> = CsvLine<S3TypeWriter<W, Rng>>;
pub type CsvLineReader<R> = CsvLine<S3TypeReader<R>>;

/// One CSV record. Columns are grouped into chunks: a new chunk starts when the s3 product
/// of the current one overflows `u64`.
pub struct CsvLine<T> {
    cols: Vec<T>,
    /// S3 product of the last chunk
    last_s3: u64,
    /// How many bits can fit (per chunk)
    chunk_sz: Vec<u8>,
}

impl<T: S3WriterInfo> CsvLine<T> {
    pub fn new() -> Self {
        Self { cols: Vec::with_capacity(8), last_s3: 1, chunk_sz: vec![0] }
    }

    pub fn add_column(&mut self, ty: T) {
        let s3 = ty.s3_once();
        match self.last_s3.checked_mul(s3) {
            Some(x) => self.last_s3 = x,
            None => {
                self.last_s3 = s3;
                self.chunk_sz.push(0);
            }
        }
        let last = self.chunk_sz.len() - 1;
        self.chunk_sz[last] = self.last_s3.ilog2() as u8; // + (!self.last_s3.is_power_of_two()) as u8;
        self.cols.push(ty);
    }
}

impl<W: WriteExt, Rng: RngMinimal> CsvLineWriter<W, Rng> {
    pub fn write_line<R>(
        &mut self,
        s3full: &mut S3Full<'_, R, W, Rng>,
        sep: &CsvSepInfo,
        fake: bool,
    ) -> Result<(), std::io::Error>
    where
        R: std::io::Read,
    {
        let mut is_eof_stream = false;
        let mut chunks = self.chunk_sz.iter().copied();

        for (i, s3w) in self.cols.iter_mut().enumerate() {
            if s3full.is_need_chunk() {
                if let Some(chunk_sz) = chunks.next() {
                    s3full.set_next_chunk(chunk_sz);
                }
            }

            if i != 0 {
                s3full.writer_mut().write_char(sep.sep)?;
            }

            is_eof_stream = s3full.write_s3(s3w, fake || is_eof_stream)?;
        }

        if !sep.end.is_empty() {
            s3full.writer_mut().write_str(sep.end.as_ref())?;
        }
        Ok(())
    }
}

impl<R: std::io::Read> CsvLineReader<R> {
    pub fn read_line<W>(
        &mut self,
        s3full: &mut S3FullReader<'_, R, W>,
        sep: &CsvSepInfo,
        fake: bool,
    ) -> Result<(), std::io::Error>
    where
        W: std::io::Write,
    {
        let mut chunks = self.chunk_sz.iter().copied();

        for (i, s3r) in self.cols.iter_mut().enumerate() {
            if s3full.is_need_chunk() {
                if let Some(chunk_sz) = chunks.next() {
                    s3full.set_next_chunk(chunk_sz);
                }
            }

            if i != 0 {
                s3full.reader_mut().read_char_expect(sep.sep, false)?;
            }

            if s3full.read_s3(s3r, fake)? {
                return Ok(())
            }
        }

        if !sep.end.is_empty() {
            s3full.reader_mut().read_str_expect(sep.end.as_ref(), true)?;
        }
        Ok(())
    }
}
