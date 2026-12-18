//! Small helpers: metadata extraction, magic bytes, path cleaning, URL checks.

use crate::civitai_download::log;
use serde_json::{Map, Value};
use std::sync::LazyLock;
use url::Url;

pub const BASE_API_URL: &str = "https://civitai.com/api/v1/images";
pub const MODELS_API_URL: &str = "https://civitai.com/api/v1/models";
pub const CIVITAI_WEB_URL: &str = "https://civitai.red";
pub const IMAGE_API_LIMIT: u32 = 200;

const ALLOWED_API_HOSTS: [&str; 4] = [
    "civitai.com",
    "www.civitai.com",
    "civitai.red",
    "www.civitai.red",
];

pub static WIDTH_PARAM_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"width=\d{3,4}").expect("valid regex"));
pub static MODEL_LINE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?im)^Model:\s*(.+?)\s*$").expect("valid regex")
});

/// Detect a file extension from the first bytes of a response.
pub fn detect_extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(".png");
    }
    if data.starts_with(b"\xff\xd8\xff") {
        return Some(".jpeg");
    }
    if data.starts_with(b"RIFF") && data.len() >= 12 && &data[8..12] == b"WEBP" {
        return Some(".webp");
    }
    if data.len() >= 8 && &data[4..8] == b"ftyp" {
        return Some(".mp4");
    }
    if data.starts_with(b"\x1A\x45\xDF\xA3") {
        return Some(".webm");
    }
    None
}

/// Extract the generation metadata map from an image API item.
pub fn extract_image_meta(item: &Value) -> Map<String, Value> {
    let Some(Value::Object(meta_field)) = item.get("meta") else {
        return Map::new();
    };
    if let Some(Value::Object(nested)) = meta_field.get("meta") {
        if !nested.is_empty() {
            return nested.clone();
        }
    }
    if meta_field.contains_key("prompt")
        || meta_field.contains_key("Model")
        || meta_field.contains_key("seed")
    {
        return meta_field.clone();
    }
    Map::new()
}

/// Format a metadata value as it appears in a `_meta.txt` sidecar.
pub fn meta_value_to_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn is_invalid_path_char(c: char) -> bool {
    matches!(
        c,
        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\t' | '\n' | '\r'
    ) || (c as u32) < 32
}

/// Sanitize a single path component (folder or file name) and cap its length.
pub fn clean_path_component(path_part: &str, max_length: usize) -> String {
    let decoded = path_part
        .replace("%20", " ")
        .replace("%2B", "+")
        .replace("%26", "&");
    let replaced: String = decoded
        .chars()
        .map(|c| if is_invalid_path_char(c) { '_' } else { c })
        .collect();
    let trimmed = replaced.trim_matches(|c| c == '.' || c == ' ' || c == '_');
    let mut collapsed = String::with_capacity(trimmed.len());
    let mut prev_underscore = false;
    for c in trimmed.chars() {
        if c == '_' {
            if !prev_underscore {
                collapsed.push('_');
            }
            prev_underscore = true;
        } else {
            collapsed.push(c);
            prev_underscore = false;
        }
    }

    let mut cleaned = collapsed;
    if cleaned.chars().count() > max_length {
        let shortened = match cleaned.rfind('.') {
            Some(idx) if cleaned[idx + 1..].chars().count() < 10 => {
                let base = &cleaned[..idx];
                let ext = &cleaned[idx + 1..];
                let allowed = max_length
                    .saturating_sub(1 + ext.chars().count())
                    .max(1);
                let new_base: String = base.chars().take(allowed).collect();
                let new_base = new_base.trim_end_matches('_');
                format!("{new_base}.{ext}")
            }
            _ => {
                let trunc: String = cleaned.chars().take(max_length).collect();
                trunc.trim_end_matches('_').to_string()
            }
        };
        cleaned = shortened;
    }

    if cleaned.is_empty() {
        "_".to_string()
    } else {
        cleaned
    }
}

/// Percent-encode a query value (RFC 3986 unreserved characters kept).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Build an image API URL with an explicit page size and metadata enabled.
pub fn image_api_url(params: &[(&str, String)]) -> String {
    let mut url = Url::parse(BASE_API_URL).expect("valid base url");
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("limit", &IMAGE_API_LIMIT.to_string());
        query.append_pair("withMeta", "true");
        for (key, value) in params {
            query.append_pair(key, value);
        }
    }
    url.to_string()
}

/// Validate a `nextPage` URL returned by the API, rejecting unexpected hosts.
pub fn validate_next_page(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let mut url = match Url::parse(raw) {
        Ok(url) => url,
        Err(e) => {
            log::warn(format!("Failed to parse nextPage URL: {e}"));
            return None;
        }
    };
    if url.scheme() != "https" {
        log::warn(format!(
            "Rejected non-HTTPS nextPage URL (scheme: {:?})",
            url.scheme()
        ));
        return None;
    }
    if url.port().is_some() {
        log::warn(format!("Rejected nextPage URL with unexpected port: {raw}"));
        return None;
    }
    let host = url.host_str().unwrap_or("");
    if !ALLOWED_API_HOSTS.contains(&host) {
        log::warn(format!(
            "Rejected nextPage URL with unexpected host: {host:?}"
        ));
        return None;
    }
    if !url.path().starts_with("/api/") {
        log::warn(format!(
            "Rejected nextPage URL with unexpected path: {:?}",
            url.path()
        ));
        return None;
    }
    if url.path().starts_with("/api/v1/images") {
        let has_with_meta = url
            .query_pairs()
            .any(|(k, v)| k == "withMeta" && v == "true");
        if !has_with_meta {
            url.query_pairs_mut().append_pair("withMeta", "true");
            return Some(url.to_string());
        }
    }
    Some(url.to_string())
}

/// HTTP status codes that should be retried.
pub fn retryable_status(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

/// Parse a Retry-After header (seconds or HTTP date), capped at 60 seconds.
pub fn parse_retry_after(value: Option<&str>) -> Option<f64> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    let seconds = if let Ok(n) = value.parse::<f64>() {
        n
    } else {
        let retry_at = chrono::DateTime::parse_from_rfc2822(value).ok()?;
        (retry_at.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_milliseconds() as f64
            / 1000.0
    };
    Some(seconds.clamp(0.0, 60.0))
}

/// Render an identifier value from JSON.
pub fn value_to_id_string(value: &Value) -> Option<String> {
    match value {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// Collect integer IDs from a JSON array field.
pub fn json_i64_vec(value: Option<&Value>) -> Vec<i64> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|v| v.as_i64().or_else(|| v.as_str()?.parse::<i64>().ok()))
        .collect()
}
