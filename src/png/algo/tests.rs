use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage};
use rand::{Rng, RngExt};

use super::*;
use crate::header::{Header, HeaderData, MainHeader};
use crate::keystream::{DATA_STREAM, KeystreamRegistry, Seed};
use crate::payload::{PayloadDst, PayloadSrc, StreamFiller};
use crate::png::prelude::*;
use crate::prelude::*;
use crate::stats::{BitSeq, raw_stream};
use crate::stego::{Cursor, HideSession, Hider, MethodParams, RevealSession, Revealer};

const MSG: &[u8] = b"Roundtrip message for the png methods: 0123456789!";
/// The in-memory roundtrips are whitened, the file ones are plain.
const SEED: Seed = [7; 32];

fn keyed() -> StreamFiller<Box<dyn crate::keystream::Keystream>> {
    StreamFiller::keyed(&KeystreamRegistry::DEFAULT, &SEED, DATA_STREAM)
}

fn tmp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("stego_png_algo_tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_imgs(dir: &Path, n: u32, w: u32, h: u32) -> (Vec<String>, Vec<String>) {
    let mut inputs = vec![];
    let mut outputs = vec![];
    for i in 0..n {
        let img = RgbImage::from_fn(w, h, |x, y| {
            let k = x + y * w + i * 1000;
            Rgb([(k * 7 % 256) as u8, (k * 31 % 251) as u8, (x * 13 + y * 3) as u8])
        });
        let input = dir.join(format!("in{i}.png")).to_str().unwrap().to_string();
        img.save(&input).unwrap();
        inputs.push(input);
        outputs.push(dir.join(format!("out{i}.png")).to_str().unwrap().to_string());
    }
    (inputs, outputs)
}

fn test_img(name: &str) -> RgbImage {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/imgs").join(name);
    image::open(path).unwrap().to_rgb8()
}

fn hide_files<H>(
    name: &str,
    n: u32,
    w: u32,
    header: H,
    method: H,
) -> (Vec<String>, Vec<String>)
where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
{
    let dir = tmp_dir(name);
    let (inputs, outputs) = make_imgs(&dir, n, w, w);
    let mut r = MSG;
    let mut filler = StreamFiller::default();
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let modified = ImgPaths::new(outputs.clone());
    let len = MSG.len() as u64;
    hide_imgs(header, method, &mut src, len, MsgType::Txt, &inputs, &modified).unwrap();
    (inputs, outputs)
}

fn check_revealed(msg: &[u8], ty: Result<Option<MsgType>>) {
    assert_eq!(ty.unwrap(), Some(MsgType::Txt));
    assert_eq!(msg, MSG);
}

fn delta_files(name: &str, n: u32, w: u32, bits: u8) {
    let (inputs, outputs) =
        hide_files(name, n, w, Delta::header(), Delta::new(bits).unwrap());
    let mut msg = vec![];
    let dst = PayloadDst::new(&mut msg);
    let ty = reveal_imgs_with_covers(Delta::header(), &inputs, &outputs, dst);
    check_revealed(&msg, ty);
}

fn avg_sum_files(name: &str, n: u32, w: u32, bits: u8, chunk_size: u8) {
    let method = AvgSum::new(bits, chunk_size).unwrap();
    let (_, outputs) = hide_files(name, n, w, AvgSum::header(), method);
    let mut msg = vec![];
    let ty = reveal_imgs(|_| AvgSum::header(), &outputs, PayloadDst::new(&mut msg));
    check_revealed(&msg, ty);
}

fn less_sign_files(name: &str, n: u32, w: u32, bits: u8, gray: bool) {
    let method = LessSign::new(bits, gray).unwrap();
    let (_, outputs) = hide_files(name, n, w, LessSign::header(gray), method);
    let mut msg = vec![];
    let header = |img: &_| LessSign::header(LessSign::detect_gray(img));
    let ty = reveal_imgs(header, &outputs, PayloadDst::new(&mut msg));
    check_revealed(&msg, ty);
}

