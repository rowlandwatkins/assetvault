use chrono::{NaiveDate, NaiveDateTime};
use std::io::Cursor;
use std::path::Path;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, Debug, Default)]
pub struct LibraryMetadata {
    pub capture_time: Option<NaiveDateTime>,
    pub camera: Option<String>,
    pub aperture: Option<f64>,
    pub iso: Option<u32>,
    pub focal_length: Option<f64>,
}

fn is_ai_filename(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            let lower = name.to_ascii_lowercase();
            [
                "civitai",
                "tensorart",
                "tensor.art",
                "midjourney",
                "dall-e",
                "dalle",
                "stable_diffusion",
                "stablediffusion",
                "novelai",
                "comfyui",
                "invokeai",
            ]
            .iter()
            .any(|m| lower.contains(m))
        })
}

/// Fast heuristic check for AI-generated images: filename markers plus
/// embedded generator metadata / structural markers (PNG text chunks, EXIF
/// user comments, XMP, C2PA/Content Credentials, IPTC DigitalSourceType).
pub fn is_ai_generated(path: &Path) -> bool {
    if is_ai_filename(path) {
        return true;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    if !matches!(
        ext.as_deref(),
        Some(
            "jpg"
                | "jpeg"
                | "png"
                | "webp"
                | "gif"
                | "bmp"
                | "tiff"
                | "tif"
                | "heic"
                | "heif"
                | "avif"
        )
    ) {
        return false;
    }
    let Some(buf) = read_head_tail(path, 256 * 1024) else {
        return false;
    };
    contains_ai_markers(&buf)
}

/// Read up to `n` bytes from the start and (if the file is larger) up to `n`
/// bytes from the end — enough to cover EXIF/XMP/PNG-text/C2PA metadata for
/// most files without loading large images into memory.
fn read_head_tail(path: &Path, n: u64) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len <= n * 2 {
        let mut buf = Vec::with_capacity(len as usize);
        file.read_to_end(&mut buf).ok()?;
        return Some(buf);
    }
    let mut buf = vec![0u8; (n * 2) as usize];
    file.read_exact(&mut buf[..n as usize]).ok()?;
    file.seek(SeekFrom::End(-(n as i64))).ok()?;
    file.read_exact(&mut buf[n as usize..]).ok()?;
    Some(buf)
}

/// AI detection on raw image bytes (scans head and tail only).
pub fn is_ai_generated_bytes(bytes: &[u8]) -> bool {
    const SCAN: usize = 256 * 1024;
    let head = &bytes[..bytes.len().min(SCAN)];
    if contains_ai_markers(head) {
        return true;
    }
    if bytes.len() > SCAN {
        let tail = &bytes[bytes.len() - SCAN..];
        return contains_ai_markers(tail);
    }
    false
}

/// Scan raw metadata bytes for generator names / structural markers, in both
/// UTF-8/ASCII and UTF-16LE.
fn contains_ai_markers(buf: &[u8]) -> bool {
    const UTF8_PLATFORM: &[&[u8]] = &[
        b"Civitai",
        b"Stable Diffusion",
        b"StableDiffusion",
        b"ComfyUI",
        b"NovelAI",
        b"Midjourney",
        b"TensorArt",
        b"InvokeAI",
        b"Automatic1111",
        b"DALL-E",
        b"DALL\xC2\xB7E",
        b"DALLE",
        b"Adobe Firefly",
        b"DreamStudio",
        b"OpenAI",
        b"trainedAlgorithmicMedia",
        b"AI-generated",
        b"AI generated",
    ];
    for marker in UTF8_PLATFORM {
        if contains_bytes(buf, marker) {
            return true;
        }
    }

    const UTF8_STRUCTURAL: &[&[u8]] = &[
        b"Negative prompt",
        b"CFG Scale",
        b"CFG scale",
        b"Sampler:",
        b"Steps:",
        b"Model hash:",
        b"Denoising strength",
        b"Hires upscale",
        b"Clip skip:",
        b"sd-metadata",
        b"invokeai_metadata",
        b"class_type",
    ];
    for marker in UTF8_STRUCTURAL {
        if contains_bytes(buf, marker) {
            return true;
        }
    }

    const UTF16_PLATFORM: &[&str] = &[
        "Civitai",
        "Stable Diffusion",
        "ComfyUI",
        "NovelAI",
        "Midjourney",
        "InvokeAI",
        "DALL-E",
        "DALL·E",
        "Adobe Firefly",
        "trainedAlgorithmicMedia",
    ];
    for marker in UTF16_PLATFORM {
        if contains_utf16le(buf, marker) {
            return true;
        }
    }

    const UTF16_STRUCTURAL: &[&str] = &[
        "Parameters:",
        "Workflow:",
        "Prompt:",
        "Negative prompt",
        "Steps:",
        "Sampler:",
    ];
    for marker in UTF16_STRUCTURAL {
        if contains_utf16le(buf, marker) {
            return true;
        }
    }

    false
}

