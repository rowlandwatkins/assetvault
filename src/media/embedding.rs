#![allow(dead_code, reason = "used until I add SigLIP")]

use crate::vault::format::REVISION_LEN;

pub(crate) const STUB_MODEL_ID: u16 = 0;
pub(crate) const STUB_REVISION: [u8; REVISION_LEN] = *b"stub-v1\0";
pub(crate) const STUB_DIM: u16 = 768;
pub(crate) const DTYPE_F32: u8 = 0;
pub(crate) const SCHEMA_V1: u8 = 1;

pub(crate) fn embed(bytes: &[u8]) -> Vec<f32> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(bytes);

    let mut noise = vec![0u8; STUB_DIM as usize * 4];
    hasher.finalize_xof().fill(&mut noise);

    let mut vector: Vec<f32> = noise
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| {
            let raw = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            raw as f32 / u32::MAX as f32 * 2.0 - 1.0
        })
        .collect();

    normalise(&mut vector);
    vector
}

pub(crate) fn normalise(vector: &mut [f32]) {
    let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();

    if length > f32::EPSILON {
        for value in vector.iter_mut() {
            *value /= length;
        }
    }
}

pub(crate) fn to_bytes(vector: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vector.len() * 4);

    for value in vector {
        out.extend_from_slice(&value.to_le_bytes());
    }

    out
}

pub(crate) fn from_bytes(bytes: &[u8], dim: u16, dtype: u8) -> Option<Vec<f32>> {
    if dtype != DTYPE_F32 || bytes.len() != dim as usize * 4 {
        return None;
    }

    Some(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_bytes_always_give_the_same_vector() {
        assert_eq!(embed(b"a photo"), embed(b"a photo"));
    }

    #[test]
    fn different_bytes_give_different_vectors() {
        assert_ne!(embed(b"a photo"), embed(b"another photo"));
    }

    #[test]
    fn a_vector_comes_out_the_declared_length_and_normalised() {
        let vector = embed(b"a photo");
        let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();

        assert_eq!(vector.len(), STUB_DIM as usize);
        assert!((length - 1.0).abs() < 1e-5, "length was {length}");
    }

    #[test]
    fn a_vector_survives_the_round_trip_through_bytes() {
        let vector = embed(b"a photo");
        let bytes = to_bytes(&vector);

        assert_eq!(bytes.len(), STUB_DIM as usize * 4);
        assert_eq!(from_bytes(&bytes, STUB_DIM, DTYPE_F32), Some(vector));
    }

    #[test]
    fn a_vector_of_the_wrong_shape_is_refused_rather_than_reinterpreted() {
        let bytes = to_bytes(&embed(b"a photo"));

        assert!(from_bytes(&bytes, STUB_DIM + 1, DTYPE_F32).is_none());
        assert!(from_bytes(&bytes, STUB_DIM, DTYPE_F32 + 1).is_none());
        assert!(from_bytes(&bytes[..4], STUB_DIM, DTYPE_F32).is_none());
    }
}
