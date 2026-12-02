use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage};

use super::*;
use crate::png::prelude::*;
use crate::prelude::*;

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
    let hider = LessSignHider {
        msg: MSG.to_vec(),
        ty: MsgType::Txt,
        initial_img: inputs,
        modified_img: ImgPaths::new(outputs.clone()),
        bits,
        gray,
    };
    hider.transmute_msg().hide().unwrap();

    let revealer = LessSignRevealer { modified_img: outputs, save_path: None };
    let (msg, ty) = revealer.reveal().unwrap();
    assert_eq!(msg, MSG);
    assert_eq!(ty as u8, MsgType::Txt as u8);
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
