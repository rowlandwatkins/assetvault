//! HDR detection for HEIC/HEIF images.
//!
//! Parses the ISOBMFF (ISO Base Media File Format) box tree to check:
//! - `pixi` box: `essential_samp_size` (bit depth). > 3 means > 8-bit.
//! - `colr` box with `nclx` type: transfer characteristic 16 (PQ) or 18 (HLG) = HDR.
//!
//! HDR is true if either signal is present.

use std::fs::File;
use std::io::Read;
use std::path::Path;

const HDR_SCAN_BYTES: usize = 64 * 1024;

/// Result of HDR detection on a HEIC file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HdrInfo {
    /// True if the image appears to be HDR.
    pub is_hdr: bool,
    /// Bit depth from `pixi` box (2^value), or None if not found.
    pub bit_depth: Option<u8>,
    /// Transfer characteristic from `nclx` (16=PQ, 18=HLG), or None.
    pub transfer: Option<u16>,
}

/// Return whether a path has a HEIC/HEIF filename extension.
pub fn is_heic_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("heic") || extension.eq_ignore_ascii_case("heif")
        })
}

fn is_heif_brand(brand: &[u8]) -> bool {
    matches!(
        brand,
        b"heic"
            | b"heif"
            | b"heix"
            | b"hevc"
            | b"hevx"
            | b"heim"
            | b"heis"
            | b"hevm"
            | b"hevs"
            | b"mif1"
            | b"msf1"
    )
}

/// Detect HDR from HEIC/HEIF bytes without writing plaintext to disk.
///
/// Only the first 64KB is inspected. Non-HEIF brands, truncated input, and
/// data without a `meta` box return `None` so callers can omit the badge.
pub fn detect_heic_hdr_bytes(bytes: &[u8]) -> Option<HdrInfo> {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let ftyp_size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if ftyp_size < 16 || ftyp_size > bytes.len() || !is_heif_brand(&bytes[8..12]) {
        return None;
    }

    let data = &bytes[..bytes.len().min(HDR_SCAN_BYTES)];
    let meta_pos = find_meta_box(data)?;
    let meta_size = u32::from_be_bytes([
        data[meta_pos],
        data[meta_pos + 1],
        data[meta_pos + 2],
        data[meta_pos + 3],
    ]) as usize;
    let meta_end = (meta_pos + meta_size).min(data.len());
    let mut info = HdrInfo::default();
    // meta box has a 4-byte version/flags after the 8-byte header
    walk_boxes(data, meta_pos + 12, meta_end, &mut info, 0);
    // Determine HDR: PQ/HLG transfer OR > 8-bit
    info.is_hdr = info.transfer.map(|t| t == 16 || t == 18).unwrap_or(false)
        || info.bit_depth.map(|b| b > 3).unwrap_or(false);
    Some(info)
}

/// Detect HDR in a HEIC/HEIF file by parsing its ISOBMFF box tree.
///
/// Only reads the first 64KB (enough for the `meta` box), not the full `mdat`.
/// Returns `Ok(None)` for readable data without a recognized HDR result.
/// An I/O error is separate so the caller does not cache a failed read.
pub fn detect_heic_hdr(path: &Path) -> std::io::Result<Option<HdrInfo>> {
    let file = File::open(path)?;
    let mut buf = Vec::with_capacity(HDR_SCAN_BYTES);
    file.take(HDR_SCAN_BYTES as u64).read_to_end(&mut buf)?;
    Ok(detect_heic_hdr_bytes(&buf))
}

fn find_meta_box(data: &[u8]) -> Option<usize> {
    let mut pos = 0;
    while pos + 8 <= data.len() {
        let size =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        if size < 8 {
            return None;
        }
        if &data[pos + 4..pos + 8] == b"meta" {
            return Some(pos);
        }
        pos += size;
    }
    None
}

