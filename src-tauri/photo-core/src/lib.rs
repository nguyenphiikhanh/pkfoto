pub mod ai_pipeline;
pub mod ai_runtime;
pub mod camera;
pub mod cleanup;
pub mod hardware;
pub mod metadata;
pub mod names;
pub mod packs;
pub mod portrait;
pub mod retouch;
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader,
    codecs::tiff::TiffDecoder,
};
use std::{
    borrow::Cow,
    fs,
    io::{self, Cursor, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub fn real_dir(dir: &Path) -> Result<(), String> {
    let info = dir.symlink_metadata().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("Reparse point".into());
        }
    }
    if !info.is_dir() || info.is_symlink() {
        return Err("Expected directory".into());
    }
    Ok(())
}

pub fn subfolder(dir: &Path) -> Result<PathBuf, String> {
    real_dir(dir)?;
    let child = dir.join("PK-Foto");
    match fs::create_dir(&child) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.to_string()),
    }
    real_dir(&child)?;
    Ok(child)
}

fn decode(data: &[u8], format: ImageFormat) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(768 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|e| e.to_string())
}

pub fn encode(img: &DynamicImage, format: ImageFormat) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

pub fn preview(data: Vec<u8>) -> Result<Vec<u8>, String> {
    match image::guess_format(&data).map_err(|e| e.to_string())? {
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP => Ok(data),
        ImageFormat::Tiff => {
            let mut decoder = TiffDecoder::new(Cursor::new(&data)).map_err(|e| e.to_string())?;
            let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
            let icc = decoder.icc_profile().ok().flatten();
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(32768);
            limits.max_image_height = Some(32768);
            limits.max_alloc = Some(768 * 1024 * 1024);
            decoder.set_limits(limits).map_err(|e| e.to_string())?;
            let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
            img.apply_orientation(orientation);
            if let Some(profile) = icc.as_deref() {
                let _ = metadata::convert_image_icc_to_srgb(&mut img, profile);
            }
            let srgb = metadata::srgb_icc_profile().ok();
            metadata::encode_png_with_icc(&img, srgb)
        }
        ImageFormat::Bmp => encode(&decode(&data, ImageFormat::Bmp)?, ImageFormat::Png),
        _ => Err("Unsupported file type".into()),
    }
}

// Commit a complete file under an unused name, keeping the extension and original stem.
pub fn publish(
    dir: &Path,
    stem: &str,
    data: &[u8],
    format: Option<&str>,
) -> Result<PathBuf, String> {
    real_dir(dir)?;
    names::safe_name(stem)?;
    let (ext, pixels): (&str, Cow<'_, [u8]>) = match (image::guess_format(data), format) {
        (Ok(ImageFormat::Jpeg), None | Some("jpg" | "jpeg")) if data.ends_with(&[0xff, 0xd9]) => {
            ("jpg", Cow::Borrowed(data))
        }
        (Ok(ImageFormat::Png), None | Some("png")) => ("png", Cow::Borrowed(data)),
        (Ok(ImageFormat::Png), Some(ext @ ("bmp" | "tif"))) => {
            let image = decode(data, ImageFormat::Png)?;
            let format = if ext == "bmp" {
                ImageFormat::Bmp
            } else {
                ImageFormat::Tiff
            };
            (ext, Cow::Owned(encode(&image, format)?))
        }
        _ => return Err("Invalid output format".into()),
    };
    commit(dir, stem, ext, &pixels, false)
}

