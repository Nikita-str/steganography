use super::CsvSepInfo;
use crate::text::str_reader::PeakableReadExt;
use crate::text::str_writer::WriteExt;
use std::borrow::Cow;

pub struct CsvHeaderWriter {
    names: Vec<Cow<'static, str>>,
}

impl CsvHeaderWriter {
    pub fn new() -> Self {
        Self { names: Vec::with_capacity(8) }
    }

    pub fn add_name_str(&mut self, str: &'static str) {
        self.names.push(Cow::Borrowed(str));
    }

    pub fn add_name_string(&mut self, str: String) {
        self.names.push(Cow::Owned(str));
    }

    pub fn write_header<W: WriteExt + ?Sized>(
        &self,
        w: &mut W,
        sep: &CsvSepInfo,
    ) -> Result<(), std::io::Error> {
        let mut is_first = true;
        for name in &self.names {
            if !is_first {
                w.write_char(sep.sep)?;
            }
            is_first = false;
            w.write_str(name)?;
        }

        if !sep.end.is_empty() {
            w.write_str(sep.end.as_ref())?;
        }
        Ok(())
    }
}

pub struct CsvHeaderReader {
    len: usize,
}
impl CsvHeaderReader {
    pub fn new() -> Self {
        Self { len: 0 }
    }

    pub fn add_column(&mut self) {
        self.len += 1;
    }

    pub fn read_header<R: PeakableReadExt + ?Sized>(
        &self,
        r: &mut R,
        sep: &CsvSepInfo,
    ) -> Result<(), std::io::Error> {
        let invalid =
            |msg| Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, msg));
        if self.len == 0 {
            return invalid("CsvHeaderReader: no columns")
        }
        let end = sep.end.as_bytes();
        if end.is_empty() {
            return invalid("CsvHeaderReader: empty line end is not supported")
        }

        for _ in 0..(self.len - 1) {
            while r.read_char()? != sep.sep {}
        }

        let mut ind_sep = 0;
        loop {
            let byte = r.read_byte()?;
            if byte == end[ind_sep] {
                ind_sep += 1;
                if ind_sep == end.len() {
                    break
                }
            } else if ind_sep != 0 {
                if end.iter().find(|&&x| x == byte).is_some() {
                    // 01012 but we have 0101[0] -> 010
                    return Err(std::io::Error::other(
                        "CsvHeaderReader: separator with duplicated chars is not supported rn",
                    ))
                } else {
                    ind_sep = 0;
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::str_reader::ReadWraper;

    #[test]
    fn test_csv_header_invalid() {
        let sep = |end: &'static str| CsvSepInfo { end: end.into(), sep: ',' };

        let mut r = ReadWraper::new_std("a,b\n".as_bytes());
        let err = CsvHeaderReader { len: 0 }
            .read_header(&mut r, &sep("\n"))
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);

        let mut r = ReadWraper::new_std("a,b\n".as_bytes());
        let err = CsvHeaderReader { len: 2 }.read_header(&mut r, &sep("")).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);

        let mut r = ReadWraper::new_std("a,b\nx".as_bytes());
        CsvHeaderReader { len: 2 }.read_header(&mut r, &sep("\n")).unwrap();
        assert_eq!(r.read_char().unwrap(), 'x');
    }
}
