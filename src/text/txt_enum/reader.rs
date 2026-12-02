use std::borrow::Cow;
use std::collections::HashMap;

use super::variation::s3_bits;
use super::{IsValidChar, IsValidCharSeq, TxtVariation};
use crate::text::s3::{S3Reader, S3WriterInfo};
use crate::text::str_reader::StrReadWraper;

struct InnerReader {
    map: HashMap<Cow<'static, str>, u32>,
    valid_chars: IsValidChar, //MAYBE: use prefix tree
}

pub struct TxtVariationReader {
    inner: Box<InnerReader>,
    s3: u32,
    unkn_value: Option<u32>,
}
impl TxtVariationReader {
    pub fn new(
        mut var: TxtVariation,
        valid_char: IsValidChar,
        default: Option<u32>,
    ) -> Self {
        var.inner.transmute_small_into_big();
        let map = var.inner.take_big().into_iter().map(|(k, v)| (v, k)).collect();

        if let Some(x) = default {
            assert!(x < var.s3, "must be: {x} < {}", var.s3);
        }

        Self {
            inner: Box::new(InnerReader { map, valid_chars: valid_char }),
            s3: var.s3,
            unkn_value: default,
        }
    }
}

impl S3WriterInfo for TxtVariationReader {
    fn bits_once(&self) -> u8 {
        s3_bits(self.s3_once())
    }

    fn s3_once(&self) -> u64 {
        self.s3 as u64
    }
}

impl<R: std::io::Read> S3Reader<StrReadWraper<R>> for TxtVariationReader {
    type Error = std::io::Error;

    fn read(&mut self, r: &mut StrReadWraper<R>) -> Result<u64, Self::Error> {
        let valid_chars = &mut self.inner.valid_chars;
        valid_chars.reset();
        let mut s = &*r.read_while(|c| valid_chars.is_valid(c), true)?;
        self.read(&mut s)
    }
}

impl S3Reader<&str> for TxtVariationReader {
    type Error = std::io::Error;

    fn read(&mut self, s: &mut &str) -> Result<u64, Self::Error> {
        match self.inner.map.get(*s) {
            // writer can use any of `x + k * s3` variations
            Some(&x) => Ok((x % self.s3) as u64),
            None => match self.unkn_value {
                Some(x) => Ok(x as u64),
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("TxtVariationReader: {s:?} unknown variation"),
                )),
            },
        }
    }
}
