//! Perf baseline, ignored by default:
//! `cargo test --release --test perf -- --ignored --nocapture`.
//! Results: `tests/out/perf_<case>_<release|debug>.txt` (overwritten on each run).
//! Cases run one by one (`LOCK`), so parallel tests do not distort the timings.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use image::{Rgb, RgbImage};
use rand::RngCore;
use steganography::payload::{Filler, PayloadDst, PayloadSrc, RngFiller, ZeroFiller};
use steganography::png::ImgPaths;
use steganography::png::algo::{
    AvgSum, Delta, LessSign, hide_imgs, reveal_imgs, reveal_imgs_with_covers,
};
use steganography::reader::ConstBufReader;
use steganography::stego::{
    HideSession, Hider, MethodParams, PlainHeader, RevealSession, Revealer,
};
use steganography::text::csv::{CsvReader, CsvWriter};
use steganography::text::price::{FracVariation, PricePostfixInfo};
use steganography::text::s3::{S3Full, S3FullReader};
use steganography::text::s3_rw_ty::{S3CtorsRW, S3Signature, S3Type};
use steganography::text::str_reader::StrReadWraper;
use steganography::text::str_writer::WriterFmt;
use steganography::text::time::TimeFormat;
use steganography::text::{RepeatCharHider, RepeatCharRevealer, RepeatConstTypo};
use steganography::writer::IterByteWriter;
use steganography::{MsgType, Result};

static LOCK: Mutex<()> = Mutex::new(());

const MIB: f64 = (1 << 20) as f64;

fn profile() -> &'static str {
    if cfg!(debug_assertions) { "debug" } else { "release" }
}

fn rand_bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0; n];
    rand::rng().fill_bytes(&mut v);
    v
}

struct Report {
    case: &'static str,
    text: String,
}
impl Report {
    fn new(case: &'static str) -> Self {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let text = format!("# perf_{case} ({}), unix time {secs}\n", profile());
        Self { case, text }
    }

    /// Runs `f` `reps` times; logs min / median time and the throughput of `bytes`.
    fn measure<T>(
        &mut self,
        name: &str,
        bytes: usize,
        reps: usize,
        mut f: impl FnMut() -> T,
    ) -> T {
        let mut times = Vec::with_capacity(reps);
        let mut last = None;
        for _ in 0..reps {
            let start = Instant::now();
            let res = std::hint::black_box(f());
            times.push(start.elapsed());
            last = Some(res);
        }
        times.sort();
        self.log(name, bytes, times[0], times[times.len() / 2]);
        last.unwrap()
    }

    fn log(&mut self, name: &str, bytes: usize, min: Duration, med: Duration) {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let mib_s = bytes as f64 / MIB / min.as_secs_f64();
        let line = format!(
            "{name:<32} {:>9} KiB  min {:>10.2} ms  med {:>10.2} ms  {mib_s:>9.2} MiB/s",
            bytes / 1024,
            ms(min),
            ms(med),
        );
        println!("{line}");
        self.text.push_str(&line);
        self.text.push('\n');
    }

    fn note(&mut self, note: &str) {
        println!("{note}");
        writeln!(self.text, "{note}").unwrap();
    }

    fn save(self) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("out");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("perf_{}_{}.txt", self.case, profile()));
        std::fs::write(path, self.text).unwrap();
    }
}

