use std::ops::ControlFlow;

use crate::header::{HeaderReader, HeaderWriter};
use crate::payload::{PayloadDst, PayloadSrc};
use crate::{Error, Result};

/// Position in the slot sequence of one carrier (channels, char chunks, fields, ...).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    pub slot: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HideReport {
    /// Payload bits written (filler bits are not counted).
    pub bits: u64,
}

/// Contract for `hide` / `reveal`: they start at `cur` and leave it after the last slot they
/// touched (a partially used chunk counts as used), so the next segment starts there.
pub trait Hider {
    type Cover: ?Sized;
    type Stego: ?Sized;

    /// Free payload bits from `cur`; `None` = unbounded.
    fn capacity_bits(
        &self,
        cover: &Self::Cover,
        stego: &Self::Stego,
        cur: &Cursor,
    ) -> Option<u64>;

    /// Stops at the end of `src` (the last chunk is filled up) or at the carrier end.
    fn hide(
        &self,
        cover: &Self::Cover,
        stego: &mut Self::Stego,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport>;

    /// Fills the slots from `cur` to the carrier end (after the last segment).
    fn fill_rest(
        &self,
        _cover: &Self::Cover,
        _stego: &mut Self::Stego,
        _cur: &mut Cursor,
        _src: &mut PayloadSrc,
    ) -> Result<()> {
        Ok(())
    }
}

pub trait Revealer {
    type Cover: ?Sized;
    type Stego: ?Sized;

    /// `Break`: `dst` reached its limit; `Continue`: the carrier ended.
    fn reveal(
        &self,
        cover: &Self::Cover,
        stego: &Self::Stego,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>>;
}

impl<H: Hider + ?Sized> Hider for &H {
    type Cover = H::Cover;
    type Stego = H::Stego;

    fn capacity_bits(
        &self,
        cover: &Self::Cover,
        stego: &Self::Stego,
        cur: &Cursor,
    ) -> Option<u64> {
        (**self).capacity_bits(cover, stego, cur)
    }

    fn hide(
        &self,
        cover: &Self::Cover,
        stego: &mut Self::Stego,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<HideReport> {
        (**self).hide(cover, stego, cur, src)
    }

    fn fill_rest(
        &self,
        cover: &Self::Cover,
        stego: &mut Self::Stego,
        cur: &mut Cursor,
        src: &mut PayloadSrc,
    ) -> Result<()> {
        (**self).fill_rest(cover, stego, cur, src)
    }
}

impl<R: Revealer + ?Sized> Revealer for &R {
    type Cover = R::Cover;
    type Stego = R::Stego;

    fn reveal(
        &self,
        cover: &Self::Cover,
        stego: &Self::Stego,
        cur: &mut Cursor,
        dst: &mut PayloadDst,
    ) -> Result<ControlFlow<()>> {
        (**self).reveal(cover, stego, cur, dst)
    }
}

/// Encoded method params (a few bytes usually: no allocation).
pub type ParamBytes = smallvec::SmallVec<[u8; 16]>;

/// Method params stored in a header (e.g. `bits`, `chunk_size`), variable size.
pub trait MethodParams: Sized {
    fn write_params(&self, w: &mut HeaderWriter) -> Result<()>;
    fn read_params(r: &mut HeaderReader) -> Result<Self>;

    /// The data method from the header params; `self` is the header method, so a method with
    /// params outside the header (the S3 schema) takes them from it.
    fn read_params_with(&self, r: &mut HeaderReader) -> Result<Self> {
        Self::read_params(r)
    }

    /// Segments in one carrier need the same slot unit (e.g. LessSign: channel vs gray pixel).
    fn same_slot_unit(&self, _other: &Self) -> bool {
        true
    }

    fn to_params(&self) -> Result<ParamBytes> {
        let mut w = HeaderWriter::new();
        self.write_params(&mut w)?;
        Ok(ParamBytes::from_slice(w.as_bytes()))
    }

    /// `read_params` over the whole `params`.
    fn from_params(params: &[u8]) -> Result<Self> {
        read_all(params, Self::read_params)
    }

    /// `read_params_with` over the whole `params`.
    fn with_params(&self, params: &[u8]) -> Result<Self> {
        read_all(params, |r| self.read_params_with(r))
    }
}

fn read_all<T>(
    params: &[u8],
    read: impl FnOnce(&mut HeaderReader) -> Result<T>,
) -> Result<T> {
    let mut r = HeaderReader::new(params);
    let out = read(&mut r)?;
    if r.pos() != params.len() {
        return Err(Error::InvalidHeader("trailing method params"))
    }
    Ok(out)
}
