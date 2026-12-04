use super::{CsvSepInfo, S3Csv};
use crate::header::MainHeader;
use crate::keystream::{DATA_STREAM, KeystreamRegistry, random_seed};
use crate::payload::{PayloadDst, PayloadSrc, StreamFiller};
use crate::stats::{BitSeq, raw_stream};
use crate::stego::{HideSession, RevealSession};
use crate::text::price::{FracVariation, PricePostfixInfo};
use crate::text::s3::{RngMinimal, S3Reader, S3WriterInfo, S3WriterRand};
use crate::text::s3_rw_ty::{
    S3CtorRW, S3CtorsRW, S3DynReader, S3DynWriter, S3Text, S3Type,
};
use crate::text::str_reader::StrReadWraper;
use crate::text::str_writer::{WriteExt, WriterFmt};
use crate::text::time::TimeFormat;
use crate::text::txt_enum::{IsValidChar, IsValidCharEng, TxtVariation};
use crate::{Error, MsgType};
use rand::rng;

type TestW = WriterFmt<String>;
type TestRng = rand::rngs::ThreadRng;
type TestCsv = S3Csv<TestW>;
type Sep = (&'static str, char);

const STD_SEP: Sep = ("\n", ',');

fn make_ctors() -> S3CtorsRW<TestW> {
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
        "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India",
    ]);
    reduced.set_s3(4);
    ctors.add_txt_var(2, reduced, eng());

    const WORDS: [&str; 8] =
        ["red", "green", "blue", "cyan", "gray", "pink", "teal", "gold"];
    for k in 2..=WORDS.len() {
        let mut var = TxtVariation::new(k);
        var.add_str_iter(WORDS[..k].iter().copied());
        ctors.add_txt_var(RADIX_VAR + k as u16, var, eng());
    }

    ctors.add_ctor(CONST_ID, Box::new(ConstCtor));
    ctors
}

/// `var_id` of a word enum with `s3 = k` is `RADIX_VAR + k` (`k` in `2..=8`).
const RADIX_VAR: u16 = 100;

fn radix(k: u16) -> S3Type {
    S3Type::new_dyn_txt_variation(RADIX_VAR + k, None)
}

/// A user field with `s3 = 1` (no data): always `const`.
const CONST_ID: u32 = 7;
struct ConstCtor;
struct ConstField;

impl S3WriterInfo for ConstField {
    fn bits_once(&self) -> u8 {
        0
    }

    fn s3_once(&self) -> u64 {
        1
    }
}

impl S3WriterRand<TestW> for ConstField {
    type Error = std::io::Error;

    fn write(
        &mut self,
        _: u64,
        w: &mut TestW,
        _: &mut dyn RngMinimal,
    ) -> std::io::Result<()> {
        w.write_str("const")
    }
}

impl<'a> S3Reader<S3Text<'a>> for ConstField {
    type Error = std::io::Error;

    fn read(&mut self, r: &mut S3Text<'a>) -> std::io::Result<u64> {
        match &*r.read_while(|c| c.is_ascii_alphabetic(), true)? {
            "const" => Ok(0),
            _ => Err(std::io::ErrorKind::InvalidData.into()),
        }
    }
}

impl S3CtorRW<TestW> for ConstCtor {
    fn ctor_reader(&self, _: &[u8]) -> S3DynReader {
        Box::new(ConstField)
    }

    fn ctor_writer(&self, _: &[u8]) -> S3DynWriter<TestW> {
        Box::new(ConstField)
    }
}

fn konst() -> S3Type {
    S3Type::new_dyn(CONST_ID, vec![])
}

fn make_csv(types: impl IntoIterator<Item = S3Type>, sep: &Sep) -> TestCsv {
    let mut csv = S3Csv::new(make_ctors(), CsvSepInfo::new(sep.0, sep.1)).unwrap();
    types.into_iter().for_each(|ty| csv.add_column("col", ty).unwrap());
    csv
}

fn csv_hide(csv: &TestCsv, data: &[u8]) -> String {
    let mut out = WriterFmt::new(String::new());
    let mut filler = StreamFiller::default();
    csv.hide_all(&mut &data[..], &mut out, &mut filler).unwrap();
    out.take_inner()
}

