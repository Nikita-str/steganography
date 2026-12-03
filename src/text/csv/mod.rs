//! S3 cover text as CSV: a header line + records until the data ends.
//!
//! - `header`: `CsvHeaderWriter` / `CsvHeaderReader` (column names line);
//! - `table`: `S3Csv` (the method: `Hider` / `Revealer` over the records), chunk plan;
//! - `tests`: hide -> reveal roundtrips (fixed & random signatures, sessions);
//! - here: `CsvSepInfo`.

use std::borrow::Cow;

mod header;
mod table;
#[cfg(test)]
mod tests;

pub use header::{CsvHeaderReader, CsvHeaderWriter};
pub use table::S3Csv;

pub struct CsvSepInfo {
    pub end: Cow<'static, str>,
    pub sep: char,
}

impl CsvSepInfo {
    pub fn new(end: impl Into<Cow<'static, str>>, sep: char) -> Self {
        Self { end: end.into(), sep }
    }

    /// `\n` and `,`.
    pub fn new_std() -> Self {
        Self::new("\n", ',')
    }
}
