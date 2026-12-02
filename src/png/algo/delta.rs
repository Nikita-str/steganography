use crate::png::prelude::*;
use crate::png::reader::*;
use crate::png::writer::*;
use crate::prelude::*;

use super::common::hider_loop;

pub struct DeltaHider {
    pub msg: Vec<u8>,

    pub initial_img: Vec<String>,
    pub modified_img: ImgPaths,

    /// Bits per pixel channel. (Preferably 1 or 2).
    /// Not allowed to be more than 4.
    pub bits: u8,
    pub ty: MsgType,
}

impl DeltaHider {
    pub fn hide(self) -> Result<()> {
        let msg_len = self.msg.len();
        let msg_iter = self.msg.into_iter();
        let mut msg_writer =
            DeltaByteMsgWriter::new(msg_len, msg_iter, self.bits, self.ty)?;

        // TODO: it can be paralleled (by images & by chunks of pixels in an image)
        hider_loop(
            &mut msg_writer,
            &self.initial_img,
            &self.modified_img,
            |msg_writer, img| {
                let chan_iter = img.pixels_mut().flat_map(|x| &mut x.0);
                msg_writer.write(chan_iter);
                Ok(())
            },
        )
    }
}

pub struct DeltaRevealer {
    pub initial_img: Vec<String>,
    pub modified_img: Vec<String>,
    pub save_path: Option<String>,
    pub bits: u8,
}
impl DeltaRevealer {
    pub fn reveal(&self) -> Result<(Vec<u8>, MsgType)> {
        let mut msg_reader = DeltaByteMsgReader::new(self.bits);

        // TODO: it can be paralleled (by images & by chunks of pixels in an image)
        for (path_a, path_b) in self.initial_img.iter().zip(self.modified_img.iter()) {
            let img_a = Img::open_img(path_a)?;
            let img_b = Img::open_img(path_b)?;
            if img_a.width() != img_b.width() || img_a.height() != img_b.height() {
                return Err(Error::ImageInconsistentSize(
                    img_a.width(),
                    img_a.height(),
                    img_b.width(),
                    img_b.height(),
                ))
            }

            let chan_iter_a = img_a.img.pixels().flat_map(|x| &x.0).cloned();
            let chan_iter_b = img_b.img.pixels().flat_map(|x| &x.0).cloned();
            let chan_pair_iter = chan_iter_a.zip(chan_iter_b);
            msg_reader.read(chan_pair_iter)?;

            if msg_reader.is_finished() {
                break
            }
        }

        let Some(ty) = msg_reader.ty() else {
            return Err(Error::UnreadedHeader)
        };
        let Some(msg) = msg_reader.take_msg() else {
            return Err(Error::UnreadedHeader)
        };
        Ok((msg, ty))
    }
}
