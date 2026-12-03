pub trait RepeatTypo {
    /// The char inserted between `cur` and `next`; must differ from `next`.
    fn next_typo(&self, cur: char, next: char) -> char;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatConstTypo {
    a: char,
    b: char,
}
impl RepeatConstTypo {
    /// # panic
    /// * if `a == b`
    pub fn new(a: char, b: char) -> Self {
        assert_ne!(a, b);
        Self { a, b }
    }
}
impl Default for RepeatConstTypo {
    fn default() -> Self {
        Self { a: ' ', b: '.' }
    }
}
impl RepeatTypo for RepeatConstTypo {
    fn next_typo(&self, cur: char, next: char) -> char {
        if cur != next {
            cur
        } else if self.a == next {
            self.b
        } else {
            self.a
        }
    }
}
