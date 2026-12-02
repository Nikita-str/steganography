use std::ops::ControlFlow;

use crate::Result;
use crate::payload::{PayloadDst, PayloadSrc};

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

pub const METHOD_PARAMS_LEN: usize = 7;
pub type ParamBytes = [u8; METHOD_PARAMS_LEN];

/// Method params stored in a header (e.g. `bits`, `chunk_size`).
pub trait MethodParams: Sized {
    fn to_params(&self) -> ParamBytes;
    fn from_params(params: &ParamBytes) -> Result<Self>;

    /// Segments in one carrier need the same slot unit (e.g. LessSign: channel vs gray pixel).
    fn same_slot_unit(&self, _other: &Self) -> bool {
        true
    }
}
