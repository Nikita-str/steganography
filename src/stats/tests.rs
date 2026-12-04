use rand::{Rng, RngExt};

use super::*;

fn rand_bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0; n];
    rand::rng().fill_bytes(&mut v);
    v
}

#[test]
fn test_bit_seq_basic() {
    let seq = BitSeq::from_bytes(&[0b0000_0011, 0xFF, 0]);
    assert_eq!((seq.len(), seq.ones()), (24, 10));
    assert!(seq.bit(0) && seq.bit(1) && !seq.bit(2) && seq.bit(8) && !seq.bit(16));
    assert_eq!(seq.block_ones(8), [2, 8, 0]);
    assert_eq!(seq.block_ones(10), [4, 6]);
    assert_eq!(seq.slot_ones_ratio(2), [5.0 / 12.0, 5.0 / 12.0]);
    assert_eq!(seq.slot_ones_ratio(3), [4.0 / 8.0, 3.0 / 8.0, 3.0 / 8.0]);

    let alt = BitSeq::from_bytes(&[0x55; 100]);
    let r = alt.autocorr(4);
    assert_eq!(r, [-1.0, 1.0, -1.0, 1.0]);
    assert_eq!(alt.ones_ratio(), 0.5);
    assert!(alt.max_sigma(4) > 20.0, "sqrt(799) sigmas");
    assert!(BitSeq::from_bytes(&[]).autocorr(4).is_empty());
}

/// `autocorr` and `ones_in` over word boundaries vs a bit-by-bit reference.
#[test]
fn test_bit_seq_vs_naive() {
    let mut rng = rand::rng();
    for len in [1, 7, 8, 9, 15, 64, 100] {
        let seq = BitSeq::from_bytes(&rand_bytes(len));
        let n = seq.len();
        for (i, r) in seq.autocorr(70).into_iter().enumerate() {
            let lag = i as u64 + 1;
            let diff = (0..n - lag).filter(|&j| seq.bit(j) != seq.bit(j + lag)).count();
            assert_eq!(
                r,
                1.0 - 2.0 * diff as f64 / (n - lag) as f64,
                "len {len} lag {lag}"
            );
        }
        let block = rng.random_range(1..=n);
        for (b, ones) in seq.block_ones(block).into_iter().enumerate() {
            let range = b as u64 * block..(b as u64 + 1) * block;
            assert_eq!(ones, range.filter(|&j| seq.bit(j)).count() as u64);
        }
    }
}

#[test]
fn test_bit_seq_random_and_period() {
    let data = rand_bytes(1 << 14);
    assert!(BitSeq::from_bytes(&data).max_sigma(64) < 6.0);

    let period = rand_bytes(5).repeat(1 << 10);
    let r = BitSeq::from_bytes(&period).autocorr(64);
    assert_eq!(r[40 - 1], 1.0, "period of 40 bits");
}

#[test]
fn test_plane_ones() {
    let ones = plane_ones(&[0b1000_0001, 0b0000_0011, 0, 0xFF]);
    assert_eq!(ones, [0.75, 0.5, 0.25, 0.25, 0.25, 0.25, 0.25, 0.5]);
}

#[test]
fn test_value_hist() {
    let hist = value_hist(&[0, 5, 5, 255]);
    assert_eq!((hist[0], hist[5], hist[255], hist.iter().sum::<u64>()), (1, 2, 1, 4));
}
