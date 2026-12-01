use std::borrow::Cow;

use crate::text::s3::{RngMinimal, S3Full, S3FullReader, S3WriterInfo};
use crate::text::s3_rw_ty::{S3TypeReader, S3TypeWriter};
use crate::text::str_reader::PeakableReadExt;
use crate::text::str_writer::WriteExt;

pub struct CsvHeaderWriter {
    names: Vec<Cow<'static, str>>,
}

impl CsvHeaderWriter {
    pub fn new() -> Self {
        Self { names: Vec::with_capacity(8) }
    }

    pub fn add_name_str(&mut self, str: &'static str) {
        self.names.push(Cow::Borrowed(str));
    }

    pub fn add_name_string(&mut self, str: String) {
        self.names.push(Cow::Owned(str));
    }

    pub fn write_header<W: WriteExt + ?Sized>(
        &self,
        w: &mut W,
        sep: &CsvSepInfo,
    ) -> Result<(), std::io::Error> {
        let mut is_first = true;
        for name in &self.names {
            if !is_first {
                w.write_char(sep.sep)?;
            }
            is_first = false;
            w.write_str(name)?;
        }

        if !sep.end.is_empty() {
            w.write_str(sep.end.as_ref())?;
        }
        Ok(())
    }
}

pub struct CsvHeaderReader {
    len: usize,
}
impl CsvHeaderReader {
    pub fn read_header<R: PeakableReadExt + ?Sized>(
        &self,
        r: &mut R,
        sep: &CsvSepInfo,
    ) -> Result<(), std::io::Error> {
        let invalid =
            |msg| Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, msg));
        if self.len == 0 {
            return invalid("CsvHeaderReader: no columns")
        }
        let end = sep.end.as_bytes();
        if end.is_empty() {
            return invalid("CsvHeaderReader: empty line end is not supported")
        }

        for _ in 0..(self.len - 1) {
            while r.read_char()? != sep.sep {}
        }

        let mut ind_sep = 0;
        loop {
            let byte = r.read_byte()?;
            if byte == end[ind_sep] {
                ind_sep += 1;
                if ind_sep == end.len() {
                    break
                }
            } else if ind_sep != 0 {
                if end.iter().find(|&&x| x == byte).is_some() {
                    // 01012 but we have 0101[0] -> 010
                    return Err(std::io::Error::other(
                        "CsvHeaderReader: separator with duplicated chars is not supported rn",
                    ))
                } else {
                    ind_sep = 0;
                }
            }
        }

        Ok(())
    }
}

pub struct CsvLineWriter<W, Rng> {
    cols: Vec<S3TypeWriter<W, Rng>>,
    s3: Vec<u64>,
    /// How many bits can fit
    chunk_sz: Vec<u8>,
}

impl<W: WriteExt, Rng: RngMinimal> CsvLineWriter<W, Rng> {
    pub fn new() -> Self {
        Self { cols: Vec::with_capacity(8), s3: vec![1], chunk_sz: vec![0] }
    }

    pub fn add_column(&mut self, ty: S3TypeWriter<W, Rng>) {
        let s3 = ty.s3_once();
        let last = self.s3.len() - 1;
        let prev_x = self.s3[last];
        if let Some(x) = prev_x.checked_mul(s3) {
            self.s3[last] = x;
            // how many bits can fit:
            self.chunk_sz[last] = x.ilog2() as u8; // + (!x.is_power_of_two()) as u8;
        } else {
            self.s3.push(1);
            self.chunk_sz.push(0);
            let last = last + 1;
            self.s3[last] = s3;
            // how many bits can fit:
            self.chunk_sz[last] = s3.ilog2() as u8; // + (!s3.is_power_of_two()) as u8;
        }
        self.cols.push(ty);
    }