/// Read EXIF/PNG metadata for a file. Returns lines of "Label: Value".
/// Uses disk cache if available.
pub fn read_metadata(path: &Path) -> Vec<String> {
    // Try cache
    if let Some(cached) = crate::media::cache::load_exif(path)
        && !cached.is_empty()
    {
        return cached;
    }

    read_metadata_from_file(path)
        .unwrap_or_else(|error| vec![format!("Unable to read image metadata: {error}")])
}

/// Parse the file itself and refresh its cache entry. Only failures to read
/// the file are errors.
fn read_metadata_from_file(path: &Path) -> std::io::Result<Vec<String>> {
    let bytes = std::fs::read(path)?;
    let lines = match read_metadata_lines(&bytes) {
        Ok(lines) if lines.is_empty() => {
            vec![String::from("No image metadata found for this file.")]
        }
        Ok(lines) => lines,
        Err(error) => vec![format!("Unable to read image metadata: {error}")],
    };
    // An unchanged readable file produces the same result even if it has no
    // metadata or cannot be decoded. Retry filesystem read failures instead.
    crate::media::cache::save_exif(path, &lines);
    Ok(lines)
}

/// Read metadata from raw bytes.
pub fn read_metadata_lines(bytes: &[u8]) -> std::result::Result<Vec<String>, String> {
    if is_png(bytes) {
        read_png_metadata_lines(bytes)
    } else {
        read_exif_lines(bytes)
    }
}

/// Read the library Insights fields from the same cached metadata lines used
/// by the inspector. Missing values remain missing; filesystem data is not used.
/// `changed` skips those cached lines, which can outlive a file that was
/// replaced by an older one.
pub fn library_metadata(path: &Path, changed: bool) -> std::io::Result<LibraryMetadata> {
    if !changed
        && let Some(cached) = crate::media::cache::load_exif(path)
        && !cached.is_empty()
    {
        return Ok(metadata_from_lines(&cached));
    }
    read_metadata_from_file(path).map(|lines| metadata_from_lines(&lines))
}

/// Read library Insights fields from encoded bytes, including vault items.
pub fn library_metadata_bytes(bytes: &[u8]) -> LibraryMetadata {
    read_metadata_lines(bytes)
        .map(|lines| metadata_from_lines(&lines))
        .unwrap_or_default()
}

/// Read only the capture date while preserving the distinction between a
/// missing EXIF value and metadata that could not be decoded.
pub fn capture_date_status(path: &Path) -> Result<Option<NaiveDateTime>, String> {
    let lines = read_metadata(path);
    if lines.iter().any(|line| is_absent_exif_error(line)) {
        return Ok(None);
    }
    if let Some(error) = lines
        .iter()
        .find_map(|line| line.strip_prefix("Unable to read image metadata: "))
    {
        return Err(error.to_string());
    }
    Ok(capture_time_from_lines(&lines))
}

