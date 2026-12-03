use std::string::FromUtf8Error;
use steganography::Error;
use thiserror::Error;

#[derive(Error, Debug)]
#[must_use]
pub enum CliError {
    #[error(transparent)]
    Lib(#[from] Error),
    #[error(
        "Empty initial paths, use `--init` cli arg: `--init png_path_0 ... png_path_n`"
    )]
    EmptyInit,
    #[error("Empty modified paths on reveal stage; use `--mod`")]
    EmptyModified,
    #[error(
        "Inconsistent length of modified paths, `--mod` arg should have same amount of paths as `--init`"
    )]
    InconsistModLen,
    #[error("Invalid text (not UTF-8): {0}")]
    InvalidUtf8(Box<FromUtf8Error>),
    #[error(
        "Save problem.\nMost likely the prefix `file:`.\nFile path: \"{1}\".\nThe problem: {0}"
    )]
    SaveProblem(std::io::Error, String),
    #[error("The command is not a {0}.")]
    WrongCmd(&'static str),
}
impl From<std::io::Error> for CliError {
    fn from(err: std::io::Error) -> Self {
        Self::Lib(Error::from(err))
    }
}
impl From<FromUtf8Error> for CliError {
    fn from(err: FromUtf8Error) -> Self {
        Self::InvalidUtf8(Box::new(err))
    }
}

pub type CliResult<T> = std::result::Result<T, CliError>;
