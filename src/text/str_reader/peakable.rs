use super::Result;

#[inline(always)]
fn convert_bytes_to_char(bytes: &[u8]) -> std::io::Result<char> {
    let s = str::from_utf8(bytes)
        .map_err(|_| std::io::Error::other("Invalid UTF-8 char seq"))?;
    s.chars()
        .next()
        .ok_or_else(|| std::io::Error::other("Empty string?!"))
}

pub trait PeakableReadExt {
    fn is_eof(&mut self) -> Result<bool>;
    fn read_byte(&mut self) -> Result<u8>;
    fn try_read_byte(&mut self) -> Result<Option<u8>>;

    fn peak_byte(&mut self, n: u8) -> Result<Option<u8>>;
    fn peak_next_byte(&mut self) -> Result<Option<u8>> {
        self.peak_byte(0)
    }

    fn test_byte(&mut self, n: u8, expect: u8) -> Result<bool> {
        self.peak_byte(n).map(|x| x == Some(expect))
    }
    fn test_next_bytes(&mut self, expects: &[u8]) -> Result<bool> {
        for (n, x) in expects.iter().enumerate() {
            let peak = self.peak_byte(n as u8)?;
            if peak != Some(*x) {
                return Ok(false)
            }
        }
        Ok(true)
    }
    fn test_next_char(&mut self, expect_char: char) -> Result<bool> {
        let len = expect_char.len_utf8();
        if len == 1 {
            Ok(self.peak_next_byte()? == Some(expect_char as u8))
        } else {
            let mut bytes = [0; 4];
            expect_char.encode_utf8(&mut bytes);
            self.test_next_bytes(&bytes[0..len])
        }
    }

    fn try_read_char(&mut self) -> std::io::Result<Option<char>> {
        if self.is_eof()? {
            Ok(None)
        } else {
            Ok(Some(self.read_char()?))
        }
    }

    fn peak_char(&mut self) -> std::io::Result<Option<char>> {
        macro_rules! peak_b {
            ($peak_n:literal) => {
                if let Some(b) = self.peak_byte($peak_n)? {
                    b
                } else {
                    return Ok(None)
                }
            };
        }
        let b1 = peak_b!(0);

        match b1.leading_ones() {
            0 => Ok(Some(b1 as char)),
            2 => {
                let b2 = peak_b!(1);
                convert_bytes_to_char(&[b1, b2]).map(Some)
            }
            3 => {
                let b2 = peak_b!(1);
                let b3 = peak_b!(2);
                convert_bytes_to_char(&[b1, b2, b3]).map(Some)
            }
            4 => {
                let b2 = peak_b!(1);
                let b3 = peak_b!(2);
                let b4 = peak_b!(3);
                convert_bytes_to_char(&[b1, b2, b3, b4]).map(Some)
            }
            _ => Err(std::io::Error::other("Invalid UTF-8 char seq")),
        }
    }

    fn skip_char_while(
        &mut self,
        mut skip_while: impl FnMut(char) -> bool,
    ) -> std::io::Result<()> {
        loop {
            if self.is_eof()? {
                break
            }
            if skip_while(self.peak_char()?.unwrap()) {
                self.read_char()?;
            } else {
                break
            }
        }
        Ok(())
    }

    fn read_char_expect(
        &mut self,
        expect_char: char,
        allow_empty: bool,
    ) -> std::io::Result<()> {
        let char = self.try_read_char()?;
        match char {
            Some(c) if c == expect_char => Ok(()),
            None if allow_empty => Ok(()),
            _ => Err(std::io::Error::other("expect char")),
        }
    }

    fn read_str_expect(
        &mut self,
        expect_str: &str,
        mut allow_empty: bool,
    ) -> std::io::Result<()> {
        if expect_str.is_empty() && allow_empty {
            return Ok(())
        }

        for expect_char in expect_str.chars() {
            self.read_char_expect(expect_char, allow_empty)?;
            allow_empty = false;
        }

        Ok(())
    }

    fn read_char(&mut self) -> std::io::Result<char> {
        let b1 = self.read_byte()?;

        match b1.leading_ones() {
            0 => Ok(b1 as char),
            2 => {
                let b2 = self.read_byte()?;
                convert_bytes_to_char(&[b1, b2])
            }
            3 => {
                let b2 = self.read_byte()?;
                let b3 = self.read_byte()?;
                convert_bytes_to_char(&[b1, b2, b3])
            }
            4 => {
                let b2 = self.read_byte()?;
                let b3 = self.read_byte()?;
                let b4 = self.read_byte()?;
                convert_bytes_to_char(&[b1, b2, b3, b4])
            }
            _ => Err(std::io::Error::other("Invalid UTF-8 char seq")),
        }
    }

    /// Reads [z]eroed `n2` that in `0..=99`
    fn read_n2z(&mut self) -> std::io::Result<u8> {
        let n1 = self.read_char()?;
        let n2 = self.read_char()?;

        if !n1.is_ascii_digit() || !n2.is_ascii_digit() {
            return Err(std::io::Error::other(format!(
                "char ({n1:?} | {n2:?}) was not a digit"
            )))
        }

        let n1 = (n1 as u8) - b'0';
        let n2 = (n2 as u8) - b'0';
        Ok(n1 * 10 + n2)
    }

    /// Reads [z]eroed `n2` that in `0..=999`
    fn read_n3z(&mut self) -> std::io::Result<u16> {
        let n2z = self.read_n2z()? as u16;
        let n3 = self.read_char()?;

        if !n3.is_ascii_digit() {
            return Err(std::io::Error::other(format!("char ({n3:?}) was not a digit")))
        }

        let n3 = ((n3 as u8) - b'0') as u16;
        Ok(n2z * 10 + n3)
    }

    fn read_str(&mut self, str: &mut String, char_len: u8) -> std::io::Result<()> {
        for _ in 0..char_len {
            str.push(self.read_char()?);
        }
        Ok(())
    }

    fn read_str_until_char(
        &mut self,
        str: &mut String,
        unitl_char: char,
    ) -> std::io::Result<()> {
        loop {
            if self.is_eof()? {
                break
            }
            if self.test_next_char(unitl_char)? {
                break
            }
            str.push(self.read_char()?);
        }
        Ok(())
    }

    /// # Returns
    /// `Option<next_char>`
    fn read_str_until_char_ext(
        &mut self,
        str: &mut String,
        unitl_char: char,
    ) -> std::io::Result<Option<char>> {
        loop {
            if self.is_eof()? {
                return Ok(None)
            }
            let ch = self.read_char()?;
            if ch == unitl_char {
                return Ok(Some(unitl_char))
            }
            str.push(ch);
        }
    }

    fn read_str_while(
        &mut self,
        str: &mut String,
        mut while_f: impl FnMut(char) -> bool,
    ) -> std::io::Result<()> {
        loop {
            if self.is_eof()? {
                break
            }
            match self.peak_char()? {
                Some(ch) if while_f(ch) => {
                    let rch = self.read_char()?;
                    debug_assert_eq!(ch, rch);
                    str.push(rch);
                }
                _ => return Ok(()),
            }
        }
        Ok(())
    }

    fn read_str_while_ext(
        &mut self,
        str: &mut String,
        mut while_f: impl FnMut(char) -> bool,
    ) -> std::io::Result<Option<char>> {
        loop {
            if self.is_eof()? {
                return Ok(None)
            }
            match self.try_read_char()? {
                Some(ch) if while_f(ch) => {
                    str.push(ch);
                }
                Some(ch) => return Ok(Some(ch)),
                None => return Ok(None),
            }
        }
    }
}
