//! Decimal number fields.
//!
//! - `conv`: `Num10ToBits` / `BitsToNum10` (bits chunk <-> decimal digits);
//! - `digit`: `S3NumWriter` (a single digit, s3 = 10);
//! - `nums`: `S3NumsWriter` / `S3NumsReader` (fixed max length number, plain or reversed read);
//! - `rev_nums`: `S3RevNumsWriter` (reversed digits order).

mod conv;
mod digit;
mod nums;
mod rev_nums;

pub use conv::{BitsToNum10, Num10ToBits};
pub use digit::S3NumWriter;
pub use nums::{S3NumsReader, S3NumsWriter};
pub use rev_nums::S3RevNumsWriter;
