//! HEIC/HEIF/AVIF decoding with Windows' own imaging component (WIC).
//!
//! Windows supplies the codecs: HEIF Image Extensions reads the container, and
//! HEVC or AV1 Video Extension decodes HEIC or AVIF. Any of them can be missing,
//! so failure is expected. Decoding is in memory: vault photos never reach disk.

use image::{DynamicImage, RgbaImage, metadata::Orientation};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameDecode,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::w;

/// Refuse absurd sizes before the codec allocates for them.
const MAX_PIXELS: u64 = 300_000_000;

/// Balances COM initialisation on a pooled worker thread.
struct Com(bool);
impl Com {
    fn new() -> Self {
        // A thread already using another model is fine: WIC works in both.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// Decode the main image, upright and at most `max_dim` on its longest edge.
pub fn decode(bytes: &[u8], max_dim: u32) -> Option<DynamicImage> {
    let _com = Com::new();
    unsafe { decode_frame(bytes, max_dim) }.ok().flatten()
}

unsafe fn decode_frame(
    bytes: &[u8],
    max_dim: u32,
) -> windows::core::Result<Option<DynamicImage>> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        // The stream borrows `bytes`; everything using it is dropped on return.
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Ok(None);
        }
        let (width, height) = fit(width, height, max_dim);
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok(RgbaImage::from_raw(width, height, pixels).map(|image| {
            let mut image = DynamicImage::ImageRgba8(image);
            image.apply_orientation(orientation(&frame));
            image
        }))
    }
}

fn orientation(frame: &IWICBitmapFrameDecode) -> Orientation {
    unsafe {
        frame
            .GetMetadataQueryReader()
            .and_then(|reader| {
                let mut value = Default::default();
                reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut value)?;
                Ok(value)
            })
            .ok()
            .and_then(|value| u16::try_from(&value).ok())
            .and_then(|value| Orientation::from_exif(value.try_into().ok()?))
            .unwrap_or(Orientation::NoTransforms)
    }
}

/// Shrink to fit, never enlarge, and never round an edge down to nothing.
fn fit(width: u32, height: u32, max_dim: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_dim {
        return (width, height);
    }
    let scale =
        |edge: u32| ((u64::from(edge) * u64::from(max_dim) / u64::from(longest)) as u32).max(1);
    (scale(width), scale(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_shrink_to_fit_without_vanishing() {
        assert_eq!(fit(4032, 3024, 2560), (2560, 1920));
        assert_eq!(fit(100, 50, 256), (100, 50));
        assert_eq!(fit(100_000, 1, 256), (256, 1));
    }

    #[test]
    fn unreadable_data_is_refused() {
        assert!(decode(b"\0\0\0\x18ftypheic\0\0\0\0", 256).is_none());
        assert!(decode(&[], 256).is_none());
    }
}
