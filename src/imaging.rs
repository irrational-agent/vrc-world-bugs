//! Pictures: what is kept of them, thumbnails, and what VRChat has written into its photos.

use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};

use crate::language::tr;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
pub const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];

/// A picture ready to be saved. It carries no names, places or other hidden notes.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// Takes a file's bytes. PNG and JPEG keep their pixels as they are, other formats become PNG.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let format = image::guess_format(bytes).context(tr("це не зображення", "this is not a picture"))?;
        match format {
            // A damaged file must fail here, not when somebody opens the report.
            ImageFormat::Png => {
                let image = image::load_from_memory_with_format(bytes, format)?;
                let bytes = clean_png(bytes)?;
                Ok(Self { bytes, extension: "png", width: image.width(), height: image.height() })
            }
            ImageFormat::Jpeg => {
                let mut decoder = JpegDecoder::new(Cursor::new(bytes))?;
                let orientation = decoder.orientation()?;
                let mut image = DynamicImage::from_decoder(decoder)?;
                let bytes = if orientation == Orientation::NoTransforms {
                    clean_jpeg(bytes)?
                } else {
                    // The note about the rotation goes away with the rest, so the pixels are turned instead.
                    image.apply_orientation(orientation);
                    let mut turned = Vec::new();
                    image.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut turned, 93))?;
                    turned
                };
                Ok(Self { bytes, extension: "jpg", width: image.width(), height: image.height() })
            }
            _ => Self::from_pixels(&image::load_from_memory_with_format(bytes, format)?.to_rgba8()),
        }
    }

    pub fn from_pixels(image: &RgbaImage) -> Result<Self> {
        let mut bytes = Vec::new();
        let encoder = PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Adaptive);
        if image.pixels().all(|p| p[3] == 255) {
            DynamicImage::ImageRgba8(image.clone()).to_rgb8().write_with_encoder(encoder)?;
        } else {
            image.write_with_encoder(encoder)?;
        }
        Ok(Self { bytes, extension: "png", width: image.width(), height: image.height() })
    }
}

/// Opens a picture for the screen, no larger than `side`.
pub fn thumbnail(path: &Path, side: u32) -> Result<RgbaImage> {
    let image = ImageReader::open(path)?.with_guessed_format()?.decode()?;
    let image = if image.width().max(image.height()) > side { image.thumbnail(side, side) } else { image };
    Ok(image.to_rgba8())
}

/// The world of a photo, which VRChat writes into the file.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoWorld {
    pub id: String,
    pub name: String,
}

pub fn photo_world(bytes: &[u8]) -> Option<PhotoWorld> {
    let notes = png_chunks(bytes).ok()?.into_iter().filter(|c| c.kind == b"iTXt");
    notes.map(|c| String::from_utf8_lossy(c.data)).find_map(|text| {
        let field = |name: &str| {
            let start = text.find(&format!("<vrc:{name}>"))? + name.len() + 6;
            let end = start + text[start..].find("</")?;
            Some(unescape(&text[start..end]))
        };
        let id = field("WorldID").filter(|id| id.starts_with("wrld_"))?;
        Some(PhotoWorld { id, name: field("WorldDisplayName").unwrap_or_default() })
    })
}

fn unescape(xml: &str) -> String {
    // The ampersand is last, or `&amp;lt;` would turn into a bracket.
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&amp;", "&")]
        .iter()
        .fold(xml.to_owned(), |text, (from, to)| text.replace(from, to))
}

struct Chunk<'a> {
    kind: &'a [u8],
    data: &'a [u8],
    /// With the length, the kind and the checksum.
    whole: &'a [u8],
}

fn png_chunks(bytes: &[u8]) -> Result<Vec<Chunk<'_>>> {
    let mut rest = bytes.strip_prefix(PNG_SIGNATURE).context(tr("це не PNG", "this is not a PNG"))?;
    let mut chunks = Vec::new();
    loop {
        let len = rest.get(..4).context(tr("обірваний PNG", "the PNG is cut off"))?;
        let len = u32::from_be_bytes(len.try_into()?) as usize;
        let whole = rest.get(..len.saturating_add(12)).context(tr("обірваний PNG", "the PNG is cut off"))?;
        let chunk = Chunk { kind: &whole[4..8], data: &whole[8..8 + len], whole };
        rest = &rest[whole.len()..];
        let last = chunk.kind == b"IEND";
        chunks.push(chunk);
        if last {
            return Ok(chunks);
        }
    }
}