fn csv_reveal(csv: &TestCsv, text: &str) -> crate::Result<Vec<u8>> {
    let mut w = vec![];
    csv.reveal_all(&mut text.as_bytes(), &mut w)?;
    Ok(w)
}

/// Hide → reveal; the last record must carry data (no extra fully fake record).
/// # Returns
/// Trailing garbage bytes.
fn check_roundtrip(csv: &TestCsv, end: &str, data: &[u8]) -> Result<usize, String> {
    let n = data.len();
    let text = csv_hide(csv, data);
    let got = csv_reveal(csv, &text).map_err(|err| format!("reveal error {err:?}"))?;
    if got.len() < n || got[..n] != data[..] {
        return Err(format!("wrong data (got len {})", got.len()))
    }

    let records: Vec<&str> = text.split_terminator(end).collect();
    if n > 0 && records.len() > 2 {
        let cut = records[..records.len() - 1].join(end) + end;
        if let Ok(cut) = csv_reveal(csv, &cut) {
            if cut.len() >= n && cut[..n] == data[..] {
                return Err("extra record".into())
            }
        }
    }
    Ok(got.len() - n)
}

#[test]
fn test_csv() {
    let mut rng = rng();
    let mut tests = vec![
        "Давай".to_string().into_bytes(),
        vec![0b1111_1111; 42],
        vec![0b1111_1101; 42],
        vec![0b1010_0101; 42],
        "Давай проверим этот текст, что ли?".to_string().into_bytes(),
    ];
    for len in [3, 17, 25, 67, 129, 255, 997, 1023, 9999, 1024 * 25] {
        tests.push((0..len).map(|_| rng.r8()).collect());
    }

    let price = || {
        S3Type::new_price_float(
            2,
            3,
            PricePostfixInfo::new_empty(),
            FracVariation::HighNum,
        )
    };
    let sigs = || {
        let time = S3Type::new_time;
        [
            vec![
                ("prod_id", S3Type::new_id(21, 2, 1)),
                ("price", price()),
                ("time", time(TimeFormat::HMS)),
            ],
            vec![("prod_id", S3Type::new_id(1, 1, 0)), ("time", time(TimeFormat::HMS))],
            vec![
                ("user_id", S3Type::new_id(13, 2, 1)),
                ("time_a", time(TimeFormat::HMSMill)),
                ("time_b", time(TimeFormat::HMSMill)),
                ("value", S3Type::new_price_int(3, 2, PricePostfixInfo::new_0(1))),
                ("amount", S3Type::new_int_num(3, false)),
            ],
            vec![
                ("lvl", S3Type::new_dyn_txt_variation(1, None)),
                ("type", S3Type::new_dyn_txt_variation(0, None)),
            ],
        ]
    };

    for test in &tests {
        for sig in sigs() {
            let mut csv = S3Csv::new(make_ctors(), CsvSepInfo::new_std()).unwrap();
            sig.into_iter()
                .for_each(|(name, ty)| csv.add_column(name, ty).unwrap());
            let text = csv_hide(&csv, test);
            let got = csv_reveal(&csv, &text).unwrap();
            assert_eq!(test, &got[..test.len()]);
            assert!(got.len() <= test.len() + 16);
        }
    }
}

