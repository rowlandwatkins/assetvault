//! Media module: file scanning, metadata, HDR detection, 3D meshes.
pub mod cache;
pub mod embedding;
pub mod geo;
pub mod hdr;
pub mod map;
pub mod mesh;
pub mod metadata;
pub mod render3d;
pub mod scan;
pub mod thumb;
#[cfg(windows)]
pub mod wic;
