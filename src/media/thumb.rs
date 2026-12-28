//! Thumbnail and viewer-preview generation.
//!
//! Uses the `image` crate for formats it can decode (JPEG/PNG/WebP/BMP/TIFF)
//! and falls back to the system for HEIC/HEIF/AVIF: `sips` (ImageIO) on macOS
//! and WIC on Windows. Linux has no fallback.

use image::{DynamicImage, ImageDecoder, ImageReader, metadata::Orientation};
use std::io::Cursor;
use std::path::Path;

#[cfg(any(target_os = "macos", all(test, unix)))]
fn conversion_dir() -> std::io::Result<tempfile::TempDir> {
    use std::os::unix::fs::PermissionsExt;
    tempfile::Builder::new()
        .prefix(".assetvault-image-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
}

#[cfg(all(test, unix))]
#[test]
fn nested_image_conversions_are_private_and_independently_cleaned_up() {
    use std::os::unix::fs::PermissionsExt;
    let input = conversion_dir().unwrap();
    let output = conversion_dir().unwrap();
    assert_ne!(input.path(), output.path());
    assert_eq!(
        input.path().metadata().unwrap().permissions().mode() & 0o077,
        0
    );
    let original = input.path().to_owned();
    drop(output);
    assert!(original.is_dir());
    drop(input);
    assert!(!original.exists());
}

/// Maximum edge length of a generated thumbnail.
const THUMB_MAX: u32 = 256;
/// Maximum edge length of a viewer preview.
pub const PREVIEW_MAX: u32 = 2560;

/// True for 3D model formats the software renderer can draw.
pub fn is_3d(path: &Path) -> bool {
    crate::media::scan::is_supported_3d(path)
}

/// True for formats that need a generated preview/thumbnail rather than a
/// direct `img()` of the source file (HEIC/AVIF via `sips`, 3D via renderer).
pub fn needs_preview(path: &Path) -> bool {
    needs_sips(path) || is_3d(path)
}

/// True for formats the `image` crate can't decode but macOS ImageIO can.
pub fn needs_sips(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "heic" | "heif" | "avif"))
}

/// Decode `path` and encode a JPEG thumbnail (<= 256 px on its longest edge).
pub fn make_thumb(path: &Path) -> Option<Vec<u8>> {
    if is_3d(path) {
        return render_3d_jpeg(path, THUMB_MAX);
    }
    if needs_sips(path) {
        return sips_jpeg(path, THUMB_MAX);
    }
    image_thumb(path).or_else(|| sips_jpeg(path, THUMB_MAX))
}

/// Decode `path` and encode a large JPEG preview for the full-screen viewer.
pub fn make_preview(path: &Path) -> Option<Vec<u8>> {
    if is_3d(path) {
        return render_3d_jpeg(path, PREVIEW_MAX);
    }
    sips_jpeg(path, PREVIEW_MAX)
}

/// Decode a bounded cached JPEG for the startup grid off the UI thread. `sips`
/// leaves the pixels unturned and records the orientation in the thumbnail.
pub fn decode_cached_thumbnail(path: &Path) -> Option<image::RgbaImage> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    let mut reader =
        ImageReader::with_format(std::io::BufReader::new(file), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(THUMB_MAX);
    limits.max_image_height = Some(THUMB_MAX);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let transform = orientation(&mut decoder);
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(transform);
    Some(image.into_rgba8())
}

/// Generate a thumbnail from the exact snapshot being imported, not a second
/// read of a path that may have been moved or changed since selection.
pub fn import_thumb(path: &Path, bytes: &[u8]) -> Option<Vec<u8>> {
    if is_3d(path) {
        let mesh = crate::media::mesh::Mesh::from_bytes(path, bytes).ok()?;
        return render_mesh(mesh, THUMB_MAX);
    }
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_decoder().ok())
        .and_then(thumbnail_from_decoder)
        .or_else(|| sips_jpeg_bytes(bytes, image_extension_hint(bytes), THUMB_MAX))
}

