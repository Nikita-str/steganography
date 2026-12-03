use std::collections::HashMap;
use std::io::Read;

use crate::text::id::{IdReader, IdWriter};
use crate::text::num::{S3NumsReader, S3NumsWriter, S3RevNumsWriter};
use crate::text::price::{
    FracVariation, PricePostfixInfo, S3FloatPriceReader, S3FloatPriceWriter,
    S3IntPriceReader, S3IntPriceWriter,
};
use crate::text::s3::{RngMinimal, S3Reader, S3WriterInfo, S3WriterRand};
use crate::text::str_reader::StrReadWraper;
use crate::text::str_writer::WriteExt;
use crate::text::time::{S3TimeRW, TimeFormat};

use crate::text::s3::S3WriterRandWrap as WrapR;
use crate::text::txt_enum::{
    IsValidChar, TxtVariation, TxtVariationReader, TxtVariationWriter,
};

/// The text a reader parses; `dyn Read`, so readers do not depend on the source type.
pub type S3Text<'a> = StrReadWraper<dyn Read + 'a>;

pub type S3DynReader = Box<dyn for<'a> S3Reader<S3Text<'a>, Error = std::io::Error>>;
pub type S3DynWriter<W> = Box<dyn S3WriterRand<W, Error = std::io::Error>>;

pub enum S3TypeWriter<W> {
    Time(WrapR<S3TimeRW>),
    IntPrice(S3IntPriceWriter),
    FloatPrice(S3FloatPriceWriter),
    Id(IdWriter),
    IntNumRev(WrapR<S3RevNumsWriter>),
    IntNum(WrapR<S3NumsWriter>),
    TxtVariation(TxtVariationWriter),
    Dyn(S3DynWriter<W>),
}

macro_rules! sub_call_impl_w {
    ($self:ident [$($var:ident),+] => $x:ident $call_expr:expr ) => {
        match $self {
            $(
                S3TypeWriter::$var($x) => $call_expr
            ),+
        }
    };

    ($self:ident $fn_name:ident ($($arg_name:ident),*) ) => {
        sub_call_impl_w!($self [Time, IntPrice, FloatPrice, Id, IntNumRev, IntNum, TxtVariation, Dyn] => x x.$fn_name($($arg_name),*) )
    };

    ($self:ident $fn_name:ident) => {
        sub_call_impl_w!($self [Time, IntPrice, FloatPrice, Id, IntNumRev, IntNum, TxtVariation, Dyn] $fn_name)
    };
}

impl<W> S3WriterInfo for S3TypeWriter<W> {
    fn bits_once(&self) -> u8 {
        sub_call_impl_w!(self bits_once())
    }

    fn s3_once(&self) -> u64 {
        sub_call_impl_w!(self s3_once())
    }
}

impl<W: WriteExt> S3WriterRand<W> for S3TypeWriter<W> {
    type Error = std::io::Error;