/// Commit an exported photo while attaching a standard sRGB ICC profile and sanitized EXIF
/// metadata extracted from the source image (orientation reset, dimensions updated, stale thumbnail cleared).
pub fn publish_with_metadata(
    dir: &Path,
    stem: &str,
    data: &[u8],
    format: Option<&str>,
    source: Option<&metadata::SourceMetadata>,
) -> Result<PathBuf, String> {
    real_dir(dir)?;
    names::safe_name(stem)?;
    let dims = metadata::fast_dimensions(data);
    let sanitized_exif = source
        .and_then(|m| m.exif.as_deref())
        .and_then(|raw| dims.and_then(|(w, h)| metadata::sanitize_exif_for_export(raw, w, h)));
    let srgb_icc = metadata::srgb_icc_profile().ok();

    let (ext, pixels): (&str, Cow<'_, [u8]>) = match (image::guess_format(data), format) {
        (Ok(ImageFormat::Jpeg), None | Some("jpg" | "jpeg")) if data.ends_with(&[0xff, 0xd9]) => {
            let enriched =
                metadata::inject_jpeg_metadata(data, sanitized_exif.as_deref(), srgb_icc)?;
            ("jpg", Cow::Owned(enriched))
        }
        (Ok(ImageFormat::Png), None | Some("png")) => {
            let enriched =
                metadata::inject_png_metadata(data, sanitized_exif.as_deref(), srgb_icc)?;
            ("png", Cow::Owned(enriched))
        }
        (Ok(ImageFormat::Png), Some("tif")) => {
            let image = decode(data, ImageFormat::Png)?;
            ("tif", Cow::Owned(metadata::encode_tiff_with_icc(&image, srgb_icc)?))
        }
        (Ok(ImageFormat::Png), Some("bmp")) => {
            let image = decode(data, ImageFormat::Png)?;
            ("bmp", Cow::Owned(encode(&image, ImageFormat::Bmp)?))
        }
        _ => return Err("Invalid output format".into()),
    };
    commit(dir, stem, ext, &pixels, false)
}

pub fn publish_face(dir: &Path, stem: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    real_dir(dir)?;
    names::safe_name(stem)?;
    if bytes.len() > 200 * 1024 * 1024
        || !bytes.starts_with(&[255, 216, 255])
        || !bytes.ends_with(&[255, 217])
    {
        return Err("Invalid face sample JPEG".into());
    }
    let prefix: String = stem.chars().take(110).collect();
    commit(dir, &format!("{prefix}_FaceMau"), "jpg", bytes, true)
}