fn walk_boxes(data: &[u8], start: usize, end: usize, info: &mut HdrInfo, depth: usize) {
    if depth > 8 {
        return;
    }
    let end = end.min(data.len());
    let mut pos = start;
    while pos + 8 <= end {
        let size =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        if size < 8 || pos + size > data.len() {
            break;
        }
        let btype = &data[pos + 4..pos + 8];

        if btype == b"pixi" && size >= 13 {
            let bit_depth = data[pos + 12];
            if info.bit_depth.is_none() {
                info.bit_depth = Some(bit_depth);
            }
        }

        if btype == b"colr" && size >= 19 && &data[pos + 8..pos + 12] == b"nclx" {
            let transfer = u16::from_be_bytes([data[pos + 14], data[pos + 15]]);
            info.transfer = Some(transfer);
        }

        if matches!(btype, b"iprp" | b"ipco" | b"ipma" | b"iinf" | b"iref") {
            walk_boxes(data, pos + 8, pos + size, info, depth + 1);
        }

        pos += size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_heic(primaries: Option<u16>, transfer: Option<u16>, bit_depth: Option<u8>) -> Vec<u8> {
        let mut ipco_payload = Vec::new();

        if let (Some(p), Some(t)) = (primaries, transfer) {
            let mut box_data = Vec::new();
            let nclx_payload = [
                p.to_be_bytes()[0],
                p.to_be_bytes()[1],
                t.to_be_bytes()[0],
                t.to_be_bytes()[1],
                0,
                0,
                0,
            ];
            let colr_size = 8 + 4 + nclx_payload.len();
            box_data.extend_from_slice(&(colr_size as u32).to_be_bytes());
            box_data.extend_from_slice(b"colr");
            box_data.extend_from_slice(b"nclx");
            box_data.extend_from_slice(&nclx_payload);
            ipco_payload.extend_from_slice(&box_data);
        }

        if let Some(bd) = bit_depth {
            let pixi_payload = [0, 0, 0, 0, bd, 0, 0, 1, 0, 0];
            let pixi_size = 8 + pixi_payload.len();
            let mut box_data = Vec::new();
            box_data.extend_from_slice(&(pixi_size as u32).to_be_bytes());
            box_data.extend_from_slice(b"pixi");
            box_data.extend_from_slice(&pixi_payload);
            ipco_payload.extend_from_slice(&box_data);
        }

        let ipco_size = 8 + ipco_payload.len();
        let mut ipco = Vec::new();
        ipco.extend_from_slice(&(ipco_size as u32).to_be_bytes());
        ipco.extend_from_slice(b"ipco");
        ipco.extend_from_slice(&ipco_payload);

        let iprp_size = 8 + ipco.len();
        let mut iprp = Vec::new();
        iprp.extend_from_slice(&(iprp_size as u32).to_be_bytes());
        iprp.extend_from_slice(b"iprp");
        iprp.extend_from_slice(&ipco);

        let meta_size = 12 + iprp.len();
        let mut meta = Vec::new();
        meta.extend_from_slice(&(meta_size as u32).to_be_bytes());
        meta.extend_from_slice(b"meta");
        meta.extend_from_slice(&[0, 0, 0, 0]);
        meta.extend_from_slice(&iprp);

        let mut file = Vec::new();
        file.extend_from_slice(&16u32.to_be_bytes());
        file.extend_from_slice(b"ftyp");
        file.extend_from_slice(b"heic");
        file.extend_from_slice(&[0, 0, 0, 0]);
        file.extend_from_slice(&meta);
        file
    }

    #[test]
    fn sdr_8bit_is_not_hdr() {
        let data = make_heic(Some(1), Some(1), Some(3));
        let tmp = std::env::temp_dir().join("hdr_test_sdr.heic");
        std::fs::write(&tmp, &data).unwrap();
        let info = detect_heic_hdr(&tmp).unwrap().unwrap();
        assert!(!info.is_hdr);
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn hdr10_pq_is_hdr() {
        let data = make_heic(Some(9), Some(16), Some(3));
        let tmp = std::env::temp_dir().join("hdr_test_pq.heic");
        std::fs::write(&tmp, &data).unwrap();
        let info = detect_heic_hdr(&tmp).unwrap().unwrap();
        assert!(info.is_hdr);
        assert_eq!(info.transfer, Some(16));
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn hlg_is_hdr() {
        let data = make_heic(Some(9), Some(18), Some(3));
        let tmp = std::env::temp_dir().join("hdr_test_hlg.heic");
        std::fs::write(&tmp, &data).unwrap();
        let info = detect_heic_hdr(&tmp).unwrap().unwrap();
        assert!(info.is_hdr);
        assert_eq!(info.transfer, Some(18));
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn ten_bit_is_hdr() {
        let data = make_heic(Some(1), Some(1), Some(4));
        let tmp = std::env::temp_dir().join("hdr_test_10bit.heic");
        std::fs::write(&tmp, &data).unwrap();
        let info = detect_heic_hdr(&tmp).unwrap().unwrap();
        assert!(info.is_hdr);
        assert_eq!(info.bit_depth, Some(4));
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn byte_detection_filters_brands_and_truncation() {
        let mut hdr = make_heic(Some(9), Some(16), Some(3));
        assert!(detect_heic_hdr_bytes(&hdr).is_some_and(|info| info.is_hdr));

        let sdr = make_heic(Some(1), Some(1), Some(3));
        assert!(detect_heic_hdr_bytes(&sdr).is_some_and(|info| !info.is_hdr));

        for brand in [b"avif", b"isom"] {
            hdr[8..12].copy_from_slice(brand);
            assert!(detect_heic_hdr_bytes(&hdr).is_none());
        }
        assert!(detect_heic_hdr_bytes(&hdr[..12]).is_none());
        assert!(is_heic_path(Path::new("photo.HEIC")));
        assert!(!is_heic_path(Path::new("photo.avif")));
    }

    #[test]
    fn non_heic_file_returns_none() {
        let tmp = std::env::temp_dir().join("hdr_test_jpg.jpg");
        std::fs::write(&tmp, b"\xFF\xD8\xFF\xE0not a heic").unwrap();
        assert_eq!(detect_heic_hdr(&tmp).unwrap(), None);
        std::fs::remove_file(&tmp).ok();
    }

    #[test]
    fn missing_heic_file_returns_an_io_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = detect_heic_hdr(&temp.path().join("missing.heic")).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    }
}