/// Render a 3D model (STL/OBJ) to a JPEG with the software renderer.
fn render_3d_jpeg(path: &Path, size: u32) -> Option<Vec<u8>> {
    render_mesh(crate::media::mesh::Mesh::load(path).ok()?, size)
}

fn render_mesh(mesh: crate::media::mesh::Mesh, size: u32) -> Option<Vec<u8>> {
    let mut renderer = crate::media::render3d::Renderer::new(size, size);
    renderer.load_mesh(mesh);
    // Frame the model: the renderer's camera distance is absolute, so scale it
    // by the model radius.
    let radius = renderer.model_radius().max(1e-4);
    let camera = crate::media::render3d::Camera {
        distance: radius * 3.0,
        ..Default::default()
    };
    renderer.set_camera(camera);
    let frame = renderer.render()?;
    let mut rgb = Vec::with_capacity((frame.width * frame.height * 3) as usize);
    for px in frame.pixels.as_chunks::<4>().0 {
        rgb.extend_from_slice(&px[..3]);
    }
    let img = image::RgbImage::from_raw(frame.width, frame.height, rgb)?;
    let mut buf = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85);
    image::DynamicImage::ImageRgb8(img)
        .write_with_encoder(enc)
        .ok()?;
    Some(buf)
}

// GPUI applies orientation when reading files. Match it for in-memory vault
// images and for thumbnails (whose JPEG encoder strips the source metadata).
fn orientation(decoder: &mut impl ImageDecoder) -> Orientation {
    decoder.orientation().unwrap_or(Orientation::NoTransforms)
}

pub fn decode_oriented(bytes: &[u8]) -> Option<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let transform = orientation(&mut decoder);
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(transform);
    Some(image)
}

/// Guesses an extension hint for `sips` from the ISOBMFF `ftyp` brand. Used
/// for HEIC/HEIF/AVIF bytes from vault items or in-memory previews.
pub fn image_extension_hint(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return match &bytes[8..12] {
            b"avif" | b"avis" => "avif",
            // Apple/HEIF brands; any remaining ISOBMFF ftyp is most likely HEIC.
            _ => "heic",
        };
    }
    "img"
}

/// Decodes an image for analysis (tagging / face detection). Uses the
/// `image` crate first, then falls back to `sips` (macOS) or WIC (Windows) for
/// HEIC/HEIF/AVIF. `max_dim` bounds the generated preview; on macOS the
/// source is passed through a private temporary directory and removed
/// immediately.
pub fn decode_bytes_for_analysis(bytes: &[u8], max_dim: u32) -> Option<DynamicImage> {
    if let Some(image) = decode_oriented(bytes) {
        return Some(image);
    }
    let hint = image_extension_hint(bytes);
    let jpeg = sips_jpeg_bytes(bytes, hint, max_dim)?;
    decode_oriented(&jpeg)
}

/// Decodes a folder image for analysis with fallbacks to the cached/generated
/// preview for formats ImageIO needs (HEIC/AVIF) or unusual files.
pub fn decode_path_bytes_for_analysis(
    path: &Path,
    bytes: &[u8],
    max_dim: u32,
) -> Option<DynamicImage> {
    if let Some(image) = decode_bytes_for_analysis(bytes, max_dim) {
        return Some(image);
    }
    if let Some(preview) = crate::media::cache::preview_path(path)
        && let Ok(jpeg) = std::fs::read(&preview)
        && let Some(image) = decode_oriented(&jpeg)
    {
        return Some(image);
    }
    let jpeg = make_preview(path)?;
    decode_oriented(&jpeg)
}

pub fn decode_path_for_analysis(path: &Path, max_dim: u32) -> Option<DynamicImage> {
    let bytes = std::fs::read(path).ok()?;
    decode_bytes_for_analysis(&bytes, max_dim)
}

