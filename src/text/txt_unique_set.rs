use crate::text::s3::{RngMinimal, S3Reader, S3WriterInfo, S3WriterRand};
use crate::text::str_reader::{HiddenByteReader, PeakableReadExt, StrReadWraper};
use crate::text::str_writer::{HiddenByteWriter, WriteExt};
use crate::text::txt_enum::{
    IsValidChar, TxtVariation, TxtVariationReader, TxtVariationWriter,
};
use bitvec::vec::BitVec;
use std::borrow::Cow;

pub struct TxtUniqueSet {
    full_set: TxtVariation,
}

impl TxtUniqueSet {
    pub fn with_capacity(capacity: usize) -> Self {
        Self { full_set: TxtVariation::new(capacity) }
    }

    pub fn add_string_iter(&mut self, iter: impl IntoIterator<Item = String>) {
        iter.into_iter().for_each(|s| self.add_string(s));
    }

    pub fn add_string(&mut self, s: String) {
        self.add_cow(Cow::Owned(s));
    }

    pub fn add_str_iter(&mut self, iter: impl IntoIterator<Item = &'static str>) {
        iter.into_iter().for_each(|s| self.add_str(s));
    }

    pub fn add_str(&mut self, s: &'static str) {
        self.add_cow(Cow::Borrowed(s));
    }

    pub fn add_cow(&mut self, cow: Cow<'static, str>) {
        self.full_set.add_cow(cow);
    }

    pub fn seal_w(self) -> TxtUniqueSetWriter {
        TxtUniqueSetWriter::new(self)
    }