/// Whitened; the number of used images; `None`: capacity exceeded.
fn hide_mem<H>(header: H, method: H, data: &[u8], imgs: &mut [RgbImage]) -> Option<usize>
where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
{
    hide_mem_with(header, method, data, imgs, true)
}

fn hide_mem_with<H>(
    header: H,
    method: H,
    data: &[u8],
    imgs: &mut [RgbImage],
    white: bool,
) -> Option<usize>
where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams,
{
    let len = data.len() as u64;
    let mut s =
        HideSession::new(&MainHeader, header, method, MsgType::File, len).unwrap();
    let mut r = data;
    let (mut filler, mut ks) = (StreamFiller::default(), keyed());
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    if white {
        src = src.with_whitening(&mut ks);
    }
    let mut used = 0;
    for img in imgs.iter_mut() {
        used += 1;
        if s.next(&mut src, &(), img).unwrap().is_break() {
            break
        }
    }
    match s.finish(&mut src) {
        Ok(()) => Some(used),
        Err(Error::CapacityExceeded { .. }) => None,
        Err(err) => panic!("{err:?}"),
    }
}

fn reveal_mem<R>(header: R, covers: &[R::Cover], imgs: &[RgbImage]) -> Vec<u8>
where
    R: Revealer<Stego = RgbImage> + MethodParams,
    R::Cover: Sized,
{
    let (mut out, mut ks) = (vec![], keyed());
    let mut dst = PayloadDst::new(&mut out).with_whitening(&mut ks);
    let mut s = RevealSession::new(MainHeader, header);
    for (cover, img) in covers.iter().zip(imgs) {
        if s.next(&mut dst, cover, img).unwrap().is_break() {
            break
        }
    }
    assert_eq!(s.finish(dst).unwrap(), Some(MsgType::File));
    out
}

/// Noisy, or (with `bounds`) also flat / only `0` and `255`.
fn random_img(rng: &mut impl Rng, bounds: bool) -> RgbImage {
    let (w, h) = (rng.random_range(12..40), rng.random_range(12..40));
    let flat = [0, u8::MAX, rng.random()][rng.random_range(0..3)];
    match rng.random_range(0..if bounds { 4 } else { 1 }) {
        1 => RgbImage::from_pixel(w, h, Rgb([flat; 3])),
        2 => RgbImage::from_fn(w, h, |_, _| {
            Rgb(std::array::from_fn(|_| if rng.random() { u8::MAX } else { 0 }))
        }),
        _ => RgbImage::from_fn(w, h, |_, _| Rgb(rng.random())),
    }
}

fn random_case(rng: &mut impl Rng, bounds: bool) -> (Vec<u8>, Vec<RgbImage>) {
    let mut data = vec![0; rng.random_range(0..300)];
    rng.fill_bytes(&mut data);
    let imgs = (0..rng.random_range(1..4)).map(|_| random_img(rng, bounds)).collect();
    (data, imgs)
}

fn assert_untouched_after(imgs: &[RgbImage], orig: &[RgbImage], used: usize) {
    assert!(imgs[used..] == orig[used..], "the images after the last one are untouched");
}

#[test]
fn test_less_sign_random_in_memory() {
    let mut rng = rand::rng();
    for _ in 0..200 {
        let (bits, gray) = (rng.random_range(1..=MAX_BIT_PER_CHAN), rng.random());
        let method = LessSign::new(bits, gray).unwrap();
        let (data, mut imgs) = random_case(&mut rng, false);
        let orig = imgs.clone();
        let Some(used) = hide_mem(LessSign::header(gray), method, &data, &mut imgs)
        else {
            continue
        };

        let keep = !((1u8 << bits) - 1);
        for (img, orig) in imgs[..used].iter().zip(&orig) {
            if gray {
                assert!(img.pixels().all(|p| p.0[0] == p.0[1] && p.0[0] == p.0[2]));
            } else {
                assert!(img.iter().zip(orig.iter()).all(|(a, b)| a & keep == b & keep));
            }
        }
        assert_untouched_after(&imgs, &orig, used);

        let header = LessSign::header(LessSign::detect_gray(&imgs[0]));
        assert_eq!(reveal_mem(header, &vec![(); used], &imgs[..used]), data);
    }
}