/// VRChat writes the photographer's name into a photo, and VRCX adds everybody who was in the room. Only the chunks
/// that make up the image stay.
fn clean_png(bytes: &[u8]) -> Result<Vec<u8>> {
    const KEEP: [&[u8]; 11] =
        [b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND", b"gAMA", b"cHRM", b"sRGB", b"iCCP", b"cICP", b"sBIT"];
    let mut clean = PNG_SIGNATURE.to_vec();
    for chunk in png_chunks(bytes)?.iter().filter(|c| KEEP.contains(&c.kind)) {
        clean.extend_from_slice(chunk.whole);
    }
    Ok(clean)
}

/// Phone photos keep the place where they were taken in APP1. Only the colour profile and Adobe's colour note stay.
fn clean_jpeg(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut clean = bytes.get(..2).context(tr("обірваний JPEG", "the JPEG is cut off"))?.to_vec();
    let mut at = 2;
    loop {
        let (Some(&0xFF), Some(&kind)) = (bytes.get(at), bytes.get(at + 1)) else {
            bail!(tr("обірваний JPEG", "the JPEG is cut off"))
        };
        if kind == 0xFF {
            at += 1; // padding
            continue;
        }
        let len = bytes.get(at + 2..at + 4).context(tr("обірваний JPEG", "the JPEG is cut off"))?;
        let end = at + 2 + u16::from_be_bytes([len[0], len[1]]) as usize;
        let segment = bytes.get(at..end).context(tr("обірваний JPEG", "the JPEG is cut off"))?;
        let profile = kind == 0xE2 && segment.get(4..).is_some_and(|d| d.starts_with(b"ICC_PROFILE"));
        let note = (0xE1..=0xEF).contains(&kind) || kind == 0xFE;
        if profile || kind == 0xEE || !note {
            clean.extend_from_slice(segment);
        }
        at = end;
        // After the start of the scan come the pixels. Whatever follows the end of the image is dropped.
        if kind == 0xDA {
            let stop = bytes.windows(2).rposition(|w| w == [0xFF, 0xD9]).filter(|&stop| stop >= at);
            clean.extend_from_slice(&bytes[at..stop.map_or(bytes.len(), |stop| stop + 2)]);
            return Ok(clean);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba};

    fn picture() -> RgbImage {
        RgbImage::from_fn(40, 20, |x, y| Rgb([(x * 6) as u8, (y * 12) as u8, 90]))
    }

    fn encoded(format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture().write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn with_note(png: &[u8], text: &str) -> Vec<u8> {
        let note = [b"XML:com.adobe.xmp\0\0\0\0\0".as_slice(), text.as_bytes()].concat();
        // The checksum is not looked at: the chunk is thrown away.
        let chunk = [&(note.len() as u32).to_be_bytes(), b"iTXt".as_slice(), &note, &[0; 4]].concat();
        [&png[..33], &chunk, &png[33..]].concat()
    }

    const NOTE: &str = "<xmp:Author>Somebody</xmp:Author><vrc:WorldID>wrld_1</vrc:WorldID>\
        <vrc:WorldDisplayName>1&apos;s &amp;lt; Box</vrc:WorldDisplayName>";

    #[test]
    fn a_photo_tells_its_world_and_loses_the_names() {
        let photo = with_note(&encoded(ImageFormat::Png), NOTE);
        assert_eq!(photo_world(&photo), Some(PhotoWorld { id: "wrld_1".into(), name: "1's &lt; Box".into() }));
        // Bytes after the end are not a part of the picture either.
        let clean = clean_png(&[photo, b"Somebody".to_vec()].concat()).unwrap();
        assert!(!String::from_utf8_lossy(&clean).contains("Somebody"));
        assert_eq!(image::load_from_memory(&clean).unwrap().to_rgb8(), picture());
        assert_eq!(photo_world(&clean), None);
    }

    #[test]
    fn a_jpeg_keeps_its_pixels_and_loses_the_place() {
        let jpeg = encoded(ImageFormat::Jpeg);
        let note = b"\xFF\xE1\x00\x0AGPS here";
        let noted = [&jpeg[..2], note, &jpeg[2..], b"tail".as_slice()].concat();
        let clean = Picture::from_bytes(&noted).unwrap();
        assert_eq!(clean.bytes, jpeg);
        assert_eq!((clean.extension, clean.width, clean.height), ("jpg", 40, 20));
    }

    #[test]
    fn a_turned_jpeg_is_turned_for_real() {
        let jpeg = encoded(ImageFormat::Jpeg);
        // Orientation 6: the camera was held upright.
        let exif = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let clean = Picture::from_bytes(&[&jpeg[..2], exif, &jpeg[2..]].concat()).unwrap();
        assert_eq!((clean.width, clean.height), (20, 40));
        let image = image::load_from_memory(&clean.bytes).unwrap();
        assert_eq!((image.width(), image.height()), (20, 40));
    }

    #[test]
    fn other_formats_become_png() {
        let clean = Picture::from_bytes(&encoded(ImageFormat::Bmp)).unwrap();
        assert_eq!(clean.extension, "png");
        assert_eq!(image::load_from_memory(&clean.bytes).unwrap().to_rgb8(), picture());
    }

    #[test]
    fn damaged_files_are_refused() {
        assert!(Picture::from_bytes(b"plain text").is_err());
        let png = encoded(ImageFormat::Png);
        assert!(Picture::from_bytes(&png[..png.len() / 2]).is_err());
    }

    #[test]
    fn transparency_is_kept() {
        let image = RgbaImage::from_pixel(3, 2, Rgba([10, 20, 30, 128]));
        let png = Picture::from_pixels(&image).unwrap();
        assert_eq!(image::load_from_memory(&png.bytes).unwrap().to_rgba8(), image);
    }
}
