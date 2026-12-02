//! S3 cover text as CSV: a header line + records until the data ends.
//!
//! - `header`: `CsvHeaderWriter` / `CsvHeaderReader` (column names line);
//! - `line`: `CsvLineWriter` / `CsvLineReader` (one record, groups columns into s3 chunks);
//! - `table`: `CsvWriter` / `CsvReader` (header + all records over `S3Full` / `S3FullReader`);
//! - `tests`: hide -> reveal roundtrips (fixed & random signatures);
//! - here: `CsvSepInfo`.

use std::borrow::Cow;

mod header;
mod line;
mod table;
#[cfg(test)]
mod tests;

pub use header::{CsvHeaderReader, CsvHeaderWriter};
pub use line::{CsvLine, CsvLineReader, CsvLineWriter};
pub use table::{CsvReader, CsvWriter};

pub struct CsvSepInfo {
    pub end: Cow<'static, str>,
    pub sep: char,
}
//TODO: CsvSepInfo fns
