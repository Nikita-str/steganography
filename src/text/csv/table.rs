use super::{CsvHeaderReader, CsvHeaderWriter, CsvLineReader, CsvLineWriter, CsvSepInfo};
use crate::text::s3::{RngMinimal, S3Full, S3FullReader};
use crate::text::s3_rw_ty::{S3TypeReader, S3TypeWriter};
use crate::text::str_writer::WriteExt;
use std::borrow::Cow;

pub struct CsvWriter<W, R> {
    header: CsvHeaderWriter,
    line: CsvLineWriter<W, R>,
    sep: CsvSepInfo,
}
impl<W: WriteExt, Rng: RngMinimal> CsvWriter<W, Rng> {
    pub fn new_std() -> Self {
        Self::new("\n".into(), ',')
    }

    pub fn new(end: Cow<'static, str>, sep: char) -> Self {
        Self {
            header: CsvHeaderWriter::new(),
            line: CsvLineWriter::new(),
            sep: CsvSepInfo { end, sep },
        }
    }

    pub fn add_column_str(&mut self, str: &'static str, ty: S3TypeWriter<W, Rng>) {
        self.header.add_name_str(str);
        self.line.add_column(ty);
    }

    pub fn add_column_string(&mut self, str: String, ty: S3TypeWriter<W, Rng>) {
        self.header.add_name_string(str);
        self.line.add_column(ty);
    }

    pub fn write_all<R>(
        &mut self,
        s3full: &mut S3Full<'_, R, W, Rng>,
    ) -> Result<(), std::io::Error>
    where
        R: std::io::Read,
    {
        self.header.write_header(s3full.writer_mut(), &self.sep)?;

        loop {
            self.line.write_line(s3full, &self.sep, false)?;

            // we need writer atleast one line to make non-empty CSV, so break only after first iter
            if s3full.is_eof_stream() {
                break
            }
        }
        Ok(())
    }
}

pub struct CsvReader<R> {
    header: CsvHeaderReader,
    line: CsvLineReader<R>,
    sep: CsvSepInfo,
}
impl<R: std::io::Read> CsvReader<R> {
    pub fn new_std() -> Self {
        Self::new("\n".into(), ',')
    }

    pub fn new(end: Cow<'static, str>, sep: char) -> Self {
        Self {
            header: CsvHeaderReader { len: 0 },
            line: CsvLineReader::new(),
            sep: CsvSepInfo { end, sep },
        }
    }

    pub fn add_column(&mut self, ty: S3TypeReader<R>) {
        self.line.add_column(ty);
        self.header.len += 1;
    }

    pub fn read_all<W>(
        &mut self,
        s3full: &mut S3FullReader<'_, R, W>,
    ) -> Result<(), std::io::Error>
    where
        W: std::io::Write,
    {
        self.header.read_header(s3full.reader_mut(), &self.sep)?;

        loop {
            self.line.read_line(s3full, &self.sep, false)?;

            // we need writer atleast one line to make non-empty CSV, so break only after first iter
            if s3full.is_eof_stream() {
                break
            }
        }
        Ok(())
    }
}