/// Hide side: old `IterByteWriter` vs `PayloadSrc`; reveal side: old `ConstBufReader` vs
/// `PayloadDst`; over a plain channel buffer. Plus `RngFiller`.
#[test]
#[ignore]
fn perf_bits() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut report = Report::new("bits");
    let msg = rand_bytes(4 << 20);

    for bits in [1u8, 2, 4, 8] {
        let mut chans = rand_bytes(msg.len() * 8 / bits as usize);
        let low = u8::MAX >> (8 - bits);
        let keep = !low;

        report.measure(&format!("payload_src bits={bits}"), msg.len(), 3, || {
            let mut r = &msg[..];
            let mut filler = ZeroFiller;
            let mut src = PayloadSrc::new(&mut r, &mut filler);
            for ch in chans.iter_mut() {
                let (v, real) = src.take(bits).unwrap();
                if real == 0 {
                    break
                }
                *ch = (*ch & keep) | v as u8;
            }
        });

        let got =
            report.measure(&format!("payload_dst bits={bits}"), msg.len(), 3, || {
                let mut out = Vec::with_capacity(msg.len());
                let mut dst = PayloadDst::new(&mut out);
                for &ch in &chans {
                    let _ = dst.put((ch & low) as u64, bits).unwrap();
                }
                dst.finish().unwrap();
                out
            });
        assert!(got == msg, "payload bits={bits}: roundtrip mismatch");

        // bits = 8 is not covered: `SingleByteWriter` / `ConstBufReader` mask overflows
        if bits == 8 {
            continue
        }
        report.measure(&format!("iter_byte_writer bits={bits}"), msg.len(), 3, || {
            let mut w = IterByteWriter::new(msg.iter().copied(), bits);
            for ch in chans.iter_mut() {
                let done = w.write_bits(|v| {
                    *ch = (*ch & keep) | v;
                    true
                });
                if done {
                    break
                }
            }
        });

        let got = report.measure(
            &format!("const_buf_reader bits={bits}"),
            msg.len(),
            3,
            || {
                let mut r = ConstBufReader::new(msg.len(), bits);
                r.read_while_can(&mut chans.iter().copied(), |it| Some(it.next()? & low));
                r.take_buf()
            },
        );
        assert!(got == msg, "bits={bits}: roundtrip mismatch");
    }

    let mut filler = RngFiller::new(rand::rng());
    for n in [1u8, 7, 64] {
        let calls = (msg.len() * 8).div_ceil(n as usize);
        report.measure(&format!("rng_filler n={n}"), msg.len(), 3, || {
            (0..calls).fold(0u64, |acc, _| acc ^ filler.bits(n))
        });
    }
    report.save();
}

fn noisy_img(w: u32, h: u32) -> RgbImage {
    let noise = rand_bytes((w * h * 3) as usize);
    RgbImage::from_fn(w, h, |x, y| {
        let i = ((x + y * w) * 3) as usize;
        let base = [(x * 255 / w) as u8, (y * 255 / h) as u8, ((x + y) % 256) as u8];
        Rgb(std::array::from_fn(|c| base[c].saturating_add(noise[i + c] % 24)))
    })
}

fn png_hide<H>(header: H, method: H, msg: &[u8], inits: Vec<String>, mods: Vec<String>)
where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
{
    let mut r = msg;
    let mut filler = RngFiller::new(rand::rng());
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let (len, mods) = (msg.len() as u64, ImgPaths::new(mods));
    hide_imgs(header, method, &mut src, len, MsgType::Txt, &inits, &mods).unwrap();
}

