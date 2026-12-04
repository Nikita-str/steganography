//! Distributions for plots, ignored by default:
//! `cargo test --release --test stats -- --ignored --nocapture`, then
//! `python tests/out/plot_stats.py`.
//! Output (overwritten): `tests/out/stats.csv` (`case,kind,x,y`; case = `method/payload/mode`,
//! a PNG method is `name@cover`); the stego images `tests/out/stats_imgs/<method>/` (`cover.png`,
//! `<payload>_<mode>.png`) for the bit plane pictures.
//! Covers: `tests/imgs/sky_02_512.png` (noisy) and `tests/out/test_pic_01.png` (local, if any).
//! Payload `zero` / `text` (a real text, so a plain one has its byte structure), mode `plain` /
//! `white`. Kinds: `byte_bit` (ones ratio per bit index in a byte), `block_ones` (ones per
//! 1024-bit block), `autocorr` (lag 1..=64), PNG only: `hist_cover`, `hist_stego` (channel
//! values), `diff` (stego - cover), `plane_cover`, `plane_stego` (ones ratio per bit plane).

use std::fmt::Write as _;
use std::path::PathBuf;

use image::RgbImage;
use steganography::MsgType;
use steganography::header::MainHeader;
use steganography::keystream::{DATA_STREAM, KeystreamRegistry, random_seed};
use steganography::payload::{PayloadSrc, StreamFiller};
use steganography::png::algo::{AvgSum, Delta, LessSign};
use steganography::stats::{BitSeq, plane_ones, raw_stream, value_hist};
use steganography::stego::{Cursor, HideSession, Hider, MethodParams, Revealer};
use steganography::text::csv::{CsvSepInfo, S3Csv};
use steganography::text::price::{FracVariation, PricePostfixInfo};
use steganography::text::s3_rw_ty::{S3CtorsRW, S3Type};
use steganography::text::str_writer::WriterFmt;
use steganography::text::time::TimeFormat;
use steganography::text::{RepeatChar, RepeatConstTypo};

const BLOCK: u64 = 1024;
const MAX_LAG: u64 = 64;
/// An upper bound of the header bits (the capacity left for the data).
const HEADER_BITS: u64 = 16 * 8;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn text() -> String {
    std::fs::read_to_string(root().join("txt/Dostoevsky_Idiot.txt")).unwrap()
}

fn payload(kind: &str, len: usize) -> Vec<u8> {
    match kind {
        "zero" => vec![0; len],
        _ => text().into_bytes().into_iter().cycle().take(len).collect(),
    }
}

/// One carrier, the whole payload.
fn hide_one<H: Hider + MethodParams>(
    header: H,
    method: H,
    data: &[u8],
    white: bool,
    cover: &H::Cover,
    stego: &mut H::Stego,
) {
    let seed = random_seed();
    let mut ks = StreamFiller::keyed(&KeystreamRegistry::DEFAULT, &seed, DATA_STREAM);
    let (mut r, mut rng) = (data, StreamFiller::default());
    let mut src = PayloadSrc::new(&mut r, &mut rng);
    if white {
        src = src.with_whitening(&mut ks);
    }
    let len = data.len() as u64;
    let mut s =
        HideSession::new(&MainHeader, header, method, MsgType::File, len).unwrap();
    assert!(s.next(&mut src, cover, stego).unwrap().is_break());
}

#[derive(Default)]
struct Dump {
    csv: String,
}

impl Dump {
    fn rows(&mut self, case: &str, kind: &str, xy: impl IntoIterator<Item = (f64, f64)>) {
        for (x, y) in xy {
            writeln!(self.csv, "{case},{kind},{x},{y}").unwrap();
        }
    }

    fn bits(&mut self, case: &str, raw: &[u8]) {
        let seq = BitSeq::from_bytes(raw);
        let ratio = seq.slot_ones_ratio(8).into_iter().enumerate();
        self.rows(case, "byte_bit", ratio.map(|(i, r)| (i as f64, r)));
        let blocks = seq.block_ones(BLOCK).into_iter().enumerate();
        self.rows(case, "block_ones", blocks.map(|(i, n)| (i as f64, n as f64)));
        let corr = seq.autocorr(MAX_LAG).into_iter().enumerate();
        self.rows(case, "autocorr", corr.map(|(i, r)| (i as f64 + 1.0, r)));
        println!(
            "{case:<32} {:>9} bits  ones {:.4}  max sigma {:>9.2}",
            seq.len(),
            seq.ones_ratio(),
            seq.max_sigma(MAX_LAG)
        );
    }

    fn imgs(&mut self, case: &str, cover: &RgbImage, stego: &RgbImage) {
        let hist = |img: &RgbImage| value_hist(img.as_raw()).into_iter().enumerate();
        self.rows(case, "hist_cover", hist(cover).map(|(v, n)| (v as f64, n as f64)));
        self.rows(case, "hist_stego", hist(stego).map(|(v, n)| (v as f64, n as f64)));
        let mut diff = [0u64; 511];
        for (a, b) in cover.iter().zip(stego.iter()) {
            diff[(*b as i32 - *a as i32 + 255) as usize] += 1;
        }
        let diff = diff.into_iter().enumerate().filter(|(_, n)| *n > 0);
        self.rows(case, "diff", diff.map(|(d, n)| (d as f64 - 255.0, n as f64)));
        let planes = |img: &RgbImage| plane_ones(img.as_raw()).into_iter().enumerate();
        self.rows(case, "plane_cover", planes(cover).map(|(k, r)| (k as f64, r)));
        self.rows(case, "plane_stego", planes(stego).map(|(k, r)| (k as f64, r)));
    }

