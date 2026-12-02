pub type Result<T> = std::io::Result<T>;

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

pub struct ReadWraper<R> {
    r: R,
    buf: Vec<u8>,
    i_start: usize,
    i_end: usize,
    is_buf_empty: bool,
    is_r_eof: bool,
}
impl<R> ReadWraper<R> {
    const KB: usize = 1024;
    const BUF_SZ: usize = Self::KB * 4;

    pub fn new_std(r: R) -> Self {
        Self::with_capacity(r, Self::BUF_SZ)
    }

    pub fn with_capacity(r: R, capacity: usize) -> Self {
        Self {
            r,
            buf: vec![0; capacity],
            i_start: 0,
            i_end: 0,
            is_buf_empty: true,
            is_r_eof: false,
        }
    }

    #[inline(always)]
    pub fn is_eof(&mut self) -> bool {
        self.is_buf_empty && self.is_r_eof
    }

    #[inline(always)]
    fn buf_capacity(&self) -> usize {
        self.buf.len()
    }

    #[inline(always)]
    fn is_buf_empty(&self) -> bool {
        self.is_buf_empty
    }

    fn buf_len(&self) -> usize {
        if self.is_buf_empty() {
            0
        } else if self.i_end <= self.i_start {
            let sep_point = self.buf_capacity();
            self.i_end + sep_point - self.i_start
        } else {
            self.i_end - self.i_start
        }
    }
}

impl<R: std::io::Read> ReadWraper<R> {
    /// Moves the data to the start of the ring buffer and grows it up to `capacity`.
    fn grow(&mut self, capacity: usize) {
        let len = self.buf_len();
        self.buf.rotate_left(self.i_start);
        self.i_start = 0;
        self.i_end = len;
        self.buf.resize(capacity, 0);
    }

    pub fn peak(&mut self, n: usize) -> Result<Option<u8>> {
        let n = n + 1;
        if self.buf_len() < n {
            self.fill_buf()?;
        }
        if !self.is_r_eof && self.buf_len() < n {
            self.grow(n.max(self.buf_capacity() * 2));
            self.fill_buf()?;
        }

        if self.buf_len() < n {
            return Ok(None)
        }
        let n = n - 1;

        let i = self.i_start + n;
        if i < self.buf_capacity() {
            Ok(Some(self.buf[i]))
        } else {
            let delta = self.buf_capacity() - self.i_start;
            Ok(Some(self.buf[n - delta]))
        }
    }

    fn fill_buf(&mut self) -> Result<()> {
        if self.is_r_eof {
            return Ok(())
        }

        let capacity = self.buf_capacity();
        let mut need_read = capacity - self.buf_len();
        let mut readed_once = false;

        let mut from;
        let mut to;
        let mut need_change_from_to;
        if self.i_end == capacity {
            from = 0;
            to = need_read;
            need_change_from_to = false;
        } else if self.i_start <= self.i_end {
            from = self.i_end;
            to = capacity;
            need_change_from_to = self.i_start != 0;
        } else {
            from = self.i_end;
            to = self.i_start;
            need_change_from_to = false;
        }

        loop {
            if need_read == 0 {
                break
            }

            let readed = self.r.read(&mut self.buf[from..to])?;
            let is_eof = readed == 0;
            if is_eof {
                self.is_r_eof = true;
                break
            }
            readed_once |= !is_eof;
            need_read -= readed;

            from += readed;
            self.i_end += readed;
            if from == to {
                self.is_buf_empty = false;
                if need_change_from_to {
                    need_change_from_to = false;
                    from = 0;
                    to = need_read;
                }
            }
        }

        if self.i_end != capacity {
            self.i_end %= capacity;
        }
        self.is_buf_empty &= !readed_once;

        Ok(())
    }

    fn upd_bounds(&mut self) {
        let is_empty = self.i_start == self.i_end;
        if is_empty {
            self.is_buf_empty = true;
            self.i_start = 0;
            self.i_end = 0;
        }
        if self.i_start == self.buf_capacity() {
            self.i_start = 0;
        }
    }