pub fn oriented_dimensions(path: &Path) -> Option<(u32, u32)> {
    decoder_dimensions(ImageReader::open(path).ok()?.into_decoder().ok()?)
}

pub fn memory_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    decoder_dimensions(reader.into_decoder().ok()?)
}

fn decoder_dimensions(mut decoder: impl ImageDecoder) -> Option<(u32, u32)> {
    let (w, h) = decoder.dimensions();
    Some(match orientation(&mut decoder) {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => (h, w),
        _ => (w, h),
    })
}

fn image_thumb(path: &Path) -> Option<Vec<u8>> {
    thumbnail_from_decoder(ImageReader::open(path).ok()?.into_decoder().ok()?)
}

fn thumbnail_from_decoder(mut decoder: impl ImageDecoder) -> Option<Vec<u8>> {
    let transform = orientation(&mut decoder);
    let img = DynamicImage::from_decoder(decoder).ok()?;
    let mut thumb = img.thumbnail(THUMB_MAX, THUMB_MAX);
    thumb.apply_orientation(transform);
    let mut buf = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80);
    thumb.write_with_encoder(enc).ok()?;
    Some(buf)
}

/// Convert `path` to a JPEG (max edge `max_dim`) with macOS `sips` and return
/// the bytes. Returns `None` on non-macOS or on any failure.
///
/// `sips` only writes to a file, so the conversion goes through a private
/// (0700) temporary directory that is removed immediately afterwards — this
/// matters when the source is a vault item, whose plaintext image must not
/// linger on disk.
#[cfg(target_os = "macos")]
fn sips_jpeg(path: &Path, max_dim: u32) -> Option<Vec<u8>> {
    let dir = conversion_dir().ok()?;
    let out_file = dir.path().join("out.jpg");
    std::process::Command::new("sips")
        .args(["-s", "format", "jpeg", "-Z", &max_dim.to_string()])
        .arg(path)
        .arg("--out")
        .arg(&out_file)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|_| std::fs::read(&out_file).ok())
}

#[cfg(windows)]
fn sips_jpeg(path: &Path, max_dim: u32) -> Option<Vec<u8>> {
    sips_jpeg_bytes(&std::fs::read(path).ok()?, "", max_dim)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn sips_jpeg(_path: &Path, _max_dim: u32) -> Option<Vec<u8>> {
    None
}

/// Convert raw image bytes (e.g. a decrypted vault blob) to a JPEG via macOS
/// `sips`. `ext` is the source extension hint (e.g. `"heic"`) so sips can
/// identify the format. Uses a private (0700) temp directory removed
/// immediately afterwards.
#[cfg(target_os = "macos")]
pub fn sips_jpeg_bytes(bytes: &[u8], ext: &str, max_dim: u32) -> Option<Vec<u8>> {
    let dir = conversion_dir().ok()?;
    let safe_ext = if ext.chars().all(|c| c.is_ascii_alphanumeric()) && !ext.is_empty() {
        ext
    } else {
        "img"
    };
    let in_file = dir.path().join(format!("in.{safe_ext}"));
    std::fs::write(&in_file, bytes).ok()?;
    sips_jpeg(&in_file, max_dim)
}

/// The same conversion with Windows' own codecs, entirely in memory. Only
/// HEIC/HEIF/AVIF data is handed over; other formats stay with `image`.
#[cfg(windows)]
pub fn sips_jpeg_bytes(bytes: &[u8], _ext: &str, max_dim: u32) -> Option<Vec<u8>> {
    if image_extension_hint(bytes) == "img" {
        return None;
    }
    let image = crate::media::wic::decode(bytes, max_dim)?;
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88);
    DynamicImage::ImageRgb8(image.into_rgb8())
        .write_with_encoder(encoder)
        .ok()?;
    Some(jpeg)
}

