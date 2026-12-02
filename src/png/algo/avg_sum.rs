use crate::png::prelude::*;
use crate::png::writer::*;
use crate::prelude::*;
use crate::reader::ConstBytesReader;

use super::common::hider_loop;

pub struct AvgSumHider {
    pub msg: Vec<u8>,
    pub ty: MsgType,

    pub initial_img: Vec<String>,
    pub modified_img: ImgPaths,

    /// Bits per chunk.
    /// Max value is 6.
    pub bits_per_chunk: u8,

    /// Size of a chunk.
    /// Max value is 64.
    pub chunk_size: u8,
}

impl AvgSumHider {
    const HEADER_CHUNK_SIZE: u8 = 8;
    const HEADER_BITS_PER_CHUNK: u8 = 4;

    pub fn header_writer(
        &self,
    ) -> Result<AvgSumHideBlockWriter<impl Iterator<Item = u8> + 'static>> {
        let msg_len = self.msg.len();
        Error::test_too_big_msg(msg_len)?;
        let mut header = vec![self.ty as u8, self.bits_per_chunk, self.chunk_size];
        header.extend((msg_len as u32).to_le_bytes());

        Ok(AvgSumHideBlockWriter::new(
            header,
            Self::HEADER_BITS_PER_CHUNK,
            Self::HEADER_CHUNK_SIZE,
        ))
    }

    pub fn hide(self) -> Result<()> {
        let mut header_writer = self.header_writer()?;
        let mut msg_writer =
            AvgSumHideBlockWriter::new(self.msg, self.bits_per_chunk, self.chunk_size);

        hider_loop(
            &mut msg_writer,
            &self.initial_img,
            &self.modified_img,
            |msg_writer, img| {
                let mut chan_iter = img.pixels_mut().flat_map(|x| &mut x.0);

                let mut chunk_buf_top: Vec<&mut u8> =
                    Vec::with_capacity(MAX_WIN_SZ as usize);
                let mut chunk_buf_bottom: Vec<&mut u8> =
                    Vec::with_capacity(MAX_WIN_SZ as usize);

                let chunks = &mut TopBottomChunks {
                    chunk_top: &mut chunk_buf_top,
                    chunk_bottom: &mut chunk_buf_bottom,
                };

                if !header_writer.is_done() {
                    loop {
                        let flags = header_writer.write_bits(chunks, &mut chan_iter);
                        if flags.continue_init {
                            return Ok(())
                        }
                        if flags.is_done {
                            break
                        }
                    }
                }

                if !msg_writer.is_done() {
                    loop {
                        let flags = msg_writer.write_bits(chunks, &mut chan_iter);
                        if flags.continue_init {
                            return Ok(())
                        }
                        if flags.is_done {
                            break
                        }
                    }
                }
                Ok(())
            },
        )
    }
}

pub struct AvgSumRevealer {
    pub modified_img: Vec<String>,
    pub save_path: Option<String>,
}
impl AvgSumRevealer {
    const HEADER_SIZE: usize = 7;

    fn msg_reader_ctor(header: &[u8]) -> Result<(Option<AvgSumChunkReader>, MsgType)> {
        let ty = match MsgType::try_from_u8(header[0]) {
            Some(ty_x) => ty_x,
            _ => return Err(Error::InvalidMsgTypeByte(header[0])),
        };

        let bits_per_chunk = header[1];
        let chunk_size = header[2];

        let len_bytes: [u8; 4] =
            header[Self::HEADER_SIZE - 4..Self::HEADER_SIZE].try_into().unwrap();
        let msg_len = u32::from_le_bytes(len_bytes) as usize;

        let reader = AvgSumChunkReader::new(msg_len, chunk_size, bits_per_chunk);
        Ok((Some(reader), ty))
    }

    pub fn reveal(&self) -> Result<(Vec<u8>, MsgType)> {
        let chunk_size = AvgSumHider::HEADER_CHUNK_SIZE;
        let bits_per_chunk = AvgSumHider::HEADER_BITS_PER_CHUNK;
        let mut header_reader =
            AvgSumChunkReader::new(Self::HEADER_SIZE, chunk_size, bits_per_chunk);
        let mut ty = MsgType::Reserved;

        let mut msg_reader: Option<AvgSumChunkReader> = None;

        // TODO: it can be paralleled (by images & by chunks of pixels in an image)
        'modi: for path in &self.modified_img {
            let img = Img::open_img(path)?;
            let mut chan_iter = img.img.pixels().flat_map(|x| &x.0).cloned();

            if header_reader.read_while_can(&mut chan_iter) {
                continue 'modi
            } else if msg_reader.is_none() {
                assert_eq!(header_reader.buf.len(), Self::HEADER_SIZE);
                let header = &header_reader.buf;
                (msg_reader, ty) = Self::msg_reader_ctor(header)?;
            }

            if let Some(msg_reader) = &mut msg_reader {
                if msg_reader.read_while_can(&mut chan_iter) {
                    continue 'modi
                }

                break 'modi
            }
        }

        if ty.is_reserved() {
            return Err(Error::UnreadedHeader)
        }
        let Some(msg_reader) = msg_reader else {
            return Err(Error::UnreadedHeader)
        };
        if msg_reader.buf.len() != msg_reader.expected_size {
            return Err(Error::UnfullResult(
                msg_reader.expected_size - msg_reader.buf.len(),
            ))
        }
        Ok((msg_reader.buf, ty))
    }
}

struct AvgSumChunkReader {
    reader: ConstBytesReader,
    buf: Vec<u8>,
    expected_size: usize,
    chunk_size: u8,
    rem: u16,
}
impl AvgSumChunkReader {
    fn new(expected_size: usize, chunk_size: u8, bits_per_chunk: u8) -> Self {
        let rem = 1u16 << bits_per_chunk;
        let reader = ConstBytesReader::new(bits_per_chunk);
        let buf = Vec::with_capacity(expected_size);
        Self { reader, buf, expected_size, chunk_size, rem }
    }
    /// # Result
    /// is iter ended
    fn read_while_can(&mut self, mut chan_iter: impl Iterator<Item = u8>) -> bool {
        while self.buf.len() != self.expected_size {
            let mut sum = 0;
            for _ in 0..self.chunk_size {
                if let Some(byte) = chan_iter.next() {
                    sum += byte as u16;
                } else {
                    return true
                }
            }

            let part_of_byte = sum % self.rem;
            if let Some(byte) = self.reader.try_take_next_le_byte(part_of_byte as u8) {
                self.buf.push(byte)
            }
        }
        false
    }
}
