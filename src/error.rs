use crate::MAX_BIT_PER_CHAN;
use crate::text::MIN_BIT_FREQ;
use image::ImageError;
use thiserror::Error;

#[derive(Error, Debug)]
#[must_use]
pub enum Error {
    #[error("Image save error: {0}")]
    ImageSave(Box<ImageError>),
    #[error("Image open error ({0}): {1}")]
    ImageOpen(std::path::PathBuf, Box<ImageError>),
    #[error("Inconsistent image sizes: {0}x{1} & {2}x{3}")]
    ImageInconsistentSize(u32, u32, u32, u32),
    #[error("I/O error: {0}")]
    ErrorIO(std::io::Error),
    #[error("Unexpected byte({0}) of msg type")]
    InvalidMsgTypeByte(u8),
    #[error("Header was not readed (img too small)")]
    UnreadedHeader,
    #[error(
        "The output file readed unfully (maybe there are more modified pics?); need read {0} bytes more"
    )]
    UnfullResult(usize),
    #[error("Path({0}) is not a file.")]
    PathIsNotAFile(std::path::PathBuf),
    #[error("Inconsistent initial text")]
    InconsistentInitText,
    #[error("The bit frequency {0} is too small, should be at least {MIN_BIT_FREQ}")]
    TooSmallBitFreq(u16),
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
    #[error(
        "AvgSum params are out of range: bits {bits} (1..=6), chunk size {chunk_size} (1..=64)"
    )]
    InvalidAvgSumParams { bits: u8, chunk_size: u8 },
    #[error("Invalid S3 schema: {0}")]
    InvalidS3Schema(&'static str),
    #[error("Unknown keystream id {0}")]
    UnknownKeystreamId(u8),
    #[error("Unknown keystream name `{0}`")]
    UnknownKeystreamName(String),
    #[error("Keystream id {id} or name `{name}` is already registered")]
    KeystreamTaken { id: u8, name: &'static str },
    #[error("KDF error: {0}")]
    Kdf(String),
    /// Can be useful for lib user errors
    #[error("{0}")]
    Other(String),
}
impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::ErrorIO(err)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