#[test]
fn test_delta_random_in_memory() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let bits = rng.random_range(1..=MAX_BIT_PER_CHAN);
        let (data, mut imgs) = random_case(&mut rng, true);
        let orig = imgs.clone();
        let method = Delta::new(bits).unwrap();
        let Some(used) = hide_mem(Delta::header(), method, &data, &mut imgs) else {
            continue
        };

        // no wrap-around past `0` / `255`
        let max = (1u8 << bits) - 1;
        for (img, orig) in imgs[..used].iter().zip(&orig) {
            assert!(img.iter().zip(orig.iter()).all(|(a, b)| a.abs_diff(*b) <= max));
        }
        assert_untouched_after(&imgs, &orig, used);

        assert_eq!(reveal_mem(Delta::header(), &orig[..used], &imgs[..used]), data);
    }
}

/// Each chunk moves in one direction by less than `2^bits` in total.
fn check_avg_sum_chunks(a: &[u8], b: &[u8], chunk_size: u8, bits: u8) {
    let chunks = a
        .chunks_exact(chunk_size as usize)
        .zip(b.chunks_exact(chunk_size as usize));
    for (ca, cb) in chunks {
        let up = ca.iter().zip(cb).any(|(x, y)| y > x);
        let down = ca.iter().zip(cb).any(|(x, y)| y < x);
        assert!(!(up && down), "{ca:?} -> {cb:?}");
        let total: u32 = ca.iter().zip(cb).map(|(x, y)| x.abs_diff(*y) as u32).sum();
        assert!(total < 1 << bits, "{ca:?} -> {cb:?}");
    }
}

#[test]
fn test_avg_sum_random_in_memory() {
    let mut rng = rand::rng();
    for _ in 0..300 {
        let bits = rng.random_range(1..=AvgSum::MAX_BITS);
        let chunk_size = rng.random_range(1..=AvgSum::MAX_CHUNK_SIZE);
        let (data, mut imgs) = random_case(&mut rng, true);
        let orig = imgs.clone();
        let method = AvgSum::new(bits, chunk_size).unwrap();
        let header = HeaderData {
            len_bits: data.len() as u64 * 8,
            ty: Some(MsgType::File),
            params: method.to_params().unwrap(),
        };
        let header_bits = MainHeader.to_bytes(&header).unwrap().len() * 8;
        let header_chans = header_bits.div_ceil(AvgSum::HEADER_BITS as usize)
            * AvgSum::HEADER_CHUNK_SIZE as usize;
        let Some(used) = hide_mem(AvgSum::header(), method, &data, &mut imgs) else {
            continue
        };

        for (i, (img, orig)) in imgs[..used].iter().zip(&orig).enumerate() {
            let start = if i == 0 {
                let (hb, hc) = (AvgSum::HEADER_BITS, AvgSum::HEADER_CHUNK_SIZE);
                check_avg_sum_chunks(
                    &orig.as_raw()[..header_chans],
                    &img.as_raw()[..header_chans],
                    hc,
                    hb,
                );
                header_chans
            } else {
                0
            };
            check_avg_sum_chunks(
                &orig.as_raw()[start..],
                &img.as_raw()[start..],
                chunk_size,
                bits,
            );
        }
        assert_untouched_after(&imgs, &orig, used);

        assert_eq!(reveal_mem(AvgSum::header(), &vec![(); used], &imgs[..used]), data);
    }
}

fn random_data(len: usize) -> Vec<u8> {
    let mut data = vec![0; len];
    rand::rng().fill_bytes(&mut data);
    data
}

fn assert_balanced(up: usize, total: usize) {
    let frac = up as f64 / total as f64;
    assert!(total > 10_000 && (0.48..0.52).contains(&frac), "up {up} of {total}");
}