    pub fn write_line<R>(
        &mut self,
        s3full: &mut S3Full<'_, R, W, Rng>,
        sep: &CsvSepInfo,
        fake: bool,
    ) -> Result<(), std::io::Error>
    where
        R: std::io::Read,
    {
        let mut is_eof_stream = false;
        let mut chunk_ind = 0;
        let mut is_first = true;

        for s3w in &mut self.cols {
            if s3full.is_need_chunk() {
                if let Some(chunk_sz) = self.chunk_sz.get(chunk_ind).cloned() {
                    s3full.set_next_chunk(chunk_sz);
                    chunk_ind += 1;
                }
            }

            if !is_first {
                s3full.writer_mut().write_char(sep.sep)?;
            }
            is_first = false;

            is_eof_stream = s3full.write_s3(s3w, fake || is_eof_stream)?;
        }

        if !sep.end.is_empty() {
            s3full.writer_mut().write_str(sep.end.as_ref())?;
        }
        Ok(())
    }
}

pub struct CsvLineReader<R> {
    cols: Vec<S3TypeReader<R>>,
    s3: Vec<u64>,
    /// How many bits can fit
    chunk_sz: Vec<u8>,
}

impl<R: std::io::Read> CsvLineReader<R> {
    pub fn new() -> Self {
        Self { cols: Vec::with_capacity(8), s3: vec![1], chunk_sz: vec![0] }
    }

    pub fn add_column(&mut self, ty: S3TypeReader<R>) {
        let s3 = ty.s3_once();
        let last = self.s3.len() - 1;
        let prev_x = self.s3[last];
        if let Some(x) = prev_x.checked_mul(s3) {
            self.s3[last] = x;
            // how many bits can fit:
            self.chunk_sz[last] = x.ilog2() as u8; // + (!x.is_power_of_two()) as u8;
        } else {
            self.s3.push(1);
            self.chunk_sz.push(0);
            let last = last + 1;
            self.s3[last] = s3;
            // how many bits can fit:
            self.chunk_sz[last] = s3.ilog2() as u8; // + (!s3.is_power_of_two()) as u8;
        }
        self.cols.push(ty);
    }

    pub fn read_line<W>(
        &mut self,
        s3full: &mut S3FullReader<'_, R, W>,
        sep: &CsvSepInfo,
        fake: bool,
    ) -> Result<(), std::io::Error>
    where
        W: std::io::Write,
    {
        let mut chunk_ind = 0;
        let mut is_first = true;

        for s3r in &mut self.cols {
            if s3full.is_need_chunk() {
                if let Some(chunk_sz) = self.chunk_sz.get(chunk_ind).cloned() {
                    s3full.set_next_chunk(chunk_sz);
                    chunk_ind += 1;
                }
            }

            if !is_first {
                s3full.reader_mut().read_char_expect(sep.sep, false)?;
            }
            is_first = false;

            if s3full.read_s3(s3r, fake)? {
                return Ok(())
            }
        }

        if !sep.end.is_empty() {
            s3full.reader_mut().read_str_expect(sep.end.as_ref(), true)?;
        }
        Ok(())
    }
}

pub struct CsvSepInfo {
    pub end: Cow<'static, str>,
    pub sep: char,
}
//TODO: CsvSepInfo fns

pub struct CsvWriter<W, R> {
    header: CsvHeaderWriter,
    line: CsvLineWriter<W, R>,
    sep: CsvSepInfo,
}
impl<W: WriteExt, Rng: RngMinimal> CsvWriter<W, Rng> {
    pub fn new_std() -> Self {
        Self::new("\n".into(), ',')
    }

    pub fn new(end: Cow<'static, str>, sep: char) -> Self {
        Self {
            header: CsvHeaderWriter::new(),
            line: CsvLineWriter::new(),
            sep: CsvSepInfo { end, sep },
        }
    }

    pub fn add_column_str(&mut self, str: &'static str, ty: S3TypeWriter<W, Rng>) {
        self.header.add_name_str(str);
        self.line.add_column(ty);
    }

    pub fn add_column_string(&mut self, str: String, ty: S3TypeWriter<W, Rng>) {
        self.header.add_name_string(str);
        self.line.add_column(ty);
    }

    pub fn write_all<R>(
        &mut self,
        s3full: &mut S3Full<'_, R, W, Rng>,
    ) -> Result<(), std::io::Error>
    where
        R: std::io::Read,
    {
        self.header.write_header(s3full.writer_mut(), &self.sep)?;

        loop {
            self.line.write_line(s3full, &self.sep, false)?;

            // we need writer atleast one line to make non-empty CSV, so break only after first iter
            if s3full.is_eof_stream() {
                break
            }
        }
        Ok(())
    }
}

