//! GPS / location metadata extraction.
//!
//! Reads EXIF GPS tags from JPEG, TIFF, PNG (eXIf chunk), WebP and HEIC/HEIF
//! containers via `kamadak-exif`.

use exif::{In, Tag, Value};
use serde::{Deserialize, Serialize};
use std::io::{BufReader, Cursor, Seek};
use std::path::Path;

/// A geographic coordinate extracted from image metadata.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<f64>,
}

impl GeoPoint {
    /// "51.50740, -0.12780"
    pub fn coords_text(&self) -> String {
        format!("{:.5}, {:.5}", self.lat, self.lon)
    }

    /// Compact 3-decimal pair for hover hints: "51.500, -0.117".
    pub fn short_text(&self) -> String {
        format!("{:.3}, {:.3}", self.lat, self.lon)
    }

    /// Human readable including altitude when present.
    pub fn display_text(&self) -> String {
        match self.alt {
            Some(alt) => format!("{:.5}, {:.5}  (±{:.0} m)", self.lat, self.lon, alt),
            None => self.coords_text(),
        }
    }
}

/// Read GPS coordinates from the EXIF metadata of a file, falling back to
/// XMP `exif:GPSLatitude` / `exif:GPSLongitude` when there is no EXIF block.
pub fn location(path: &Path) -> Option<GeoPoint> {
    if let Ok(file) = std::fs::File::open(path) {
        let mut reader = BufReader::new(file);
        if let Some(point) = location_from_reader(&mut reader) {
            return Some(point);
        }
    }
    let head_tail = read_head_tail(path, 512 * 1024)?;
    xmp_location(&head_tail)
}

/// Read GPS coordinates from raw file bytes (e.g. a decrypted vault blob).
pub fn location_from_bytes(bytes: &[u8]) -> Option<GeoPoint> {
    if let Some(point) = location_from_reader(&mut Cursor::new(bytes)) {
        return Some(point);
    }
    xmp_location(bytes)
}

/// Read up to `n` bytes from the start and end of a file.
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

/// Extract GPS coordinates from XMP metadata:
/// `exif:GPSLatitude="51,30.0N"` or `<exif:GPSLatitude>51,30,0N</exif:GPSLatitude>`
/// and the matching `exif:GPSLongitude` (degrees, optional minutes/seconds,
/// hemisphere suffix).
fn xmp_location(bytes: &[u8]) -> Option<GeoPoint> {
    let text = String::from_utf8_lossy(bytes);
    let lat = xmp_field(&text, "GPSLatitude")?;
    let lon = xmp_field(&text, "GPSLongitude")?;
    let (lat_value, lat_hemi) = parse_xmp_coord(&lat)?;
    let (lon_value, lon_hemi) = parse_xmp_coord(&lon)?;
    if !matches!(lat_hemi, 'N' | 'S') || !matches!(lon_hemi, 'E' | 'W') {
        return None;
    }
    let lat = if lat_hemi == 'S' {
        -lat_value
    } else {
        lat_value
    };
    let lon = if lon_hemi == 'W' {
        -lon_value
    } else {
        lon_value
    };
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    Some(GeoPoint {
        lat,
        lon,
        alt: None,
    })
}

/// Find `name="value"` or `<...name>value</...name>` in an XMP packet.
fn xmp_field(text: &str, name: &str) -> Option<String> {
    let mut rest = text;
    while let Some(pos) = rest.find(name) {
        let after = &rest[pos + name.len()..];
        let first = after.chars().next()?;
        if first == '=' {
            let value_start = after[1..].trim_start();
            let quoted = value_start
                .strip_prefix('"')
                .or_else(|| value_start.strip_prefix('\''));
            if let Some(quoted) = quoted {
                let quote = value_start.chars().next()?;
                if let Some(end) = quoted.find(quote) {
                    return Some(quoted[..end].to_string());
                }
            }
        } else if first == '>'
            && let Some(end) = after.find('<')
            && !after[1..end].trim().is_empty()
        {
            return Some(after[1..end].trim().to_string());
        }
        rest = &after[1.min(after.len())..];
    }
    None
}

