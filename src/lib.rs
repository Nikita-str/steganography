pub mod png;
pub mod text;

mod error;
pub mod header;
pub mod kdf;
pub mod keystream;
mod msg;
pub mod payload;
pub mod stats;
pub mod stego;

pub use error::{Error, Result};
pub use msg::MsgType;

pub const MAX_BIT_PER_CHAN: u8 = 4;

pub mod prelude {
    pub use crate::MAX_BIT_PER_CHAN;

    pub use crate::{Error, MsgType, Result};
}