/// The direction is random where both directions fit (was: always towards the middle).
#[test]
fn test_delta_direction_unbiased() {
    let cover = test_img("sky_01_256.png");
    let header_chans = MainHeader.max_size() * 8 / Delta::HEADER_BITS as usize;
    let bits = 2;
    let data = random_data((cover.len() - header_chans) * bits as usize / 8);
    let mut imgs = [cover.clone()];
    let used = hide_mem(Delta::header(), Delta::new(bits).unwrap(), &data, &mut imgs);
    assert_eq!(used, Some(1));

    let (mut up, mut total) = (0, 0);
    for (a, b) in cover.iter().zip(imgs[0].iter()).skip(header_chans) {
        let d = a.abs_diff(*b);
        if d != 0 && *a >= d && *a <= u8::MAX - d {
            total += 1;
            up += (b > a) as usize;
        }
    }
    assert_balanced(up, total);
    assert_eq!(reveal_mem(Delta::header(), std::slice::from_ref(&cover), &imgs), data);
}

/// The direction follows the data (the smaller shift), not the brightness.
#[test]
fn test_avg_sum_direction_unbiased() {
    let cover = test_img("sky_10b_512.png");
    let header_chans = MainHeader.max_size() * 8 / AvgSum::HEADER_BITS as usize
        * AvgSum::HEADER_CHUNK_SIZE as usize;
    let (bits, chunk_size) = (4, 4);
    let chunks = (cover.len() - header_chans) / chunk_size;
    let data = random_data(chunks * bits / 8);
    let mut imgs = [cover.clone()];
    let method = AvgSum::new(bits as u8, chunk_size as u8).unwrap();
    assert_eq!(hide_mem(AvgSum::header(), method, &data, &mut imgs), Some(1));

    let sum = |c: &[u8]| c.iter().map(|x| *x as i32).sum::<i32>();
    let pairs = cover.as_raw()[header_chans..]
        .chunks_exact(chunk_size)
        .zip(imgs[0].as_raw()[header_chans..].chunks_exact(chunk_size));
    let (mut up, mut total) = (0, 0);
    for (a, b) in pairs {
        let free = a.iter().all(|x| (8..=u8::MAX - 8).contains(x));
        if free && sum(a) != sum(b) {
            total += 1;
            up += (sum(b) > sum(a)) as usize;
        }
    }
    assert_balanced(up, total);
    assert_eq!(reveal_mem(AvgSum::header(), &[()], &imgs), data);
}

/// A message across two real images.
#[test]
fn test_real_imgs_roundtrip() {
    let covers = [test_img("sky_01_256.png"), test_img("sky_10b_512.png")];
    let data = random_data(covers[0].len() / 8 + 1000);

    let mut imgs = covers.clone();
    let used = hide_mem(Delta::header(), Delta::new(1).unwrap(), &data, &mut imgs);
    assert_eq!(used, Some(2));
    assert_eq!(reveal_mem(Delta::header(), &covers, &imgs), data);

    let mut imgs = covers.clone();
    let method = AvgSum::new(1, 1).unwrap();
    assert_eq!(hide_mem(AvgSum::header(), method, &data, &mut imgs), Some(2));
    assert_eq!(reveal_mem(AvgSum::header(), &[(), ()], &imgs), data);
}

#[test]
fn test_less_sign_params() {
    assert!(matches!(LessSign::new(0, false), Err(Error::InvalidBits(0))));
    assert!(matches!(LessSign::new(5, true), Err(Error::InvalidBits(5))));
    for (bits, gray) in [(1, false), (4, true), (3, true)] {
        let m = LessSign::new(bits, gray).unwrap();
        assert_eq!(LessSign::from_params(&m.to_params().unwrap()).unwrap(), m);
    }
    let mut params = LessSign::new(2, false).unwrap().to_params().unwrap();
    params.push(1);
    assert!(matches!(LessSign::from_params(&params), Err(Error::InvalidHeader(_))));

    let res = HideSession::new(
        &MainHeader,
        LessSign::header(true),
        LessSign::header(false),
        MsgType::Txt,
        1,
    );
    assert!(matches!(res, Err(Error::SlotUnitMismatch)));
}

