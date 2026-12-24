//! Activity-rail icons: host SF Symbols on macOS, Lucide elsewhere or as fallback.

use gpui_kit::assets::IconName;
#[cfg(any(target_os = "macos", test))]
use std::sync::Arc;
#[cfg(any(target_os = "macos", test))]
use vtracer::{ColorImage, Config, Preset};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum Symbol {
    Images,
    AiBrowser,
    People,
    Settings,
    Help,
    Sun,
    Moon,
}

impl Symbol {
    pub(crate) fn lucide(self) -> IconName {
        match self {
            Self::Images => IconName::Images,
            Self::AiBrowser => IconName::Sparkles,
            Self::People => IconName::User,
            Self::Settings => IconName::Settings,
            Self::Help => IconName::CircleQuestionMark,
            Self::Sun => IconName::Sun,
            Self::Moon => IconName::Moon,
        }
    }

    pub(crate) fn optical_scale(self) -> f32 {
        match self {
            Self::Images | Self::Help => 1.0,
            Self::AiBrowser => 1.12,
            Self::People | Self::Settings => 0.96,
            Self::Sun | Self::Moon => 1.06,
        }
    }

    #[cfg(target_os = "macos")]
    fn sf_name(self) -> &'static str {
        match self {
            Self::Images => "photo.on.rectangle",
            Self::AiBrowser => "sparkles",
            Self::People => "person.crop.circle",
            Self::Settings => "gearshape",
            Self::Help => "questionmark.circle",
            Self::Sun => "sun.max",
            Self::Moon => "moon",
        }
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) struct Artwork {
    pub(crate) bytes: Arc<[u8]>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[cfg(any(target_os = "macos", test))]
impl Artwork {
    pub(crate) fn fit(&self, max_extent: f32) -> (f32, f32) {
        let scale = max_extent / self.width.max(self.height) as f32;
        (self.width as f32 * scale, self.height as f32 * scale)
    }
}

#[cfg(target_os = "macos")]
pub(crate) enum CachedSymbol {
    Pending,
    Ready(Option<Arc<Artwork>>),
}

/// Convert decoded symbol pixels into genuine SVG paths. This runs on a
/// background executor; no raster image is embedded in the resulting SVG.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn vectorize(width: u32, height: u32, rgba: Vec<u8>) -> Option<Arc<Artwork>> {
    if width == 0 || height == 0 {
        return None;
    }
    let decoded = image::RgbaImage::from_raw(width, height, rgba)?;
    let scale = 256. / width.max(height) as f32;
    let target_width = ((width as f32 * scale).round() as u32).max(1);
    let target_height = ((height as f32 * scale).round() as u32).max(1);
    let decoded = image::imageops::resize(
        &decoded,
        target_width,
        target_height,
        image::imageops::FilterType::Lanczos3,
    );
    let (width, height) = decoded.dimensions();
    let mut pixels = decoded.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        // Preserve an opaque white background while treating every other
        // antialiased pixel as symbol ink.
        let ink = if alpha == 255 && pixel[..3].iter().all(|channel| *channel >= 250) {
            0
        } else {
            alpha
        };
        let value = (255 - ink) as u8;
        pixel[0] = value;
        pixel[1] = value;
        pixel[2] = value;
        pixel[3] = 255;
    }
    let image = ColorImage {
        pixels,
        width: width as usize,
        height: height as usize,
    };
    let mut config = Config::from_preset(Preset::Bw);
    // Trace the alpha mask rather than luminance so faint hierarchical layers
    // and thin outer rings are not discarded. Pure white remains background.
    config.binary_threshold = 254;
    config.optimize = 2;
    let svg = config.build().ok()?.to_svg(&image).ok()?;
    let svg = svg.replace("fill=\"#000000\"", "fill=\"#2563eb\"");
    // Tracers commonly put ink on the viewport boundary. Expand the user-space
    // viewBox without changing the viewport dimensions so antialiased edges
    // are not clipped by GPUI's sprite atlas. Artwork dimensions stay unchanged.
    let padding = (width.max(height) as f32 * 0.0625).round() as u32;
    let view_box = format!(
        "-{padding} -{padding} {} {}",
        width + 2 * padding,
        height + 2 * padding
    );
    let svg = svg.replacen("<svg ", &format!("<svg viewBox=\"{view_box}\" "), 1);
    if !svg.contains("<path") || svg.contains("<image") {
        return None;
    }
    Some(Arc::new(Artwork {
        bytes: Arc::from(svg.into_bytes()),
        width,
        height,
    }))
}

#[cfg(target_os = "macos")]
pub(crate) mod macos {
    use super::Symbol;
    use objc2::MainThreadMarker;
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{
        NSColor, NSFontWeightRegular, NSImage, NSImageSymbolConfiguration, NSImageSymbolScale,
    };
    use objc2_foundation::NSString;

    /// Export high-resolution pixels on the main thread. Vectorization is
    /// deliberately separate and runs on the background executor.
    pub(crate) fn rasterize(symbol: Symbol) -> Option<(u32, u32, Vec<u8>)> {
        MainThreadMarker::new()?;
        autoreleasepool(|_| {
            let name = NSString::from_str(symbol.sf_name());
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None)?;
            let blue = NSColor::colorWithRed_green_blue_alpha(
                37. / 255.,
                99. / 255.,
                235. / 255.,
                1.,
            );
            let color = NSImageSymbolConfiguration::configurationWithHierarchicalColor(&blue);
            // SAFETY: this is an immutable AppKit font-weight constant.
            let weight = unsafe { NSFontWeightRegular };
            let scale = NSImageSymbolConfiguration::configurationWithPointSize_weight_scale(
                256.,
                weight,
                NSImageSymbolScale::Medium,
            );
            let configuration = scale.configurationByApplyingConfiguration(&color);
            let image = image.imageWithSymbolConfiguration(&configuration)?;
            let data = image.TIFFRepresentation()?;
            let decoded = image::load_from_memory(&data.to_vec()).ok()?.to_rgba8();
            let (width, height) = decoded.dimensions();
            Some((width, height, decoded.into_raw()))
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn optical_scales_are_bounded() {
        for symbol in [
            super::Symbol::Images,
            super::Symbol::AiBrowser,
            super::Symbol::People,
            super::Symbol::Settings,
            super::Symbol::Help,
            super::Symbol::Sun,
            super::Symbol::Moon,
        ] {
            assert!((0.9..=1.2).contains(&symbol.optical_scale()));
        }
    }

    #[test]
    fn vectorized_symbols_are_real_svg_paths_with_preserved_aspect_ratio() {
        let mut image = image::RgbaImage::from_pixel(64, 32, image::Rgba([255, 255, 255, 255]));
        for y in 8..24 {
            for x in 16..48 {
                image.put_pixel(x, y, image::Rgba([37, 99, 235, 255]));
            }
        }
        let artwork = super::vectorize(64, 32, image.into_raw()).expect("SVG artwork");
        assert_eq!((artwork.width, artwork.height), (256, 128));
        assert_eq!(artwork.fit(24.), (24., 12.));
        let svg = std::str::from_utf8(&artwork.bytes).unwrap();
        assert!(svg.contains("viewBox=\"-16 -16 288 160\""));
        assert!(svg.contains("<path"));
        assert!(!svg.contains("<image"));
        assert!(svg.contains("#2563eb"));
    }
}