#[test]
#[ignore = "example: prints the cover CSV, run with `--ignored --nocapture`"]
fn example_csv_hide_reveal() {
    let data = "let mut rng = rand::rng();\nrng.random_range(0..10);";
    let price = S3Type::new_price_float(
        2,
        3,
        PricePostfixInfo::new_empty(),
        FracVariation::HighNum,
    );
    let mut csv = S3Csv::new(make_ctors(), CsvSepInfo::new_std()).unwrap();
    csv.add_column("prod_id", S3Type::new_id(21, 2, 1)).unwrap();
    csv.add_column("price", price).unwrap();
    csv.add_column("time", S3Type::new_time(TimeFormat::HMS)).unwrap();
    csv.add_column("color", S3Type::new_dyn_txt_variation(103, None))
        .unwrap();

    let text = csv_hide(&csv, data.as_bytes());
    let revealed = csv_reveal(&csv, &text).unwrap();
    let (payload, tail) = revealed.split_at(data.len());

    println!("### hidden ({} bytes):\n{data}\n", data.len());
    println!(
        "### cover CSV ({} bytes, efficiency {:.4}):\n{text}",
        text.len(),
        csv.efficiency()
    );
    println!("### revealed:\n{}\n", String::from_utf8_lossy(payload));
    println!("### random tail ({} bytes, no length yet): {tail:?}", tail.len());

    assert_eq!(data.as_bytes(), payload);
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
            (S3Type::new_id(start, hide, post), format!("Id({start}, {hide}, {post})"))
        }
        4 => {
            let (len, zeroed) = (rng.r8_range(1..=6), rng.r8() & 1 == 0);
            (S3Type::new_int_num_rev(len, zeroed), format!("IntNumRev({len}, {zeroed})"))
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

            let mut sr = StrReadWraper::new_std(s.as_bytes());
            match r.read(&mut sr) {
                Ok(y) if y == x => {}
                res => failures.push(format!("{desc}: x={x} -> {s:?} -> {res:?}")),
            }
        }
    }

    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn test_csv_random() {
    let mut rng = rng();
    let seps = [("\n", ','), ("\n", ';'), ("\r\n", ','), ("\n", '|'), ("\r\n", '\t')];
    let mut failures = vec![];
    let mut max_garbage = 0;

    for _ in 0..400 {
        let mut types = vec![];
        let mut descs = vec![];
        for _ in 0..rng.r8_range(1..=6) {
            let (ty, desc) = rand_s3_type(&mut rng);
            types.push(ty);
            descs.push(desc);
        }
        let sep = &seps[rng.r8_range(0..=(seps.len() - 1) as u8) as usize];
        let n = rng.r64_range_excl(0..3000) as usize;
        let data: Vec<u8> = (0..n).map(|_| rng.r8()).collect();
        let ctx = format!("n={n}, sep={sep:?}, sig=[{}]", descs.join(", "));

        match check_roundtrip(&make_csv(types, sep), sep.0, &data) {
            Ok(garbage) => max_garbage = max_garbage.max(garbage),
            Err(err) => failures.push(format!("{err}: {ctx}")),
        }
    }

    println!("max trailing garbage bytes: {max_garbage}");
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

/// Small / prime radices, big fields (a chunk product overflows `u64`), `s3 = 1` columns.
#[test]
fn test_csv_edge_radices() {
    let num = |len, zeroed| S3Type::new_int_num(len, zeroed);
    let sigs = || -> Vec<(&str, Vec<S3Type>)> {
        vec![
            ("[2]", vec![radix(2)]),
            ("[3]", vec![radix(3)]),
            ("[3, 7]", vec![radix(3), radix(7)]),
            ("[2, 2, 2]", vec![radix(2), radix(2), radix(2)]),
            ("[4, 4]", vec![radix(4), radix(4)]),
            ("[7, 3, 5]", vec![radix(7), radix(3), radix(5)]),
            ("[8, 6, 5]", vec![radix(8), radix(6), radix(5)]),
            ("[10^18]", vec![num(18, true)]),
            ("[10^18, 10^17]", vec![num(18, true), num(17, false)]),
            ("[3, 10^18, 5]", vec![radix(3), num(18, false), radix(5)]),
            ("[10^18, 7, 10^18]", vec![num(18, true), radix(7), num(18, true)]),
            ("[1, 3]", vec![konst(), radix(3)]),
            ("[3, 1]", vec![radix(3), konst()]),
            ("[1, 2, 1]", vec![konst(), radix(2), konst()]),
            ("[1, 10^18, 1, 1]", vec![konst(), num(18, true), konst(), konst()]),
        ]
    };

    let mut rng = rng();
    let mut failures = vec![];
    for n in [0, 1, 2, 7, 8, 9, 63, 64, 65, 300] {
        for _ in 0..4 {
            for (desc, types) in sigs() {
                let data: Vec<u8> = (0..n).map(|_| rng.r8()).collect();
                if let Err(err) = check_roundtrip(&make_csv(types, &STD_SEP), "\n", &data)
                {
                    failures.push(format!("{err}: n={n}, sig={desc}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn test_csv_efficiency_fixed() {
    let eff = |types: Vec<S3Type>| make_csv(types, &STD_SEP).efficiency();
    assert_eq!(eff(vec![]), 0.0);
    assert_eq!(eff(vec![konst(), konst()]), 0.0);
    assert_eq!(eff(vec![radix(2)]), 1.0);
    assert_eq!(eff(vec![radix(4), konst(), radix(8)]), 1.0);
    // 3^40 = 2^63.4: 63 bits per 40 fields
    let expected = 63.0 / (40.0 * 3f64.log2());
    assert!((eff(vec![radix(3)]) - expected).abs() < 1e-12);
    assert!((eff(vec![konst(), radix(3), konst()]) - expected).abs() < 1e-12);
}

/// `efficiency` vs the payload bits per `Σ log2(s3)` of a real cover text.
#[test]
fn test_csv_efficiency_measured() {
    let mut rng = rng();
    let ctors = make_ctors();
    let mut failures = vec![];
    for _ in 0..20 {
        let mut types = vec![];
        let mut descs = vec![];
        for _ in 0..rng.r8_range(1..=6) {
            let (ty, desc) = rand_s3_type(&mut rng);
            types.push(ty);
            descs.push(desc);
        }
        let record_bits: f64 = types
            .iter()
            .map(|ty| (ty.to_dyn_writer(&ctors).s3_once() as f64).log2())
            .sum();
        let csv = make_csv(types, &STD_SEP);
        let data: Vec<u8> = (0..16_000).map(|_| rng.r8()).collect();
        let records = csv_hide(&csv, &data).lines().count() - 1;

        let cap = records as f64 * record_bits;
        let measured = (data.len() * 8) as f64 / cap;
        // the last chunk & record, <= 1 bit per chunk before the cycle
        let tol = (64.0 + 2.0 * record_bits + csv.columns() as f64) / cap;
        let eff = csv.efficiency();
        // println!("eff = {:.2}%  :  [{}]", eff * 100., descs.join(", "));
        if (measured - eff).abs() > tol {
            failures.push(format!(
                "eff={eff:.5}, measured={measured:.5}, tol={tol:.5}, sig=[{}]",
                descs.join(", ")
            ));
        }
    }
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

fn is_schema_err<T>(res: crate::Result<T>) -> bool {
    matches!(res, Err(Error::InvalidS3Schema(_)))
}

#[test]
fn test_csv_invalid_schema() {
    assert!(is_schema_err(S3Csv::<TestW>::new(make_ctors(), CsvSepInfo::new("", ','))));

    let mut filler = StreamFiller::default();
    for types in [vec![], vec![konst()], vec![konst(), konst()]] {
        let csv = make_csv(types, &STD_SEP);
        let mut out = WriterFmt::new(String::new());
        assert!(is_schema_err(csv.hide_all(&mut &[1u8][..], &mut out, &mut filler)));
        assert!(is_schema_err(csv_reveal(&csv, "col\nconst\n")));
    }
}

#[test]
fn test_csv_reveal_invalid_text() {
    let types = || vec![S3Type::new_time(TimeFormat::HM), radix(3)];
    let csv = make_csv(types(), &STD_SEP);
    let text = csv_hide(&csv, &[0xA5; 40]);

    // a cut record, a value out of s3, garbage
    let cut = &text[..text.trim_end().rfind(',').unwrap()];
    for bad in
        [cut, "col,col\n25:00,red\n", "col,col\n12:00;red\n", "col,col\n\u{1F600}\n"]
    {
        assert!(csv_reveal(&csv, bad).is_err(), "{bad:?}");
    }
    // a lost line end at the text end is fine
    assert_eq!(
        csv_reveal(&csv, text.trim_end()).unwrap(),
        csv_reveal(&csv, &text).unwrap()
    );
    assert!(csv_reveal(&csv, "").unwrap().is_empty());
}

/// `HideSession` / `RevealSession` + `MainHeader`: the exact length, segments inside a record;
/// whitened data (the last digit of a chunk takes the hider randomness).
#[test]
fn test_csv_session() {
    let mut rng = rng();
    let sigs = || {
        [
            vec![S3Type::new_id(10, 2, 0)],
            vec![S3Type::new_time(TimeFormat::HMS), radix(3), konst()],
            vec![S3Type::new_int_num(18, true), radix(7), S3Type::new_int_num(18, false)],
        ]
    };
    for n in [0, 1, 5, 16, 17, 100, 1000] {
        for csv in sigs().map(|types| make_csv(types, &STD_SEP)) {
            let data: Vec<u8> = (0..n).map(|_| rng.r8()).collect();
            let seed = random_seed();
            let keyed =
                || StreamFiller::keyed(&KeystreamRegistry::DEFAULT, &seed, DATA_STREAM);
            let (mut filler, mut ks) = (StreamFiller::default(), keyed());
            let mut r = &data[..];
            let mut src = PayloadSrc::new(&mut r, &mut filler).with_whitening(&mut ks);
            let mut out = WriterFmt::new(String::new());
            let mut hs =
                HideSession::new(&MainHeader, &csv, &csv, MsgType::File, n as u64)
                    .unwrap();
            assert!(hs.next(&mut src, &(), &mut out).unwrap().is_break());
            hs.finish(&mut src).unwrap();
            let text = out.take_inner();

            let (mut got, mut ks) = (vec![], keyed());
            let mut dst = PayloadDst::new(&mut got).with_whitening(&mut ks);
            let mut rs = RevealSession::new(MainHeader, &csv);
            assert!(rs.next(&mut dst, &(), &text).unwrap().is_break());
            assert_eq!(rs.finish(dst).unwrap(), Some(MsgType::File));
            assert_eq!(got, data, "n={n}");
        }
    }
}

/// The `Id` prefix keeps growing across the header and the data segments.
#[test]
fn test_csv_session_id_continues() {
    let csv = make_csv([S3Type::new_id(10, 2, 0)], &STD_SEP);
    let data = [0x5Au8; 64];
    let mut filler = StreamFiller::default();
    let mut r = &data[..];
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let mut out = WriterFmt::new(String::new());
    let mut hs = HideSession::new(&MainHeader, &csv, &csv, MsgType::Txt, 64).unwrap();
    assert!(hs.next(&mut src, &(), &mut out).unwrap().is_break());

    let prefixes: Vec<u64> = out
        .lines()
        .skip(1)
        .map(|id| id[..id.len() - 2].parse().unwrap())
        .collect();
    assert!(prefixes.windows(2).all(|w| w[0] < w[1]), "{prefixes:?}");
}

/// Zero payload: whitened, the digit bits look random; plain, they are zeros.
#[test]
fn test_csv_white_balance() {
    let types = [S3Type::new_time(TimeFormat::HMS), radix(3), radix(8), konst()];
    let csv = make_csv(types, &STD_SEP);
    let (data, seed) = (vec![0; 4096], random_seed());
    for white in [true, false] {
        let mut ks = StreamFiller::keyed(&KeystreamRegistry::DEFAULT, &seed, DATA_STREAM);
        let (mut r, mut filler) = (&data[..], StreamFiller::default());
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        if white {
            src = src.with_whitening(&mut ks);
        }
        let len = data.len() as u64;
        let mut hs =
            HideSession::new(&MainHeader, &csv, &csv, MsgType::File, len).unwrap();
        let mut out = WriterFmt::new(String::new());
        assert!(hs.next(&mut src, &(), &mut out).unwrap().is_break());
        let text = out.take_inner();

        let raw = raw_stream(&MainHeader, &&csv, &(), text.as_str()).unwrap();
        let raw = &raw[..data.len()];
        match white {
            true => assert!(BitSeq::from_bytes(raw).max_sigma(64) < 6.0),
            false => assert!(raw.iter().all(|b| *b == 0)),
        }
    }
}