/// Byte-oriented form used for decrypted vault items.
pub fn capture_date_status_bytes(bytes: &[u8]) -> Result<Option<NaiveDateTime>, String> {
    match read_metadata_lines(bytes) {
        Ok(lines) => Ok(capture_time_from_lines(&lines)),
        Err(error) if is_absent_exif_error(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn is_absent_exif_error(error: &str) -> bool {
    error.to_ascii_lowercase().contains("no exif data found")
}

pub(crate) fn metadata_from_lines(lines: &[String]) -> LibraryMetadata {
    let mut metadata = LibraryMetadata {
        capture_time: capture_time_from_lines(lines),
        ..LibraryMetadata::default()
    };
    let mut make = None;
    let mut model = None;
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        match key {
            "Make" => make = nonempty_metadata_text(value),
            "Model" => model = nonempty_metadata_text(value),
            "FNumber" | "ApertureValue" if metadata.aperture.is_none() => {
                metadata.aperture = parse_metadata_number(value).filter(|value| *value > 0.0);
            }
            "PhotographicSensitivity" | "ISOSpeedRatings" if metadata.iso.is_none() => {
                metadata.iso = parse_metadata_number(value)
                    .filter(|value| value.is_finite() && *value > 0.0)
                    .map(|value| value.round() as u32);
            }
            "FocalLength" if metadata.focal_length.is_none() => {
                metadata.focal_length = parse_metadata_number(value).filter(|value| *value > 0.0);
            }
            _ => {}
        }
    }
    // EXIF Model is normally the complete consumer camera name (for example
    // "iPhone X"); Make is the fallback for bodies that only record a maker.
    metadata.camera = model.or(make);
    metadata
}

fn nonempty_metadata_text(value: &str) -> Option<String> {
    let value = value
        .trim()
        .trim_matches('"')
        .trim()
        .trim_end_matches('\0')
        .trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn parse_metadata_number(value: &str) -> Option<f64> {
    let value = value.trim().trim_matches('"').trim();
    let value = value
        .strip_prefix("f/")
        .or_else(|| value.strip_prefix("ISO "))
        .unwrap_or(value);
    let token = value.split_whitespace().next()?;
    if let Some((numerator, denominator)) = token.split_once('/') {
        let numerator = numerator.parse::<f64>().ok()?;
        let denominator = denominator.parse::<f64>().ok()?;
        (denominator != 0.0).then_some(numerator / denominator)
    } else {
        token.parse::<f64>().ok()
    }
    .filter(|value| value.is_finite())
}

fn capture_time_from_lines(lines: &[String]) -> Option<NaiveDateTime> {
    for tag in ["DateTimeOriginal", "DateTimeDigitized", "DateTime"] {
        for line in lines {
            let Some((key, value)) = line.split_once(": ") else {
                continue;
            };
            if key == tag
                && let Some(capture) = parse_capture_datetime(value)
            {
                return Some(capture);
            }
        }
    }
    None
}

fn parse_capture_datetime(value: &str) -> Option<NaiveDateTime> {
    let value = value.trim();
    for format in ["%Y:%m:%d %H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
        if let Some(prefix) = value.get(..19)
            && let Ok(capture) = NaiveDateTime::parse_from_str(prefix, format)
        {
            return Some(capture);
        }
    }
    for format in ["%Y:%m:%d", "%Y-%m-%d"] {
        if let Some(prefix) = value.get(..10)
            && let Ok(date) = NaiveDate::parse_from_str(prefix, format)
        {
            return date.and_hms_opt(0, 0, 0);
        }
    }
    None
}

fn read_png_metadata_lines(bytes: &[u8]) -> std::result::Result<Vec<String>, String> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let reader = decoder.read_info().map_err(|error| error.to_string())?;
    let info = reader.info();

    let mut lines = vec![
        String::from("Format: PNG"),
        format!("Dimensions: {} × {}", info.width, info.height),
        format!("Bit depth: {:?}", info.bit_depth),
        format!("Color type: {:?}", info.color_type),
    ];

    for text_chunk in &info.uncompressed_latin1_text {
        lines.push(format!("{}: {}", text_chunk.keyword, text_chunk.text));
    }

    for text_chunk in &info.compressed_latin1_text {
        let value = text_chunk.get_text().map_err(|error| error.to_string())?;
        lines.push(format!("{}: {}", text_chunk.keyword, value));
    }

    for text_chunk in &info.utf8_text {
        let value = text_chunk.get_text().map_err(|error| error.to_string())?;
        lines.push(format!("{}: {}", text_chunk.keyword, value));
    }

    Ok(lines)
}

fn read_exif_lines(bytes: &[u8]) -> std::result::Result<Vec<String>, String> {
    let mut reader = Cursor::new(bytes);
    let exif = exif::Reader::new()
        .read_from_container(&mut reader)
        .map_err(|error| error.to_string())?;

    let mut lines = Vec::new();

    for field in exif.fields() {
        if field.tag == exif::Tag::UserComment
            && let exif::Value::Undefined(ref raw, _) = field.value
        {
            let decoded = decode_user_comment(raw);
            if !decoded.is_empty() {
                lines.push(format!("UserComment: {}", decoded));
                continue;
            }
        }
        let value = field.display_value().with_unit(&exif).to_string();
        lines.push(format!("{}: {}", field.tag, value));
    }

    lines.sort();
    Ok(lines)
}

/// Decode an EXIF UserComment value, handling the 8-byte encoding header.
fn decode_user_comment(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }

    if raw.len() >= 8 && &raw[..4] != b"\0\0\0\0" {
        let payload = &raw[8..];

        if &raw[..7] == b"UNICODE" {
            let le: Vec<u16> = payload
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let be: Vec<u16> = payload
                .chunks(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            let le_text = String::from_utf16(&le).ok();
            let be_text = String::from_utf16(&be).ok();
            let score = |s: &str| {
                s.chars()
                    .filter(|c| *c == ' ' || ((*c as u32) >= 0x21 && (*c as u32) < 0x7f))
                    .count()
            };
            let (le_s, be_s) = (
                le_text.as_deref().map(score).unwrap_or(0),
                be_text.as_deref().map(score).unwrap_or(0),
            );
            if le_s >= be_s
                && let Some(t) = le_text
            {
                let t = t.trim().to_string();
                if t.chars()
                    .filter(|c| !c.is_whitespace() && *c != '\0')
                    .count()
                    > 3
                {
                    return t;
                }
            }
            if let Some(t) = be_text {
                let t = t.trim().to_string();
                if t.chars()
                    .filter(|c| !c.is_whitespace() && *c != '\0')
                    .count()
                    > 3
                {
                    return t;
                }
            }
        } else if &raw[..5] == b"ASCII" {
            return String::from_utf8_lossy(payload).trim().to_string();
        } else if &raw[..4] == b"JPEG" {
            return String::from("[JPEG thumbnail]");
        }
    }

    let ascii = String::from_utf8_lossy(raw).trim().to_string();
    let nulls: usize = ascii.chars().filter(|c| *c == '\0').count();
    if nulls * 3 > ascii.len() && raw.len() >= 2 && raw.len() % 2 == 0 {
        let le: Vec<u16> = raw
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        if let Ok(text) = String::from_utf16(&le) {
            let text = text.trim().to_string();
            if !text.is_empty() && text.chars().filter(|c| *c != '\0').count() > 3 {
                return text;
            }
        }
        let be: Vec<u16> = raw
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        if let Ok(text) = String::from_utf16(&be) {
            let text = text.trim().to_string();
            if !text.is_empty() && text.chars().filter(|c| *c != '\0').count() > 3 {
                return text;
            }
        }
    }
    ascii
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn contains_utf16le(haystack: &[u8], needle: &str) -> bool {
    let pattern: Vec<u8> = needle.chars().flat_map(|c| vec![c as u8, 0]).collect();
    if pattern.len() > haystack.len() {
        return false;
    }
    haystack
        .windows(pattern.len())
        .any(|w| w == pattern.as_slice())
}

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_SIGNATURE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_metadata_reads_camera_and_photography_fields() {
        let metadata = library_metadata_bytes(include_bytes!(
            "../../assets/guide/provenance/examples/06-camera-exif.jpg"
        ));
        assert_eq!(
            metadata.capture_time,
            NaiveDate::from_ymd_opt(2026, 12, 16)
                .unwrap()
                .and_hms_opt(10, 0, 0)
        );
        assert_eq!(metadata.camera.as_deref(), Some("Sample Camera X1"));
        assert_eq!(metadata.aperture, Some(2.8));
        assert_eq!(metadata.iso, Some(100));
        assert_eq!(metadata.focal_length, Some(50.0));
    }

    #[test]
    fn capture_date_status_distinguishes_missing_and_unreadable_metadata() {
        let dated = capture_date_status_bytes(include_bytes!(
            "../../assets/guide/provenance/examples/06-camera-exif.jpg"
        ))
        .unwrap();
        assert_eq!(
            dated,
            NaiveDate::from_ymd_opt(2026, 12, 16)
                .unwrap()
                .and_hms_opt(10, 0, 0)
        );
        let missing = capture_date_status_bytes(include_bytes!(
            "../../assets/guide/provenance/examples/07-transparent-logo.png"
        ))
        .unwrap();
        assert_eq!(missing, None);
        let missing_jpeg = capture_date_status_bytes(include_bytes!(
            "../../assets/guide/provenance/examples/05-ai-generated.jpg"
        ))
        .unwrap();
        assert_eq!(missing_jpeg, None);
        assert!(capture_date_status_bytes(b"not an image").is_err());
    }

    #[test]
    fn metadata_numbers_accept_units_prefixes_and_rationals() {
        assert_eq!(parse_metadata_number("f/2.8"), Some(2.8));
        assert_eq!(parse_metadata_number("50 mm"), Some(50.0));
        assert_eq!(parse_metadata_number("14/5"), Some(2.8));
        assert_eq!(parse_metadata_number("ISO 100"), Some(100.0));
        assert_eq!(parse_metadata_number("unknown"), None);
        assert_eq!(parse_metadata_number("1/0"), None);
    }

    #[test]
    fn capture_datetime_accepts_exif_and_iso_forms_only() {
        let expected = NaiveDate::from_ymd_opt(2026, 12, 16)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        assert_eq!(
            parse_capture_datetime("2026:12:16 10:00:00"),
            Some(expected)
        );
        assert_eq!(
            parse_capture_datetime("2026-12-16 10:00:00"),
            Some(expected)
        );
        assert_eq!(
            parse_capture_datetime("2026:12:16"),
            Some(
                NaiveDate::from_ymd_opt(2026, 12, 16)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
            )
        );
        assert_eq!(parse_capture_datetime("16/12/2026 10:00"), None);
        assert_eq!(parse_capture_datetime("not a date"), None);
    }

    #[test]
    fn user_comment_unicode_le_is_decoded() {
        let header = b"UNICODE\0";
        let text: Vec<u8> = "hello"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes().to_vec())
            .collect();
        let mut raw = header.to_vec();
        raw.extend(text);
        assert_eq!(decode_user_comment(&raw), "hello");
    }

    #[test]
    fn user_comment_ascii_is_decoded() {
        let header = b"ASCII\0\0\0";
        let mut raw = header.to_vec();
        raw.extend_from_slice(b"world");
        assert_eq!(decode_user_comment(&raw), "world");
    }

    #[test]
    fn user_comment_civitai_prompt_is_decoded() {
        let header = b"UNICODE\0";
        let prompt = "Steps: 9, Sampler: euler, CFG scale: 1, Seed: 12345";
        let text: Vec<u8> = prompt
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes().to_vec())
            .collect();
        let mut raw = header.to_vec();
        raw.extend(text);
        let decoded = decode_user_comment(&raw);
        assert!(decoded.contains("Steps: 9"));
    }

    #[test]
    fn ai_detection_finds_civitai_marker() {
        let tmp = std::env::temp_dir().join("ai_test_civitai.jpg");
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0];
        data.extend_from_slice(b"Civitai");
        data.extend_from_slice(&[0u8; 100]);
        std::fs::write(&tmp, &data).unwrap();
        assert!(is_ai_generated(&tmp));
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn ai_detection_ignores_normal_photos() {
        let tmp = std::env::temp_dir().join("ai_test_normal.jpg");
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0];
        data.extend_from_slice(b"Canon EOS R5");
        data.extend_from_slice(&[0u8; 200]);
        std::fs::write(&tmp, &data).unwrap();
        assert!(!is_ai_generated(&tmp));
        std::fs::remove_file(&tmp).ok();
    }
}
