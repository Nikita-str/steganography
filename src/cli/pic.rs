use super::error::{CliError, CliResult};
use super::msg::{self, Msg, SaveArg};
use clap::{Parser, Subcommand};
use image::RgbImage;
use steganography::payload::{PayloadDst, PayloadSrc, RngFiller};
use steganography::png::algo::{self, AvgSum, Delta, LessSign};
use steganography::png::prelude::*;
use steganography::stego::{Hider, MethodParams};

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
pub struct Info {
    #[arg(long = "init", value_delimiter = ',')]
    /// Paths of initial .png
    pub initial_img: Option<Vec<String>>,

    #[arg(long = "mod", value_delimiter = ',')]
    /// Paths of modified .png
    pub modified_img: Option<Vec<String>>,
}
impl Info {
    fn check_init_img(initial_img: Option<Vec<String>>) -> CliResult<Vec<String>> {
        let Some(initial_img) = initial_img else {
            return Err(CliError::EmptyInit)
        };
        if initial_img.is_empty() {
            return Err(CliError::EmptyInit)
        };
        Ok(initial_img)
    }

    fn check_mod_img(modified_img: Option<Vec<String>>) -> CliResult<Vec<String>> {
        let Some(modified_img) = modified_img else {
            return Err(CliError::EmptyModified)
        };
        Ok(modified_img)
    }

    fn check_consist_len(
        initial_img: &[String],
        modified_img: &Option<Vec<String>>,
    ) -> CliResult<()> {
        if let Some(modified_img) = modified_img {
            if modified_img.len() != initial_img.len() {
                return Err(CliError::InconsistModLen)
            }
        }
        Ok(())
    }
}

impl PicArgs {
    fn hide<H>(info: Info, msg: Msg, header: H, method: H) -> CliResult<()>
    where
        H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
    {
        let (msg, ty) = msg.into_pair()?;
        let initial_img = Info::check_init_img(info.initial_img)?;
        Info::check_consist_len(&initial_img, &info.modified_img)?;
        let modified_img = ImgPaths::new_any(info.modified_img);

        let mut r = &msg[..];
        let mut filler = RngFiller::new(rand::rng());
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        let len = msg.len() as u64;
        Ok(algo::hide_imgs(
            header,
            method,
            &mut src,
            len,
            ty,
            &initial_img,
            &modified_img,
        )?)
    }

    pub fn delta_hide(self) -> CliResult<()> {
        let PicCmd::DeltaHide { msg, arg } = self.cmd else {
            return Err(CliError::WrongCmd("delta hide"))
        };
        let method = Delta::new(arg.bits_per_pixel_chan)?;
        Self::hide(self.info, msg, Delta::header(), method)
    }

    pub fn delta_reveal(self) -> CliResult<()> {
        let PicCmd::DeltaReveal { save } = self.cmd else {
            return Err(CliError::WrongCmd("delta reveal"))
        };
        let initial_img = Info::check_init_img(self.info.initial_img)?;
        Info::check_consist_len(&initial_img, &self.info.modified_img)?;
        let modified_img = Info::check_mod_img(self.info.modified_img)?;

        let mut msg = vec![];
        let dst = PayloadDst::new(&mut msg);
        let ty = algo::reveal_imgs_with_covers(
            Delta::header(),
            &initial_img,
            &modified_img,
            dst,
        )?;
        msg::output(ty, msg, save.save)
    }

    pub fn avg_sum_hide(self) -> CliResult<()> {
        let PicCmd::AvgSumHide { msg, bits_per_chunk, chunk_size } = self.cmd else {
            return Err(CliError::WrongCmd("avg sum hide"))
        };
        let method = AvgSum::new(bits_per_chunk, chunk_size)?;
        Self::hide(self.info, msg, AvgSum::header(), method)
    }

    pub fn avg_sum_reveal(self) -> CliResult<()> {
        let PicCmd::AvgSumReveal { save } = self.cmd else {
            return Err(CliError::WrongCmd("avg sum reveal"))
        };
        let modified_img = Info::check_mod_img(self.info.modified_img)?;

        let mut msg = vec![];
        let dst = PayloadDst::new(&mut msg);
        let ty = algo::reveal_imgs(|_| AvgSum::header(), &modified_img, dst)?;
        msg::output(ty, msg, save.save)
    }

    pub fn less_sign_hide(self) -> CliResult<()> {
        let PicCmd::LessSignificantHide { msg, bits, gray } = self.cmd else {
            return Err(CliError::WrongCmd("less significant hide"))
        };
        let method = LessSign::new(bits, gray)?;
        Self::hide(self.info, msg, LessSign::header(gray), method)
    }

    pub fn less_sign_reveal(self) -> CliResult<()> {
        let PicCmd::LessSignificantReveal { save, gray, color } = self.cmd else {
            return Err(CliError::WrongCmd("less significant reveal"))
        };
        let modified_img = Info::check_mod_img(self.info.modified_img)?;

        let mode = |img: &_| gray || (!color && LessSign::detect_gray(img));
        let mut msg = vec![];
        let dst = PayloadDst::new(&mut msg);
        let ty =
            algo::reveal_imgs(|img| LessSign::header(mode(img)), &modified_img, dst)?;
        msg::output(ty, msg, save.save)
    }
}
