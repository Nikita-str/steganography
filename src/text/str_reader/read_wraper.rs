use super::{PeakableReadExt, Result};

/// `R` is the last field, so `&mut ReadWraper<R>` coerces to `&mut ReadWraper<dyn Read>`.
pub struct ReadWraper<R: ?Sized> {
    buf: Vec<u8>,
    i_start: usize,
    i_end: usize,
    is_buf_empty: bool,
    is_r_eof: bool,
    r: R,
}
impl<R> ReadWraper<R> {
    const KB: usize = 1024;
    const BUF_SZ: usize = Self::KB * 4;

    pub fn new_std(r: R) -> Self {
        Self::with_capacity(r, Self::BUF_SZ)
    }

    pub fn with_capacity(r: R, capacity: usize) -> Self {
        Self {
            buf: vec![0; capacity],
            i_start: 0,
            i_end: 0,
            is_buf_empty: true,
            is_r_eof: false,
            r,
        }
    }
}

impl<R: ?Sized> ReadWraper<R> {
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

impl<R: std::io::Read + ?Sized> ReadWraper<R> {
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

impl<R: std::io::Read + ?Sized> PeakableReadExt for ReadWraper<R> {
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

impl<R: std::io::Read + ?Sized> std::io::Read for ReadWraper<R> {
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
