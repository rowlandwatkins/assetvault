//! Five-point ArcFace alignment for SFace.
//!
//! Mirrors OpenCV `FaceRecognizerSF::alignCrop` / `getSimilarityTransformMatrix`:
//! a proper-rotation similarity transform maps the detected landmarks to the
//! canonical 112×112 destination points, then bilinear inverse mapping renders
//! the crop with a black border.

use image::RgbImage;

/// Output side length of the aligned face crop expected by SFace.
pub const ALIGNED_SIZE: u32 = 112;

/// Canonical 112×112 ArcFace landmark positions (OpenCV `FaceRecognizerSF`).
pub const ARCFACE_DST: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

#[derive(Debug, Clone, Copy)]
pub struct Similarity2D {
    /// Scale applied after rotation.
    pub scale: f32,
    /// Rotation angle (radians); matrix is `[[cos, -sin], [sin, cos]]`.
    pub angle: f32,
    /// Translation applied after scale + rotation (maps source to destination).
    pub translation: [f32; 2],
}

impl Similarity2D {
    /// Maps a source point into destination (aligned) coordinates.
    pub fn apply(&self, p: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.angle.sin_cos();
        [
            self.scale * (cos * p[0] - sin * p[1]) + self.translation[0],
            self.scale * (sin * p[0] + cos * p[1]) + self.translation[1],
        ]
    }

    /// Maps a destination (aligned) point back into source coordinates.
    pub fn apply_inverse(&self, p: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.angle.sin_cos();
        let dx = (p[0] - self.translation[0]) / self.scale;
        let dy = (p[1] - self.translation[1]) / self.scale;
        [cos * dx + sin * dy, -sin * dx + cos * dy]
    }
}

