// Use the codecs installed on Windows. A missing RAW codec is reported to the caller.
// Reads EXIF orientation and embedded ICC profile from WIC when provided by the codec.
use image::{DynamicImage, RgbaImage, metadata::Orientation};
use pk_photo_core::metadata::{convert_rgba8_icc_to_srgb, encode_png_with_icc, srgb_icc_profile};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, StructuredStorage::PROPVARIANT,
        },
    },
    core::{HSTRING, w},
};

struct ComScope;
impl Drop for ComScope {
    fn drop(&mut self) {
        // SAFETY: A successful CoInitializeEx on this thread owns one COM reference.
        unsafe { CoUninitialize() }
    }
}

unsafe fn read_orientation(frame: &IWICBitmapFrameDecode) -> Orientation {
    let Ok(reader) = (unsafe { frame.GetMetadataQueryReader() }) else {
        return Orientation::NoTransforms;
    };
    for query in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
        let mut prop = PROPVARIANT::default();
        if unsafe { reader.GetMetadataByName(query, &mut prop) }.is_ok() {
            if let Ok(value) = u16::try_from(&prop) {
                if let Some(orient) = Orientation::from_exif(value as u8) {
                    return orient;
                }
            }
        }
    }
    Orientation::NoTransforms
}

unsafe fn read_icc_profile(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
) -> Option<Vec<u8>> {
    let mut count = 0u32;
    if unsafe { frame.GetColorContexts(&mut [], &mut count) }.is_err() || count == 0 {
        return None;
    }
    let count = (count as usize).min(4);
    let mut contexts: Vec<Option<IWICColorContext>> = (0..count)
        .map(|_| unsafe { factory.CreateColorContext() }.ok())
        .collect();
    let mut actual = 0u32;
    if unsafe { frame.GetColorContexts(&mut contexts, &mut actual) }.is_err() {
        return None;
    }
    for ctx in contexts.into_iter().take(actual as usize).flatten() {
        if unsafe { ctx.GetType() }.ok() != Some(WICColorContextProfile) {
            continue;
        }
        let mut needed = 0u32;
        let _ = unsafe { ctx.GetProfileBytes(&mut [], &mut needed) };
        if needed == 0 || needed > 16 * 1024 * 1024 {
            continue;
        }
        let mut bytes = vec![0u8; needed as usize];
        let mut written = 0u32;
        if unsafe { ctx.GetProfileBytes(&mut bytes, &mut written) }.is_ok() && written > 0 {
            bytes.truncate(written as usize);
            return Some(bytes);
        }
    }
    None
}

pub fn decode(path: &Path) -> Result<Vec<u8>, String> {
    let file = HSTRING::from(path.as_os_str());
    // SAFETY: All COM objects remain on this worker and drop before the COM scope.
    // The stride and allocation below cover exactly width * height RGBA pixels.
    let (w, h, mut pixels, orientation, icc) = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let _com = ComScope;
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
        let decoder = factory
            .CreateDecoderFromFilename(&file, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .map_err(|_| "Raw codec unavailable")?;
        let frame = decoder.GetFrame(0).map_err(|e| e.to_string())?;
        let orientation = read_orientation(&frame);
        let icc = read_icc_profile(&factory, &frame);
        let bitmap = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame)
            .map_err(|e| e.to_string())?;
        let (mut w, mut h) = (0, 0);
        bitmap.GetSize(&mut w, &mut h).map_err(|e| e.to_string())?;
        let size = w
            .checked_mul(h)
            .filter(|n| (1..=100_000_000).contains(n))
            .ok_or("Invalid RAW dimensions")?;
        let mut pixels = vec![0; size as usize * 4];
        bitmap
            .CopyPixels(std::ptr::null(), w * 4, &mut pixels)
            .map_err(|e| e.to_string())?;
        (w, h, pixels, orientation, icc)
    };
    if let Some(profile) = icc.as_deref() {
        let _ = convert_rgba8_icc_to_srgb(&mut pixels, profile);
    }
    let rgba = RgbaImage::from_raw(w, h, pixels).ok_or("Invalid pixels")?;
    let mut image = DynamicImage::ImageRgba8(rgba);
    image.apply_orientation(orientation);
    let srgb = srgb_icc_profile().ok();
    encode_png_with_icc(&image, srgb)
}
