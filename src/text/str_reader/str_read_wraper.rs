use super::{PeakableReadExt, ReadWraper, Result};

/// `R` is the last field, so `&mut StrReadWraper<R>` coerces to `&mut StrReadWraper<dyn Read>`.
pub struct StrReadWraper<R: ?Sized> {
    str_buf: String,
    r_wrap: ReadWraper<R>,
}
impl<R: std::io::Read> StrReadWraper<R> {
    pub fn new_std(r: R) -> Self {
        Self {
            r_wrap: ReadWraper::new_std(r),
            str_buf: String::with_capacity(256),
        }
    }

    pub fn with_capacity(r: R, capacity: usize) -> Self {
        Self {
            r_wrap: ReadWraper::with_capacity(r, capacity),
            str_buf: String::with_capacity(256),
        }
    }

    /// # Panics
    /// * if `!self.str_buf_is_empty()` (you will lose data)
    pub fn into_wrap(mut self) -> ReadWraper<R> {
        self.str_buf_empty_test(false);
        self.r_wrap
    }
}

impl<R: std::io::Read + ?Sized> StrReadWraper<R> {
    #[inline(always)]
    pub fn str_buf_is_empty(&self) -> bool {
        self.str_buf.is_empty()
    }

    #[inline(always)]
    fn str_buf_empty_test(&mut self, clear: bool) {
        if !self.str_buf_is_empty() && !clear {
            panic!("`str_buf` is not empty!")
        } else if !self.str_buf_is_empty() {
            self.str_buf.clear();
        }
    }

    pub fn wrap_mut(&mut self) -> &mut ReadWraper<R> {
        &mut self.r_wrap
    }

    pub fn str_buf(&self) -> &str {
        &self.str_buf
    }

    pub fn str_buf_mut(&mut self) -> &mut str {
        &mut self.str_buf
    }

    pub fn clear_str_buf(&mut self) {
        self.str_buf.clear();
    }

    pub fn read_while_not_ignore(
        &mut self,
        not_ch: char,
        clear: bool,
    ) -> Result<&mut str> {
        self.str_buf_empty_test(clear);

        let r = self.r_wrap.read_str_while_ext(&mut self.str_buf, |ch| ch != not_ch)?;
        if r != Some(not_ch) {
            return Err(std::io::Error::other(format!(
                "Expected Some({not_ch}) but was {r:?}"
            )))
        }

        Ok(&mut self.str_buf)
    }

    pub fn read_nums(&mut self, clear: bool) -> Result<&mut str> {
        self.str_buf_empty_test(clear);
        self.r_wrap
            .read_str_while(&mut self.str_buf, |c| c.is_ascii_digit())?;
        Ok(&mut self.str_buf)
    }

    pub fn read_while(
        &mut self,
        while_f: impl FnMut(char) -> bool,
        clear: bool,
    ) -> Result<&mut str> {
        self.str_buf_empty_test(clear);
        self.r_wrap.read_str_while(&mut self.str_buf, while_f)?;
        Ok(&mut self.str_buf)
    }
}
