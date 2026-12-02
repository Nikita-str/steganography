use image::RgbImage;

use crate::png::prelude::*;
use crate::prelude::*;
use crate::writer::HiderWriter;

macro_rules! paths_pair {
    ($x: ident) => {
        PathsPair { initial_img: &$x.initial_img, modified_img: &$x.modified_img }
    };
}
pub(super) struct PathsPair<'a> {
    pub initial_img: &'a Vec<String>,
    pub modified_img: &'a ImgPaths,
}

pub fn hider_loop<'a, H, F>(
    writer: &mut H,
    paths: PathsPair<'a>,
    mut img_f: F,
) -> Result<()>
where
    H: HiderWriter,
    F: FnMut(&mut H, &mut RgbImage) -> Result<()>,
{
    for (index, path) in paths.initial_img.iter().enumerate() {
        let mut img = Img::open_img(path)?;
        img_f(writer, &mut img.img)?;
        img.save_img(paths.modified_img, index)?;
        if writer.is_done() {
            break
        }
    }

    if !writer.is_done() {
        return Err(Error::NotEnoughSizeOfInit(writer.bytes_left()))
    }
    Ok(())
}
