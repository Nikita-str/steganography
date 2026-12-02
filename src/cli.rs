use std::borrow::Cow;

use clap::{Parser, Subcommand};

use image::RgbImage;
use steganography::payload::{PayloadDst, PayloadSrc, RngFiller};
use steganography::png::algo::{self, AvgSum, Delta, LessSign};
use steganography::png::prelude::*;
use steganography::prelude::*;
use steganography::stego::{Hider, MethodParams};
use steganography::text::RepeatConstTypo;

// TODO: text in code comment
// TODO: .webp
// TODO: alpha channel : ignore?

// TODO: chacha8rng for noise

#[derive(Parser, Debug)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: CliCmd,
}

#[derive(Parser, Debug)]
pub enum CliCmd {
    #[command(name = "txt")]
    TxtCmd(TxtArgs),

    #[command(name = "pic")]
    PicCmd(PicArgs),
}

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
        bit_freq: usize,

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
        bit_freq: usize,

        #[command(flatten)]
        save: SaveArg,
    },
}

#[derive(Parser, Debug)]
pub struct PicArgs {
    #[command(flatten)]
    pub info: Info,

    #[command(subcommand)]
    pub cmd: PicCmd,
    // TODO: reordering of pixels
}

#[derive(Debug, Subcommand)]
pub enum PicCmd {
    #[command(name = "png-delta-hide", aliases = &["png-dh", "png-d+"])]
    /// Hide a message into `.png`s by using delta of initial & modified(will be created) pictures
    DeltaHide {
        #[arg(long)]
        /// Message that is transmitted (if it is a file, add preffix: `file:`).
        /// It's better if the message encrypted before steganography.
        msg: Msg,

        #[command(flatten)]
        arg: DeltaArg,
    },

    #[command(name = "png-delta-reveal", aliases = &["png-dr", "png-d="])]
    /// Reveal a message from `.png`s by using delta of initial & modified pictures
    DeltaReveal {
        #[command(flatten)]
        save: SaveArg,
    },

    #[command(name = "png-avg-sum-hide", aliases = &["png-sumh", "png-sum+"])]
    /// Hide a message into `.png`'s by using avg sum of initial images (modified will be created)
    AvgSumHide {
        #[arg(long)]
        /// Message that is transmitted (if it is a file, add preffix: `file:`).
        /// It's better if the message encrypted before steganography.
        msg: Msg,

        #[arg(long = "chunk-bits", default_value_t = 4)]
        /// Bits per chunk.
        /// Max value is 6.
        bits_per_chunk: u8,

        #[arg(short, long, default_value_t = 8)]
        /// Size of a chunk.
        /// Max value is 64.
        chunk_size: u8,
        // TODO: strategy : rand / the same / etc
    },

    #[command(name = "png-avg-sum-reveal", aliases = &["png-sumr", "png-sum="])]
    /// Reveal a message from `.png`'s by using avg sum of modfied images
    AvgSumReveal {
        #[command(flatten)]
        save: SaveArg,
    },

    #[command(name = "png-less-hide", aliases = &["png-lh", "png-l+"])]
    /// Hide a message into `.png`'s by using less significant bits of pixel channels in initial images (modified will be created)
    LessSignificantHide {
        #[arg(long)]
        /// Message that is transmitted (if it is a file, add preffix: `file:`).
        /// It's better if the message encrypted before steganography.
        msg: Msg,

        #[arg(long = "bits", default_value_t = 4)]
        /// Hiden bits per channel / pixel(in grayscale mode).
        /// Max value is 4.
        bits: u8,

        #[arg(long)]
        /// Make image grayscaled (density is 3 times less).
        gray: bool,
    },

    #[command(name = "png-less-reveal", aliases = &["png-lr", "png-l="])]
    /// Reveal a message into `.png`'s by using less significant bits of pixel channels
    LessSignificantReveal {
        #[command(flatten)]
        save: SaveArg,

        #[arg(long, conflicts_with = "color")]
        /// Read in the grayscale mode (default: detected by the first image).
        gray: bool,

        #[arg(long)]
        /// Read in the color mode (default: detected by the first image).
        color: bool,
    },
}

#[derive(Parser, Debug)]
pub struct DeltaArg {
    #[arg(long = "bits", default_value_t = 1)]
    /// Bits per pixel channel. (Preferably 1 or 2).
    /// Not allowed to be more than 4.
    pub bits_per_pixel_chan: u8,
}

#[derive(Parser, Debug)]
pub struct SaveArg {
    #[arg(long)]
    /// If message is not a text, but is a file, then it will be saved to this path.
    /// Otherwise into default: `file.bin`
    save: Option<String>,
}
impl SaveArg {
    pub fn clone_inner(&self) -> Option<String> {
        self.save.clone()
    }
}

#[derive(Parser, Debug)]
pub struct Info {
    #[arg(long = "init", value_delimiter = ',')]
    /// Paths of initial .png
    pub initial_img: Option<Vec<String>>,

    #[arg(long = "mod", value_delimiter = ',')]
    /// Paths of modified .png
    pub modified_img: Option<Vec<String>>,
}
impl Cli {
    fn check_init_img(initial_img: Option<Vec<String>>) -> Result<Vec<String>> {
        let Some(initial_img) = initial_img else {
            return Err(Error::EmptyInit)
        };
        if initial_img.is_empty() {
            return Err(Error::EmptyInit)
        };
        Ok(initial_img)
    }