    fn save(self) {
        let dir = root().join("out");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stats.csv"), format!("case,kind,x,y\n{}", self.csv))
            .unwrap();
    }
}

const MODES: [(&str, bool); 2] = [("plain", false), ("white", true)];
const PAYLOADS: [&str; 2] = ["zero", "text"];

/// `(name, image)`; the second one is local (not in git), skipped if missing.
fn covers() -> Vec<(&'static str, RgbImage)> {
    let paths = [("sky_02", "imgs/sky_02_512.png"), ("pic_01", "out/test_pic_01.png")];
    let open =
        |(name, path): (_, &str)| Some((name, image::open(root().join(path)).ok()?));
    paths
        .into_iter()
        .filter_map(open)
        .map(|(n, img)| (n, img.to_rgb8()))
        .collect()
}

/// The payload fills each cover after the header.
fn png_cases<H>(
    dump: &mut Dump,
    covers: &[(&str, RgbImage)],
    name: &str,
    (header, method): (H, H),
    header_slots: u64,
    raw: impl Fn(&RgbImage, &RgbImage) -> Vec<u8>,
) where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams + Copy,
{
    for (cover_name, cover) in covers {
        let name = format!("{name}@{cover_name}");
        let dir = root().join("out/stats_imgs").join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        cover.save(dir.join("cover.png")).unwrap();
        let cap = method
            .capacity_bits(&(), cover, &Cursor { slot: header_slots })
            .unwrap();
        for kind in PAYLOADS {
            let data = payload(kind, cap as usize / 8);
            for (mode, white) in MODES {
                let mut stego = cover.clone();
                hide_one(header, method, &data, white, &(), &mut stego);
                let case = format!("{name}/{kind}/{mode}");
                dump.bits(&case, &raw(cover, &stego)[..data.len()]);
                dump.imgs(&case, cover, &stego);
                stego.save(dir.join(format!("{kind}_{mode}.png"))).unwrap();
            }
        }
    }
}

fn raw_of<R>(header: R) -> impl Fn(&RgbImage, &RgbImage) -> Vec<u8>
where
    R: Revealer<Cover = (), Stego = RgbImage> + MethodParams,
{
    move |_, img| raw_stream(&MainHeader, &header, &(), img).unwrap()
}

fn s3_csv() -> S3Csv<WriterFmt<String>> {
    let mut csv = S3Csv::new(S3CtorsRW::new(), CsvSepInfo::new_std()).unwrap();
    let postfix = PricePostfixInfo::new_empty();
    let price = S3Type::new_price_float(2, 3, postfix, FracVariation::HighNum);
    csv.add_column("id", S3Type::new_id(21, 2, 1)).unwrap();
    csv.add_column("price", price).unwrap();
    csv.add_column("time", S3Type::new_time(TimeFormat::HMS)).unwrap();
    csv
}

fn text_cases(dump: &mut Dump) {
    let cover = text();
    let rc =
        RepeatChar::<RepeatConstTypo>::new(5, RepeatConstTypo::new('.', ' ')).unwrap();
    let cap = rc
        .capacity_bits(&cover, &Vec::new(), &Cursor { slot: HEADER_BITS })
        .unwrap();
    let csv = s3_csv();
    for kind in PAYLOADS {
        let data = payload(kind, cap as usize / 8 - 1);
        for (mode, white) in MODES {
            let mut out = vec![];
            hide_one(rc, rc, &data, white, cover.as_str(), &mut out);
            let stego = String::from_utf8(out).unwrap();
            let raw = raw_stream(&MainHeader, &rc, cover.as_str(), &stego).unwrap();
            dump.bits(&format!("repeat_char_f5/{kind}/{mode}"), &raw[..data.len()]);
        }

        let data = payload(kind, 64 << 10);
        for (mode, white) in MODES {
            let mut out = WriterFmt::new(String::new());
            hide_one(&csv, &csv, &data, white, &(), &mut out);
            let stego = out.take_inner();
            let raw = raw_stream(&MainHeader, &&csv, &(), stego.as_str()).unwrap();
            dump.bits(&format!("s3_id_price_time/{kind}/{mode}"), &raw[..data.len()]);
        }
    }
}

#[test]
#[ignore]
fn stats_dump() {
    let (mut dump, covers) = (Dump::default(), covers());
    let delta_raw = |cover: &RgbImage, img: &RgbImage| {
        raw_stream(&MainHeader, &Delta::header(), cover, img).unwrap()
    };
    let delta = (Delta::header(), Delta::new(2).unwrap());
    png_cases(&mut dump, &covers, "delta_b2", delta, HEADER_BITS, delta_raw);

    let avg_sum = (AvgSum::header(), AvgSum::new(2, 4).unwrap());
    let slots =
        HEADER_BITS / AvgSum::HEADER_BITS as u64 * AvgSum::HEADER_CHUNK_SIZE as u64;
    let raw = raw_of(AvgSum::header());
    png_cases(&mut dump, &covers, "avg_sum_b2_c4", avg_sum, slots, raw);

    for (name, gray, bits) in [("less_sign_b1", false, 1), ("less_sign_b2_gray", true, 2)]
    {
        let less_sign = (LessSign::header(gray), LessSign::new(bits, gray).unwrap());
        let raw = raw_of(LessSign::header(gray));
        png_cases(&mut dump, &covers, name, less_sign, HEADER_BITS, raw);
    }

    text_cases(&mut dump);
    dump.save();
}
