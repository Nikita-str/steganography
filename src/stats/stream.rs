use crate::Result;
use crate::header::Header;
use crate::payload::PayloadDst;
use crate::stego::{Cursor, MethodParams, Revealer, reveal_header};

pub fn value_hist(values: &[u8]) -> [u64; 256] {
    let mut hist = [0; 256];
    values.iter().for_each(|v| hist[*v as usize] += 1);
    hist
}

/// Ones ratio of each bit plane (bit 0 = the low bit).
pub fn plane_ones(values: &[u8]) -> [f64; 8] {
    let mut ones = [0u64; 8];
    for v in values {
        (0..8).for_each(|k| ones[k] += (v >> k & 1) as u64);
    }
    ones.map(|n| n as f64 / values.len() as f64)
}

/// The bits the data method (from the header) reads from the header end to the carrier end:
/// what an analyst who knows the method sees (the payload as is, so whitened or not, then the
/// padding or the cover). The tail shorter than a byte is dropped.
pub fn raw_stream<R: Revealer + MethodParams>(
    header: &dyn Header,
    header_method: &R,
    cover: &R::Cover,
    stego: &R::Stego,
) -> Result<Vec<u8>> {
    let mut cur = Cursor::default();
    let data = reveal_header(header, header_method, cover, stego, &mut cur)?;
    let method = header_method.with_params(&data.params)?;
    let mut out = vec![];
    let mut dst = PayloadDst::new(&mut out);
    let _ = method.reveal(cover, stego, &mut cur, &mut dst)?;
    dst.finish()?;
    Ok(out)
}