    fn read_byte_unchecked(&mut self) -> u8 {
        let x = self.buf[self.i_start];

        self.i_start += 1;
        self.upd_bounds();

        x
    }
}

pub struct StrReadWraper<R> {
    r_wrap: ReadWraper<R>,
    str_buf: String,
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

    /// # Panics
    /// * if `!self.str_buf_is_empty()` (you will lose data)
    pub fn into_wrap(mut self) -> ReadWraper<R> {
        self.str_buf_empty_test(false);
        self.r_wrap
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

impl<R: std::io::Read> PeakableReadExt for ReadWraper<R> {
    /// Unlike inherent [`ReadWraper::is_eof`], it tries to fill the empty buffer first,
    /// so the result is exact.
    fn is_eof(&mut self) -> Result<bool> {
        if self.is_buf_empty() {
            self.fill_buf()?;
        }
        Ok(self.is_eof())
    }

    fn read_byte(&mut self) -> Result<u8> {
        if self.is_buf_empty() {
            self.fill_buf()?;
        }
        if self.is_eof() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "ReadWraper: read after EOF",
            ))
        }

        Ok(self.read_byte_unchecked())
    }

    fn try_read_byte(&mut self) -> Result<Option<u8>> {
        if self.is_buf_empty() {
            self.fill_buf()?;
        }
        if self.is_eof() {
            return Ok(None)
        }
        Ok(Some(self.read_byte_unchecked()))
    }

    fn peak_byte(&mut self, n: u8) -> Result<Option<u8>> {
        self.peak(n as usize)
    }
}

impl<R: std::io::Read> std::io::Read for ReadWraper<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut readed = 0;

        loop {
            if buf.len() == readed {
                break
            }

            if self.is_buf_empty() {
                self.fill_buf()?;
            }
            if self.is_eof() {
                break
            }

            let from = self.i_start;
            let len = if self.i_start < self.i_end {
                (buf.len() - readed).min(self.i_end - self.i_start)
            } else {
                (buf.len() - readed).min(self.buf_capacity() - self.i_start)
            };

            let sub_buf = &mut buf[readed..readed + len];
            sub_buf.copy_from_slice(&self.buf[from..from + len]);

            debug_assert!(len != 0);
            self.i_start += len;
            readed += len;

            self.upd_bounds();
        }

        Ok(readed)
    }
}

pub trait HiddenByteReader {
    fn is_eof(&self) -> bool;

    /// Can return some zeros on the end of `u64` on EOF
    ///
    /// `max_s3` is escluded
    fn get_s3_bytes(&mut self, max_s3: u64) -> std::io::Result<u64>;

