use rand::{Rng, RngExt};

use super::*;
use crate::header::{Header, HeaderWriter, MainHeader};
use crate::keystream::{DATA_STREAM, KeystreamRegistry, random_seed};
use crate::payload::{PayloadDst, PayloadSrc, StreamFiller};
use crate::prelude::*;
use crate::stats::{BitSeq, raw_stream};
use crate::stego::{Cursor, HideSession, Hider, MethodParams, RevealSession, Revealer};

const INIT: &str = "\
Наказанный сынок не успел подрасти\n\
Капризное весло отказалось грести\n\
Упрямый парашют не раскрылся в свой срок\n\
А залётный бумеранг посмел поверить в то, что мол —\n\
обратной дороги нет\n\
обратной дороги нет\n\
обратной дороги нет\n\
обратной дороги нет\n\
нет уж лучше ты послушай как впивается в ладони дождь\n\
слушай как по горлу пробегает мышь\n\
слушай как под сердцем возникает брешь\n\
как в желудке копошится зима\n\
как ползёт по позвоночнику землистый лишай\n\
как вливается в глазницы родниковый потоп\n\
как настырный одуванчик раздирает асфальт\n\
как ржавеют втихомолку потаённые прозрачные двери\n\
слушай как сквозь кожу прорастает рожь\n\
слушай как по горлу пробегает мышь\n\
слушай как в желудке пузырится смех\n\
слушай как спешит по гулким венам вдаль твоя\n\
сладкая радуга...\n\
звонкая радуга...\n\
как на яблоне на ветке созревает звезда\n\
крошечная поздняя милая ручная...\n\
слушай как блуждают по покинутым селениям\n\
шальные хороводы деревянных невест...
\n\
слушай как под сердцем колосится рожь\n\
слушай как по горлу пробегает мышь\n\
слушай как в желудке распухает ночь\n\
как вонзается в ладонь стебелёк
\n\
как лениво высыхает молоко на губах\n\
как ворочается в печени червивый клубок\n\
как шевелятся кузнечики в густом янтаре\n\
погружаясь в изнурительное бегство в никуда из ниоткуда...
\n\
вот и хорошо, вот и баиньки\n\
страшно безымянному заиньке\n\
под глазастыми заборами в удушливых потёмках\n\
своего замысловатого сырого нутра...\
";

/// Static dispatch of the stego writer; the session test covers `dyn Write`.
type Rc = RepeatChar<RepeatConstTypo, Vec<u8>>;

fn hide(rc: &Rc, cover: &str, msg: &[u8]) -> Result<String> {
    let mut out = vec![];
    rc.hide_all(cover, msg, &mut out, &mut StreamFiller::default())?;
    Ok(String::from_utf8(out).unwrap())
}

fn reveal<W: ?Sized>(
    rc: &RepeatChar<RepeatConstTypo, W>,
    cover: &str,
    stego: &str,
) -> Result<Vec<u8>> {
    let mut out = vec![];
    rc.reveal_all(cover, stego, &mut out)?;
    Ok(out)
}

fn typo() -> RepeatConstTypo {
    RepeatConstTypo::new('.', ' ')
}

#[test]
fn test_repeat_char_hide_reveal() -> Result<()> {
    let init_msg_pairs = [
        (INIT.to_owned(), "нет.", 23),
        (INIT.repeat(17 * 8 * 2 + 1), INIT, 17),
        (". ".repeat(2000), "прыг-скок", 5),
        (" ".repeat(900), "прыг-скок", 6),
        (" ".repeat(900 - 10), "прыг-скок", 6),
        (" ".repeat(900 - 12), "прыг-скок", 6),
        (" ".repeat(900 - 14), "прыг-скок", 6),
        (" ".repeat(900 - 15), "прыг-скок", 6),
        (".".repeat(2000), "прыг+скок", 7),
        ("x".repeat(16_500), "вот и хорошо, вот и баиньки", 42),
    ];

    for (init, msg, bit_freq) in init_msg_pairs {
        let rc = Rc::new(bit_freq, typo())?;
        let output = hide(&rc, &init, msg.as_bytes())?;
        assert_eq!(reveal(&rc, &init, &output)?, msg.as_bytes());
    }
    Ok(())
}

