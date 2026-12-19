//! YuNet (OpenCV Zoo `face_detection_yunet_2026may.onnx`) preprocessing,
//! decoding and NMS. Matches OpenCV's `FaceDetectorYN` implementation.

use image::RgbImage;
use ort::session::Session;
use ort::value::Tensor;

pub const YUNET_DIVISOR: u32 = 32;
pub const YUNET_SCORE_THRESHOLD: f32 = 0.6;
pub const YUNET_NMS_THRESHOLD: f32 = 0.3;
pub const YUNET_TOP_K: usize = 5000;

#[derive(Debug, Clone)]
pub struct Detection {
    /// Top-left `(x, y)` and size `(w, h)` in source image pixels.
    pub bbox: [f32; 4],
    /// Five landmarks in source image pixels:
    /// right eye, left eye, nose tip, right mouth corner, left mouth corner
    /// (in image-space left/right, matching YuNet/OpenCV ordering).
    pub landmarks: [[f32; 2]; 5],
    pub score: f32,
}

/// Pads an image to a multiple of 32 with black on right/bottom, returning the
/// padded RGB buffer and the padded dimensions. No resizing.
pub fn pad_image(image: &RgbImage) -> (Vec<u8>, u32, u32) {
    let width = image.width();
    let height = image.height();
    let pad_w = width.div_ceil(YUNET_DIVISOR) * YUNET_DIVISOR;
    let pad_h = height.div_ceil(YUNET_DIVISOR) * YUNET_DIVISOR;
    let mut padded = vec![0u8; (pad_w * pad_h * 3) as usize];
    for y in 0..height {
        let src_start = (y * width * 3) as usize;
        let dst_start = (y * pad_w * 3) as usize;
        let len = (width * 3) as usize;
        padded[dst_start..dst_start + len]
            .copy_from_slice(&image.as_raw()[src_start..src_start + len]);
    }
    (padded, pad_w, pad_h)
}

/// Converts padded RGB pixels to NCHW float32 **BGR** raw 0..255, as OpenCV's
/// `blobFromImage` does for a BGR `cv::Mat` input to `FaceDetectorYN`.
pub fn to_bgr_chw(padded: &[u8], width: u32, height: u32) -> Vec<f32> {
    let plane = (width * height) as usize;
    let mut chw = vec![0.0f32; plane * 3];
    for i in 0..plane {
        let r = padded[i * 3] as f32;
        let g = padded[i * 3 + 1] as f32;
        let b = padded[i * 3 + 2] as f32;
        chw[i] = b;
        chw[plane + i] = g;
        chw[plane * 2 + i] = r;
    }
    chw
}

/// Runs the YuNet detector on an image and returns decoded, NMS-filtered faces
/// in source-image coordinates.
pub fn detect(session: &mut Session, image: &RgbImage) -> Result<Vec<Detection>, String> {
    let (padded, pad_w, pad_h) = pad_image(image);
    let input = to_bgr_chw(&padded, pad_w, pad_h);
    let tensor = Tensor::from_array(([1usize, 3, pad_h as usize, pad_w as usize], input))
        .map_err(|e| format!("YuNet input tensor: {e}"))?;
    let outputs = session
        .run(ort::inputs![tensor])
        .map_err(|e| format!("YuNet inference: {e}"))?;

    let strides = [8u32, 16u32, 32u32];
    let mut candidates: Vec<Detection> = Vec::new();

    for (i, &stride) in strides.iter().enumerate() {
        let suffix = stride.to_string();
        let cols = (pad_w / stride) as usize;
        let rows = (pad_h / stride) as usize;
        let cls_name = format!("cls_{suffix}");
        let obj_name = format!("obj_{suffix}");
        let bbox_name = format!("bbox_{suffix}");
        let kps_name = format!("kps_{suffix}");
        let (_, cls) = outputs[cls_name.as_str()]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("YuNet {cls_name}: {e}"))?;
        let (_, obj) = outputs[obj_name.as_str()]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("YuNet {obj_name}: {e}"))?;
        let (_, bbox) = outputs[bbox_name.as_str()]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("YuNet {bbox_name}: {e}"))?;
        let (_, kps) = outputs[kps_name.as_str()]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("YuNet {kps_name}: {e}"))?;
        let expected = cols * rows;
        if cls.len() < expected
            || obj.len() < expected
            || bbox.len() < expected * 4
            || kps.len() < expected * 10
        {
            return Err(format!("YuNet stride {stride}: unexpected output lengths"));
        }
        let _ = i;

        for r in 0..rows {
            for c in 0..cols {
                let idx = r * cols + c;
                let cls_score = cls[idx].clamp(0.0, 1.0);
                let obj_score = obj[idx].clamp(0.0, 1.0);
                let score = (cls_score * obj_score).sqrt();
                if score < YUNET_SCORE_THRESHOLD {
                    continue;
                }
                let cx = (c as f32 + bbox[idx * 4]) * stride as f32;
                let cy = (r as f32 + bbox[idx * 4 + 1]) * stride as f32;
                let w = bbox[idx * 4 + 2].exp() * stride as f32;
                let h = bbox[idx * 4 + 3].exp() * stride as f32;
                let x1 = cx - w / 2.0;
                let y1 = cy - h / 2.0;
                let mut landmarks = [[0.0f32; 2]; 5];
                for n in 0..5 {
                    landmarks[n][0] = (kps[idx * 10 + 2 * n] + c as f32) * stride as f32;
                    landmarks[n][1] = (kps[idx * 10 + 2 * n + 1] + r as f32) * stride as f32;
                }
                candidates.push(Detection {
                    bbox: [x1, y1, w, h],
                    landmarks,
                    score,
                });
            }
        }
    }

    Ok(nms(candidates, YUNET_NMS_THRESHOLD, YUNET_TOP_K))
}

