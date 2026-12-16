use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Scan folders for AI-generated images (fast: filename + byte scan).
pub fn detect_ai_images(folders: &[PathBuf]) -> HashSet<PathBuf> {
    let mut ai_images = HashSet::new();

    for folder in folders {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_jpeg_png = path.extension().is_some_and(|e| {
                matches!(
                    e.to_str().map(|s| s.to_ascii_lowercase()).as_deref(),
                    Some("jpg" | "jpeg" | "png")
                )
            });
            if !is_jpeg_png {
                continue;
            }

            if is_ai_filename(&path) || is_ai_bytes(&path) {
                ai_images.insert(path);
            }
        }
    }

    ai_images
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
        Some("jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tiff" | "tif" | "heic" | "heif" | "avif")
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

fn is_ai_bytes(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    use std::io::Read;
    let mut buf = Vec::with_capacity(64 * 1024);
    if file.take(64 * 1024).read_to_end(&mut buf).is_err() {
        return false;
    }
    contains_ai_markers(&buf)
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
    if let Some(cached) = crate::media::cache::load_exif(path) {
        if !cached.is_empty() {
            return cached;
        }
    }

    let result = std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| read_metadata_lines(&bytes));

    match result {
        Ok(lines) if lines.is_empty() => {
            vec![String::from("No image metadata found for this file.")]
        }
        Ok(lines) => {
            crate::media::cache::save_exif(path, &lines);
            lines
        }
        Err(error) => vec![format!("Unable to read image metadata: {error}")],
    }
}

/// Read metadata from raw bytes.
pub fn read_metadata_lines(bytes: &[u8]) -> std::result::Result<Vec<String>, String> {
    if is_png(bytes) {
        read_png_metadata_lines(bytes)
    } else {
        read_exif_lines(bytes)
    }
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
        if field.tag == exif::Tag::UserComment {
            if let exif::Value::Undefined(ref raw, _) = field.value {
                let decoded = decode_user_comment(raw);
                if !decoded.is_empty() {
                    lines.push(format!("UserComment: {}", decoded));
                    continue;
                }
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
            if le_s >= be_s {
                if let Some(t) = le_text {
                    let t = t.trim().to_string();
                    if t.chars().filter(|c| !c.is_whitespace() && *c != '\0').count() > 3 {
                        return t;
                    }
                }
            }
            if let Some(t) = be_text {
                let t = t.trim().to_string();
                if t.chars().filter(|c| !c.is_whitespace() && *c != '\0').count() > 3 {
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

pub fn is_ai_image(path: &Path) -> bool {
    is_ai_filename(path) || is_ai_bytes(path)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn contains_utf16le(haystack: &[u8], needle: &str) -> bool {
    let pattern: Vec<u8> = needle
        .chars()
        .flat_map(|c| vec![c as u8, 0])
        .collect();
    if pattern.len() > haystack.len() {
        return false;
    }
    haystack.windows(pattern.len()).any(|w| w == pattern.as_slice())
}

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_SIGNATURE)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        data.extend_from_slice(&vec![0u8; 100]);
        std::fs::write(&tmp, &data).unwrap();
        assert!(is_ai_image(&tmp));
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn ai_detection_ignores_normal_photos() {
        let tmp = std::env::temp_dir().join("ai_test_normal.jpg");
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0];
        data.extend_from_slice(b"Canon EOS R5");
        data.extend_from_slice(&vec![0u8; 200]);
        std::fs::write(&tmp, &data).unwrap();
        assert!(!is_ai_image(&tmp));
        std::fs::remove_file(&tmp).ok();
    }
}
