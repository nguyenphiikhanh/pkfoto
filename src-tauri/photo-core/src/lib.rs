pub mod names;
use image::{DynamicImage, ImageFormat, ImageReader};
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
        f @ (ImageFormat::Tiff | ImageFormat::Bmp) => encode(&decode(&data, f)?, ImageFormat::Png),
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
}
