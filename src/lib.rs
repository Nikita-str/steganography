pub mod png;
pub mod text;

mod error;
mod msg;
pub mod payload;
pub mod reader;
pub mod stego;
pub mod writer;

pub use error::{Error, Result};
pub use msg::{Msg, MsgType};

pub const MAX_BIT_PER_CHAN: u8 = 4;

pub mod prelude {
    pub use crate::MAX_BIT_PER_CHAN;

    pub use crate::{Error, Msg, MsgType, Result};
}
