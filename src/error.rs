use crate::MAX_BIT_PER_CHAN;
use crate::text::MIN_BIT_FREQ;
use image::ImageError;
use std::string::FromUtf8Error;
use thiserror::Error;

#[derive(Error, Debug)]
#[must_use]
pub enum Error {
    #[error(
        "Empty initial paths, use `--init` cli arg: `--init png_path_0 ... png_path_n`"
    )]
    EmptyInit,
    #[error("Empty modified paths on reveal stage; use `--mod`")]
    EmptyModified,
    #[error(
        "Inconsistent lenght of modified paths, `--modt` arg should have same amount of paths as `--init`"
    )]
    InconsistModLen,
    #[error("The delta {0} is too big, should be no more than {MAX_BIT_PER_CHAN}")]
    TooBigDelta(u8),
    #[error("The msg is too big(no more than 4GB)")]
    TooBigMsg,
    #[error("Image save error: {0}")]
    ImageSave(Box<ImageError>),
    #[error("Image open error ({0}): {1}")]
    ImageOpen(std::path::PathBuf, Box<ImageError>),
    #[error(
        "In case of reveal operation you should provide modified paths (with the same len)"
    )]
    RevealWithoutModified,
    #[error("Inconsistent image sizes: {0}x{1} & {2}x{3}")]
    ImageInconsistentSize(u32, u32, u32, u32),
    #[error("Invalid revealed message: {0}")]
    InvalidMsg(Box<FromUtf8Error>),
    #[error("File is not a txt: {0}")]
    InvalidTxtFile(Box<FromUtf8Error>),
    #[error("I/O error: {0}")]
    ErrorIO(std::io::Error),
    #[error(
        "Save probelm.\nMost likely the prefix `file:`.\nFile path: \"{1}\".\nThe problem: {0}"
    )]
    SaveProblem(std::io::Error, String),
    #[error("Unexpected byte({0}) of msg type")]
    InvalidMsgTypeByte(u8),
    #[error("Header was not readed (img too small)")]
    UnreadedHeader,
    #[error(
        "Not enough size of initial images in total (need to hide {0} bytes more). To fix it add more images into `--init` arg."
    )]
    NotEnoughSizeOfInit(usize),
    #[error(
        "The output file readed unfully (maybe there are more modified pics?); need read {0} bytes more"
    )]
    UnfullResult(usize),
    #[error("Path({0}) is not a file.")]
    PathIsNotAFile(std::path::PathBuf),
    #[error("Inconsistent initial text")]
    InconsistentInitText,
    #[error("The bit frequency {0} is too small, should be at least {MIN_BIT_FREQ}")]
    TooSmallBitFreq(usize),
    #[error(
        "Revealed bits do not form whole bytes (wrong bit frequency or corrupted text)"
    )]
    IncompleteByte,
    #[error(
        "Not enough capacity of the carriers in total (need to hide {bits_left} bits more)"
    )]
    CapacityExceeded { bits_left: u64 },
    #[error("The header does not fit into the first carrier")]
    HeaderDoesNotFit,
    #[error("Invalid header: {0}")]
    InvalidHeader(&'static str),
    #[error("The payload length differs from the length in the header")]
    PayloadLenMismatch,
    #[error("The header and the data segments have different slot units")]
    SlotUnitMismatch,
    #[error("Bits per slot {0} is out of range 1..={MAX_BIT_PER_CHAN}")]
    InvalidBits(u8),
    #[error("{0}")]
    Other(String),
}
impl Error {
    pub fn test_too_big_msg(msg_len: usize) -> Result<()> {
        if msg_len > u32::MAX as usize {
            Err(Error::TooBigMsg)
        } else {
            Ok(())
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::ErrorIO(err)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