    fn check_mod_img(modified_img: Option<Vec<String>>) -> Result<Vec<String>> {
        let Some(modified_img) = modified_img else {
            return Err(Error::EmptyModified)
        };
        Ok(modified_img)
    }

    fn check_consist_len(
        initial_img: &[String],
        modified_img: &Option<Vec<String>>,
    ) -> Result<()> {
        if let Some(modified_img) = modified_img {
            if modified_img.len() != initial_img.len() {
                return Err(Error::InconsistModLen)
            }
        }
        Ok(())
    }
}

impl PicArgs {
    fn hide<H>(info: Info, msg: Msg, header: H, method: H) -> Result<()>
    where
        H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
    {
        let (msg, ty) = msg.into_pair()?;
        let initial_img = Cli::check_init_img(info.initial_img)?;
        Cli::check_consist_len(&initial_img, &info.modified_img)?;
        let modified_img = ImgPaths::new_any(info.modified_img);

        let mut r = &msg[..];
        let mut filler = RngFiller::new(rand::rng());
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        let len = msg.len() as u64;
        algo::hide_imgs(header, method, &mut src, len, ty, &initial_img, &modified_img)
    }

    fn wrong_cmd(name: &str) -> Error {
        Error::Other(format!("The command is not a {name}."))
    }

    pub fn delta_hide(self) -> Result<()> {
        let PicCmd::DeltaHide { msg, arg } = self.cmd else {
            return Err(Self::wrong_cmd("delta hide"))
        };
        let method = Delta::new(arg.bits_per_pixel_chan)?;
        Self::hide(self.info, msg, Delta::header(), method)
    }

    pub fn delta_reveal(self) -> Result<()> {
        let PicCmd::DeltaReveal { save } = self.cmd else {
            return Err(Self::wrong_cmd("delta reveal"))
        };
        let initial_img = Cli::check_init_img(self.info.initial_img)?;
        Cli::check_consist_len(&initial_img, &self.info.modified_img)?;
        let modified_img = Cli::check_mod_img(self.info.modified_img)?;

        let mut msg = vec![];
        let dst = PayloadDst::new(&mut msg);
        let ty = algo::reveal_imgs_with_covers(
            Delta::header(),
            &initial_img,
            &modified_img,
            dst,
        )?;
        ty.do_action(msg, save.save)
    }

    pub fn avg_sum_hide(self) -> Result<()> {
        let PicCmd::AvgSumHide { msg, bits_per_chunk, chunk_size } = self.cmd else {
            return Err(Self::wrong_cmd("avg sum hide"))
        };
        let method = AvgSum::new(bits_per_chunk, chunk_size)?;
        Self::hide(self.info, msg, AvgSum::header(), method)
    }

    pub fn avg_sum_reveal(self) -> Result<()> {
        let PicCmd::AvgSumReveal { save } = self.cmd else {
            return Err(Self::wrong_cmd("avg sum reveal"))
        };
        let modified_img = Cli::check_mod_img(self.info.modified_img)?;

        let mut msg = vec![];
        let dst = PayloadDst::new(&mut msg);
        let ty = algo::reveal_imgs(|_| AvgSum::header(), &modified_img, dst)?;
        ty.do_action(msg, save.save)
    }

    pub fn less_sign_hide(self) -> Result<()> {
        let PicCmd::LessSignificantHide { msg, bits, gray } = self.cmd else {
            return Err(Self::wrong_cmd("less significant hide"))
        };
        let method = LessSign::new(bits, gray)?;
        Self::hide(self.info, msg, LessSign::header(gray), method)
    }

    pub fn less_sign_reveal(self) -> Result<()> {
        let PicCmd::LessSignificantReveal { save, gray, color } = self.cmd else {
            return Err(Self::wrong_cmd("less significant reveal"))
        };
        let modified_img = Cli::check_mod_img(self.info.modified_img)?;

        let mode = |img: &_| gray || (!color && LessSign::detect_gray(img));
        let mut msg = vec![];
        let dst = PayloadDst::new(&mut msg);
        let ty =
            algo::reveal_imgs(|img| LessSign::header(mode(img)), &modified_img, dst)?;
        ty.do_action(msg, save.save)
    }
}

impl TryFrom<TxtArgs> for steganography::text::RepeatCharHider<'static, RepeatConstTypo> {
    type Error = steganography::Error;

    fn try_from(args: TxtArgs) -> Result<Self> {
        if let TxtCmd::RepeatHide { msg, bit_freq, typo_a, typo_b, modified: _ } =
            args.cmd
        {
            Ok(Self {
                initial: Cow::from(args.init.into_string()?),
                bit_freq,
                msg: Cow::Owned(msg.into_bytes()?),
                typo: RepeatConstTypo::new(typo_a, typo_b),
            })
        } else {
            Err(Error::Other(
                "Cannot convert into args: command is not a txt repeat hide.".into(),
            ))
        }
    }
}

impl TryFrom<TxtArgs> for steganography::text::RepeatCharRevealer<'static> {
    type Error = steganography::Error;

    fn try_from(args: TxtArgs) -> Result<Self> {
        if let TxtCmd::RepeatReveal { modified, bit_freq, .. } = args.cmd {
            Ok(Self {
                initial: Cow::from(args.init.into_string()?),
                modified: Cow::from(modified.into_string()?),
                bit_freq,
                with_header: false,
            })
        } else {
            Err(Error::Other(
                "Cannot convert into args: command is not a txt repeat reveal.".into(),
            ))
        }
    }
}
