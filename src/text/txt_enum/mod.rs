//! Word enum field: a value is one of the given words. `s3` may be less than the word count,
//! the extra words act as random synonyms (`x + k * s3`).
//!
//! - `variation`: `TxtVariation` (word list builder, `seal_w` / `seal_r`);
//! - `writer`: `TxtVariationWriter`;
//! - `reader`: `TxtVariationReader`;
//! - `valid_char`: `IsValidCharSeq` and its impls (`IsValidCharEng`, `IsValidCharEngNum`,
//!   `IsValidChar`), which chars a word read may consume.

mod reader;
mod valid_char;
mod variation;
mod writer;

#[cfg(test)]
mod tests;

pub use reader::TxtVariationReader;
pub use valid_char::{IsValidChar, IsValidCharEng, IsValidCharEngNum, IsValidCharSeq};
pub use variation::TxtVariation;
pub use writer::TxtVariationWriter;
