//! Common method interface.
//!
//! - `traits`: `Hider` / `Revealer`, `Cursor`, `MethodParams`;
//! - `header`: `Header` trait, `HeaderData`, `PlainHeader` (temporary, phase 1);
//! - `session`: `HideSession` / `RevealSession` (header segment + data segment over carriers).

mod header;
mod session;
mod traits;

#[cfg(test)]
mod tests;

pub use header::{Header, HeaderData, PlainHeader};
pub(crate) use session::reveal_header;
pub use session::{HideSession, RevealSession};
pub use traits::{
    Cursor, HideReport, Hider, METHOD_PARAMS_LEN, MethodParams, ParamBytes, Revealer,
};