/// Public png hide / reveal (with file io); `png_io` is open + save alone, for the io share.
#[test]
#[ignore]
fn perf_png() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut report = Report::new("png");
    const SIDE: u32 = 1024;
    const REPS: usize = 5;

    let dir = std::env::temp_dir().join("stego_perf_png");
    std::fs::create_dir_all(&dir).unwrap();
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let input = path("in.png");
    let output = path("out.png");
    noisy_img(SIDE, SIDE).save(&input).unwrap();

    // AvgSum (bits 2, chunk 4) fits 192 KiB in 1024x1024
    let msg = rand_bytes(128 << 10);
    let raw = (SIDE * SIDE * 3) as usize;
    report.note(&format!("image {SIDE}x{SIDE}, msg {} KiB", msg.len() / 1024));

    report.measure("png_io (open + save)", raw, REPS, || {
        image::open(&input).unwrap().to_rgb8().save(&output).unwrap();
    });

    let inits = || vec![input.clone()];
    let mods = || vec![output.clone()];
    let reveal = |f: &dyn Fn(PayloadDst) -> Result<MsgType>| {
        let mut got = vec![];
        assert_eq!(f(PayloadDst::new(&mut got)).unwrap(), MsgType::Txt);
        got
    };

    report.measure("delta hide bits=2", msg.len(), REPS, || {
        png_hide(Delta::header(), Delta::new(2).unwrap(), &msg, inits(), mods())
    });
    let got = report.measure("delta reveal bits=2", msg.len(), REPS, || {
        reveal(&|dst| reveal_imgs_with_covers(Delta::header(), &inits(), &mods(), dst))
    });
    assert!(got == msg, "delta: roundtrip mismatch");

    report.measure("avg_sum hide bits=2 chunk=4", msg.len(), REPS, || {
        png_hide(AvgSum::header(), AvgSum::new(2, 4).unwrap(), &msg, inits(), mods())
    });
    let got = report.measure("avg_sum reveal bits=2 chunk=4", msg.len(), REPS, || {
        reveal(&|dst| reveal_imgs(|_| AvgSum::header(), &mods(), dst))
    });
    assert!(got == msg, "avg_sum: roundtrip mismatch");

    for gray in [false, true] {
        let name = |op: &str| {
            format!("less_sign {op} bits=2{}", if gray { " gray" } else { "" })
        };
        report.measure(&name("hide"), msg.len(), REPS, || {
            png_hide(
                LessSign::header(gray),
                LessSign::new(2, gray).unwrap(),
                &msg,
                inits(),
                mods(),
            )
        });
        let got = report.measure(&name("reveal"), msg.len(), REPS, || {
            let header = |img: &_| LessSign::header(LessSign::detect_gray(img));
            reveal(&|dst| reveal_imgs(header, &mods(), dst))
        });
        assert!(got == msg, "less_sign gray={gray}: roundtrip mismatch");
    }

    let _ = std::fs::remove_dir_all(&dir);
    report.save();
}

fn mem_hide<H>(header: H, method: H, msg: &[u8], img: &mut RgbImage)
where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
{
    let len = msg.len() as u64;
    let mut s =
        HideSession::new(&PlainHeader, header, method, MsgType::Txt, len).unwrap();
    let mut r = msg;
    let mut filler = RngFiller::new(rand::rng());
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    assert!(s.next(&mut src, &(), img).unwrap().is_break());
    s.finish(&mut src).unwrap();
}

fn mem_reveal<R>(header: R, cover: &R::Cover, img: &RgbImage) -> Vec<u8>
where
    R: Revealer<Stego = RgbImage> + MethodParams,
    R::Cover: Sized,
{
    let mut got = vec![];
    let mut dst = PayloadDst::new(&mut got);
    let mut s = RevealSession::new(PlainHeader, header);
    assert!(s.next(&mut dst, cover, img).unwrap().is_break());
    assert_eq!(s.finish(dst).unwrap(), MsgType::Txt);
    got
}

/// Hide (with a cover clone) and reveal of one in-memory image.
fn mem_case<M>(
    report: &mut Report,
    name: &str,
    (header, method): (M, M),
    msg: &[u8],
    cover: &RgbImage,
    reveal_cover: &<M as Revealer>::Cover,
) where
    M: Hider<Cover = (), Stego = RgbImage>
        + Revealer<Stego = RgbImage>
        + MethodParams
        + Copy,
    <M as Revealer>::Cover: Sized,
{
    const REPS: usize = 20;
    let stego = report.measure(&format!("{name} hide"), msg.len(), REPS, || {
        let mut img = cover.clone();
        mem_hide(header, method, msg, &mut img);
        img
    });
    let got = report.measure(&format!("{name} reveal"), msg.len(), REPS, || {
        mem_reveal(header, reveal_cover, &stego)
    });
    assert!(got == msg, "{name}: roundtrip mismatch");
}