#[test]
fn test_delta_params() {
    assert!(matches!(Delta::new(0), Err(Error::InvalidBits(0))));
    assert!(matches!(Delta::new(5), Err(Error::InvalidBits(5))));
    for bits in 1..=MAX_BIT_PER_CHAN {
        let m = Delta::new(bits).unwrap();
        assert_eq!(Delta::from_params(&m.to_params().unwrap()).unwrap(), m);
    }
    let mut params = Delta::new(2).unwrap().to_params().unwrap();
    params.push(1);
    assert!(matches!(Delta::from_params(&params), Err(Error::InvalidHeader(_))));
}

#[test]
fn test_delta_reveal_size_mismatch() {
    let (cover, stego) = (RgbImage::new(4, 4), RgbImage::new(4, 5));
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    let res = Delta::header().reveal(&cover, &stego, &mut Cursor::default(), &mut dst);
    assert!(matches!(res, Err(Error::ImageInconsistentSize(4, 4, 4, 5))));
}

/// Delta reveal puts up to 64 bits at once: a limit (or a start) mid-word keeps `cur` exact.
#[test]
fn test_delta_reveal_limit_mid_word() {
    let mut rng = rand::rng();
    let cover = random_img(&mut rng, true);
    let stego = RgbImage::from_fn(cover.width(), cover.height(), |x, y| {
        Rgb(cover.get_pixel(x, y).0.map(|c| c ^ rng.random::<u8>()))
    });
    for bits in 1..=MAX_BIT_PER_CHAN {
        let delta = Delta::new(bits).unwrap();
        let mask = (1u8 << bits) - 1;
        let diffs = cover.iter().zip(stego.iter()).map(|(a, b)| a.abs_diff(*b) & mask);
        let all: Vec<u8> = diffs.collect();
        for start in [0, 1, 7, 33] {
            for limit in [0, 1, 7, 63, 64, 65, 129, 200] {
                let mut out = vec![];
                let mut dst = PayloadDst::new(&mut out);
                dst.set_limit(limit);
                let mut cur = Cursor { slot: start };
                let flow = delta.reveal(&cover, &stego, &mut cur, &mut dst).unwrap();
                assert!(flow.is_break());
                let slots = limit.div_ceil(bits as u64);
                assert_eq!(cur.slot, start + slots, "bits {bits}, limit {limit}");

                let (tail, tail_n) = dst.finish().unwrap();
                let mut expect = vec![];
                let mut expect_dst = PayloadDst::new(&mut expect);
                expect_dst.set_limit(limit);
                for d in &all[start as usize..(start + slots) as usize] {
                    let _ = expect_dst.put(*d as u64, bits).unwrap();
                }
                assert_eq!(expect_dst.finish().unwrap(), (tail, tail_n));
                assert_eq!(out, expect, "bits {bits}, limit {limit}");
            }
        }
    }
}

#[test]
fn test_avg_sum_params() {
    for (bits, chunk_size) in [(0, 8), (7, 8), (4, 0), (4, 65)] {
        let res = AvgSum::new(bits, chunk_size);
        assert!(
            matches!(res, Err(Error::InvalidAvgSumParams { .. })),
            "{bits} {chunk_size}"
        );
    }
    for (bits, chunk_size) in [(1, 1), (6, 64), (3, 5)] {
        let m = AvgSum::new(bits, chunk_size).unwrap();
        assert_eq!(AvgSum::from_params(&m.to_params().unwrap()).unwrap(), m);
    }
    let mut params = AvgSum::new(2, 4).unwrap().to_params().unwrap();
    params.push(1);
    assert!(matches!(AvgSum::from_params(&params), Err(Error::InvalidHeader(_))));
}

#[test]
fn test_delta_roundtrip() {
    delta_files("delta_one", 1, 40, 2);
    delta_files("delta_multi", 3, 12, 1);
}