fn commit(dir: &Path, stem: &str, ext: &str, pixels: &[u8], face: bool) -> Result<PathBuf, String> {
    let mut file = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    file.write_all(pixels).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    for n in 1..=10000 {
        let path = if n == 1 {
            dir.join(format!("{stem}.{ext}"))
        } else if face {
            dir.join(format!("{stem}_{}.{ext}", n - 1))
        } else {
            dir.join(format!("{stem} ({n}).{ext}"))
        };
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.to_string()),
        }
    }
    Err("Too many copies".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_names() {
        for name in [
            "",
            "a/b",
            "..",
            "x.",
            "a:b",
            "LPT9.png",
            "com1",
            "pRn",
            "x?",
            "NUL",
            "x ",
            "bad\0name",
        ] {
            assert!(names::safe_name(name).is_err())
        }
        for name in ["Đà Lạt 02", "a.b", "🪷", "LPT10", "auxiliary"] {
            assert!(names::safe_name(name).is_ok())
        }
        assert_eq!(names::stem(r"C:\ảnh\Đẹp.01.DNG"), "Đẹp.01");
        assert_eq!(names::stem(".test"), ".test");
    }
    #[test]
    fn face_sample_names() {
        let temp = tempfile::tempdir().unwrap();
        let bytes = [255, 216, 255, 1, 255, 217];
        for name in ["Mẫu_FaceMau.jpg", "Mẫu_FaceMau_1.jpg"] {
            let file = publish_face(temp.path(), "Mẫu", &bytes).unwrap();
            assert_eq!(file, temp.path().join(name));
        }
    }
    #[test]
    #[cfg(windows)]
    fn locked_destination_preserves_original_and_publishes_numbered_copy() {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let original = dir.join("Ảnh cưới.png");
        fs::write(&original, b"original").unwrap();
        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&original).unwrap();
        let png = encode(&DynamicImage::new_rgba8(4, 3), ImageFormat::Png).unwrap();
        let copy = publish_with_metadata(dir, "Ảnh cưới", &png, Some("png"), None).unwrap();
        assert_eq!(copy, dir.join("Ảnh cưới (2).png"));
        drop(lock);
        assert_eq!(fs::read(original).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    }

    #[test]
    fn collision_and_formats() {
        let temp = tempfile::tempdir().unwrap();
        let dir = subfolder(temp.path()).unwrap();
        let bytes = encode(&DynamicImage::new_rgba8(4, 3), ImageFormat::Png).unwrap();
        for ext in ["tif", "bmp", "png"] {
            let first = publish(&dir, "Ảnh", &bytes, Some(ext)).unwrap();
            assert_eq!(first, dir.join(format!("Ảnh.{ext}")));
            let second = publish(&dir, "Ảnh", &bytes, Some(ext)).unwrap();
            assert_eq!(second, dir.join(format!("Ảnh (2).{ext}")));
            let result = preview(fs::read(first).unwrap()).unwrap();
            assert_eq!(decode(&result, ImageFormat::Png).unwrap().width(), 4);
        }
        assert!(publish(&dir, "../escape", &bytes, None).is_err());
        assert!(publish(&dir, "broken", &[255, 216, 255], None).is_err());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 6);
    }
    #[cfg(unix)]
    #[test]
    fn reject_link() {
        let root = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(root.path(), root.path().join("PK-Foto")).unwrap();
        assert!(subfolder(root.path()).is_err());
    }
    #[test]
    fn publish_with_metadata_embeds_icc_and_sanitized_exif() {
        let temp = tempfile::tempdir().unwrap();
        let dir = subfolder(temp.path()).unwrap();
        let png = encode(&DynamicImage::new_rgba8(12, 8), ImageFormat::Png).unwrap();
        let source_meta = metadata::SourceMetadata {
            exif: Some({
                // Minimal EXIF with Orientation=6.
                let mut b = Vec::new();
                b.extend_from_slice(b"II");
                b.extend_from_slice(&42u16.to_le_bytes());
                b.extend_from_slice(&8u32.to_le_bytes());
                b.extend_from_slice(&1u16.to_le_bytes());
                b.extend_from_slice(&0x0112u16.to_le_bytes());
                b.extend_from_slice(&3u16.to_le_bytes());
                b.extend_from_slice(&1u32.to_le_bytes());
                b.extend_from_slice(&6u16.to_le_bytes());
                b.extend_from_slice(&0u16.to_le_bytes());
                b.extend_from_slice(&0u32.to_le_bytes());
                b
            }),
            icc: None,
        };
        let png_file = publish_with_metadata(&dir, "Meta", &png, Some("png"), Some(&source_meta)).unwrap();
        let extracted_png = metadata::extract_metadata_from_path(&png_file);
        assert!(extracted_png.icc.is_some());
        assert_eq!(
            image::metadata::Orientation::from_exif_chunk(extracted_png.exif.as_deref().unwrap()),
            Some(image::metadata::Orientation::NoTransforms)
        );
        let tif_file = publish_with_metadata(&dir, "Meta", &png, Some("tif"), Some(&source_meta)).unwrap();
        let extracted_tif = metadata::extract_metadata_from_path(&tif_file);
        assert!(extracted_tif.icc.is_some());
    }
    #[test]
    fn vietnamese_collisions_and_tiff_icc_preview_work_cleanly() {
        let temp = tempfile::tempdir().unwrap();
        let dir = subfolder(temp.path()).unwrap();
        let jpg = [0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 8, 0, 2, 0, 2, 1, 1, 0x11, 0, 0xFF, 0xDA, 0x00, 0x08, 1, 1, 0, 0, 63, 0, 0, 0xFF, 0xD9];
        let stem = "Ảnh cưới Đà Lạt — áo dài";
        for n in 1..=25 {
            let path = publish_with_metadata(&dir, stem, &jpg, Some("jpg"), None).unwrap();
            let expected = if n == 1 {
                format!("{stem}.jpg")
            } else {
                format!("{stem} ({n}).jpg")
            };
            assert_eq!(path.file_name().unwrap().to_str().unwrap(), expected);
        }
        // Exactly 25 files, zero leftover temp files.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 25);

        // Wide-gamut Adobe RGB TIFF converts to sRGB PNG with embedded sRGB ICC on preview().
        let adobe = moxcms::ColorProfile::new_adobe_rgb().encode().unwrap();
        let wide_img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            16,
            12,
            image::Rgb([30, 190, 30]),
        ));
        let tiff = metadata::encode_tiff_with_icc(&wide_img, Some(&adobe)).unwrap();
        let preview_png = preview(tiff).unwrap();
        let meta = metadata::extract_source_metadata(&preview_png);
        assert!(meta.icc.is_some());
        let decoded = decode(&preview_png, ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (16, 12));
        assert_ne!(decoded.to_rgb8().get_pixel(0, 0).0, [30, 190, 30]);
    }
    #[cfg(unix)]
    #[test]
    fn read_only_output_dir_fails_cleanly_without_leaving_temp_files() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let dir = subfolder(temp.path()).unwrap();
        let png = encode(&DynamicImage::new_rgba8(4, 4), ImageFormat::Png).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let result = publish_with_metadata(&dir, "ReadOnly", &png, Some("png"), None);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
}
#[cfg(windows)]
pub mod ultra;
