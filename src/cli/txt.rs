use super::error::{CliError, CliResult};
use super::msg::{self, Msg, SaveArg};
use clap::{Parser, Subcommand};
use steganography::MsgType;
use steganography::payload::StreamFiller;
use steganography::text::{RepeatChar, RepeatConstTypo};

#[derive(Parser, Debug)]
pub struct TxtArgs {
    #[arg(long = "init")]
    /// Initial text. Can be text, or txt file (add prefix `file:` then).
    init: Msg,

    #[command(subcommand)]
    pub cmd: TxtCmd,
}

#[derive(Debug, Subcommand)]
pub enum TxtCmd {
    #[command(name = "txt-repeat-hide", aliases = &["txt-rh", "txt-r+"])]
    RepeatHide {
        #[arg(long = "msg")]
        /// Message that will be hidden.
        msg: Msg,

        #[arg(long = "mod")]
        /// Where save hidden message.
        modified: Option<String>,

        #[arg(long = "freq")]
        /// Frequency of a repeat typo.
        bit_freq: u16,

        #[arg(long = "typo-a", default_value_t = ' ')]
        /// Typo for cases when we cannot just repeat.
        typo_a: char,

        #[arg(long = "typo-b", default_value_t = '.')]
        /// Second typo for cases when we cannot just repeat.
        typo_b: char,
    },

    #[command(name = "txt-repeat-reveal", aliases = &["txt-rr", "txt-r="])]
    RepeatReveal {
        #[arg(long = "mod")]
        /// Modified text.
        modified: Msg,

        #[arg(long = "freq")]
        /// Frequency of a repeat typo.
        bit_freq: u16,

        #[command(flatten)]
        save: SaveArg,
    },
}

impl TxtArgs {
    /// RepeatChar without a header: the payload ends with the end marker.
    pub fn repeat_hide(self) -> CliResult<()> {
        let TxtCmd::RepeatHide { msg, modified, bit_freq, typo_a, typo_b } = self.cmd
        else {
            return Err(CliError::WrongCmd("txt repeat hide"))
        };
        let (ty, msg) = (msg.ty(), msg.into_bytes()?);
        let cover = self.init.into_string()?;
        let method = RepeatChar::new(bit_freq, RepeatConstTypo::new(typo_a, typo_b))?;
        let mut stego = Vec::with_capacity(cover.len() + msg.len() * 8);
        let mut rng = StreamFiller::default();
        method.hide_all(&cover, &msg, &mut stego, &mut rng)?;
        msg::output(Some(ty), stego, modified)
    }

    pub fn repeat_reveal(self) -> CliResult<()> {
        let TxtCmd::RepeatReveal { modified, bit_freq, save } = self.cmd else {
            return Err(CliError::WrongCmd("txt repeat reveal"))
        };
        let (cover, stego) = (self.init.into_string()?, modified.into_string()?);
        let mut msg = vec![];
        RepeatChar::<RepeatConstTypo>::new(bit_freq, RepeatConstTypo::default())?
            .reveal_all(&cover, &stego, &mut msg)?;
        msg::output(Some(MsgType::File), msg, save.save)
    }
}