/// Png methods without file io: the method cost alone (hide includes a cover clone).
#[test]
#[ignore]
fn perf_png_mem() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut report = Report::new("png_mem");
    const SIDE: u32 = 1024;

    let cover = noisy_img(SIDE, SIDE);
    let msg = rand_bytes(128 << 10);
    let raw = (SIDE * SIDE * 3) as usize;
    report.note(&format!("image {SIDE}x{SIDE}, msg {} KiB", msg.len() / 1024));
    report.measure("cover clone", raw, 20, || cover.clone());

    let r = &mut report;
    let delta = (Delta::header(), Delta::new(2).unwrap());
    mem_case(r, "delta bits=2", delta, &msg, &cover, &cover);
    let avg_sum = (AvgSum::header(), AvgSum::new(2, 4).unwrap());
    mem_case(r, "avg_sum bits=2 chunk=4", avg_sum, &msg, &cover, &());
    let avg_sum = (AvgSum::header(), AvgSum::new(4, 8).unwrap());
    mem_case(r, "avg_sum bits=4 chunk=8", avg_sum, &msg, &cover, &());
    for gray in [false, true] {
        let name = format!("less_sign bits=2{}", if gray { " gray" } else { "" });
        let less_sign = (LessSign::header(gray), LessSign::new(2, gray).unwrap());
        mem_case(r, &name, less_sign, &msg, &cover, &());
    }
    report.save();
}

type PerfCtors =
    S3CtorsRW<std::io::Cursor<Vec<u8>>, WriterFmt<String>, rand::rngs::ThreadRng>;

/// S3 csv in memory: data → text → data.
#[test]
#[ignore]
fn perf_s3_csv() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut report = Report::new("s3_csv");
    let data = rand_bytes(1 << 20);
    let ctors = PerfCtors::new();

    let mut sig = S3Signature::new();
    sig.add_s3_type(S3Type::new_id(21, 2, 1));
    sig.add_s3_type(S3Type::new_price_float(
        2,
        3,
        PricePostfixInfo::new_empty(),
        FracVariation::HighNum,
    ));
    sig.add_s3_type(S3Type::new_time(TimeFormat::HMS));

    let mut rng = rand::rng();
    let text = report.measure("csv hide (id, price, time)", data.len(), 3, || {
        let mut csv = CsvWriter::new_std();
        sig.iter_writers(&ctors).for_each(|ty| csv.add_column_str("col", ty));
        let mut out = WriterFmt::new(String::with_capacity(data.len() * 4));
        let mut read = &data[..];
        let mut s3full = S3Full::new(&mut read, &mut out, &mut rng).unwrap();
        csv.write_all(&mut s3full).unwrap();
        out.take_inner()
    });
    report.note(&format!(
        "text {} KiB ({:.2}x data)",
        text.len() / 1024,
        text.len() as f64 / data.len() as f64
    ));

    let got = report.measure("csv reveal (id, price, time)", data.len(), 3, || {
        let mut csv = CsvReader::new_std();
        sig.iter_readers(&ctors).for_each(|ty| csv.add_column(ty));
        let mut r =
            StrReadWraper::new_std(std::io::Cursor::new(text.as_bytes().to_vec()));
        let mut w = Vec::with_capacity(data.len() + 64);
        let mut s3full = S3FullReader::new(&mut r, &mut w);
        csv.read_all(&mut s3full).unwrap();
        w
    });
    assert!(
        got.len() >= data.len() && got[..data.len()] == data[..],
        "s3 csv: roundtrip mismatch"
    );
    report.save();
}

/// RepeatChar over a long real text (`tests/txt/Dostoevsky_Idiot.txt`).
#[test]
#[ignore]
fn perf_repeat_char() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut report = Report::new("repeat_char");
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/txt/Dostoevsky_Idiot.txt");
    let init = std::fs::read_to_string(path).unwrap();
    const BIT_FREQ: usize = 5;
    let msg = rand_bytes(16 << 10);
    report.note(&format!(
        "init {} KiB ({} chars), bit_freq {BIT_FREQ}, msg {} KiB",
        init.len() / 1024,
        init.chars().count(),
        msg.len() / 1024
    ));

    let modified = report.measure("repeat_char hide", msg.len(), 3, || {
        let typo = RepeatConstTypo::new('.', ' ');
        RepeatCharHider::new_ref(&init, &msg, BIT_FREQ, typo).hide().unwrap()
    });
    let got = report.measure("repeat_char reveal", msg.len(), 3, || {
        let revealer = RepeatCharRevealer {
            initial: Cow::Borrowed(&init),
            modified: Cow::Borrowed(&modified),
            bit_freq: BIT_FREQ,
            with_header: false,
        };
        revealer.reveal().unwrap()
    });
    assert!(got == msg, "repeat_char: roundtrip mismatch");
    report.save();
}