pub struct CsvReader<R> {
    header: CsvHeaderReader,
    line: CsvLineReader<R>,
    sep: CsvSepInfo,
}
impl<R: std::io::Read> CsvReader<R> {
    pub fn new_std() -> Self {
        Self::new("\n".into(), ',')
    }

    pub fn new(end: Cow<'static, str>, sep: char) -> Self {
        Self {
            header: CsvHeaderReader { len: 0 },
            line: CsvLineReader::new(),
            sep: CsvSepInfo { end, sep },
        }
    }

    pub fn add_column(&mut self, ty: S3TypeReader<R>) {
        self.line.add_column(ty);
        self.header.len += 1;
    }

    pub fn read_all<W>(
        &mut self,
        s3full: &mut S3FullReader<'_, R, W>,
    ) -> Result<(), std::io::Error>
    where
        W: std::io::Write,
    {
        self.header.read_header(s3full.reader_mut(), &self.sep)?;

        loop {
            self.line.read_line(s3full, &self.sep, false)?;

            // we need writer atleast one line to make non-empty CSV, so break only after first iter
            if s3full.is_eof_stream() {
                break
            }
        }
        Ok(())
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::price::{FracVariation, PricePostfixInfo};
    use crate::text::s3_rw_ty::{S3CtorsRW, S3Signature, S3Type};
    use crate::text::str_reader::StrReadWraper;
    use crate::text::str_writer::WriterFmt;
    use crate::text::time::TimeFormat;
    use crate::text::txt_enum::{IsValidChar, IsValidCharEng, TxtVariation};
    use image::EncodableLayout;
    use rand::rng;

    #[allow(unused)]
    struct Rng1;
    impl RngMinimal for Rng1 {
        fn r8(&mut self) -> u8 {
            0xFF
        }

        fn r32(&mut self) -> u32 {
            0xFFFF_FFFF
        }

        fn r64(&mut self) -> u64 {
            0xFFFF_FFFF_FFFF_FFFF
        }

        fn r8_range(&mut self, range: std::ops::RangeInclusive<u8>) -> u8 {
            *range.end()
        }

        fn r64_range_excl(&mut self, range: std::ops::Range<u64>) -> u64 {
            range.end - 1
        }
    }

    #[test]
    fn test_csv() {
        let mut rng = rng();
        let mut str = String::with_capacity(1000);

        let mut tests = vec![
            "Давай".to_string().into_bytes(),
            vec![0b1111_1111; 42],
            vec![0b1111_1101; 42],
            vec![0b1010_0101; 42],
            "Давай проверим этот текст, что ли?".to_string().into_bytes(),
        ];

        for len in [3, 17, 25, 67, 129, 255, 997, 1023, 9999, 1024 * 25] {
            let mut v = Vec::with_capacity(len);
            (0..len).for_each(|_| v.push(rng.r8()));
            tests.push(v);
        }

        let mut sigs = vec![];
        let mut sig1 = S3Signature::new();
        sig1.add_s3_type(S3Type::new_id(21, 2, 1));
        sig1.add_s3_type(S3Type::new_price_float(
            2,
            3,
            PricePostfixInfo::new_empty(),
            FracVariation::HighNum,
        ));
        sig1.add_s3_type(S3Type::new_time(TimeFormat::HMS));
        let columns: &[_] = &["prod_id", "price", "time"];
        sigs.push((sig1, columns));

        let mut sig2 = S3Signature::new();
        sig2.add_s3_type(S3Type::new_id(1, 1, 0));
        sig2.add_s3_type(S3Type::new_time(TimeFormat::HMS));
        let columns: &[_] = &["prod_id", "time"];
        sigs.push((sig2, columns));

        let mut sig3 = S3Signature::new();
        sig3.add_s3_type(S3Type::new_id(13, 2, 1));
        sig3.add_s3_type(S3Type::new_time(TimeFormat::HMSMill));
        sig3.add_s3_type(S3Type::new_time(TimeFormat::HMSMill));
        sig3.add_s3_type(S3Type::new_price_int(3, 2, PricePostfixInfo::new_0(1)));
        sig3.add_s3_type(S3Type::new_int_num(3, false));
        let columns: &[_] = &["user_id", "time_a", "time_b", "value", "amount"];
        sigs.push((sig3, columns));

        let mut sig4 = S3Signature::new();
        sig4.add_s3_type(S3Type::new_dyn_txt_variation(1, None));
        sig4.add_s3_type(S3Type::new_dyn_txt_variation(0, None));
        let columns: &[_] = &["lvl", "type"];
        sigs.push((sig4, columns));

        let mut txt_variation_log = TxtVariation::new(4);
        txt_variation_log.add_str_iter(["ERROR", "WARN", "INFO", "DEBUG"]);

        let mut txt_variation_lvl = TxtVariation::new(4);
        txt_variation_lvl.add_str_iter(["A", "B", "C", "D"]);

        for test in &tests {
            for (sig, columns) in &sigs {
                let mut read = test.as_bytes();

                str.clear();
                let mut str_w = WriterFmt::new(str);

                let mut s3_dyn_ctors = S3CtorsRW::new();
                s3_dyn_ctors.add_txt_var(
                    0,
                    txt_variation_log.clone(),
                    IsValidChar::Eng(IsValidCharEng::new_any()),
                );
                s3_dyn_ctors.add_txt_var(
                    1,
                    txt_variation_lvl.clone(),
                    IsValidChar::Eng(IsValidCharEng::new_any()),
                );

                let mut csv = CsvWriter::new_std();
                columns.iter().zip(sig.iter_writers(&s3_dyn_ctors)).for_each(
                    |(column, ty)| {
                        csv.add_column_str(column, ty);
                    },
                );

                // let mut rng = Rng1;
                let mut s3full = S3Full::new(&mut read, &mut str_w, &mut rng).unwrap();

                csv.write_all(&mut s3full).unwrap();

                let mut csv_r = CsvReader::new_std();
                sig.iter_readers(&s3_dyn_ctors).for_each(|ty| {
                    csv_r.add_column(ty);
                });

                let mut r = StrReadWraper::new_std(str_w.as_bytes());
                let mut w = Vec::with_capacity(1024);
                let mut s3full = S3FullReader::new(&mut r, &mut w);
                csv_r.read_all(&mut s3full).unwrap();
                assert_eq!(test, &w[..test.len()]);
                assert!(w.len() <= test.len() + 16);

                drop(csv_r);
                drop(s3_dyn_ctors);
                str = str_w.take_inner();
                // if test.len() < 20 { println!("{test:?}:\n{str}") }
            }
        }
    }

    type TestR = std::io::Cursor<Vec<u8>>;
    type TestW = WriterFmt<String>;
    type TestRng = rand::rngs::ThreadRng;
    type TestCtors = S3CtorsRW<TestR, TestW, TestRng>;

    fn make_ctors() -> TestCtors {
        let mut ctors = S3CtorsRW::new();
        let eng = || IsValidChar::Eng(IsValidCharEng::new_any());

        let mut log = TxtVariation::new(4);
        log.add_str_iter(["ERROR", "WARN", "INFO", "DEBUG"]);
        ctors.add_txt_var(0, log, eng());

        let mut lvl = TxtVariation::new(4);
        lvl.add_str_iter(["A", "B", "C", "D"]);
        ctors.add_txt_var(1, lvl, eng());

        let mut reduced = TxtVariation::new(9);
        reduced.add_str_iter([
            "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel",
            "India",
        ]);
        reduced.set_s3(4);
        ctors.add_txt_var(2, reduced, eng());

        ctors
    }

    fn rand_postfix(rng: &mut TestRng) -> (PricePostfixInfo, String) {
        match rng.r8_range(0..=2) {
            0 => (PricePostfixInfo::new_empty(), "empty".into()),
            1 => {
                let len = rng.r8_range(1..=2);
                (PricePostfixInfo::new_0(len), format!("0x{len}"))
            }
            _ => {
                let len = rng.r8_range(1..=2);
                (PricePostfixInfo::new_9(len), format!("9x{len}"))
            }
        }
    }

    fn rand_frac(rng: &mut TestRng) -> FracVariation {
        match rng.r8_range(0..=5) {
            0 => FracVariation::Zeros,
            1 => FracVariation::Nines,
            2 => FracVariation::Fifty,
            3 => FracVariation::ZeroOrNinty,
            4 => FracVariation::HighNum,
            _ => FracVariation::Step5,
        }
    }

    /// Random valid `S3Type` & its description
    fn rand_s3_type(rng: &mut TestRng) -> (S3Type, String) {
        match rng.r8_range(0..=6) {
            0 => {
                let (fmt, name) = match rng.r8_range(0..=2) {
                    0 => (TimeFormat::HM, "HM"),
                    1 => (TimeFormat::HMS, "HMS"),
                    _ => (TimeFormat::HMSMill, "HMSMill"),
                };
                (S3Type::new_time(fmt), format!("Time({name})"))
            }
            1 => {
                let (int_len, prefix) = (rng.r8_range(1..=4), rng.r8_range(0..=20));
                let (postfix, desc) = rand_postfix(rng);
                let ty = S3Type::new_price_int(int_len, prefix, postfix);
                (ty, format!("IntPrice(len={int_len}, prefix={prefix}, postfix={desc})"))
            }
            2 => {
                let (int_len, prefix) = (rng.r8_range(1..=4), rng.r8_range(0..=20));
                let (postfix, desc) = rand_postfix(rng);
                let frac = rand_frac(rng);
                let frac_s3 = frac.s3_once();
                let ty = S3Type::new_price_float(int_len, prefix, postfix, frac);
                let desc = format!(
                    "FloatPrice(len={int_len}, prefix={prefix}, postfix={desc}, frac_s3={frac_s3})"
                );
                (ty, desc)
            }
            3 => {
                let start = rng.r8_range(0..=200) as u32;
                let (hide, post) = (rng.r8_range(1..=4), rng.r8_range(0..=3));
                (
                    S3Type::new_id(start, hide, post),
                    format!("Id({start}, {hide}, {post})"),
                )
            }
            4 => {
                let (len, zeroed) = (rng.r8_range(1..=6), rng.r8() & 1 == 0);
                (
                    S3Type::new_int_num_rev(len, zeroed),
                    format!("IntNumRev({len}, {zeroed})"),
                )
            }
            5 => {
                let (len, zeroed) = (rng.r8_range(1..=6), rng.r8() & 1 == 0);
                (S3Type::new_int_num(len, zeroed), format!("IntNum({len}, {zeroed})"))
            }
            _ => {
                let var_id = rng.r8_range(0..=2) as u16;
                (S3Type::new_dyn_txt_variation(var_id, None), format!("TxtVar({var_id})"))
            }
        }
    }

    #[test]
    fn test_s3_types_random_rw() {
        use crate::text::s3::{S3Reader, S3WriterRand};

        let mut rng = rng();
        let ctors = make_ctors();
        let mut failures = vec![];

        for _ in 0..3000 {
            let (ty, desc) = rand_s3_type(&mut rng);
            let mut w = ty.to_dyn_writer(&ctors);
            let mut r = ty.to_dyn_reader(&ctors);
            let s3 = w.s3_once();
            assert_eq!(s3, r.s3_once(), "{desc}");

            for x in [0, s3 - 1, rng.r64_range_excl(0..s3)] {
                let mut s = WriterFmt::new(String::new());
                w.write(x, &mut s, &mut rng).unwrap();
                let s = s.take_inner();

                let mut sr =
                    StrReadWraper::new_std(std::io::Cursor::new(s.clone().into_bytes()));
                match r.read(&mut sr) {
                    Ok(y) if y == x => {}
                    res => failures.push(format!("{desc}: x={x} -> {s:?} -> {res:?}")),
                }
            }
        }

        assert!(
            failures.is_empty(),
            "{} failures:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    fn csv_hide(
        sig: &S3Signature,
        ctors: &TestCtors,
        sep: &(&'static str, char),
        data: &[u8],
        rng: &mut TestRng,
    ) -> String {
        let mut csv = CsvWriter::new(sep.0.into(), sep.1);
        sig.iter_writers(ctors).for_each(|ty| csv.add_column_str("col", ty));

        let mut out = WriterFmt::new(String::new());
        let mut read = data;
        let mut s3full = S3Full::new(&mut read, &mut out, rng).unwrap();
        csv.write_all(&mut s3full).unwrap();
        out.take_inner()
    }

    fn csv_reveal(
        sig: &S3Signature,
        ctors: &TestCtors,
        sep: &(&'static str, char),
        text: &str,
    ) -> std::io::Result<Vec<u8>> {
        let mut csv = CsvReader::new(sep.0.into(), sep.1);
        sig.iter_readers(ctors).for_each(|ty| csv.add_column(ty));

        let mut r =
            StrReadWraper::new_std(std::io::Cursor::new(text.as_bytes().to_vec()));
        let mut w = Vec::new();
        let mut s3full = S3FullReader::new(&mut r, &mut w);
        csv.read_all(&mut s3full)?;
        Ok(w)
    }

    #[test]
    fn test_csv_random() {
        let mut rng = rng();
        let ctors = make_ctors();
        let seps = [("\n", ','), ("\n", ';'), ("\r\n", ','), ("\n", '|'), ("\r\n", '\t')];
        let mut failures = vec![];
        let mut max_garbage = 0;

        for _ in 0..400 {
            let mut sig = S3Signature::new();
            let mut descs = vec![];
            for _ in 0..rng.r8_range(1..=6) {
                let (ty, desc) = rand_s3_type(&mut rng);
                sig.add_s3_type(ty);
                descs.push(desc);
            }
            let sep = &seps[rng.r8_range(0..=(seps.len() - 1) as u8) as usize];
            let n = rng.r64_range_excl(0..3000) as usize;
            let data: Vec<u8> = (0..n).map(|_| rng.r8()).collect();
            let ctx = format!("n={n}, sep={sep:?}, sig=[{}]", descs.join(", "));

            let text = csv_hide(&sig, &ctors, sep, &data, &mut rng);
            let got = match csv_reveal(&sig, &ctors, sep, &text) {
                Ok(got) => got,
                Err(err) => {
                    failures.push(format!("reveal error {err:?}: {ctx}"));
                    continue
                }
            };
            if got.len() < n || got[..n] != data[..] {
                failures.push(format!("wrong data (got len {}): {ctx}", got.len()));
                continue
            }
            max_garbage = max_garbage.max(got.len() - n);

            // the last record must carry data (no extra fully fake record)
            let records: Vec<&str> = text.split_terminator(sep.0).collect();
            if n > 0 && records.len() > 2 {
                let cut = records[..records.len() - 1].join(sep.0) + sep.0;
                if let Ok(got) = csv_reveal(&sig, &ctors, sep, &cut) {
                    if got.len() >= n && got[..n] == data[..] {
                        failures.push(format!("extra record: {ctx}"));
                    }
                }
            }
        }

        println!("max trailing garbage bytes: {max_garbage}");
        assert!(
            failures.is_empty(),
            "{} failures:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    #[test]
    fn test_csv_header_invalid() {
        use crate::text::str_reader::ReadWraper;
        let sep = |end: &'static str| CsvSepInfo { end: end.into(), sep: ',' };

        let mut r = ReadWraper::new_std("a,b\n".as_bytes());
        let err = CsvHeaderReader { len: 0 }
            .read_header(&mut r, &sep("\n"))
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);

        let mut r = ReadWraper::new_std("a,b\n".as_bytes());
        let err = CsvHeaderReader { len: 2 }.read_header(&mut r, &sep("")).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);

        let mut r = ReadWraper::new_std("a,b\nx".as_bytes());
        CsvHeaderReader { len: 2 }.read_header(&mut r, &sep("\n")).unwrap();
        assert_eq!(r.read_char().unwrap(), 'x');
    }
}
