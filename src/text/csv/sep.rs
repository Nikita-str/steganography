use std::borrow::Cow;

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