fn iou(a: &Detection, b: &Detection) -> f32 {
    let [ax, ay, aw, ah] = a.bbox;
    let [bx, by, bw, bh] = b.bbox;
    let x1 = ax.max(bx);
    let y1 = ay.max(by);
    let x2 = (ax + aw).min(bx + bw);
    let y2 = (ay + ah).min(by + bh);
    let w = (x2 - x1).max(0.0);
    let h = (y2 - y1).max(0.0);
    let inter = w * h;
    if inter <= 0.0 {
        return 0.0;
    }
    let union = aw * ah + bw * bh - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// Greedy non-maximum suppression ordered by descending score.
pub fn nms(mut candidates: Vec<Detection>, threshold: f32, top_k: usize) -> Vec<Detection> {
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut kept: Vec<Detection> = Vec::new();
    for candidate in candidates {
        if kept.len() >= top_k {
            break;
        }
        if kept
            .iter()
            .all(|existing| iou(existing, &candidate) <= threshold)
        {
            kept.push(candidate);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(x: f32, y: f32, w: f32, h: f32, score: f32) -> Detection {
        Detection {
            bbox: [x, y, w, h],
            landmarks: [[0.0; 2]; 5],
            score,
        }
    }

    #[test]
    fn padding_rounds_up_to_multiple_of_32_and_preserves_pixels() {
        let image = RgbImage::from_pixel(33, 40, image::Rgb([10, 20, 30]));
        let (padded, w, h) = pad_image(&image);
        assert_eq!((w, h), (64, 64));
        assert_eq!(&padded[0..3], &[10, 20, 30]);
        // Pixel (33, 0) is in the right padding column and must be black.
        let at = |x: usize, y: usize| padded[(y * w as usize + x) * 3];
        assert_eq!(at(32, 0), 10);
        assert_eq!(at(33, 0), 0);
        assert_eq!(at(0, 39), 10);
        assert_eq!(at(0, 40), 0);
    }

    #[test]
    fn bgr_chw_swaps_channels_and_uses_planar_layout() {
        let padded = vec![1u8, 2, 3, 4, 5, 6];
        let chw = to_bgr_chw(&padded, 2, 1);
        assert_eq!(chw, vec![3.0, 6.0, 2.0, 5.0, 1.0, 4.0]);
    }

    #[test]
    fn nms_keeps_highest_score_and_drops_overlaps() {
        let kept = nms(
            vec![
                det(0.0, 0.0, 100.0, 100.0, 0.9),
                det(5.0, 5.0, 100.0, 100.0, 0.8),
                det(300.0, 300.0, 50.0, 50.0, 0.7),
            ],
            0.3,
            5000,
        );
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].score, 0.9);
        assert_eq!(kept[1].score, 0.7);
    }
}
