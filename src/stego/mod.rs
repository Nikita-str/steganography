//! Common method interface.
//!
//! - `traits`: `Hider` / `Revealer`, `Cursor`, `MethodParams`;
//! - `session`: `HideSession` / `RevealSession` (header segment + data segment over carriers).

mod session;
mod traits;

#[cfg(test)]
mod tests;

pub(crate) use session::reveal_header;
pub use session::{HideSession, RevealSession};
pub use traits::{
    Cursor, HideReport, Hider, METHOD_PARAMS_LEN, MethodParams, ParamBytes, Revealer,
};
