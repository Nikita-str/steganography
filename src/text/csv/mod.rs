//! S3 cover text as CSV: a header line + records until the data ends.
//!
//! - `header`: `CsvHeaderWriter` / `CsvHeaderReader` (column names line);
//! - `table`: `S3Csv` (the method: `Hider` / `Revealer` over the records), chunk plan;
//! - `tests`: hide -> reveal roundtrips (fixed & random signatures, sessions);
//! - `sep`: `CsvSepInfo`.

mod header;
mod sep;
mod table;
#[cfg(test)]
mod tests;

pub use header::{CsvHeaderReader, CsvHeaderWriter};
pub use sep::CsvSepInfo;
pub use table::S3Csv;