/// What to tell someone whose photo could not be shown.
pub fn undecodable_message(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "heic" | "heif" if cfg!(windows) => {
            "Windows cannot open this photo yet. Install HEVC Video Extensions and HEIF Image Extensions from the Microsoft Store, then restart PrismVault. If it still will not open, the file may be damaged."
        }
        "avif" if cfg!(windows) => {
            "Windows cannot open this photo yet. Install AV1 Video Extension and HEIF Image Extensions from the Microsoft Store, then restart PrismVault. If it still will not open, the file may be damaged."
        }
        "heic" | "heif" | "avif" if cfg!(target_os = "linux") => {
            "HEIC and AVIF photos cannot be shown on Linux yet."
        }
        _ => "Unable to decode this image format.",
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn sips_jpeg_bytes(_bytes: &[u8], _ext: &str, _max_dim: u32) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod orientation_tests {
    #[test]
    fn ftyp_brands_suggest_sips_extensions() {
        assert_eq!(image_extension_hint(b"\0\0\0\x18ftypheic\0\0\0\0"), "heic");
        assert_eq!(image_extension_hint(b"\0\0\0\x18ftypavif\0\0\0\0"), "avif");
        assert_eq!(image_extension_hint(b"\xff\xd8\xff"), "img");
    }

    use super::*;

    // Red left half, blue right half. A clockwise turn puts red at the top.
    fn tagged_jpeg(tag: u8) -> Vec<u8> {
        let image = image::RgbImage::from_fn(320, 160, |x, _| {
            image::Rgb(if x < 160 { [255, 0, 0] } else { [0, 0, 255] })
        });
        tag_jpeg(&DynamicImage::ImageRgb8(image), tag)
    }

    fn tag_jpeg(image: &DynamicImage, tag: u8) -> Vec<u8> {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(image)
            .unwrap();
        // APP1 with a little-endian TIFF IFD containing only tag 0x0112.
        let mut exif =
            b"\xff\xe1\x00\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend_from_slice(&[tag, 0, 0, 0, 0, 0, 0, 0]);
        jpeg.splice(2..2, exif);
        jpeg
    }

    #[test]
    fn rotated_thumbnail_matches_memory_viewer_without_double_rotation() {
        let bytes = tagged_jpeg(6);
        let decoder = image::codecs::jpeg::JpegDecoder::new(Cursor::new(&bytes)).unwrap();
        let thumb = thumbnail_from_decoder(decoder).unwrap();
        for data in [&bytes, &thumb] {
            let image = decode_oriented(data).unwrap().into_rgb8();
            assert_eq!(image.height(), image.width() * 2);
            assert!(image.get_pixel(10, 10)[0] > 220);
            assert!(image.get_pixel(10, image.height() - 10)[2] > 220);
        }
    }

    #[test]
    fn startup_preview_honours_the_thumbnail_orientation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("thumb.jpg");
        // Sized like a real thumbnail: the preview refuses anything larger.
        let small = DynamicImage::ImageRgb8(image::RgbImage::from_fn(256, 128, |x, _| {
            image::Rgb(if x < 128 { [255, 0, 0] } else { [0, 0, 255] })
        }));
        for (tag, size) in [(1, (256, 128)), (3, (256, 128)), (6, (128, 256))] {
            std::fs::write(&path, tag_jpeg(&small, tag)).unwrap();
            let image = decode_cached_thumbnail(&path).unwrap();
            assert_eq!(image.dimensions(), size);
            let first = image.get_pixel(10, 10);
            assert!(first[if tag == 3 { 2 } else { 0 }] > 220);
        }
    }

    #[test]
    fn upside_down_image_reverses_pixels_without_swapping_dimensions() {
        let image = decode_oriented(&tagged_jpeg(3)).unwrap().into_rgb8();
        assert_eq!(image.dimensions(), (320, 160));
        assert!(image.get_pixel(10, 10)[2] > 220);
    }
}