    /// Should preventing returning of zeros on the EOF
    ///
    /// `max_s3` is escluded
    fn get_s3_bytes_rng_padding<Rng>(
        &mut self,
        max_s3: u64,
        rng: &mut Rng,
    ) -> std::io::Result<u64>
    where
        Rng: crate::text::s3::RngMinimal;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn test_read() {
        let v = vec![11u8, 21u8, 31, 41, 51, 61, 71, 81, 91, 12, 13];
        let mut r = ReadWraper::with_capacity(v.as_slice(), 4);
        assert!(!r.is_eof());
        assert_eq!(r.peak_byte(1).unwrap(), Some(21));
        assert_eq!(r.peak_byte(0).unwrap(), Some(11));
        assert_eq!(r.read_byte().unwrap(), 11);
        assert_eq!(r.read_byte().unwrap(), 21);
        assert_eq!(r.peak_byte(3).unwrap(), Some(61));
        assert_eq!(r.peak_byte(0).unwrap(), Some(31));
        assert_eq!(r.peak_byte(1).unwrap(), Some(41));
        assert_eq!(r.peak_byte(2).unwrap(), Some(51));
        assert_eq!(r.read_byte().unwrap(), 31);
        assert_eq!(r.read_byte().unwrap(), 41);
        assert_eq!(r.peak_byte(3).unwrap(), Some(81));
        assert_eq!(r.peak_byte(0).unwrap(), Some(51));
        assert_eq!(r.read_byte().unwrap(), 51);
        assert_eq!(r.read_byte().unwrap(), 61);
        assert_eq!(r.peak_byte(3).unwrap(), Some(12));
        assert_eq!(r.read_byte().unwrap(), 71);
        assert_eq!(r.try_read_byte().unwrap(), Some(81));
        assert_eq!(r.read_byte().unwrap(), 91);
        assert_eq!(r.peak_byte(3).unwrap(), None);
        assert!(!r.is_eof());
        assert_eq!(r.peak_byte(0).unwrap(), Some(12));
        assert_eq!(r.peak_byte(1).unwrap(), Some(13));
        assert_eq!(r.read_byte().unwrap(), 12);
        assert!(!r.is_eof());
        assert_eq!(r.try_read_byte().unwrap(), Some(13));
        assert!(r.is_eof());
        assert_eq!(r.try_read_byte().unwrap(), None);

        for i in 0..7 {
            let mut r = ReadWraper::with_capacity(v.as_slice(), 4);
            let mut vv = vec![];
            for _ in 0..=i {
                vv.push(r.read_byte().unwrap());
            }
            r.read_to_end(&mut vv).unwrap();
            assert_eq!(vv.as_slice(), v.as_slice());
        }

        for i in 0..7 {
            let mut r = ReadWraper::with_capacity(v.as_slice(), 4);
            let mut vv = vec![];
            for _ in 0..=i {
                vv.push(r.read_byte().unwrap());
                let _ = r.peak_byte(3).unwrap();
            }
            r.read_to_end(&mut vv).unwrap();
            assert_eq!(vv.as_slice(), v.as_slice());
        }

        //TODO: rand test (for both: std::io::Read on Wrap & for PeakableReadExt)
    }

    #[test]
    fn test_eof() {
        let empty: &[u8] = &[];
        let mut r = ReadWraper::new_std(empty);
        assert_eq!(r.try_read_char().unwrap(), None);
        assert!(r.read_byte().is_err());

        // data ends exactly on the buffer boundary
        let mut r = ReadWraper::with_capacity("abcd".as_bytes(), 4);
        for expect in "abcd".chars() {
            assert_eq!(r.read_char().unwrap(), expect);
        }
        assert_eq!(r.try_read_char().unwrap(), None);
        assert!(r.read_byte().is_err());

        let mut r = ReadWraper::with_capacity("ab  ".as_bytes(), 4);
        r.read_char().unwrap();
        r.read_char().unwrap();
        r.skip_char_while(|c| c == ' ').unwrap();
        assert!(PeakableReadExt::is_eof(&mut r).unwrap());
    }

    #[test]
    fn test_peak_past_capacity() {
        let v: Vec<u8> = (0..40).collect();
        for skip in 0..10 {
            for peak_n in 0..20 {
                let mut r = ReadWraper::with_capacity(v.as_slice(), 4);
                for i in 0..skip {
                    assert_eq!(r.read_byte().unwrap(), i);
                    let _ = r.peak_byte(2).unwrap();
                }
                assert_eq!(r.peak_byte(peak_n).unwrap(), Some(skip + peak_n));
                assert_eq!(r.peak_byte(0).unwrap(), Some(skip));

                let mut vv: Vec<u8> = (0..skip).collect();
                r.read_to_end(&mut vv).unwrap();
                assert_eq!(vv, v);
            }
        }

        let mut r = ReadWraper::with_capacity(v.as_slice(), 4);
        assert_eq!(r.peak_byte(39).unwrap(), Some(39));
        assert_eq!(r.peak_byte(40).unwrap(), None);
    }

    #[test]
    fn test_read_long() {
        let v: Vec<u8> = (0..=255).cycle().take(10_000).collect();
        for capacity in [4, 7, 64, 4096] {
            let mut r = ReadWraper::with_capacity(v.as_slice(), capacity);
            let mut vv = vec![];
            r.read_to_end(&mut vv).unwrap();
            assert_eq!(vv, v);
        }
    }
}
