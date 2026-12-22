// Use the codecs installed on Windows. A missing RAW codec is reported to the caller.
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
    },
    core::HSTRING,
};

struct ComScope;
impl Drop for ComScope {
    fn drop(&mut self) {
        // SAFETY: A successful CoInitializeEx on this thread owns one COM reference.
        unsafe { CoUninitialize() }
    }
}

pub fn decode(path: &Path) -> Result<Vec<u8>, String> {
    let file = HSTRING::from(path.as_os_str());
    // SAFETY: All COM objects remain on this worker and drop before the COM scope.
    // The stride and allocation below cover exactly width * height RGBA pixels.
    let (w, h, pixels) = unsafe {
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
        (w, h, pixels)
    };
    let image = RgbaImage::from_raw(w, h, pixels).ok_or("Invalid pixels")?;
    pk_photo_core::encode(&DynamicImage::ImageRgba8(image), ImageFormat::Png)
}
