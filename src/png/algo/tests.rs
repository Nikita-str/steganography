use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage};
use rand::{Rng, RngCore};

use super::*;
use crate::payload::{PayloadDst, PayloadSrc, RngFiller};
use crate::png::prelude::*;
use crate::prelude::*;
use crate::stego::{HideSession, MethodParams, PlainHeader, RevealSession};

const MSG: &[u8] = b"Roundtrip message for the png methods: 0123456789!";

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

fn delta(name: &str, n: u32, w: u32, bits: u8) {
    let dir = tmp_dir(name);
    let (inputs, outputs) = make_imgs(&dir, n, w, w);
    let hider = DeltaHider {
        msg: MSG.to_vec(),
        initial_img: inputs.clone(),
        modified_img: ImgPaths::new(outputs.clone()),
        bits,
        ty: MsgType::Txt,
    };
    hider.hide().unwrap();

    let revealer = DeltaRevealer {
        initial_img: inputs,
        modified_img: outputs,
        save_path: None,
        bits,
    };
    let (msg, ty) = revealer.reveal().unwrap();
    assert_eq!(msg, MSG);
    assert_eq!(ty as u8, MsgType::Txt as u8);
}

fn avg_sum(name: &str, n: u32, w: u32, bits_per_chunk: u8, chunk_size: u8) {
    let dir = tmp_dir(name);
    let (inputs, outputs) = make_imgs(&dir, n, w, w);
    let hider = AvgSumHider {
        msg: MSG.to_vec(),
        ty: MsgType::File,
        initial_img: inputs,
        modified_img: ImgPaths::new(outputs.clone()),
        bits_per_chunk,
        chunk_size,
    };
    hider.hide().unwrap();

    let revealer = AvgSumRevealer { modified_img: outputs, save_path: None };
    let (msg, ty) = revealer.reveal().unwrap();
    assert_eq!(msg, MSG);
    assert_eq!(ty as u8, MsgType::File as u8);
}

fn less_sign(name: &str, n: u32, w: u32, bits: u8, gray: bool) {
    let dir = tmp_dir(name);
    let (inputs, outputs) = make_imgs(&dir, n, w, w);
    let mut r = MSG;
    let mut filler = RngFiller::new(rand::rng());
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let (header, method) = (LessSign::header(gray), LessSign::new(bits, gray).unwrap());
    let modified = ImgPaths::new(outputs.clone());
    let len = MSG.len() as u64;
    hide_imgs(header, method, &mut src, len, MsgType::Txt, &inputs, &modified).unwrap();

    let mut msg = vec![];
    let header = |img: &_| LessSign::header(LessSign::detect_gray(img));
    let ty = reveal_imgs(header, &outputs, PayloadDst::new(&mut msg)).unwrap();
    assert_eq!(msg, MSG);
    assert_eq!(ty, MsgType::Txt);
}

fn noisy_img(rng: &mut impl Rng, w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |_, _| Rgb(rng.random()))
}

#[test]
fn test_less_sign_random_in_memory() {
    let mut rng = rand::rng();
    for _ in 0..200 {
        let (bits, gray) = (rng.random_range(1..=MAX_BIT_PER_CHAN), rng.random());
        let method = LessSign::new(bits, gray).unwrap();
        let mut data = vec![0; rng.random_range(0..300)];
        rng.fill_bytes(&mut data);
        let mut imgs = vec![];
        for _ in 0..rng.random_range(1..4) {
            let (w, h) = (rng.random_range(12..40), rng.random_range(12..40));
            imgs.push(noisy_img(&mut rng, w, h));
        }
        let orig = imgs.clone();

        let mut s = HideSession::new(
            &PlainHeader,
            LessSign::header(gray),
            method,
            MsgType::File,
            data.len() as u64,
        )
        .unwrap();
        let mut r = &data[..];
        let mut filler = RngFiller::new(rand::rng());
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        let mut used = 0;
        for img in &mut imgs {
            used += 1;
            if s.next(&mut src, &(), img).unwrap().is_break() {
                break
            }
        }
        if let Err(err) = s.finish(&mut src) {
            assert!(matches!(err, Error::CapacityExceeded { .. }), "{err:?}");
            continue
        }

        let keep = !((1u8 << bits) - 1);
        for (img, orig) in imgs[..used].iter().zip(&orig) {
            if gray {
                assert!(img.pixels().all(|p| p.0[0] == p.0[1] && p.0[0] == p.0[2]));
            } else {
                assert!(img.iter().zip(orig.iter()).all(|(a, b)| a & keep == b & keep));
            }
        }
        assert!(
            imgs[used..] == orig[used..],
            "the images after the last one are untouched"
        );

        let mut out = vec![];
        let mut dst = PayloadDst::new(&mut out);
        let header = LessSign::header(LessSign::detect_gray(&imgs[0]));
        let mut s = RevealSession::new(PlainHeader, header);
        for img in &imgs[..used] {
            if s.next(&mut dst, &(), img).unwrap().is_break() {
                break
            }
        }
        assert_eq!(s.finish(dst).unwrap(), MsgType::File);
        assert_eq!(out, data);
    }
}

#[test]
fn test_less_sign_params() {
    assert!(matches!(LessSign::new(0, false), Err(Error::InvalidBits(0))));
    assert!(matches!(LessSign::new(5, true), Err(Error::InvalidBits(5))));
    for (bits, gray) in [(1, false), (4, true), (3, true)] {
        let m = LessSign::new(bits, gray).unwrap();
        assert_eq!(LessSign::from_params(&m.to_params()).unwrap(), m);
    }
    let mut params = LessSign::new(2, false).unwrap().to_params();
    params[3] = 1;
    assert!(matches!(LessSign::from_params(&params), Err(Error::InvalidHeader(_))));

    let res = HideSession::new(
        &PlainHeader,
        LessSign::header(true),
        LessSign::header(false),
        MsgType::Txt,
        1,
    );
    assert!(matches!(res, Err(Error::SlotUnitMismatch)));
}

#[test]
fn test_delta_roundtrip() {
    delta("delta_one", 1, 40, 2);
    delta("delta_multi", 3, 12, 1);
}

#[test]
fn test_avg_sum_roundtrip() {
    avg_sum("avg_sum_one", 1, 40, 3, 4);
    avg_sum("avg_sum_multi", 3, 12, 2, 2);
}

#[test]
fn test_less_sign_roundtrip() {
    less_sign("less_sign_one", 1, 40, 2, false);
    less_sign("less_sign_multi", 3, 12, 1, false);
    less_sign("less_sign_gray_one", 1, 40, 3, true);
    less_sign("less_sign_gray_multi", 3, 12, 2, true);
}
