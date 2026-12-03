mod repeat_char;
pub use repeat_char::{MIN_BIT_FREQ, RepeatChar};

mod typo;
pub use typo::{RepeatConstTypo, RepeatTypo};

#[cfg(test)]
mod tests;