/// Computes the proper-rotation similarity transform `dst = s·R(θ)·src + t`
/// minimising the least-squares error over the five landmark pairs.
///
/// This is the closed-form 2-D Procrustes/Umeyama solution used by OpenCV's
/// `getSimilarityTransformMatrix`. Returns `None` when the source landmarks are
/// degenerate (all coincident).
pub fn similarity_transform(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> Option<Similarity2D> {
    let n = src.len() as f32;
    let src_mean = [
        src.iter().map(|p| p[0]).sum::<f32>() / n,
        src.iter().map(|p| p[1]).sum::<f32>() / n,
    ];
    let dst_mean = [
        dst.iter().map(|p| p[0]).sum::<f32>() / n,
        dst.iter().map(|p| p[1]).sum::<f32>() / n,
    ];

    let mut a00 = 0.0f32;
    let mut a01 = 0.0f32;
    let mut a10 = 0.0f32;
    let mut a11 = 0.0f32;
    let mut var_src = 0.0f32;
    for i in 0..src.len() {
        let sx = src[i][0] - src_mean[0];
        let sy = src[i][1] - src_mean[1];
        let dx = dst[i][0] - dst_mean[0];
        let dy = dst[i][1] - dst_mean[1];
        a00 += dx * sx;
        a01 += dx * sy;
        a10 += dy * sx;
        a11 += dy * sy;
        var_src += sx * sx + sy * sy;
    }
    a00 /= n;
    a01 /= n;
    a10 /= n;
    a11 /= n;
    var_src /= n;

    // With A = mean(dst_centered * src_centered^T), the optimal proper rotation
    // angle maximises c*(A00+A11) + s*(A10-A01), hence:
    let sum_rot = a00 + a11;
    let diff_rot = a10 - a01;
    let magnitude = (sum_rot * sum_rot + diff_rot * diff_rot).sqrt();
    if var_src <= f32::EPSILON || magnitude <= f32::EPSILON {
        return None;
    }
    let angle = diff_rot.atan2(sum_rot);
    let scale = magnitude / var_src;
    let (sin, cos) = angle.sin_cos();
    let rotated_mean = [
        scale * (cos * src_mean[0] - sin * src_mean[1]),
        scale * (sin * src_mean[0] + cos * src_mean[1]),
    ];
    Some(Similarity2D {
        scale,
        angle,
        translation: [dst_mean[0] - rotated_mean[0], dst_mean[1] - rotated_mean[1]],
    })
}

/// Aligns a face crop to the 112×112 SFace input using the five landmarks.
///
/// `image` must be RGB; the returned crop is RGB, with bilinear sampling and
/// black (zero) pixels outside the source image, matching OpenCV `warpAffine`.
pub fn align_face(image: &RgbImage, landmarks: &[[f32; 2]; 5]) -> RgbImage {
    let mut out = RgbImage::new(ALIGNED_SIZE, ALIGNED_SIZE);
    let Some(transform) = similarity_transform(landmarks, &ARCFACE_DST) else {
        return out;
    };

    let width = image.width() as i32;
    let height = image.height() as i32;
    let max_x = (width - 1) as f32;
    let max_y = (height - 1) as f32;

    for v in 0..ALIGNED_SIZE {
        for u in 0..ALIGNED_SIZE {
            let src = transform.apply_inverse([u as f32, v as f32]);
            if src[0] < 0.0 || src[1] < 0.0 || src[0] > max_x || src[1] > max_y {
                continue;
            }
            let x0 = src[0].floor() as i32;
            let y0 = src[1].floor() as i32;
            let fx = src[0] - x0 as f32;
            let fy = src[1] - y0 as f32;
            let x1 = (x0 + 1).min(width - 1);
            let y1 = (y0 + 1).min(height - 1);
            let p00 = image.get_pixel(x0 as u32, y0 as u32);
            let p10 = image.get_pixel(x1 as u32, y0 as u32);
            let p01 = image.get_pixel(x0 as u32, y1 as u32);
            let p11 = image.get_pixel(x1 as u32, y1 as u32);
            let mut rgb = [0u8; 3];
            for c in 0..3 {
                let top = p00[c] as f32 * (1.0 - fx) + p10[c] as f32 * fx;
                let bottom = p01[c] as f32 * (1.0 - fx) + p11[c] as f32 * fx;
                rgb[c] = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
            }
            out.put_pixel(u, v, image::Rgb(rgb));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_maps_source_points_onto_destination() {
        // Build source landmarks as a known similarity transform of the
        // canonical points, then check the transform recovers it exactly.
        let angle = -0.2f32;
        let scale = 1.7f32;
        let (s, c) = angle.sin_cos();
        let src = ARCFACE_DST.map(|p| {
            [
                scale * (c * p[0] - s * p[1]) + 120.0,
                scale * (s * p[0] + c * p[1]) + 40.0,
            ]
        });
        let t = similarity_transform(&src, &ARCFACE_DST).unwrap();
        for i in 0..5 {
            let p = t.apply(src[i]);
            assert!(
                (p[0] - ARCFACE_DST[i][0]).abs() < 0.05 && (p[1] - ARCFACE_DST[i][1]).abs() < 0.05,
                "point {i}: got {p:?}, want {:?}",
                ARCFACE_DST[i]
            );
            let back = t.apply_inverse(p);
            assert!((back[0] - src[i][0]).abs() < 0.05 && (back[1] - src[i][1]).abs() < 0.05);
        }
    }

    #[test]
    fn similarity_handles_rotation_and_scale() {
        let src: [[f32; 2]; 5] = [
            [0.0, 0.0],
            [10.0, 0.0],
            [5.0, 5.0],
            [2.0, 10.0],
            [8.0, 10.0],
        ];
        let angle = 0.3f32;
        let scale = 2.0f32;
        let (s, c) = angle.sin_cos();
        let dst = src.map(|p| {
            [
                scale * (c * p[0] - s * p[1]) + 7.0,
                scale * (s * p[0] + c * p[1]) - 3.0,
            ]
        });
        let t = similarity_transform(&src, &dst).unwrap();
        assert!((t.scale - scale).abs() < 1e-4);
        assert!((t.angle - angle).abs() < 1e-4);
    }

    #[test]
    fn degenerate_landmarks_return_none() {
        let p = [[4.0, 4.0]; 5];
        assert!(similarity_transform(&p, &ARCFACE_DST).is_none());
    }

    #[test]
    fn aligned_crop_shape_is_112_and_black_for_degenerate() {
        let image = RgbImage::from_pixel(200, 200, image::Rgb([255, 255, 255]));
        let crop = align_face(&image, &[[10.0, 10.0]; 5]);
        assert_eq!((crop.width(), crop.height()), (112, 112));
        assert_eq!(crop.get_pixel(0, 0), &image::Rgb([0, 0, 0]));
    }
}
