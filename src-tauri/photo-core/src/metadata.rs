// ICC color profile management (via moxcms) and safe EXIF metadata preservation for export.

use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder,
    codecs::{png::PngEncoder, tiff::TiffDecoder, tiff::TiffEncoder},
};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use std::{
    fs::File,
    io::{BufReader, Cursor, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::OnceLock,
};

const MAX_ICC_BYTES: usize = 16 * 1024 * 1024;
const MAX_EXIF_BYTES: usize = 256 * 1024;
const JPEG_MAX_EXIF_PAYLOAD: usize = 65533 - 6; // APP1 length (u16) minus length field (2) and "Exif\0\0" (6).
const JPEG_MAX_ICC_CHUNK: usize = 65533 - 14; // APP2 length minus length field (2) and "ICC_PROFILE\0" + seq + count (14).

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMetadata {
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
}

/// Returns a standard sRGB ICC profile encoded once and cached for process lifetime.
pub fn srgb_icc_profile() -> Result<&'static [u8], String> {
    static SRGB: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    match SRGB.get_or_init(|| {
        ColorProfile::new_srgb()
            .encode()
            .map_err(|e| format!("Failed to encode sRGB ICC profile: {e:?}"))
    }) {
        Ok(bytes) => Ok(bytes.as_slice()),
        Err(err) => Err(err.clone()),
    }
}

/// Convert an 8-bit RGB or RGBA pixel buffer from `src_icc` to `dst_icc` in bounded chunks.
pub fn convert_rgb8_icc(
    pixels: &mut [u8],
    src_icc: &[u8],
    dst_icc: &[u8],
    has_alpha: bool,
) -> Result<bool, String> {
    let channels = if has_alpha { 4 } else { 3 };
    if pixels.len() % channels != 0 {
        return Err("Pixel buffer length does not match channel layout".into());
    }
    let src = ColorProfile::new_from_slice(src_icc).map_err(|e| format!("Invalid source ICC: {e:?}"))?;
    if src.color_space != DataColorSpace::Rgb {
        return Ok(false);
    }
    let dst = ColorProfile::new_from_slice(dst_icc).map_err(|e| format!("Invalid destination ICC: {e:?}"))?;
    if dst.color_space != DataColorSpace::Rgb {
        return Err("Destination ICC must be RGB".into());
    }
    let layout = if has_alpha { Layout::Rgba } else { Layout::Rgb };
    let transform = src
        .create_transform_8bit(layout, &dst, layout, TransformOptions::default())
        .map_err(|e| format!("ICC transform error: {e:?}"))?;

    // Process in <= 64 KiB chunks so large photos never require a full-frame duplicate allocation.
    let chunk_bytes = (65536 / channels) * channels;
    let mut scratch = vec![0u8; chunk_bytes.min(pixels.len())];
    for chunk in pixels.chunks_mut(chunk_bytes) {
        let out = &mut scratch[..chunk.len()];
        transform
            .transform(chunk, out)
            .map_err(|e| format!("ICC transform failed: {e:?}"))?;
        if has_alpha {
            // Preserve original alpha bytes explicitly.
            for i in (3..chunk.len()).step_by(4) {
                out[i] = chunk[i];
            }
        }
        chunk.copy_from_slice(out);
    }
    Ok(true)
}

/// Convert an 8-bit RGBA pixel buffer from an embedded ICC profile to sRGB.
pub fn convert_rgba8_icc_to_srgb(pixels: &mut [u8], src_icc: &[u8]) -> Result<bool, String> {
    let srgb = srgb_icc_profile()?;
    convert_rgb8_icc(pixels, src_icc, srgb, true)
}

