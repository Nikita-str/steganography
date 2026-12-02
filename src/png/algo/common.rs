use image::RgbImage;

use crate::png::prelude::*;
use crate::prelude::*;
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
