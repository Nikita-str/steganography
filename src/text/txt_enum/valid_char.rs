pub trait IsValidCharSeq {
    fn clone_boxed(&self) -> Box<dyn IsValidCharSeq>;

    fn reset(&mut self);
    fn is_valid(&mut self, c: char) -> bool;
}

#[derive(Clone)]
pub struct IsValidCharEng {
    lower: bool,
    capital: bool,
}
impl IsValidCharEng {
    pub fn new_lower() -> Self {
        Self { lower: true, capital: false }
    }
    pub fn new_capital() -> Self {
        Self { lower: false, capital: true }
    }
    pub fn new_any() -> Self {
        Self { lower: true, capital: true }
    }
}

impl IsValidCharSeq for IsValidCharEng {
    fn reset(&mut self) {}

    fn is_valid(&mut self, c: char) -> bool {
        match c {
            'a'..='z' if self.lower => true,
            'A'..='Z' if self.capital => true,
            _ => false,
        }
    }

    fn clone_boxed(&self) -> Box<dyn IsValidCharSeq> {
        Box::new(self.clone())
    }
}

#[derive(Clone)]
pub struct IsValidCharEngNum {
    num: IsValidCharEng,
    first: bool,
}
impl IsValidCharEngNum {
    pub fn new(num: IsValidCharEng) -> Self {
        Self { num, first: true }
    }
}
impl IsValidCharSeq for IsValidCharEngNum {
    fn reset(&mut self) {
        self.first = true;
    }

    fn is_valid(&mut self, c: char) -> bool {
        match c {
            '0'..='9' if !self.first => true,
            _ => {
                self.first = false;
                self.num.is_valid(c)
            }
        }
    }

    fn clone_boxed(&self) -> Box<dyn IsValidCharSeq> {
        Box::new(self.clone())
    }
}

pub enum IsValidChar {
    Eng(IsValidCharEng),
    EngThenNum(IsValidCharEngNum),
    Dyn(Box<dyn IsValidCharSeq>),
}
impl Clone for IsValidChar {
    fn clone(&self) -> Self {
        match self {
            Self::Eng(arg0) => Self::Eng(arg0.clone()),
            Self::EngThenNum(arg0) => Self::EngThenNum(arg0.clone()),
            Self::Dyn(arg0) => Self::Dyn(arg0.clone_boxed()),
        }
    }
}
impl IsValidCharSeq for IsValidChar {
    fn reset(&mut self) {
        match self {
            IsValidChar::Eng(x) => x.reset(),
            IsValidChar::EngThenNum(x) => x.reset(),
            IsValidChar::Dyn(x) => x.reset(),
        }
    }

    fn is_valid(&mut self, c: char) -> bool {
        match self {
            IsValidChar::Eng(x) => x.is_valid(c),
            IsValidChar::EngThenNum(x) => x.is_valid(c),
            IsValidChar::Dyn(x) => x.is_valid(c),
        }
    }

    fn clone_boxed(&self) -> Box<dyn IsValidCharSeq> {
        Box::new(self.clone())
    }
}
