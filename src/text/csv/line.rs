use super::CsvSepInfo;
use crate::text::s3::{RngMinimal, S3Full, S3FullReader, S3WriterInfo};
use crate::text::s3_rw_ty::{S3TypeReader, S3TypeWriter};
use crate::text::str_reader::PeakableReadExt;
use crate::text::str_writer::WriteExt;

pub struct CsvLineWriter<W, Rng> {
    cols: Vec<S3TypeWriter<W, Rng>>,
    s3: Vec<u64>,
    /// How many bits can fit
    chunk_sz: Vec<u8>,
}

impl<W: WriteExt, Rng: RngMinimal> CsvLineWriter<W, Rng> {
    pub fn new() -> Self {
        Self { cols: Vec::with_capacity(8), s3: vec![1], chunk_sz: vec![0] }
    }

    pub fn add_column(&mut self, ty: S3TypeWriter<W, Rng>) {
        let s3 = ty.s3_once();
        let last = self.s3.len() - 1;
        let prev_x = self.s3[last];
        if let Some(x) = prev_x.checked_mul(s3) {
            self.s3[last] = x;
            // how many bits can fit:
            self.chunk_sz[last] = x.ilog2() as u8; // + (!x.is_power_of_two()) as u8;
        } else {
            self.s3.push(1);
            self.chunk_sz.push(0);
            let last = last + 1;
            self.s3[last] = s3;
            // how many bits can fit:
            self.chunk_sz[last] = s3.ilog2() as u8; // + (!s3.is_power_of_two()) as u8;
        }
        self.cols.push(ty);
    }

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
        let mut chunk_ind = 0;
        let mut is_first = true;

        for s3w in &mut self.cols {
            if s3full.is_need_chunk() {
                if let Some(chunk_sz) = self.chunk_sz.get(chunk_ind).cloned() {
                    s3full.set_next_chunk(chunk_sz);
                    chunk_ind += 1;
                }
            }

            if !is_first {
                s3full.writer_mut().write_char(sep.sep)?;
            }
            is_first = false;

            is_eof_stream = s3full.write_s3(s3w, fake || is_eof_stream)?;
        }

        if !sep.end.is_empty() {
            s3full.writer_mut().write_str(sep.end.as_ref())?;
        }
        Ok(())
    }
}

pub struct CsvLineReader<R> {
    cols: Vec<S3TypeReader<R>>,
    s3: Vec<u64>,
    /// How many bits can fit
    chunk_sz: Vec<u8>,
}

impl<R: std::io::Read> CsvLineReader<R> {
    pub fn new() -> Self {
        Self { cols: Vec::with_capacity(8), s3: vec![1], chunk_sz: vec![0] }
    }

    pub fn add_column(&mut self, ty: S3TypeReader<R>) {
        let s3 = ty.s3_once();
        let last = self.s3.len() - 1;
        let prev_x = self.s3[last];
        if let Some(x) = prev_x.checked_mul(s3) {
            self.s3[last] = x;
            // how many bits can fit:
            self.chunk_sz[last] = x.ilog2() as u8; // + (!x.is_power_of_two()) as u8;
        } else {
            self.s3.push(1);
            self.chunk_sz.push(0);
            let last = last + 1;
            self.s3[last] = s3;
            // how many bits can fit:
            self.chunk_sz[last] = s3.ilog2() as u8; // + (!s3.is_power_of_two()) as u8;
        }
        self.cols.push(ty);
    }

    pub fn read_line<W>(
        &mut self,
        s3full: &mut S3FullReader<'_, R, W>,
        sep: &CsvSepInfo,
        fake: bool,
    ) -> Result<(), std::io::Error>
    where
        W: std::io::Write,
    {
        let mut chunk_ind = 0;
        let mut is_first = true;

        for s3r in &mut self.cols {
            if s3full.is_need_chunk() {
                if let Some(chunk_sz) = self.chunk_sz.get(chunk_ind).cloned() {
                    s3full.set_next_chunk(chunk_sz);
                    chunk_ind += 1;
                }
            }

            if !is_first {
                s3full.reader_mut().read_char_expect(sep.sep, false)?;
            }
            is_first = false;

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
