pub mod id;
pub mod num;
pub mod price;
mod repeat_char;
pub mod s3;
pub mod s3_rw_ty;
pub mod time;
pub mod txt_enum;
pub mod txt_unique_set;
// TODO: mail (especially temp mails -- the existence of a mail in tmp-mail domains is stored for a short time)

pub mod str_reader;
pub mod str_writer;

// TODO: code (rust, python)
pub mod csv;

// TODO: exchange [a -> o; i -> e;]
// TODO: chunked repeat wo key (count amount of repeatness in chunk % 2)

pub use repeat_char::{MIN_BIT_FREQ, RepeatChar, RepeatConstTypo, RepeatTypo};