/// The message fills the capacity exactly; a tail shorter than a chunk (no room for the marker).
#[test]
fn test_repeat_char_full_capacity() -> Result<()> {
    let mut rng = rand::rng();
    for bit_freq in [5u16, 6, 9] {
        for tail in 0..bit_freq as usize + 3 {
            for len in [0, 1, 7] {
                let mut msg = vec![0; len];
                rng.fill_bytes(&mut msg);
                let cover = "ab ".repeat(len * 8 * bit_freq as usize + tail);
                let cover = &cover[..len * 8 * bit_freq as usize + tail];
                let rc = Rc::new(bit_freq, typo())?;
                let cap = rc.capacity_bits(cover, &Vec::new(), &Cursor::default());
                assert_eq!(cap, Some((len * 8 + tail / bit_freq as usize) as u64));

                let output = hide(&rc, cover, &msg)?;
                assert_eq!(reveal(&rc, cover, &output)?, msg);
            }
        }
    }
    Ok(())
}

#[test]
fn test_repeat_char_capacity_exceeded() -> Result<()> {
    let rc = Rc::new(5, typo())?;
    let cover = " ".repeat(5 * 8 * 3 - 1);
    let err = hide(&rc, &cover, b"abc");
    assert!(matches!(err, Err(Error::CapacityExceeded { bits_left: 1 })));
    Ok(())
}

/// `hide` stops at the carrier end, writes the whole text and takes exactly the capacity.
#[test]
fn test_repeat_char_hide_to_carrier_end() -> Result<()> {
    let rc = Rc::new(7, typo())?;
    let cover: String = INIT.chars().take(INIT.chars().count() / 3).collect();
    let cover = cover.as_str();
    let cap = rc.capacity_bits(cover, &Vec::new(), &Cursor::default()).unwrap();

    let mut msg = vec![0; cap as usize / 8 + 10];
    rand::rng().fill_bytes(&mut msg);
    let (mut r, mut filler) = (&msg[..], StreamFiller::default());
    let mut src = PayloadSrc::new(&mut r, &mut filler);
    let mut out = vec![];
    let mut cur = Cursor::default();
    let report = rc.hide(cover, &mut out, &mut cur, &mut src)?;
    assert_eq!(report.bits, cap);

    let stego = String::from_utf8(out).unwrap();
    assert_eq!(stego.chars().count() - cover.chars().count(), msg_ones(&msg, cap));

    let mut got = vec![];
    let mut dst = PayloadDst::new(&mut got);
    let flow = rc.reveal(cover, &stego, &mut Cursor::default(), &mut dst)?;
    assert!(flow.is_continue());
    let (tail, tail_n) = dst.finish()?;
    assert_eq!(got.len() as u64 * 8 + tail_n as u64, cap);
    assert_eq!(got, msg[..got.len()]);
    assert_eq!(tail, msg[got.len()] as u64 & ((1 << tail_n) - 1));
    Ok(())
}

fn msg_ones(msg: &[u8], bits: u64) -> usize {
    (0..bits as usize).filter(|i| msg[i / 8] >> (i % 8) & 1 == 1).count()
}

#[test]
fn test_repeat_char_small_freq() {
    for bit_freq in 0..MIN_BIT_FREQ {
        assert!(matches!(Rc::new(bit_freq, typo()), Err(Error::TooSmallBitFreq(_))));
    }
}

#[test]
fn test_repeat_char_incomplete_byte() -> Result<()> {
    // 3 chunks of `bit_freq` equal chars give 3 bits: not a whole byte
    let init = "x".repeat(15);
    let rc = Rc::new(5, typo())?;
    assert!(matches!(reveal(&rc, &init, &init), Err(Error::IncompleteByte)));

    // wrong `bit_freq` must not panic
    let init = " ".repeat(2000);
    let output = hide(&Rc::new(6, typo())?, &init, b"some msg")?;
    for bit_freq in MIN_BIT_FREQ..12 {
        let _ = reveal(&Rc::new(bit_freq, typo())?, &init, &output);
    }
    Ok(())
}

#[test]
fn test_repeat_char_params() -> Result<()> {
    for bit_freq in [MIN_BIT_FREQ, 300, u16::MAX] {
        let rc = Rc::new(bit_freq, RepeatConstTypo::default())?;
        assert_eq!(Rc::from_params(&rc.to_params()?)?, rc);
    }
    let mut params = Rc::new(5, typo())?.to_params()?;
    params.push(1);
    assert!(matches!(
        RepeatChar::<RepeatConstTypo>::from_params(&params),
        Err(Error::InvalidHeader(_))
    ));
    let mut w = HeaderWriter::new();
    w.varint(u16::MAX as u64 + 1)?;
    assert!(matches!(Rc::from_params(w.as_bytes()), Err(Error::InvalidHeader(_))));
    assert!(matches!(Rc::from_params(&[]), Err(Error::InvalidHeader(_))));
    Ok(())
}

