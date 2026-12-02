use image::RgbImage;

use crate::payload::{PayloadDst, PayloadSrc};
use crate::png::prelude::*;
use crate::prelude::*;
use crate::stego::{
    HideSession, Hider, MethodParams, PlainHeader, RevealSession, Revealer,
};
use crate::writer::HiderWriter;

pub fn hider_loop<H, F>(
    writer: &mut H,
    initial_img: &[String],
    modified_img: &ImgPaths,
    mut img_f: F,
) -> Result<()>
where
    H: HiderWriter,
    F: FnMut(&mut H, &mut RgbImage) -> Result<()>,
{
    for (index, path) in initial_img.iter().enumerate() {
        let mut img = Img::open_img(path)?;
        img_f(writer, &mut img.img)?;
        img.save_img(modified_img, index)?;
        if writer.is_done() {
            break
        }
    }

    if !writer.is_done() {
        return Err(Error::NotEnoughSizeOfInit(writer.bytes_left()))
    }
    Ok(())
}

/// Hides `len` bytes of `src` into the images (plain header in the first one); saves each
/// used image.
pub fn hide_imgs<H>(
    header_method: H,
    method: H,
    src: &mut PayloadSrc,
    len: u64,
    ty: MsgType,
    initial_img: &[String],
    modified_img: &ImgPaths,
) -> Result<()>
where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
{
    let mut session = HideSession::new(&PlainHeader, header_method, method, ty, len)?;
    for (index, path) in initial_img.iter().enumerate() {
        let mut img = Img::open_img(path)?;
        let flow = session.next(src, &(), &mut img.img)?;
        img.save_img(modified_img, index)?;
        if flow.is_break() {
            break
        }
    }
    session.finish(src)
}

/// `header_method` is chosen by the first image (e.g. LessSign gray detection).
pub fn reveal_imgs<R>(
    mut header_method: impl FnMut(&RgbImage) -> R,
    modified_img: &[String],
    mut dst: PayloadDst,
) -> Result<MsgType>
where
    R: Revealer<Cover = (), Stego = RgbImage> + MethodParams,
{
    let mut session = None;
    for path in modified_img {
        let img = Img::open_img(path)?;
        let session = session.get_or_insert_with(|| {
            RevealSession::new(PlainHeader, header_method(&img.img))
        });
        if session.next(&mut dst, &(), &img.img)?.is_break() {
            break
        }
    }
    let Some(session) = session else {
        return Err(Error::UnreadedHeader)
    };
    session.finish(dst)
}
