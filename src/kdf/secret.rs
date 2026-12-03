use std::borrow::Cow;
use std::path::PathBuf;

use crate::Result;

/// Secret bytes for a `Kdf`: a passphrase, a key, bytes from a stego segment, a file read as
/// bytes, or a user source (e.g. a black-box extraction from an image).
pub trait SecretSource {
    fn secret(&self) -> Result<Cow<'_, [u8]>>;
}

impl<T: AsRef<[u8]> + ?Sized> SecretSource for T {
    fn secret(&self) -> Result<Cow<'_, [u8]>> {
        Ok(Cow::Borrowed(self.as_ref()))
    }
}

/// The whole file as bytes: a key file, or e.g. an image as it was sent (not its pixels).
#[derive(Clone, Debug)]
pub struct SecretFile(pub PathBuf);

impl SecretSource for SecretFile {
    fn secret(&self) -> Result<Cow<'_, [u8]>> {
        Ok(Cow::Owned(std::fs::read(&self.0)?))
    }
}
