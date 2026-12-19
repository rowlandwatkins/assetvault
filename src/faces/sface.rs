//! SFace embedding model (`face_recognition_sface_2021dec_int8.onnx`).
//!
//! Input: RGB 112×112, NCHW float32 raw 0..255 (OpenCV `blobFromImage` with
//! `swapRB=true`, scale 1, no mean subtraction). Output: 128-d embedding, not
//! normalised. Match threshold: cosine >= 0.363 (OpenCV `FaceRecognizerSF`).

use ort::session::Session;
use ort::value::Tensor;

use super::align::ALIGNED_SIZE;

pub const EMBEDDING_DIM: usize = 128;
pub const SFACE_MATCH_THRESHOLD: f32 = 0.363;

/// Converts an aligned RGB 112×112 crop to NCHW float32 raw 0..255.
pub fn to_rgb_chw(image: &image::RgbImage) -> Result<Vec<f32>, String> {
    if image.width() != ALIGNED_SIZE || image.height() != ALIGNED_SIZE {
        return Err(format!(
            "SFace expects a {ALIGNED_SIZE}x{ALIGNED_SIZE} crop, got {}x{}",
            image.width(),
            image.height()
        ));
    }
    let plane = (ALIGNED_SIZE * ALIGNED_SIZE) as usize;
    let raw = image.as_raw();
    let mut chw = vec![0.0f32; plane * 3];
    for i in 0..plane {
        chw[i] = raw[i * 3] as f32;
        chw[plane + i] = raw[i * 3 + 1] as f32;
        chw[plane * 2 + i] = raw[i * 3 + 2] as f32;
    }
    Ok(chw)
}

pub fn l2_normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
}

/// Cosine similarity of two L2-normalised embeddings.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Whether a cosine similarity clears the SFace match threshold.
pub fn is_match(cosine_score: f32) -> bool {
    cosine_score >= SFACE_MATCH_THRESHOLD
}

/// Computes the L2-normalised 128-d embedding of an aligned RGB crop.
pub fn embed(session: &mut Session, aligned: &image::RgbImage) -> Result<Vec<f32>, String> {
    let input = to_rgb_chw(aligned)?;
    let tensor = Tensor::from_array((
        [1usize, 3, ALIGNED_SIZE as usize, ALIGNED_SIZE as usize],
        input,
    ))
    .map_err(|e| format!("SFace input tensor: {e}"))?;
    let outputs = session
        .run(ort::inputs![tensor])
        .map_err(|e| format!("SFace inference: {e}"))?;
    let (_, data) = outputs["fc1"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("SFace output: {e}"))?;
    if data.len() != EMBEDDING_DIM {
        return Err(format!(
            "SFace returned {} values, expected {EMBEDDING_DIM}",
            data.len()
        ));
    }
    let mut vector = data.to_vec();
    l2_normalize(&mut vector);
    Ok(vector)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l2_normalize_gives_unit_length_and_keeps_zero_finite() {
        let mut v = vec![3.0, 4.0];
        l2_normalize(&mut v);
        assert!((v[0] - 0.6).abs() < 1e-6 && (v[1] - 0.8).abs() < 1e-6);
        let mut zero = vec![0.0f32; 4];
        l2_normalize(&mut zero);
        assert!(zero.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn cosine_and_threshold() {
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!((cosine(&[1.0, 0.0], &[0.0, 1.0])).abs() < 1e-6);
        assert!(!is_match(0.36));
        assert!(is_match(0.363));
    }

    #[test]
    fn to_rgb_chw_rejects_wrong_size() {
        let small = image::RgbImage::new(32, 32);
        assert!(to_rgb_chw(&small).is_err());
    }
}
