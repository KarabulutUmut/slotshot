//! PNGs produced by Slotshot are single-frame, 8-bit RGBA.
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

use image::{ColorType, DynamicImage, ImageDecoder, Limits, RgbaImage, codecs::png::PngDecoder};

use super::{Result, error};
use crate::capture::MAX_PIXELS;

pub(super) const PREVIEW: (u32, u32) = (320, 240);
const INVALID: &str =
    "The PNG is damaged or does not match the slot. Restore the original and choose Reload.";
const IEND: &[u8] = b"\0\0\0\0IEND\xaeB\x60\x82";

fn preview_size((w, h): (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(PREVIEW.0) / f64::from(w)).min(f64::from(PREVIEW.1) / f64::from(h));
    let scaled = |n| ((f64::from(n) * scale).round() as u32).max(1);
    (scaled(w), scaled(h))
}

pub(super) fn thumbnail(image: &RgbaImage) -> RgbaImage {
    let (w, h) = preview_size(image.dimensions());
    image::imageops::thumbnail(image, w, h)
}

// Four bytes per pixel, one filter byte per row and room for PNG framing
// and stored DEFLATE blocks, even for a one-pixel-wide 64 MP capture.
pub(super) fn byte_limit((w, h): (u32, u32)) -> Result<u64> {
    let pixels = u64::from(w) * u64::from(h);
    if pixels == 0 || pixels > MAX_PIXELS {
        return Err(INVALID.into());
    }
    Ok(4 * pixels + u64::from(h) + 64 * 1024)
}

pub(super) fn read(path: &Path, bounds: (u32, u32)) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(error)?;
    let len = file.metadata().map_err(error)?.len();
    if len > byte_limit(bounds)? {
        return Err("The PNG is too large for this slot.".into());
    }
    // Bound the read itself too, in case the file changes after metadata().
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len as usize + 1)
        .map_err(|_| "Not enough memory to read this PNG.")?;
    file.take(len + 1).read_to_end(&mut bytes).map_err(error)?;
    if bytes.len() as u64 != len {
        return Err(INVALID.into());
    }
    Ok(bytes)
}

fn decoder(bytes: &[u8], size: (u32, u32), preview: bool) -> Result<PngDecoder<Cursor<&[u8]>>> {
    let bounds = if preview { PREVIEW } else { size };
    let limit = byte_limit(bounds)?;
    // The image decoder can finish after the last row, before reading IEND.
    if bytes.len() as u64 > limit || !bytes.ends_with(IEND) {
        return Err(INVALID.into());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(bounds.0);
    limits.max_image_height = Some(bounds.1);
    limits.max_alloc = Some(limit);
    let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits).map_err(|_| INVALID)?;
    // Older captures used the full 320×240 rectangle for every aspect ratio.
    if (decoder.dimensions() != bounds && !(preview && decoder.dimensions() == preview_size(size)))
        || decoder.color_type() != ColorType::Rgba8
        || decoder.is_apng().map_err(|_| INVALID)?
    {
        return Err(INVALID.into());
    }
    Ok(decoder)
}

pub(super) fn decode(bytes: &[u8], size: (u32, u32), preview: bool) -> Result<RgbaImage> {
    DynamicImage::from_decoder(decoder(bytes, size, preview)?)
        .map(DynamicImage::into_rgba8)
        .map_err(|_| INVALID.into())
}

// For drag and freshly encoded captures, check the compressed payload without
// allocating a second full-resolution image. Our encoder writes one IDAT
// with a fast zlib header between the 33-byte signature + IHDR and IEND.
// Decode other layouts normally.
pub(super) fn check_original(bytes: &[u8], size: (u32, u32)) -> Result<()> {
    let decoder = decoder(bytes, size, false)?;
    if let Some(chunk) = bytes.get(33..bytes.len() - IEND.len())
        && let Some((length, chunk)) = chunk.split_first_chunk::<4>()
        && let Some((data, checksum)) = chunk.split_last_chunk::<4>()
        && data.starts_with(b"IDAT\x78\x01")
        && data.len() - 4 == u32::from_be_bytes(*length) as usize
    {
        if data.len() < 12 || crc32(data) != u32::from_be_bytes(*checksum) {
            return Err(INVALID.into());
        }
    } else {
        DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
    }
    Ok(())
}

// Standard PNG chunk CRC, over the chunk type and compressed data.
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = if crc & 1 == 0 {
                    crc >> 1
                } else {
                    (crc >> 1) ^ 0xedb88320
                };
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(u32::MAX, |crc, &b| {
        (crc >> 8) ^ TABLE[(crc as u8 ^ b) as usize]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export;

    #[test]
    fn oversized_header_is_rejected_without_allocating_its_pixels() {
        let mut bytes = export::png(&RgbaImage::new(1, 1)).unwrap();
        let size = (8193_u32, 8192_u32);
        bytes[16..20].copy_from_slice(&size.0.to_be_bytes());
        bytes[20..24].copy_from_slice(&size.1.to_be_bytes());
        let checksum = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&checksum.to_be_bytes());
        assert_eq!(
            PngDecoder::new(Cursor::new(&bytes)).unwrap().dimensions(),
            size
        );
        assert!(check_original(&bytes, size).is_err());
        assert!(decode(&bytes, (640, 480), false).is_err());
        assert!(decode(&bytes, (640, 480), true).is_err());
        assert!(byte_limit((8192, 8192)).is_ok());
    }

    #[test]
    fn encoded_file_limit_is_applied_before_decoding() {
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file()
            .set_len(byte_limit(PREVIEW).unwrap() + 1)
            .unwrap();
        assert!(
            read(file.path(), PREVIEW)
                .unwrap_err()
                .contains("too large")
        );
    }
}