/// Convert a decoded `DynamicImage` with an embedded RGB ICC profile into sRGB in place.
pub fn convert_image_icc_to_srgb(image: &mut DynamicImage, icc: &[u8]) -> Result<bool, String> {
    let src = match ColorProfile::new_from_slice(icc) {
        Ok(p) if p.color_space == DataColorSpace::Rgb => p,
        _ => return Ok(false),
    };
    let srgb = ColorProfile::new_srgb();
    let opts = TransformOptions::default();

    match image {
        DynamicImage::ImageRgb8(buf) => {
            let transform = src
                .create_transform_8bit(Layout::Rgb, &srgb, Layout::Rgb, opts)
                .map_err(|e| format!("ICC transform error: {e:?}"))?;
            transform_slice_chunked(buf.as_mut(), 3, false, |s, d| transform.transform(s, d))?;
            Ok(true)
        }
        DynamicImage::ImageRgba8(buf) => {
            let transform = src
                .create_transform_8bit(Layout::Rgba, &srgb, Layout::Rgba, opts)
                .map_err(|e| format!("ICC transform error: {e:?}"))?;
            transform_slice_chunked(buf.as_mut(), 4, true, |s, d| transform.transform(s, d))?;
            Ok(true)
        }
        DynamicImage::ImageRgb16(buf) => {
            let transform = src
                .create_transform_16bit(Layout::Rgb, &srgb, Layout::Rgb, opts)
                .map_err(|e| format!("ICC transform error: {e:?}"))?;
            transform_slice_chunked(buf.as_mut(), 3, false, |s, d| transform.transform(s, d))?;
            Ok(true)
        }
        DynamicImage::ImageRgba16(buf) => {
            let transform = src
                .create_transform_16bit(Layout::Rgba, &srgb, Layout::Rgba, opts)
                .map_err(|e| format!("ICC transform error: {e:?}"))?;
            transform_slice_chunked(buf.as_mut(), 4, true, |s, d| transform.transform(s, d))?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn transform_slice_chunked<T: Copy + Default>(
    samples: &mut [T],
    channels: usize,
    preserve_alpha: bool,
    f: impl Fn(&[T], &mut [T]) -> Result<(), moxcms::CmsError>,
) -> Result<(), String> {
    let chunk_len = (16384 / channels) * channels;
    let mut scratch = vec![T::default(); chunk_len.min(samples.len())];
    for chunk in samples.chunks_mut(chunk_len) {
        let out = &mut scratch[..chunk.len()];
        f(chunk, out).map_err(|e| format!("ICC transform failed: {e:?}"))?;
        if preserve_alpha {
            for i in (channels - 1..chunk.len()).step_by(channels) {
                out[i] = chunk[i];
            }
        }
        chunk.copy_from_slice(out);
    }
    Ok(())
}

/// Encode a `DynamicImage` as PNG and attach an ICC profile when provided.
pub fn encode_png_with_icc(image: &DynamicImage, icc: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = PngEncoder::new(&mut out);
    if let Some(profile) = icc {
        let _ = encoder.set_icc_profile(profile.to_vec());
    }
    image
        .write_with_encoder(encoder)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Encode a `DynamicImage` as TIFF and attach an ICC profile when provided.
pub fn encode_tiff_with_icc(image: &DynamicImage, icc: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out);
    if let Some(profile) = icc {
        let _ = encoder.set_icc_profile(profile.to_vec());
    }
    image
        .write_with_encoder(encoder)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Extract EXIF and ICC metadata from an in-memory image buffer.
pub fn extract_source_metadata(data: &[u8]) -> SourceMetadata {
    if data.starts_with(&[0xFF, 0xD8]) {
        extract_jpeg_metadata(data)
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        extract_png_metadata(data)
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        extract_webp_metadata(data)
    } else if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        extract_tiff_metadata(data)
    } else {
        SourceMetadata::default()
    }
}

/// Extract EXIF and ICC metadata directly from a source file without loading full pixel payloads
/// for JPEG and PNG files.
pub fn extract_metadata_from_path(path: &Path) -> SourceMetadata {
    let Ok(file) = File::open(path) else {
        return SourceMetadata::default();
    };
    let mut reader = BufReader::new(file);
    let mut magic = [0u8; 12];
    if reader.read_exact(&mut magic).is_err() {
        return SourceMetadata::default();
    }
    if reader.seek(SeekFrom::Start(0)).is_err() {
        return SourceMetadata::default();
    }
    if magic.starts_with(&[0xFF, 0xD8]) {
        extract_jpeg_metadata_stream(&mut reader)
    } else if magic.starts_with(b"\x89PNG\r\n\x1a\n") {
        extract_png_metadata_stream(&mut reader)
    } else if &magic[..4] == b"RIFF" && &magic[8..12] == b"WEBP" {
        extract_webp_metadata_stream(&mut reader)
    } else if magic.starts_with(b"II*\0") || magic.starts_with(b"MM\0*") {
        let Ok(mut decoder) = TiffDecoder::new(reader) else {
            return SourceMetadata::default();
        };
        SourceMetadata {
            exif: None,
            icc: decoder.icc_profile().ok().flatten(),
        }
    } else {
        SourceMetadata::default()
    }
}

fn extract_jpeg_metadata(data: &[u8]) -> SourceMetadata {
    let mut cursor = Cursor::new(data);
    extract_jpeg_metadata_stream(&mut cursor)
}

fn extract_jpeg_metadata_stream<R: Read + Seek>(reader: &mut R) -> SourceMetadata {
    let mut meta = SourceMetadata::default();
    let mut soi = [0u8; 2];
    if reader.read_exact(&mut soi).is_err() || soi != [0xFF, 0xD8] {
        return meta;
    }
    let mut icc_chunks: Vec<Option<Vec<u8>>> = Vec::new();
    let mut expected_total: Option<usize> = None;

    loop {
        let mut b = [0u8; 1];
        // Advance to next 0xFF marker prefix.
        loop {
            if reader.read_exact(&mut b).is_err() {
                break;
            }
            if b[0] == 0xFF {
                break;
            }
        }
        if b[0] != 0xFF {
            break;
        }
        // Skip fill 0xFF bytes.
        let marker = loop {
            if reader.read_exact(&mut b).is_err() {
                return finalize_jpeg_meta(meta, icc_chunks, expected_total);
            }
            if b[0] != 0xFF {
                break b[0];
            }
        };
        // Stop at SOS (0xDA) or EOI (0xD9) — metadata markers precede image scan data.
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        // Standalone markers without length payload.
        if matches!(marker, 0x01 | 0xD0..=0xD8) {
            continue;
        }
        let mut len_bytes = [0u8; 2];
        if reader.read_exact(&mut len_bytes).is_err() {
            break;
        }
        let seg_len = u16::from_be_bytes(len_bytes) as usize;
        if seg_len < 2 {
            break;
        }
        let payload_len = seg_len - 2;
        if marker == 0xE1 || marker == 0xE2 {
            let mut payload = vec![0u8; payload_len];
            if reader.read_exact(&mut payload).is_err() {
                break;
            }
            if marker == 0xE1 && meta.exif.is_none() && payload.starts_with(b"Exif\0\0") {
                let raw = &payload[6..];
                if raw.len() >= 8 && raw.len() <= MAX_EXIF_BYTES {
                    meta.exif = Some(raw.to_vec());
                }
            } else if marker == 0xE2 && payload.len() > 14 && payload.starts_with(b"ICC_PROFILE\0") {
                let seq = payload[12] as usize;
                let total = payload[13] as usize;
                if seq >= 1 && total >= 1 && seq <= total {
                    match expected_total {
                        None => {
                            expected_total = Some(total);
                            icc_chunks.resize(total, None);
                        }
                        Some(t) if t != total => continue,
                        _ => {}
                    }
                    icc_chunks[seq - 1] = Some(payload[14..].to_vec());
                }
            }
        } else if reader.seek(SeekFrom::Current(payload_len as i64)).is_err() {
            break;
        }
    }

    finalize_jpeg_meta(meta, icc_chunks, expected_total)
}

fn finalize_jpeg_meta(
    mut meta: SourceMetadata,
    icc_chunks: Vec<Option<Vec<u8>>>,
    expected_total: Option<usize>,
) -> SourceMetadata {
    if let Some(total) = expected_total {
        if icc_chunks.len() == total && icc_chunks.iter().all(|c| c.is_some()) {
            let total_size: usize = icc_chunks
                .iter()
                .map(|c| c.as_ref().map_or(0, Vec::len))
                .sum();
            if total_size > 0 && total_size <= MAX_ICC_BYTES {
                let mut combined = Vec::with_capacity(total_size);
                for chunk in icc_chunks.into_iter().flatten() {
                    combined.extend_from_slice(&chunk);
                }
                meta.icc = Some(combined);
            }
        }
    }
    meta
}

fn extract_png_metadata(data: &[u8]) -> SourceMetadata {
    let mut cursor = Cursor::new(data);
    extract_png_metadata_stream(&mut cursor)
}

fn extract_png_metadata_stream<R: Read + Seek>(reader: &mut R) -> SourceMetadata {
    let mut meta = SourceMetadata::default();
    let mut sig = [0u8; 8];
    if reader.read_exact(&mut sig).is_err() || &sig != b"\x89PNG\r\n\x1a\n" {
        return meta;
    }
    loop {
        let mut header = [0u8; 8];
        if reader.read_exact(&mut header).is_err() {
            break;
        }
        let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = [header[4], header[5], header[6], header[7]];
        if &kind == b"eXIf" && meta.exif.is_none() && len >= 8 && len <= MAX_EXIF_BYTES {
            let mut payload = vec![0u8; len];
            if reader.read_exact(&mut payload).is_err() {
                break;
            }
            meta.exif = Some(payload);
            if reader.seek(SeekFrom::Current(4)).is_err() {
                break;
            }
        } else if &kind == b"iCCP" && meta.icc.is_none() && len > 2 && len <= MAX_ICC_BYTES {
            let mut payload = vec![0u8; len];
            if reader.read_exact(&mut payload).is_err() {
                break;
            }
            if let Some(nul) = payload.iter().position(|&b| b == 0) {
                if nul + 2 <= payload.len() && payload[nul + 1] == 0 {
                    let compressed = &payload[nul + 2..];
                    let mut decoder = ZlibDecoder::new(compressed).take((MAX_ICC_BYTES + 1) as u64);
                    let mut icc = Vec::new();
                    if decoder.read_to_end(&mut icc).is_ok()
                        && !icc.is_empty()
                        && icc.len() <= MAX_ICC_BYTES
                    {
                        meta.icc = Some(icc);
                    }
                }
            }
            if reader.seek(SeekFrom::Current(4)).is_err() {
                break;
            }
        } else {
            if reader.seek(SeekFrom::Current(len as i64 + 4)).is_err() {
                break;
            }
        }
        if &kind == b"IEND" {
            break;
        }
    }
    meta
}

fn extract_webp_metadata(data: &[u8]) -> SourceMetadata {
    let mut cursor = Cursor::new(data);
    extract_webp_metadata_stream(&mut cursor)
}

fn extract_webp_metadata_stream<R: Read + Seek>(reader: &mut R) -> SourceMetadata {
    let mut meta = SourceMetadata::default();
    let mut header = [0u8; 12];
    if reader.read_exact(&mut header).is_err()
        || &header[..4] != b"RIFF"
        || &header[8..12] != b"WEBP"
    {
        return meta;
    }
    loop {
        let mut chunk_hdr = [0u8; 8];
        if reader.read_exact(&mut chunk_hdr).is_err() {
            break;
        }
        let kind = [chunk_hdr[0], chunk_hdr[1], chunk_hdr[2], chunk_hdr[3]];
        let len = u32::from_le_bytes([chunk_hdr[4], chunk_hdr[5], chunk_hdr[6], chunk_hdr[7]]) as usize;
        let padded = len + (len & 1);
        if &kind == b"EXIF" && meta.exif.is_none() && len >= 8 && len <= MAX_EXIF_BYTES {
            let mut payload = vec![0u8; len];
            if reader.read_exact(&mut payload).is_err() {
                break;
            }
            if len & 1 == 1 && reader.seek(SeekFrom::Current(1)).is_err() {
                break;
            }
            let raw = payload.strip_prefix(b"Exif\0\0").unwrap_or(&payload);
            if raw.len() >= 8 {
                meta.exif = Some(raw.to_vec());
            }
        } else if &kind == b"ICCP" && meta.icc.is_none() && len > 0 && len <= MAX_ICC_BYTES {
            let mut payload = vec![0u8; len];
            if reader.read_exact(&mut payload).is_err() {
                break;
            }
            if len & 1 == 1 && reader.seek(SeekFrom::Current(1)).is_err() {
                break;
            }
            meta.icc = Some(payload);
        } else if reader.seek(SeekFrom::Current(padded as i64)).is_err() {
            break;
        }
    }
    meta
}

fn extract_tiff_metadata(data: &[u8]) -> SourceMetadata {
    let Ok(mut decoder) = TiffDecoder::new(Cursor::new(data)) else {
        return SourceMetadata::default();
    };
    SourceMetadata {
        exif: None,
        icc: decoder.icc_profile().ok().flatten(),
    }
}

/// Sanitize a raw TIFF/EXIF payload in place so exported files keep photography metadata
/// (camera, lens, exposure, capture time, copyright, GPS) while resetting Orientation to 1,
/// updating pixel dimensions to the exported crop, declaring sRGB ColorSpace and detaching
/// any stale IFD1 thumbnail.
pub fn sanitize_exif_for_export(raw_exif: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if raw_exif.len() < 8 || raw_exif.len() > MAX_EXIF_BYTES {
        return None;
    }
    let little = match &raw_exif[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |buf: &[u8], off: usize| -> Option<u16> {
        let slice: [u8; 2] = buf.get(off..off + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(slice)
        } else {
            u16::from_be_bytes(slice)
        })
    };
    let read_u32 = |buf: &[u8], off: usize| -> Option<u32> {
        let slice: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(slice)
        } else {
            u32::from_be_bytes(slice)
        })
    };
    let write_u16 = |buf: &mut [u8], off: usize, value: u16| {
        let bytes = if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        buf[off..off + 2].copy_from_slice(&bytes);
    };
    let write_u32 = |buf: &mut [u8], off: usize, value: u32| {
        let bytes = if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        buf[off..off + 4].copy_from_slice(&bytes);
    };

    if read_u16(raw_exif, 2)? != 42 {
        return None;
    }
    let ifd0_off = read_u32(raw_exif, 4)? as usize;
    let count0 = read_u16(raw_exif, ifd0_off)? as usize;
    if count0 > 256 {
        return None;
    }
    let entries0_end = ifd0_off.checked_add(2)?.checked_add(count0.checked_mul(12)?)?;
    if entries0_end + 4 > raw_exif.len() {
        return None;
    }

    let mut out = raw_exif.to_vec();
    let mut exif_ifd_off: Option<usize> = None;

    for i in 0..count0 {
        let entry = ifd0_off + 2 + i * 12;
        let tag = read_u16(&out, entry)?;
        let ty = read_u16(&out, entry + 2)?;
        let count = read_u32(&out, entry + 4)?;
        let val_off = entry + 8;

        match tag {
            // Orientation: pixels are already rotated/normalized on canvas -> reset to 1 (Normal).
            0x0112 if ty == 3 && count == 1 => {
                write_u16(&mut out, val_off, 1);
                write_u16(&mut out, val_off + 2, 0);
            }
            // ImageWidth / ImageLength in IFD0
            0x0100 if count == 1 => update_dim_field(&mut out, val_off, ty, width, write_u16, write_u32),
            0x0101 if count == 1 => update_dim_field(&mut out, val_off, ty, height, write_u16, write_u32),
            // ExifIFDPointer
            0x8769 if ty == 4 && count == 1 => {
                exif_ifd_off = Some(read_u32(&out, val_off)? as usize);
            }
            _ => {}
        }
    }

    // Zero out IFD0 next_ifd_offset so stale unedited IFD1 thumbnails are not shown by viewers.
    write_u32(&mut out, entries0_end, 0);

    if let Some(exif_off) = exif_ifd_off {
        if let Some(exif_count) = read_u16(&out, exif_off).map(|c| c as usize) {
            if exif_count <= 256 {
                if let Some(end) = exif_off.checked_add(2).and_then(|v| v.checked_add(exif_count * 12)) {
                    if end <= out.len() {
                        for i in 0..exif_count {
                            let entry = exif_off + 2 + i * 12;
                            let tag = read_u16(&out, entry)?;
                            let ty = read_u16(&out, entry + 2)?;
                            let count = read_u32(&out, entry + 4)?;
                            let val_off = entry + 8;
                            match tag {
                                // PixelXDimension / PixelYDimension
                                0xA002 if count == 1 => {
                                    update_dim_field(&mut out, val_off, ty, width, write_u16, write_u32);
                                }
                                0xA003 if count == 1 => {
                                    update_dim_field(&mut out, val_off, ty, height, write_u16, write_u32);
                                }
                                // ColorSpace: 1 = sRGB (matching exported canvas pixels and embedded sRGB ICC).
                                0xA001 if ty == 3 && count == 1 => {
                                    write_u16(&mut out, val_off, 1);
                                    write_u16(&mut out, val_off + 2, 0);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }

    Some(out)
}

fn update_dim_field(
    buf: &mut [u8],
    val_off: usize,
    ty: u16,
    dim: u32,
    write_u16: impl Fn(&mut [u8], usize, u16),
    write_u32: impl Fn(&mut [u8], usize, u32),
) {
    if ty == 3 {
        write_u16(buf, val_off, dim.min(u16::MAX as u32) as u16);
        write_u16(buf, val_off + 2, 0);
    } else if ty == 4 {
        write_u32(buf, val_off, dim);
    }
}

/// Read dimensions of an exported JPEG or PNG quickly from headers without decoding pixels.
pub fn fast_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") && data.len() >= 24 && &data[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        return Some((w, h));
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 4 <= data.len() {
            while i < data.len() && data[i] != 0xFF {
                i += 1;
            }
            while i < data.len() && data[i] == 0xFF {
                i += 1;
            }
            if i >= data.len() {
                break;
            }
            let marker = data[i];
            i += 1;
            if marker == 0xDA || marker == 0xD9 {
                break;
            }
            if matches!(marker, 0x01 | 0xD0..=0xD8) {
                continue;
            }
            if i + 2 > data.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > data.len() {
                break;
            }
            // SOF0..SOF3, SOF5..SOF7, SOF9..SOF11, SOF13..SOF15
            if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF)
                && seg_len >= 9
            {
                let h = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
                let w = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
                return Some((w, h));
            }
            i += seg_len;
        }
    }
    None
}

/// Inject sanitized EXIF (APP1) and ICC profile (APP2) into an encoded JPEG byte stream.
pub fn inject_jpeg_metadata(
    jpeg: &[u8],
    exif: Option<&[u8]>,
    icc: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if jpeg.len() < 4 || !jpeg.starts_with(&[0xFF, 0xD8]) || !jpeg.ends_with(&[0xFF, 0xD9]) {
        return Err("Invalid JPEG buffer".into());
    }
    let mut out = Vec::with_capacity(
        jpeg.len() + exif.map_or(0, |e| e.len() + 16) + icc.map_or(0, |c| c.len() + 32),
    );
    out.extend_from_slice(&[0xFF, 0xD8]);

    let mut i = 2usize;
    let mut inserted = false;

    let write_meta = |dst: &mut Vec<u8>| {
        if let Some(exif_bytes) = exif {
            if !exif_bytes.is_empty() && exif_bytes.len() <= JPEG_MAX_EXIF_PAYLOAD {
                let seg_len = (2 + 6 + exif_bytes.len()) as u16;
                dst.extend_from_slice(&[0xFF, 0xE1]);
                dst.extend_from_slice(&seg_len.to_be_bytes());
                dst.extend_from_slice(b"Exif\0\0");
                dst.extend_from_slice(exif_bytes);
            }
        }
        if let Some(icc_bytes) = icc {
            if !icc_bytes.is_empty() && icc_bytes.len() <= MAX_ICC_BYTES {
                let chunks: Vec<&[u8]> = icc_bytes.chunks(JPEG_MAX_ICC_CHUNK).collect();
                if chunks.len() <= 255 {
                    let total = chunks.len() as u8;
                    for (idx, chunk) in chunks.into_iter().enumerate() {
                        let seg_len = (2 + 12 + 2 + chunk.len()) as u16;
                        dst.extend_from_slice(&[0xFF, 0xE2]);
                        dst.extend_from_slice(&seg_len.to_be_bytes());
                        dst.extend_from_slice(b"ICC_PROFILE\0");
                        dst.push((idx + 1) as u8);
                        dst.push(total);
                        dst.extend_from_slice(chunk);
                    }
                }
            }
        }
    };

    while i < jpeg.len() {
        if jpeg[i] != 0xFF {
            return Err("Malformed JPEG marker stream".into());
        }
        let marker_start = i;
        while i < jpeg.len() && jpeg[i] == 0xFF {
            i += 1;
        }
        if i >= jpeg.len() {
            return Err("Truncated JPEG marker".into());
        }
        let marker = jpeg[i];
        i += 1;

        // Preserve leading APP0 (JFIF) before inserting APP1/APP2 metadata.
        if marker == 0xE0 && !inserted {
            if i + 2 > jpeg.len() {
                return Err("Truncated JPEG APP0".into());
            }
            let seg_len = u16::from_be_bytes([jpeg[i], jpeg[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > jpeg.len() {
                return Err("Invalid JPEG APP0 length".into());
            }
            out.extend_from_slice(&jpeg[marker_start..i + seg_len]);
            i += seg_len;
            write_meta(&mut out);
            inserted = true;
            continue;
        }

        if !inserted {
            write_meta(&mut out);
            inserted = true;
        }

        // Start of Scan: copy remaining entropy-coded data + EOI verbatim.
        if marker == 0xDA {
            out.extend_from_slice(&jpeg[marker_start..]);
            return Ok(out);
        }
        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            return Ok(out);
        }
        if matches!(marker, 0x01 | 0xD0..=0xD8) {
            out.extend_from_slice(&jpeg[marker_start..i]);
            continue;
        }
        if i + 2 > jpeg.len() {
            return Err("Truncated JPEG segment".into());
        }
        let seg_len = u16::from_be_bytes([jpeg[i], jpeg[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > jpeg.len() {
            return Err("Invalid JPEG segment length".into());
        }
        let payload = &jpeg[i + 2..i + seg_len];
        let skip_duplicate = (marker == 0xE1 && exif.is_some() && payload.starts_with(b"Exif\0\0"))
            || (marker == 0xE2 && icc.is_some() && payload.starts_with(b"ICC_PROFILE\0"));
        if !skip_duplicate {
            out.extend_from_slice(&jpeg[marker_start..i + seg_len]);
        }
        i += seg_len;
    }

    Ok(out)
}

fn write_png_chunk(dst: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    let len = payload.len() as u32;
    dst.extend_from_slice(&len.to_be_bytes());
    dst.extend_from_slice(kind);
    dst.extend_from_slice(payload);
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(kind);
    hasher.update(payload);
    dst.extend_from_slice(&hasher.finalize().to_be_bytes());
}

/// Inject sanitized EXIF (`eXIf`) and ICC profile (`iCCP`) chunks into an encoded PNG.
pub fn inject_png_metadata(
    png: &[u8],
    exif: Option<&[u8]>,
    icc: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Invalid PNG buffer".into());
    }
    let mut out = Vec::with_capacity(
        png.len() + exif.map_or(0, |e| e.len() + 16) + icc.map_or(0, |c| c.len() + 32),
    );
    out.extend_from_slice(&png[..8]);

    let mut pos = 8usize;
    let mut inserted = false;

    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let chunk_end = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or("Invalid PNG chunk length")?;
        if chunk_end > png.len() {
            return Err("Truncated PNG chunk".into());
        }
        let kind: [u8; 4] = png[pos + 4..pos + 8].try_into().unwrap();
        let skip = (icc.is_some() && (&kind == b"iCCP" || &kind == b"sRGB"))
            || (exif.is_some() && &kind == b"eXIf");
        if !skip {
            out.extend_from_slice(&png[pos..chunk_end]);
        }
        if &kind == b"IHDR" && !inserted {
            if let Some(icc_bytes) = icc {
                if !icc_bytes.is_empty() && icc_bytes.len() <= MAX_ICC_BYTES {
                    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                    encoder.write_all(icc_bytes).map_err(|e| e.to_string())?;
                    let compressed = encoder.finish().map_err(|e| e.to_string())?;
                    let mut payload = Vec::with_capacity(6 + compressed.len());
                    payload.extend_from_slice(b"sRGB\0\0");
                    payload.extend_from_slice(&compressed);
                    write_png_chunk(&mut out, b"iCCP", &payload);
                }
            }
            if let Some(exif_bytes) = exif {
                if !exif_bytes.is_empty() && exif_bytes.len() <= MAX_EXIF_BYTES {
                    write_png_chunk(&mut out, b"eXIf", exif_bytes);
                }
            }
            inserted = true;
        }
        pos = chunk_end;
        if &kind == b"IEND" {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage};

    /// Build a minimal valid little-endian EXIF TIFF blob with Make, Orientation=6,
    /// IFD1 thumbnail pointer, and ExifIFD with PixelXDimension, PixelYDimension, ColorSpace=65535.
    fn sample_exif_blob() -> Vec<u8> {
        let mut buf = Vec::new();
        // Header: II, 42, IFD0 at offset 8
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&8u32.to_le_bytes());

        // IFD0 at offset 8: 3 entries (Make, Orientation, ExifIFD)
        buf.extend_from_slice(&3u16.to_le_bytes());
        // Entry 1: Make (0x010F), ASCII (2), count 6 ("Nikon\0") at offset 50
        buf.extend_from_slice(&0x010Fu16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&6u32.to_le_bytes());
        buf.extend_from_slice(&50u32.to_le_bytes());
        // Entry 2: Orientation (0x0112), SHORT (3), count 1, value 6 (Rotate 90 CW)
        buf.extend_from_slice(&0x0112u16.to_le_bytes());
        buf.extend_from_slice(&3u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&6u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        // Entry 3: ExifIFDPointer (0x8769), LONG (4), count 1, offset 56
        buf.extend_from_slice(&0x8769u16.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&56u32.to_le_bytes());
        // next_ifd_offset (stale IFD1 thumbnail pointer = 999)
        buf.extend_from_slice(&999u32.to_le_bytes());
        assert_eq!(buf.len(), 50);

        // Make string at offset 50..56
        buf.extend_from_slice(b"Nikon\0");
        assert_eq!(buf.len(), 56);

        // ExifIFD at offset 56: 3 entries
        buf.extend_from_slice(&3u16.to_le_bytes());
        // ColorSpace (0xA001), SHORT, count 1, value 65535 (Uncalibrated)
        buf.extend_from_slice(&0xA001u16.to_le_bytes());
        buf.extend_from_slice(&3u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&65535u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        // PixelXDimension (0xA002), LONG, count 1, value 6000
        buf.extend_from_slice(&0xA002u16.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&6000u32.to_le_bytes());
        // PixelYDimension (0xA003), LONG, count 1, value 4000
        buf.extend_from_slice(&0xA003u16.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&4000u32.to_le_bytes());
        // End of ExifIFD
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf
    }

    #[test]
    fn sanitize_exif_resets_orientation_updates_dims_sets_srgb_and_clears_ifd1() {
        let raw = sample_exif_blob();
        let clean = sanitize_exif_for_export(&raw, 1200, 800).unwrap();
        // Make string preserved verbatim.
        assert_eq!(&clean[50..56], b"Nikon\0");
        // Orientation reset to 1.
        assert_eq!(image::metadata::Orientation::from_exif_chunk(&clean), Some(image::metadata::Orientation::NoTransforms));
        // IFD1 thumbnail pointer cleared.
        assert_eq!(u32::from_le_bytes(clean[46..50].try_into().unwrap()), 0);
        // ExifIFD ColorSpace = 1 (sRGB), PixelXDimension = 1200, PixelYDimension = 800.
        assert_eq!(u16::from_le_bytes(clean[66..68].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(clean[78..82].try_into().unwrap()), 1200);
        assert_eq!(u32::from_le_bytes(clean[90..94].try_into().unwrap()), 800);
    }

    #[test]
    fn jpeg_and_png_roundtrip_preserve_sanitized_exif_and_srgb_icc() {
        let exif = sanitize_exif_for_export(&sample_exif_blob(), 8, 6).unwrap();
        let icc = srgb_icc_profile().unwrap();

        // Minimal synthetic JPEG (SOI + APP0 + SOF0 + SOS + EOI)
        let mut fake_jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x07, b'J', b'F', b'I', b'F', 0];
        fake_jpg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 8, 0, 6, 0, 8, 1, 1, 0x11, 0]);
        fake_jpg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0xD9]);
        assert_eq!(fast_dimensions(&fake_jpg), Some((8, 6)));

        let jpg_out = inject_jpeg_metadata(&fake_jpg, Some(&exif), Some(icc)).unwrap();
        let extracted_jpg = extract_source_metadata(&jpg_out);
        assert_eq!(extracted_jpg.exif.as_deref(), Some(exif.as_slice()));
        assert_eq!(extracted_jpg.icc.as_deref(), Some(icc));

        // Real PNG generated by image crate.
        let mut png_bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(RgbImage::from_pixel(8, 6, Rgb([200, 100, 50])))
            .write_to(&mut png_bytes, ImageFormat::Png)
            .unwrap();
        let png_raw = png_bytes.into_inner();
        assert_eq!(fast_dimensions(&png_raw), Some((8, 6)));

        let png_out = inject_png_metadata(&png_raw, Some(&exif), Some(icc)).unwrap();
        // Verify resulting PNG still decodes cleanly with the image crate AND carries both chunks.
        let decoded = image::load_from_memory_with_format(&png_out, ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (8, 6));
        let extracted_png = extract_source_metadata(&png_out);
        assert_eq!(extracted_png.exif.as_deref(), Some(exif.as_slice()));
        assert_eq!(extracted_png.icc.as_deref(), Some(icc));
    }

    #[test]
    fn icc_conversion_maps_wide_gamut_adobe_rgb_to_srgb_and_preserves_alpha() {
        let adobe = ColorProfile::new_adobe_rgb().encode().unwrap();
        // Saturated Adobe RGB green (0, 200, 0) maps to a noticeably higher sRGB green value.
        let mut pixels = vec![40u8, 180, 40, 123];
        assert!(convert_rgba8_icc_to_srgb(&mut pixels, &adobe).unwrap());
        assert_eq!(pixels[3], 123);
        assert_ne!(&pixels[..3], &[40, 180, 40]);

        // TIFF with embedded Adobe RGB ICC converts cleanly during encode/preview.
        let mut img = DynamicImage::ImageRgb8(RgbImage::from_pixel(4, 4, Rgb([40, 180, 40])));
        let tiff = encode_tiff_with_icc(&img, Some(&adobe)).unwrap();
        let meta = extract_source_metadata(&tiff);
        assert_eq!(meta.icc.as_deref(), Some(adobe.as_slice()));
        assert!(convert_image_icc_to_srgb(&mut img, &adobe).unwrap());
        assert_ne!(img.to_rgb8().get_pixel(0, 0).0, [40, 180, 40]);
    }
}
