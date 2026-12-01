mod reader;
mod writer;

pub mod algo;
pub mod img;

pub use img::{Img, ImgPaths};

pub mod prelude {
    pub use super::{Img, ImgPaths};
}