    pub fn seal_r(
        self,
        valid_char: IsValidChar,
        default: Option<u32>,
    ) -> TxtUniqueSetReader {
        let inner = self.full_set.seal_r(valid_char, default);
        TxtUniqueSetReader::new(inner)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct TxtUniqueSetWriter {
    inner: TxtVariationWriter,
    used_set: BitVec,
}

impl TxtUniqueSetWriter {
    fn new(inner: TxtUniqueSet) -> Self {
        let inner = inner.full_set.seal_w();
        Self {
            used_set: BitVec::repeat(false, inner.s3_once() as usize),
            inner,
        }
    }

    fn rand_size_of_set<Rng: RngMinimal>(&self, rng: &mut Rng) -> u64 {
        let max_n = self.inner.s3_once();

        let mut get_x = || rng.r64_range_excl(0..(max_n - 1)) + 1;
        let a = get_x();

        if max_n < 13 {
            a
        } else {
            let b = get_x();
            let c = get_x();
            a.min(b).min(c)
        }
    }

    /// Maps `value` to the `value`-th unused item to prevent writing the same (it's a set!)
    fn nth_unused(&self, value: u64) -> std::io::Result<u64> {
        self.used_set
            .iter_zeros()
            .nth(value as usize)
            .map(|x| x as u64)
            .ok_or_else(|| {
                std::io::Error::other("TxtUniqueSetWriter: no unused item left")
            })
    }

    pub fn write_fixed_n<W: WriteExt, Rng: RngMinimal>(
        &mut self,
        reader: &mut impl HiddenByteReader,
        writer: &mut W,
        rng: &mut Rng,
        n: u64,
    ) -> std::io::Result<()> {
        self.used_set.fill(false);

        writer.write_char('[')?;
        let mut ind = 0;
        while ind < n {
            let max_s3 = self.inner.s3_once() - ind;
            let write_value = reader.get_s3_bytes_rng_padding(max_s3, rng)?;
            let write_value = self.nth_unused(write_value)?;
            self.inner.write(write_value, writer, rng)?;
            self.used_set.set(write_value as usize, true);

            ind += 1;
            if ind != n {
                writer.write_str(", ")?;
            }
        }

        writer.write_char(']')?;
        Ok(())
    }

    pub fn write_rand<W: WriteExt, Rng: RngMinimal>(
        &mut self,
        reader: &mut impl HiddenByteReader,
        writer: &mut W,
        rng: &mut Rng,
    ) -> std::io::Result<()> {
        let n = self.rand_size_of_set(rng);
        self.write_fixed_n(reader, writer, rng, n)
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

pub struct TxtUniqueSetReader {
    inner: TxtVariationReader,
    used_set: BitVec,
}

impl TxtUniqueSetReader {
    fn new(inner: TxtVariationReader) -> Self {
        Self {
            used_set: BitVec::repeat(false, inner.s3_once() as usize),
            inner,
        }
    }

    /// Inverse of `TxtUniqueSetWriter::nth_unused`
    fn unused_index(&self, value: u64) -> std::io::Result<u64> {
        if self.used_set[value as usize] {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "TxtUniqueSetReader: duplicated item",
            ))
        }
        Ok(value - self.used_set[..value as usize].count_ones() as u64)
    }

    pub fn read<R: std::io::Read>(
        &mut self,
        reader: &mut StrReadWraper<R>,
        writer: &mut impl HiddenByteWriter,
    ) -> std::io::Result<()> {
        self.used_set.fill(false);

        reader.wrap_mut().read_char_expect('[', false)?;
        let mut ind = 0;
        loop {
            let max_s3 = self.inner.s3_once() - ind;
            let value = self.inner.read(reader)?;
            let s3_value = self.unused_index(value)?;
            writer.write_s3_bytes(max_s3, s3_value)?;
            self.used_set.set(value as usize, true);

            ind += 1;
            match reader.wrap_mut().peak_char()? {
                None => {
                    return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, ""))
                }
                Some(']') => {
                    reader.wrap_mut().read_char_expect(']', false)?;
                    break
                }
                Some(',') => {
                    reader.wrap_mut().read_char_expect(',', false)?;
                    reader.wrap_mut().skip_char_while(|c| c.is_whitespace())?;
                    continue
                }
                _ => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "expected ',' or ']'",
                    ))
                }
            }
        }

        Ok(())
    }
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::s3::{
        S3BitReader, S3BitWriter, S3HiderBytesPair, S3RevealerBytesPair,
    };
    use crate::text::txt_enum::IsValidCharEng;

    #[test]
    fn test_unique_set_rw() {
        #[rustfmt::skip]
        let many_dinos = [
            "Abelisaurus", "Albertosaurus", "Allosaurus", "Amargasaurus", "Ankylosaurus", 
            "Apatosaurus", "Archaeopteryx", "Argentinosaurus", "Baryonyx", "Brachiosaurus", 
            "Camarasaurus", "Carnotaurus", "Ceratosaurus", "Coelophysis", "Compsognathus", 
            "Corythosaurus", "Deinonychus", "Dilophosaurus", "Diplodocus", "Dracorex", 
            "Edmontosaurus", "Gallimimus", "Giganotosaurus", "Heterodontosaurus", "Iguanodon", 
            "Lambeosaurus", "Maiasaura", "Mamenchisaurus", "Megalosaurus", "Microraptor", 
            "Monolophosaurus", "Nodosaurus", "Ouranosaurus", "Oviraptor", "Pachycephalosaurus", 
            "Pachyrhinosaurus", "Parasaurolophus", "Protoceratops", "Spinosaurus", "Stegosaurus", 
            "Styracosaurus", "Suchomimus", "Therizinosaurus", "Torvosaurus", "Triceratops", 
            "Troodon", "Tyrannosaurus", "Utahraptor", "Velociraptor", "Yutyrannus"
        ];
        let mut set = TxtUniqueSet::with_capacity(50);
        set.add_str_iter(many_dinos);

        let mut rng = rand::rng();
        // let bytes = vec![173u8, 0x23, 0x13];
        let bytes = [0u8; 24];
        // let bytes = vec![11u8];
        // let bytes = vec![173u8, 23u8, 74u8, 28u8, 209u8, 130u8, 42u8, 45u8];
        let mut bytes = &bytes[..];
        let bytes_ref = &mut bytes;
        let mut bit_r = S3BitReader::new(bytes_ref, &mut rng).unwrap();
        let mut hider_r = S3HiderBytesPair { bit_r: &mut bit_r, r: bytes_ref };

        let mut set_w = set.seal_w();
        let mut output = Vec::with_capacity(1024);
        output.write_char('\n').unwrap();
        set_w.write_fixed_n(&mut hider_r, &mut output, &mut rng, 4).unwrap();
        output.write_char('\n').unwrap();
        set_w.write_fixed_n(&mut hider_r, &mut output, &mut rng, 4).unwrap();
        output.write_char('\n').unwrap();
        set_w.write_fixed_n(&mut hider_r, &mut output, &mut rng, 4).unwrap();
        // set_w.write_fixed_n(&mut hider_r, &mut output, &mut rng, 4).unwrap();

        let s = String::from_utf8(output).unwrap();
        println!("s3 = {}", set_w.inner.s3_once());
        println!("set: {s}");
    }

    /// # Returns
    /// `(cover_text, revealed_bytes)`
    fn roundtrip(
        words: &[&'static str],
        data: &[u8],
        fixed_n: Option<u64>,
    ) -> (String, Vec<u8>) {
        let mut rng = rand::rng();
        let new_set = || {
            let mut set = TxtUniqueSet::with_capacity(words.len());
            set.add_str_iter(words.iter().copied());
            set
        };

        let mut src = data;
        let src_ref = &mut src;
        let mut bit_r = S3BitReader::new(src_ref, &mut rng).unwrap();
        let mut hider_r = S3HiderBytesPair { bit_r: &mut bit_r, r: src_ref };

        let mut set_w = new_set().seal_w();
        let mut text = Vec::new();
        let mut sets = 0;
        while !hider_r.is_eof() {
            assert!(sets < 10_000, "hider does not reach EOF");
            match fixed_n {
                Some(n) => set_w.write_fixed_n(&mut hider_r, &mut text, &mut rng, n),
                None => set_w.write_rand(&mut hider_r, &mut text, &mut rng),
            }
            .unwrap();
            text.write_char('\n').unwrap();
            sets += 1;
        }

        let eng = IsValidChar::Eng(IsValidCharEng::new_any());
        let mut set_r = new_set().seal_r(eng, None);
        let mut str_r = StrReadWraper::new_std(&text[..]);
        let mut bit_w = S3BitWriter::new();
        let mut revealed = Vec::new();
        let mut reveal_w = S3RevealerBytesPair { bit_w: &mut bit_w, w: &mut revealed };
        for _ in 0..sets {
            set_r.read(&mut str_r, &mut reveal_w).unwrap();
            str_r.wrap_mut().read_char_expect('\n', false).unwrap();
        }
        reveal_w.finish().unwrap();

        let text = String::from_utf8(text).unwrap();
        assert!(revealed.len() >= data.len(), "too short: {revealed:?}\n{text}");
        assert_eq!(&revealed[..data.len()], data, "\n{text}");
        (text, revealed)
    }

    #[test]
    #[ignore = "example: prints the cover text, run with `--ignored --nocapture`"]
    fn example_unique_set_hide_reveal() {
        let data = "let mut rng = rand::rng();\nrng.random_range(0..10);";
        let (text, revealed) = roundtrip(&DINOS, data.as_bytes(), None);
        let (payload, tail) = revealed.split_at(data.len());

        println!("### hidden ({} bytes):\n{data}\n", data.len());
        println!("### cover text ({} bytes):\n{text}", text.len());
        println!("### revealed:\n{}\n", String::from_utf8_lossy(payload));
        println!("### random tail ({} bytes, no length yet): {tail:?}", tail.len());

        assert_eq!(data, &String::from_utf8_lossy(payload));
    }

    const DINOS: [&str; 10] = [
        "Abelisaurus",
        "Baryonyx",
        "Carnotaurus",
        "Dracorex",
        "Gallimimus",
        "Iguanodon",
        "Maiasaura",
        "Oviraptor",
        "Troodon",
        "Utahraptor",
    ];

    #[test]
    fn test_unique_set_write_read() {
        let data: Vec<u8> = (0..=255).collect();
        roundtrip(&DINOS, &data, Some(4));
        roundtrip(&DINOS, &data, Some(10));
        roundtrip(&DINOS[..8], &data, Some(3));
        roundtrip(&DINOS[..2], &data, Some(1));
        roundtrip(&DINOS, &[], Some(4));
    }

    #[test]
    fn test_unique_set_write_read_random() {
        use rand::Rng;
        let mut rng = rand::rng();
        for _ in 0..60 {
            let words = &DINOS[..rng.random_range(2..=DINOS.len())];
            let data: Vec<u8> =
                (0..rng.random_range(0..300)).map(|_| rng.random()).collect();
            roundtrip(words, &data, None);
        }
    }

    struct ConstReader(u64);
    impl HiddenByteReader for ConstReader {
        fn is_eof(&self) -> bool {
            false
        }

        fn get_s3_bytes(&mut self, _: u64) -> std::io::Result<u64> {
            Ok(self.0)
        }

        fn get_s3_bytes_rng_padding<Rng: RngMinimal>(
            &mut self,
            _: u64,
            _: &mut Rng,
        ) -> std::io::Result<u64> {
            Ok(self.0)
        }
    }

    #[test]
    fn test_unique_set_no_duplicates() {
        let words = ["w0", "w1", "w2", "w3", "w4", "w5", "w6", "w7", "w8", "w9"];
        let mut rng = rand::rng();

        for value in [0, 1, 3] {
            let mut set = TxtUniqueSet::with_capacity(words.len());
            set.add_str_iter(words);
            let mut set_w = set.seal_w();

            let mut output = Vec::new();
            set_w
                .write_fixed_n(&mut ConstReader(value), &mut output, &mut rng, 6)
                .unwrap();

            let s = String::from_utf8(output).unwrap();
            let mut items: Vec<_> = s.trim_matches(['[', ']']).split(", ").collect();
            assert_eq!(items.len(), 6);
            items.sort();
            items.dedup();
            assert_eq!(items.len(), 6, "duplicates in {s}");
        }
    }
}
