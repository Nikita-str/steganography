use super::*;
use crate::text::s3::{S3Reader, S3WriterInfo, S3WriterRand};
use crate::text::str_reader::StrReadWraper;
use crate::text::str_writer::WriterFmt;
use rand::rng;

#[test]
pub fn test_txt_rw() {
    let v = vec![
        "Abobus",
        "Autobus",
        "Bus",
        "Busy",
        "Dinosaurs",
        "Agrosaurus",
        "Triceratops",
        "TRex",
        "Diplodocus",
        "Brontosaurus",
        "Stegosaurus",
        "Streptococcus",
    ];

    let mut var = TxtVariation::new(12);
    var.add_str_iter(v.iter().copied());

    let mut w = var.clone().seal_w();
    let mut r = var.seal_r(IsValidChar::Eng(IsValidCharEng::new_any()), Some(9));

    for x in 0..=11 {
        let mut rng = rng();
        let mut str = WriterFmt::new(String::new());
        w.write(x, &mut str, &mut rng).unwrap();

        let mut str = StrReadWraper::new_std(str.as_bytes());
        let y = r.read(&mut str).unwrap();
        assert_eq!(x, y);
    }
}

#[test]
pub fn test_txt_rw_reduced_s3() {
    let v = [
        "Allosaurus",
        "Brachiosaurus",
        "Compsognathus",
        "Deinonychus",
        "Einiosaurus",
        "Fabrosaurus",
        "Gallimimus",
        "Hadrosaurus",
        "Iguanodon",
    ];

    let mut rng = rng();
    for s3 in [2, 3, 4, 5, 8] {
        let mut var = TxtVariation::new(v.len());
        var.add_str_iter(v);
        var.set_s3(s3);

        let mut w = var.clone().seal_w();
        let mut r = var.seal_r(IsValidChar::Eng(IsValidCharEng::new_any()), None);

        for _ in 0..20 {
            for x in 0..s3 as u64 {
                let mut str = WriterFmt::new(String::new());
                w.write(x, &mut str, &mut rng).unwrap();

                let mut str = StrReadWraper::new_std(str.as_bytes());
                assert_eq!(x, r.read(&mut str).unwrap());
            }
        }
    }
}

#[test]
pub fn test_txt_bit_once() {
    let mut txt_var = TxtVariation::new(10);
    txt_var.add_str_iter(["A", "B", "C"]);
    let x = txt_var.seal_w();
    assert_eq!(2, x.bits_once());

    let mut txt_var = TxtVariation::new(10);
    txt_var.add_str_iter(["A", "B", "C", "D"]);
    let x = txt_var.seal_w();
    assert_eq!(2, x.bits_once());

    let mut txt_var = TxtVariation::new(10);
    txt_var.add_str_iter(["A", "B", "C", "D", "E"]);
    let x = txt_var.seal_w();
    assert_eq!(3, x.bits_once());
}

#[test]
pub fn test_txt_enum() {
    let v = vec![
        "Abobus",
        "Autobus",
        "Bus",
        "Busy",
        "Dinosaurs",
        "Agrosaurus",
        "Triceratops",
        "T-Rexus",
        "Diplodocus",
        "Brontosaurus",
        "Stegosaurus",
        "Streptococcus",
    ];
    let mut expect = Vec::with_capacity(2);

    let mut rng = rng();
    let str = String::with_capacity(10);
    let mut str = WriterFmt::new(str);

    for s3 in [7, 12, 3, 5] {
        let mut var = TxtVariation::new(12);
        var.add_str_iter(v.iter().copied());
        var.set_s3(s3);
        let mut var = var.seal_w();

        for x in 0..100u32 {
            str.clear();

            let x = x % s3;
            var.write(x as u64, &mut str, &mut rng).unwrap();

            let s = str.as_ref();
            let i = x as usize;
            expect.clear();
            for j in 0.. {
                let i = i + j * s3 as usize;
                if i < v.len() {
                    expect.push(v[i]);
                } else {
                    break
                }
            }

            assert!(
                expect.contains(&s.as_str()),
                "{x} --> {s:?}   expect in: {expect:?}"
            );
        }
    }
}

#[test]
pub fn test_txt_unknown_without_default() {
    let mut var = TxtVariation::new(2);
    var.add_str_iter(["Alpha", "Beta"]);
    var.set_s3(2);
    let mut r = var.seal_r(IsValidChar::Eng(IsValidCharEng::new_any()), None);

    let mut s = "Gamma";
    let err = S3Reader::<&str>::read(&mut r, &mut s).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
pub fn test_is_valid_char_clone_dyn() {
    let inner = IsValidChar::Eng(IsValidCharEng::new_lower());
    let mut x = IsValidChar::Dyn(Box::new(inner)).clone();
    assert!(x.is_valid('a'));
    assert!(!x.is_valid('A'));

    let mut boxed = x.clone_boxed();
    assert!(boxed.is_valid('z'));
    assert!(!boxed.is_valid('1'));
}

#[test]
pub fn test_txt_rw_big_ratio() {
    let mut rng = rng();
    for (n, s3) in [(511u32, 2u32), (512, 2), (1000, 3), (700, 2)] {
        let mut var = TxtVariation::new(n as usize);
        var.add_string_iter((0..n).map(|i| {
            let c = |x: u32| (b'a' + (x % 26) as u8) as char;
            [c(i / 676), c(i / 26), c(i)].iter().collect()
        }));
        var.set_s3(s3);

        let mut w = var.clone().seal_w();
        let mut r = var.seal_r(IsValidChar::Eng(IsValidCharEng::new_any()), None);
        for _ in 0..200 {
            for x in 0..s3 as u64 {
                let mut str = WriterFmt::new(String::new());
                w.write(x, &mut str, &mut rng).unwrap();

                let mut str = StrReadWraper::new_std(str.as_bytes());
                assert_eq!(x, r.read(&mut str).unwrap());
            }
        }
    }
}