#[test]
fn test_avg_sum_roundtrip() {
    avg_sum_files("avg_sum_one", 1, 40, 3, 4);
    avg_sum_files("avg_sum_multi", 3, 12, 2, 2);
}

#[test]
fn test_less_sign_roundtrip() {
    less_sign_files("less_sign_one", 1, 40, 2, false);
    less_sign_files("less_sign_multi", 3, 12, 1, false);
    less_sign_files("less_sign_gray_one", 1, 40, 3, true);
    less_sign_files("less_sign_gray_multi", 3, 12, 2, true);
}

/// Zero payload of the whole capacity after the header: whitened, the bits the method reads
/// look random; plain, they are zeros (so the check reads the right bits).
fn check_white_balance<H>(
    header: H,
    method: H,
    header_slots: u64,
    raw: impl Fn(&RgbImage) -> Vec<u8>,
) where
    H: Hider<Cover = (), Stego = RgbImage> + MethodParams + Copy + std::fmt::Debug,
{
    let cover = test_img("sky_01_256.png");
    let cap = method
        .capacity_bits(&(), &cover, &Cursor { slot: header_slots })
        .unwrap();
    let data = vec![0; (cap / 8) as usize];
    for white in [true, false] {
        let mut imgs = [cover.clone()];
        assert_eq!(hide_mem_with(header, method, &data, &mut imgs, white), Some(1));
        let raw = raw(&imgs[0]);
        assert!(raw.len() >= data.len(), "{method:?}");
        let seq = BitSeq::from_bytes(&raw);
        match white {
            true => assert!(seq.max_sigma(64) < 6.0, "{method:?}: {}", seq.max_sigma(64)),
            false => assert!(raw[..data.len()].iter().all(|b| *b == 0), "{method:?}"),
        }
    }
}

fn raw<R>(header: R) -> impl Fn(&RgbImage) -> Vec<u8>
where
    R: Revealer<Cover = (), Stego = RgbImage> + MethodParams,
{
    move |img| raw_stream(&MainHeader, &header, &(), img).unwrap()
}

#[test]
fn test_methods_white_balance() {
    for bits in 1..=MAX_BIT_PER_CHAN {
        let cover = test_img("sky_01_256.png");
        let delta_raw = |img: &RgbImage| {
            raw_stream(&MainHeader, &Delta::header(), &cover, img).unwrap()
        };
        check_white_balance(Delta::header(), Delta::new(bits).unwrap(), 128, delta_raw);
        for gray in [false, true] {
            let (header, method) =
                (LessSign::header(gray), LessSign::new(bits, gray).unwrap());
            check_white_balance(header, method, 128, raw(header));
        }
    }
    let header_chans =
        128 / AvgSum::HEADER_BITS as u64 * AvgSum::HEADER_CHUNK_SIZE as u64;
    for (bits, chunk_size) in [(1, 1), (2, 4), (3, 3), (6, 64)] {
        let method = AvgSum::new(bits, chunk_size).unwrap();
        check_white_balance(
            AvgSum::header(),
            method,
            header_chans,
            raw(AvgSum::header()),
        );
    }
}

/// One keystream through the carriers: the same cover twice with zero data gives different
/// bits in the second one.
#[test]
fn test_white_carriers_differ() {
    let cover = test_img("sky_01_256.png");
    let method = LessSign::new(1, false).unwrap();
    let data = vec![0; cover.len() / 8 * 2 - 64];
    let mut imgs = [cover.clone(), cover];
    assert_eq!(hide_mem(LessSign::header(false), method, &data, &mut imgs), Some(2));

    let first = raw_stream(&MainHeader, &LessSign::header(false), &(), &imgs[0]).unwrap();
    let mut second = vec![];
    let mut dst = PayloadDst::new(&mut second);
    let _ = method
        .reveal(&(), &imgs[1], &mut Cursor::default(), &mut dst)
        .unwrap();
    dst.finish().unwrap();
    let xor: Vec<_> = first.iter().zip(&second).map(|(a, b)| a ^ b).collect();
    assert!(BitSeq::from_bytes(&xor).max_sigma(64) < 6.0);
}
