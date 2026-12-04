use super::error::{CliError, CliResult};
use clap::Parser;
use std::ffi::OsString;
use steganography::{Error, MsgType};

#[derive(Debug, Clone)]
pub enum Msg {
    /// The text of a message itself.
    Txt(String),
    /// Path to messaged file.
    File(String),
}

#[derive(Parser, Debug)]
pub struct SaveArg {
    #[arg(long)]
    /// If message is not a text, but is a file, then it will be saved to this path.
    /// Otherwise into default: `file.bin`
    pub save: Option<String>,
}
impl Msg {
    pub fn ty(&self) -> MsgType {
        match self {
            Msg::Txt(_) => MsgType::Txt,
            Msg::File(_) => MsgType::File,
        }
    }

    pub fn into_bytes(self) -> CliResult<Vec<u8>> {
        match self {
            Msg::Txt(msg) => Ok(msg.into_bytes()),
            // TODO: read chunked, for files larger than RAM
            Msg::File(path) => Ok(std::fs::read(path)?),
        }
    }

    pub fn into_string(self) -> CliResult<String> {
        match self {
            Msg::Txt(s) => Ok(s),
            Msg::File(path) => Ok(String::from_utf8(std::fs::read(path)?)?),
        }
    }

    pub fn into_pair(self) -> CliResult<(Vec<u8>, MsgType)> {
        let ty = self.ty();
        self.into_bytes().map(|x| (x, ty))
    }
}

impl From<OsString> for Msg {
    fn from(value: OsString) -> Self {
        let Some(str) = value.to_str() else {
            panic!("bad OS string (not a valid UTF-8): {value:?}")
        };

        const FILE_PREFIX: &str = "file:";
        if let Some(path) = str.strip_prefix(FILE_PREFIX) {
            Self::File(path.to_string())
        } else {
            Self::Txt(str.to_string())
        }
    }
}

/// Prints a text message, saves a file one or untyped data (default path: `file.bin`).
pub fn output(ty: Option<MsgType>, msg: Vec<u8>, save: Option<String>) -> CliResult<()> {
    match ty {
        Some(MsgType::Txt) => {
            let msg = String::from_utf8(msg)?;
            println!("msg: \"{msg}\"");
        }
        Some(MsgType::File) | None => {
            let save_path = save.unwrap_or("file.bin".to_string());
            if let Err(err) = std::fs::write(&save_path, msg) {
                return Err(CliError::SaveProblem(err, save_path))
            }
            println!("Done!\nfile saved into \"{save_path}\"");
        }
        Some(ty) => return Err(Error::InvalidMsgTypeByte(ty as u8).into()),
    }
    Ok(())
}