/// `MainHeader` + whitened data over several texts, stego `dyn Write`
/// (the header and the data share `bit_freq`).
#[test]
fn test_repeat_char_session() -> Result<()> {
    let mut rng = rand::rng();
    for _ in 0..20 {
        let bit_freq = rng.random_range(MIN_BIT_FREQ..12);
        let rc = RepeatChar::<RepeatConstTypo>::new(bit_freq, typo())?;
        let header_chars = MainHeader.max_size() * 8 * bit_freq as usize;
        let covers: Vec<String> = (0..4)
            .map(|i| {
                let extra = rng.random_range(0..3 * bit_freq as usize);
                let n = if i == 0 { header_chars + extra } else { extra + 1 };
                (0..n).map(|_| rng.random_range('a'..='d')).collect()
            })
            .collect();
        let cap: u64 = covers
            .iter()
            .map(|c| rc.capacity_bits(c, &std::io::sink(), &Cursor::default()).unwrap())
            .sum::<u64>()
            - MainHeader.max_size() as u64 * 8;
        let mut msg = vec![0; rng.random_range(0..=cap as usize / 8)];
        rng.fill_bytes(&mut msg);

        let seed = random_seed();
        let keyed =
            || StreamFiller::keyed(&KeystreamRegistry::DEFAULT, &seed, DATA_STREAM);
        let (mut r, mut filler, mut ks) = (&msg[..], StreamFiller::default(), keyed());
        let mut src = PayloadSrc::new(&mut r, &mut filler).with_whitening(&mut ks);
        let len = msg.len() as u64;
        let mut s = HideSession::new(&MainHeader, rc, rc, MsgType::File, len)?;
        let mut stegos = vec![];
        for cover in &covers {
            let mut out = vec![];
            let flow = s.next(&mut src, cover.as_str(), &mut out)?;
            stegos.push(String::from_utf8(out).unwrap());
            if flow.is_break() {
                break
            }
        }
        s.finish(&mut src)?;

        let (mut got, mut ks) = (vec![], keyed());
        let mut dst = PayloadDst::new(&mut got).with_whitening(&mut ks);
        let mut s = RevealSession::new(MainHeader, rc);
        for (cover, stego) in covers.iter().zip(&stegos) {
            if s.next(&mut dst, cover.as_str(), stego.as_str())?.is_break() {
                break
            }
        }
        assert_eq!(s.finish(dst)?, Some(MsgType::File));
        assert_eq!(got, msg);
    }
    Ok(())
}

/// Zero payload: whitened, the chunk bits look random; plain, they are zeros.
#[test]
fn test_repeat_char_white_balance() -> Result<()> {
    let rc = RepeatChar::<RepeatConstTypo>::new(5, typo())?;
    let cover = INIT.repeat(40);
    let header_slots = MainHeader.max_size() as u64 * 8;
    let cap = rc
        .capacity_bits(&cover, &Vec::new(), &Cursor { slot: header_slots })
        .unwrap();
    let data = vec![0; cap as usize / 8 - 1];
    let seed = random_seed();
    for white in [true, false] {
        let mut ks = StreamFiller::keyed(&KeystreamRegistry::DEFAULT, &seed, DATA_STREAM);
        let (mut r, mut filler) = (&data[..], StreamFiller::default());
        let mut src = PayloadSrc::new(&mut r, &mut filler);
        if white {
            src = src.with_whitening(&mut ks);
        }
        let mut s =
            HideSession::new(&MainHeader, rc, rc, MsgType::File, data.len() as u64)?;
        let mut out = vec![];
        assert!(s.next(&mut src, cover.as_str(), &mut out)?.is_break());
        let stego = String::from_utf8(out).unwrap();

        let raw = raw_stream(&MainHeader, &rc, cover.as_str(), stego.as_str())?;
        let raw = &raw[..data.len()];
        match white {
            true => assert!(BitSeq::from_bytes(raw).max_sigma(64) < 6.0),
            false => assert!(raw.iter().all(|b| *b == 0)),
        }
    }
    Ok(())
}
