use image::RgbImage;

use crate::header::MainHeader;
use crate::payload::{PayloadDst, PayloadSrc};
use crate::png::prelude::*;
use crate::prelude::*;
use crate::stego::{HideSession, Hider, MethodParams, RevealSession, Revealer};

/// Hides `len` bytes of `src` into the images (the header in the first one); saves each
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
    let mut session = HideSession::new(&MainHeader, header_method, method, ty, len)?;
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
    header_method: impl FnMut(&RgbImage) -> R,
    modified_img: &[String],
    dst: PayloadDst,
) -> Result<Option<MsgType>>
where
    R: Revealer<Cover = (), Stego = RgbImage> + MethodParams,
{
    let carriers = modified_img.iter().map(|path| Ok(((), Img::open_img(path)?.img)));
    reveal_carriers(header_method, carriers, dst)
}

/// Reveal by (initial, modified) image pairs (Delta).
pub fn reveal_imgs_with_covers<R>(
    header_method: R,
    initial_img: &[String],
    modified_img: &[String],
    dst: PayloadDst,
) -> Result<Option<MsgType>>
where
    R: Revealer<Cover = RgbImage, Stego = RgbImage> + MethodParams + Clone,
{
    let pairs = initial_img.iter().zip(modified_img);
    let carriers = pairs.map(|(a, b)| Ok((Img::open_img(a)?.img, Img::open_img(b)?.img)));
    reveal_carriers(|_| header_method.clone(), carriers, dst)
}

fn reveal_carriers<R>(
    mut header_method: impl FnMut(&RgbImage) -> R,
    carriers: impl Iterator<Item = Result<(R::Cover, RgbImage)>>,
    mut dst: PayloadDst,
) -> Result<Option<MsgType>>
where
    R: Revealer<Stego = RgbImage> + MethodParams,
    R::Cover: Sized,
{
    let mut session = None;
    for carrier in carriers {
        let (cover, img) = carrier?;
        let session = session
            .get_or_insert_with(|| RevealSession::new(MainHeader, header_method(&img)));
        if session.next(&mut dst, &cover, &img)?.is_break() {
            break
        }
    }
    let Some(session) = session else {
        return Err(Error::UnreadedHeader)
    };
    session.finish(dst)
}
