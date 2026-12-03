#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum MsgType {
    Txt = 1,
    File = 2,
    ReservedPre = 254,
    Reserved = 255,
}
impl MsgType {
    pub fn is_reserved(self) -> bool {
        matches!(self, MsgType::ReservedPre | MsgType::Reserved)
    }

    pub fn try_from_u8(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::Txt,
            2 => Self::File,
            _ => return None,
        })
    }
}
