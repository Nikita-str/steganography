use std::borrow::Cow;
use std::collections::HashMap;

use super::{IsValidChar, TxtVariationReader, TxtVariationWriter};

#[derive(Clone)]
enum TxtEnum {
    Small(Vec<Cow<'static, str>>),
    Big(HashMap<u32, Cow<'static, str>>),
}
impl TxtEnum {
    fn is_small(&self) -> bool {
        matches!(self, Self::Small(_))
    }

    fn take_small(self) -> Vec<Cow<'static, str>> {
        match self {
            TxtEnum::Small(small) => small,
            TxtEnum::Big(_) => panic!("Self is not `::Small`"),
        }
    }

    fn take_big(self) -> HashMap<u32, Cow<'static, str>> {
        match self {
            TxtEnum::Big(big) => big,
            TxtEnum::Small(_) => panic!("Self is not `::Big`"),
        }
    }

    fn transmute_small_into_big(&mut self) {
        if !self.is_small() {
            return
        }

        let mut small = TxtEnum::Small(Vec::new());
        std::mem::swap(self, &mut small);

        let mut i = 0;
        let big = small
            .take_small()
            .into_iter()
            .map(|x| {
                i += 1;
                (i - 1, x)
            })
            .collect();

        *self = TxtEnum::Big(big);
    }

    fn find_str(&self, val: u32) -> Option<&str> {
        let x = match self {
            TxtEnum::Small(small) => small.get(val as usize),
            TxtEnum::Big(big) => big.get(&val),
        };
        x.map(|x| x.as_ref())
    }
}

#[derive(Clone)]
pub struct TxtVariation {
    inner: TxtEnum,
    s3: u32,
}

impl TxtVariation {
    pub fn new(capacity: usize) -> Self {
        Self {
            s3: 0,
            inner: if capacity <= 8 {
                TxtEnum::Small(Vec::with_capacity(8))
            } else {
                TxtEnum::Big(HashMap::with_capacity(capacity))
            },
        }
    }

    pub(super) fn s3(&self) -> u32 {
        self.s3
    }

    pub(super) fn find_str(&self, val: u32) -> Option<&str> {
        self.inner.find_str(val)
    }

    pub(super) fn into_word_map(mut self) -> HashMap<u32, Cow<'static, str>> {
        self.inner.transmute_small_into_big();
        self.inner.take_big()
    }

    pub fn variation_amount(&self) -> u32 {
        match &self.inner {
            TxtEnum::Small(small) => small.len() as u32,
            TxtEnum::Big(big) => big.len() as u32,
        }
    }

    /// # Panics
    /// * if `self.variation_amount() < s3`
    pub fn set_s3(&mut self, s3: u32) {
        assert!(s3 <= self.variation_amount());
        self.s3 = s3;
    }

    pub fn add_string_iter(&mut self, iter: impl IntoIterator<Item = String>) {
        iter.into_iter().for_each(|s| self.add_string(s));
    }

    pub fn add_string(&mut self, s: String) {
        self.add_cow(Cow::Owned(s));
    }

    pub fn add_str_iter(&mut self, iter: impl IntoIterator<Item = &'static str>) {
        iter.into_iter().for_each(|s| self.add_str(s));
    }

    pub fn add_str(&mut self, s: &'static str) {
        self.add_cow(Cow::Borrowed(s));
    }

    pub fn add_cow(&mut self, cow: Cow<'static, str>) {
        if let TxtEnum::Small(small) = &self.inner {
            if small.len() >= 8 {
                self.inner.transmute_small_into_big();
            }
        }

        match &mut self.inner {
            TxtEnum::Small(small) => {
                small.push(cow);
            }
            TxtEnum::Big(big) => {
                let val = big.len() as u32;
                big.insert(val, cow);
            }
        }
    }

    fn seal_prepare(&mut self) {
        if self.s3 == 0 || self.s3 == 1 {
            self.set_s3(self.variation_amount());
        }

        assert!(self.variation_amount() > 1);
    }

    /// # Panics
    /// * if `self.variation_amount() <= 1`
    pub fn seal_w(mut self) -> TxtVariationWriter {
        self.seal_prepare();
        TxtVariationWriter::new(self)
    }

    /// # Panics
    /// * if `self.variation_amount() <= 1`
    pub fn seal_r(
        mut self,
        valid_char: IsValidChar,
        default: Option<u32>,
    ) -> TxtVariationReader {
        self.seal_prepare();
        TxtVariationReader::new(self, valid_char, default)
    }
}

pub(super) fn s3_bits(s3: u64) -> u8 {
    let is_pow_2 = (s3 & (s3 - 1)) == 0;
    s3.ilog2() as u8 + (!is_pow_2) as u8
}