    fn write(
        &mut self,
        x: u64,
        w: &mut W,
        rng: &mut dyn RngMinimal,
    ) -> Result<(), Self::Error> {
        sub_call_impl_w!(self write(x, w, rng))
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub enum S3TypeReader {
    Time(S3TimeRW),
    IntPrice(S3IntPriceReader),
    FloatPrice(S3FloatPriceReader),
    Id(IdReader),
    IntNum(S3NumsReader),
    TxtVariation(TxtVariationReader),
    Dyn(S3DynReader),
}

macro_rules! sub_call_impl_r {
    ($self:ident [$($var:ident),+] => $x:ident $call_expr:expr ) => {
        match $self {
            $(
                S3TypeReader::$var($x) => $call_expr
            ),+
        }
    };

    ($self:ident $fn_name:ident ($($arg_name:ident),*) ) => {
        sub_call_impl_r!($self [Time, IntPrice, FloatPrice, Id, IntNum, TxtVariation, Dyn] => x x.$fn_name($($arg_name),*) )
    };

    ($self:ident $fn_name:ident) => {
        sub_call_impl_r!($self [Time, IntPrice, FloatPrice, Id, IntNum, TxtVariation, Dyn] $fn_name)
    };
}

impl S3WriterInfo for S3TypeReader {
    fn bits_once(&self) -> u8 {
        sub_call_impl_r!(self bits_once())
    }

    fn s3_once(&self) -> u64 {
        sub_call_impl_r!(self s3_once())
    }
}

impl<'a> S3Reader<S3Text<'a>> for S3TypeReader {
    type Error = std::io::Error;

    fn read(&mut self, r: &mut S3Text<'a>) -> Result<u64, Self::Error> {
        sub_call_impl_r!(self read(r))
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub trait S3CtorRW<W> {
    fn ctor_reader(&self, ctor_args: &[u8]) -> S3DynReader;
    fn ctor_writer(&self, ctor_args: &[u8]) -> S3DynWriter<W>;
}

/// User field types and word enums by id.
pub struct S3CtorsRW<W> {
    map: HashMap<u32, Box<dyn S3CtorRW<W>>>,
    variations: HashMap<u16, (TxtVariation, IsValidChar)>,
}
impl<W> S3CtorsRW<W> {
    pub fn new() -> Self {
        Self {
            map: HashMap::with_capacity(16),
            variations: HashMap::with_capacity(16),
        }
    }

    pub fn is_unused_var_id(&self, var_id: u16) -> bool {
        !self.variations.contains_key(&var_id)
    }

    pub fn is_unused_id(&self, id: u32) -> bool {
        !self.map.contains_key(&id)
    }

    /// # Panics
    /// * if `!self.is_unused_var_id(var_id)`
    pub fn add_txt_var(
        &mut self,
        var_id: u16,
        txt_var: TxtVariation,
        is_valid_char: IsValidChar,
    ) {
        if self.variations.insert(var_id, (txt_var, is_valid_char)).is_some() {
            panic!("S3CtorsRW: var_id ({var_id}) is already used!")
        }
    }

    /// # Panics
    /// * if `!self.is_unused_id(id)`
    pub fn add_ctor(&mut self, id: u32, ctor: Box<dyn S3CtorRW<W>>) {
        if self.map.insert(id, ctor).is_some() {
            panic!("S3CtorsRW: id ({id}) is already used!")
        }
    }

    /// # Panics
    /// * if `self.is_unused_id(id)`
    pub fn ctor_reader(&self, id: u32, ctor_args: &[u8]) -> S3DynReader {
        match self.map.get(&id) {
            Some(ctor) => ctor.ctor_reader(ctor_args),
            None => panic!("S3CtorsRW(ctor_reader): unknown id ({id})!"),
        }
    }

    /// # Panics
    /// * if `self.is_unused_var_id(id)`
    pub fn ctor_var_reader(&self, var_id: u16, default: Option<u32>) -> S3TypeReader {
        match self.variations.get(&var_id) {
            Some((var, valid_char)) => S3TypeReader::TxtVariation(
                var.clone().seal_r(valid_char.clone(), default),
            ),
            None => {
                panic!("S3CtorsRW(ctor_var_reader): unknown id ({var_id})!")
            }
        }
    }

    /// # Panics
    /// * if `self.is_unused_id(id)`
    pub fn ctor_writer(&self, id: u32, ctor_args: &[u8]) -> S3DynWriter<W> {
        match self.map.get(&id) {
            Some(ctor) => ctor.ctor_writer(ctor_args),
            None => panic!("S3CtorsRW(ctor_writer): unknown id ({id})!"),
        }
    }

    /// # Panics
    /// * if `self.is_unused_var_id(id)`
    pub fn ctor_var_writer(&self, var_id: u16) -> S3TypeWriter<W> {
        match self.variations.get(&var_id) {
            Some((var, _)) => S3TypeWriter::TxtVariation(var.clone().seal_w()),
            None => {
                panic!("S3CtorsRW(ctor_var_writer): unknown id ({var_id})!")
            }
        }
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub enum S3Type {
    Time(TimeFormat),
    IntPrice {
        int_len: u8,
        prefix_range: u8,
        postfix: PricePostfixInfo,
    },
    FloatPrice {
        int_len: u8,
        prefix_range: u8,
        postfix: PricePostfixInfo,
        frac: FracVariation,
    },
    Id {
        prefix_start_from: u32,
        hide_len: u8,
        postfix_len: u8,
    },
    IntNumRev {
        num_len: u8,
        zeroed: bool,
    },
    IntNum {
        num_len: u8,
        zeroed: bool,
    },
    DynTxtVariation {
        var_id: u16,
        default: Option<u32>,
    },
    Dyn {
        dyn_id: u32,
        args: Vec<u8>,
    },
}

impl S3Type {
    pub fn new_time(fmt: TimeFormat) -> Self {
        Self::Time(fmt)
    }

    pub fn new_price_int(
        int_len: u8,
        prefix_range: u8,
        postfix: PricePostfixInfo,
    ) -> Self {
        Self::IntPrice { int_len, prefix_range, postfix }
    }

    pub fn new_price_float(
        int_len: u8,
        prefix_range: u8,
        postfix: PricePostfixInfo,
        frac: FracVariation,
    ) -> Self {
        Self::FloatPrice { int_len, prefix_range, postfix, frac }
    }

    pub fn new_id(prefix_start_from: u32, hide_len: u8, postfix_len: u8) -> Self {
        Self::Id { prefix_start_from, hide_len, postfix_len }
    }

    pub fn new_int_num(num_len: u8, zeroed: bool) -> Self {
        Self::IntNum { num_len, zeroed }
    }

    pub fn new_int_num_rev(num_len: u8, zeroed: bool) -> Self {
        Self::IntNumRev { num_len, zeroed }
    }

    pub fn new_dyn_txt_variation(var_id: u16, default: Option<u32>) -> Self {
        Self::DynTxtVariation { var_id, default }
    }

    pub fn new_dyn(dyn_id: u32, args: Vec<u8>) -> Self {
        Self::Dyn { dyn_id, args }
    }

    pub fn is_dyn(&self) -> bool {
        matches!(self, Self::Dyn { .. })
    }

    pub fn to_dyn_writer<W>(&self, ctors: &S3CtorsRW<W>) -> S3TypeWriter<W> {
        match self {
            Self::Dyn { dyn_id, args } => {
                S3TypeWriter::Dyn(ctors.ctor_writer(*dyn_id, args.as_slice()))
            }
            Self::DynTxtVariation { var_id, .. } => ctors.ctor_var_writer(*var_id),
            _ => self.to_writer(),
        }
    }

    pub fn to_dyn_reader<W>(&self, ctors: &S3CtorsRW<W>) -> S3TypeReader {
        match self {
            Self::Dyn { dyn_id, args } => {
                S3TypeReader::Dyn(ctors.ctor_reader(*dyn_id, args.as_slice()))
            }
            Self::DynTxtVariation { var_id, default } => {
                ctors.ctor_var_reader(*var_id, *default)
            }
            _ => self.to_reader(),
        }
    }

    /// # Panics
    /// * if `self.is_dyn()`
    pub fn to_writer<W>(&self) -> S3TypeWriter<W> {
        match *self {
            S3Type::Time(fmt) => S3TypeWriter::Time(WrapR(S3TimeRW::new(fmt))),

            S3Type::IntPrice { int_len, prefix_range, postfix } => {
                S3TypeWriter::IntPrice(S3IntPriceWriter::new(
                    int_len,
                    prefix_range,
                    postfix,
                ))
            }

            S3Type::FloatPrice { int_len, prefix_range, postfix, frac } => {
                S3TypeWriter::FloatPrice(S3FloatPriceWriter::new(
                    S3IntPriceWriter::new(int_len, prefix_range, postfix),
                    frac,
                ))
            }

            S3Type::Id { prefix_start_from, hide_len, postfix_len } => S3TypeWriter::Id(
                IdWriter::new(prefix_start_from as u64, hide_len, postfix_len),
            ),

            S3Type::IntNumRev { num_len, zeroed } => {
                S3TypeWriter::IntNumRev(WrapR(S3RevNumsWriter::new(num_len, zeroed)))
            }
            S3Type::IntNum { num_len, zeroed } => {
                S3TypeWriter::IntNum(WrapR(S3NumsWriter::new(num_len, zeroed)))
            }
            _ => panic!("S3Type(to_writer): self is dyn"),
        }
    }

    /// # Panics
    /// * if `self.is_dyn()`
    pub fn to_reader(&self) -> S3TypeReader {
        match *self {
            S3Type::Time(fmt) => S3TypeReader::Time(S3TimeRW::new(fmt)),
            S3Type::IntPrice { int_len, postfix, .. } => {
                S3TypeReader::IntPrice(S3IntPriceReader::new(int_len, postfix))
            }

            S3Type::FloatPrice { int_len, postfix, frac, .. } => {
                S3TypeReader::FloatPrice(S3FloatPriceReader::new(
                    S3IntPriceReader::new(int_len, postfix),
                    frac,
                ))
            }
            S3Type::Id { hide_len, postfix_len, .. } => {
                S3TypeReader::Id(IdReader::new(hide_len, postfix_len))
            }
            S3Type::IntNumRev { num_len, zeroed } => {
                S3TypeReader::IntNum(S3NumsReader::new(num_len, true, zeroed))
            }
            S3Type::IntNum { num_len, zeroed } => {
                S3TypeReader::IntNum(S3NumsReader::new(num_len, false, zeroed))
            }
            _ => panic!("S3Type(to_reader): self is dyn"),
        }
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct S3Signature {
    s3_types: Vec<S3Type>,
}
impl S3Signature {
    pub fn new() -> Self {
        Self::with_capacity(10)
    }
    pub fn with_capacity(capacity: usize) -> Self {
        Self { s3_types: Vec::with_capacity(capacity) }
    }

    pub fn add_s3_type(&mut self, s3_type: S3Type) {
        self.s3_types.push(s3_type);
    }

    pub fn len(&self) -> usize {
        self.s3_types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.s3_types.is_empty()
    }

    pub fn iter_readers<'a, W>(
        &'a self,
        ctors: &'a S3CtorsRW<W>,
    ) -> impl Iterator<Item = S3TypeReader> + 'a {
        self.s3_types.iter().map(|x| x.to_dyn_reader(ctors))
    }

    pub fn iter_writers<'a, W>(
        &'a self,
        ctors: &'a S3CtorsRW<W>,
    ) -> impl Iterator<Item = S3TypeWriter<W>> + 'a {
        self.s3_types.iter().map(|x| x.to_dyn_writer(ctors))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::txt_enum::IsValidCharEng;

    #[test]
    fn test_is_unused_var_id() {
        let mut ctors = S3CtorsRW::<()>::new();
        assert!(ctors.is_unused_var_id(3));
        assert!(ctors.is_unused_id(3));

        let mut var = TxtVariation::new(2);
        var.add_str_iter(["A", "B"]);
        ctors.add_txt_var(3, var, IsValidChar::Eng(IsValidCharEng::new_any()));
        assert!(!ctors.is_unused_var_id(3));
        assert!(ctors.is_unused_var_id(4));
    }
}