/// Parse an XMP coordinate value: `51,30.0N`, `51,30,15.5N` or `51.5074N`.
fn parse_xmp_coord(value: &str) -> Option<(f64, char)> {
    let value = value.trim();
    let hemisphere = value.chars().last()?.to_ascii_uppercase();
    if !matches!(hemisphere, 'N' | 'S' | 'E' | 'W') {
        return None;
    }
    let number_part = value[..value.len() - hemisphere.len_utf8()].trim();
    let parts: Vec<f64> = number_part
        .split(',')
        .map(|part| part.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut degrees = parts[0];
    if let Some(minutes) = parts.get(1) {
        degrees += minutes / 60.0;
    }
    if let Some(seconds) = parts.get(2) {
        degrees += seconds / 3600.0;
    }
    if !degrees.is_finite() {
        return None;
    }
    Some((degrees.abs(), hemisphere))
}

fn location_from_reader<R: std::io::BufRead + Seek>(reader: &mut R) -> Option<GeoPoint> {
    let exif = exif::Reader::new().read_from_container(reader).ok()?;
    let lat = coordinate(&exif, Tag::GPSLatitude, Tag::GPSLatitudeRef, 'N', 'S')?;
    let lon = coordinate(&exif, Tag::GPSLongitude, Tag::GPSLongitudeRef, 'E', 'W')?;
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    // (0, 0) is almost always a missing/default GPS fix ("null island").
    if lat == 0.0 && lon == 0.0 {
        return None;
    }

    let alt = exif
        .get_field(Tag::GPSAltitude, In::PRIMARY)
        .and_then(|field| {
            let Value::Rational(ref values) = field.value else {
                return None;
            };
            let value = values.first()?.to_f64();
            if !value.is_finite() {
                return None;
            }
            let below = exif
                .get_field(Tag::GPSAltitudeRef, In::PRIMARY)
                .and_then(|field| match field.value {
                    Value::Byte(ref bytes) => bytes.first().copied(),
                    _ => None,
                })
                .unwrap_or(0);
            Some(if below == 1 { -value } else { value })
        });

    Some(GeoPoint { lat, lon, alt })
}

/// Read a DMS rational triple and apply the hemisphere reference.
fn coordinate(
    exif: &exif::Exif,
    value_tag: Tag,
    ref_tag: Tag,
    positive: char,
    negative: char,
) -> Option<f64> {
    let field = exif.get_field(value_tag, In::PRIMARY)?;
    let Value::Rational(ref values) = field.value else {
        return None;
    };
    if values.len() < 3 {
        return None;
    }
    let degrees = values[0].to_f64();
    let minutes = values[1].to_f64();
    let seconds = values[2].to_f64();
    if !degrees.is_finite() || !minutes.is_finite() || !seconds.is_finite() {
        return None;
    }
    let mut value = degrees + minutes / 60.0 + seconds / 3600.0;

    let reference = exif
        .get_field(ref_tag, In::PRIMARY)
        .map(|field| field.display_value().to_string());
    if let Some(reference) = reference {
        let raw = reference.trim();
        if let Some(c) = raw.chars().next() {
            if c.eq_ignore_ascii_case(&negative) {
                value = -value;
            } else if !c.eq_ignore_ascii_case(&positive) {
                return None;
            }
        }
    } else if value < 0.0 {
        // No reference: only negative rationals carry sign.
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal little-endian TIFF with an Exif IFD and a GPS IFD.
    fn build_tiff(
        lat: (u32, u32, u32),
        lat_ref: &str,
        lon: (u32, u32, u32),
        lon_ref: &str,
    ) -> Vec<u8> {
        // Layout (EXIF puts both pointers in IFD0):
        // 0   : header (8 bytes)
        // 8   : IFD0 (2 + 2*12 + 4 = 30 bytes) -> Exif IFD at 38, GPS IFD at 44
        // 38  : Exif IFD (count 0 + next 0 = 6 bytes)
        // 44  : GPS IFD (2 + 4*12 + 4 = 54 bytes) -> ends 98
        // 98  : GPSLatitude 3 rationals (24)
        // 122 : GPSLongitude 3 rationals (24)
        let exif_ifd_off: u32 = 38;
        let gps_ifd_off: u32 = 44;
        let lat_data_off: u32 = 98;
        let lon_data_off: u32 = 122;

        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"II");
        out.extend_from_slice(&42u16.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());

        // IFD0: ExifIFDPointer (0x8769) then GPSInfoIFDPointer (0x8825).
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&0x8769u16.to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&exif_ifd_off.to_le_bytes());
        out.extend_from_slice(&0x8825u16.to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&gps_ifd_off.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(out.len(), 38);

        // Exif IFD: empty.
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(out.len(), 44);

        // GPS IFD: 4 entries.
        out.extend_from_slice(&4u16.to_le_bytes());
        // GPSLatitudeRef (0x0001) ASCII count 2 inline "N\0"
        out.extend_from_slice(&0x0001u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        let mut refval = [0u8; 4];
        refval[..lat_ref.len()].copy_from_slice(lat_ref.as_bytes());
        out.extend_from_slice(&refval);
        // GPSLatitude (0x0002) RATIONAL count 3 -> offset
        out.extend_from_slice(&0x0002u16.to_le_bytes());
        out.extend_from_slice(&5u16.to_le_bytes());
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&lat_data_off.to_le_bytes());
        // GPSLongitudeRef (0x0003) ASCII count 2 inline
        out.extend_from_slice(&0x0003u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        let mut refval = [0u8; 4];
        refval[..lon_ref.len()].copy_from_slice(lon_ref.as_bytes());
        out.extend_from_slice(&refval);
        // GPSLongitude (0x0004) RATIONAL count 3 -> offset
        out.extend_from_slice(&0x0004u16.to_le_bytes());
        out.extend_from_slice(&5u16.to_le_bytes());
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&lon_data_off.to_le_bytes());
        // next IFD = 0
        out.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(out.len(), 98);

        for value in [lat.0, lat.1, lat.2, lon.0, lon.1, lon.2] {
            out.extend_from_slice(&value.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
        }
        out
    }

    #[test]
    fn parses_gps_from_tiff_bytes() {
        let tiff = build_tiff((51, 30, 0), "N", (0, 7, 0), "W");
        let point = location_from_bytes(&tiff).expect("gps point");
        assert!((point.lat - 51.5).abs() < 1e-6, "lat = {}", point.lat);
        assert!((point.lon - -0.116666).abs() < 1e-4, "lon = {}", point.lon);
        assert_eq!(point.alt, None);
    }

    #[test]
    fn applies_south_east_hemispheres() {
        let tiff = build_tiff((33, 52, 0), "S", (151, 12, 0), "E");
        let point = location_from_bytes(&tiff).expect("gps point");
        assert!(point.lat < 0.0);
        assert!(point.lon > 0.0);
    }

    #[test]
    fn rejects_garbage_and_zero() {
        assert!(location_from_bytes(b"not an image").is_none());
        assert!(location_from_bytes(&build_tiff((0, 0, 0), "N", (0, 0, 0), "E")).is_none());
    }

    #[test]
    fn parses_xmp_gps_attribute() {
        let xmp = br#"<rdf:Description exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7,30W" />"#;
        let point = xmp_location(xmp).expect("xmp point");
        assert!((point.lat - 51.5).abs() < 1e-6);
        assert!((point.lon - -0.125).abs() < 1e-4);
    }

    #[test]
    fn parses_xmp_gps_element() {
        let xmp = br#"<exif:GPSLatitude>33,51.24S</exif:GPSLatitude><exif:GPSLongitude>151,12.55E</exif:GPSLongitude>"#;
        let point = xmp_location(xmp).expect("xmp point");
        assert!(point.lat < 0.0);
        assert!(point.lon > 0.0);
    }

    #[test]
    fn ignores_xmp_refs_and_invalid() {
        let xmp = br#"exif:GPSLatitudeRef="N" exif:GPSLatitude="garbage" exif:GPSLongitude="0,0E""#;
        assert!(xmp_location(xmp).is_none());
    }

    #[test]
    fn display_text_formats() {
        let p = GeoPoint {
            lat: 51.5074,
            lon: -0.1278,
            alt: Some(12.0),
        };
        assert_eq!(p.coords_text(), "51.50740, -0.12780");
        assert!(p.display_text().contains("51.50740, -0.12780"));
        assert!(p.display_text().contains("12 m"));
    }
}
