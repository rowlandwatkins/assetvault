//! Local face detection and recognition engine (CPU via ONNX Runtime).
//!
//! Stages:
//! 1. **YuNet** (OpenCV Zoo) detects faces and five landmarks.
//! 2. Five-point ArcFace alignment warps each face to a 112×112 RGB crop.
//! 3. **SFace** (OpenCV Zoo) produces a 128-d L2-normalised embedding.
//!
//! All inference runs locally through ONNX Runtime loaded dynamically
//! (`ort` `load-dynamic` feature), so the app can bundle `libonnxruntime`
//! per platform. The initial backend is CPU; native execution providers
//! (CoreML on macOS, DirectML on Windows, CUDA/OpenVINO on Linux) are the
//! next step and can be selected in this module without changing the UI or
//! model pipeline.
//!
//! Models are fetched into `assets/faces/` by `scripts/fetch-face-models.sh`
//! and are not committed.

#![allow(
    dead_code,
    unused_imports,
    reason = "CPU face engine foundation; UI and index wiring follow"
)]

pub mod align;
pub mod index;
pub mod scan;
pub mod sface;
pub mod vault;
pub mod yunet;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::RgbImage;
use ort::environment::Environment;
use ort::ep::{self, ExecutionProvider as _};
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

pub use align::{ALIGNED_SIZE, ARCFACE_DST, align_face};
pub use sface::{EMBEDDING_DIM, SFACE_MATCH_THRESHOLD, cosine, is_match};
pub use yunet::{Detection, YUNET_NMS_THRESHOLD, YUNET_SCORE_THRESHOLD};

pub const YUNET_MODEL_FILE: &str = "face_detection_yunet_2026may.onnx";
pub const SFACE_MODEL_FILE: &str = "face_recognition_sface_2021dec_int8.onnx";
pub const DEFAULT_MAX_EDGE: u32 = 1600;

/// Inference backend preference. Selected with `ASSETVAULT_FACE_BACKEND`
/// (`auto` default, `cpu`, `gpu`, `ane`). Native EPs fall back to CPU when
/// the loaded ONNX Runtime was not built with them or no device is available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceBackend {
    Auto,
    Cpu,
    Gpu,
    NeuralEngine,
}

impl FaceBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::NeuralEngine => "ane",
        }
    }

    pub fn from_env() -> Self {
        match std::env::var("ASSETVAULT_FACE_BACKEND")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "cpu" => Self::Cpu,
            "gpu" | "coreml" | "directml" | "openvino" => Self::Gpu,
            "ane" | "neural_engine" | "neural-engine" | "neuralengine" => Self::NeuralEngine,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EpKind {
    Cpu,
    CoreMl(ep::coreml::ComputeUnits),
    DirectMl,
    OpenVino,
}

fn coreml_cache_dir() -> Option<PathBuf> {
    let dir = dirs::cache_dir()?.join("assetvault").join("coreml");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Builds an ONNX Runtime session for an auxiliary model (SigLIP 2 / WD14
/// taggers) on the shared runtime/environment CPU provider.
///
/// Tag models stay on CPU deliberately: Core ML's MLProgram compiler aborts
/// the process on the WD ViT Tagger v3 graph (SIGABRT) and its partition
/// overhead is high for these one-shot classifiers, so CPU is the reliable
/// cross-platform path.
pub(crate) fn build_auxiliary_session(
    path: &Path,
    threads: usize,
) -> Result<Session, String> {
    let environment = shared_environment(None)?;
    build_session(&environment, path, threads, EpKind::Cpu)
}

/// Picks the native EP for this OS/backend preference, checking whether the
/// loaded ONNX Runtime actually includes it. Returns the EP and a short label.
fn choose_ep(backend: FaceBackend) -> (EpKind, &'static str) {
    match backend {
        FaceBackend::Cpu => (EpKind::Cpu, "CPU"),
        FaceBackend::Auto | FaceBackend::Gpu | FaceBackend::NeuralEngine => {
            #[cfg(target_os = "macos")]
            {
                let available = ep::CoreML::is_available().unwrap_or(false);
                if available {
                    let units = if backend == FaceBackend::NeuralEngine {
                        ep::coreml::ComputeUnits::CPUAndNeuralEngine
                    } else {
                        ep::coreml::ComputeUnits::All
                    };
                    return (
                        EpKind::CoreMl(units),
                        if backend == FaceBackend::NeuralEngine {
                            "CoreML (Core ML CPU + Neural Engine)"
                        } else {
                            "CoreML (Core ML MLProgram)"
                        },
                    );
                }
            }
            #[cfg(windows)]
            {
                if ep::DirectML::is_available().unwrap_or(false) {
                    return (EpKind::DirectMl, "DirectML");
                }
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                if ep::OpenVINO::is_available().unwrap_or(false) {
                    return (EpKind::OpenVino, "OpenVINO");
                }
            }
            (EpKind::Cpu, "CPU")
        }
    }
}

fn ep_dispatch(kind: EpKind) -> Vec<ep::ExecutionProviderDispatch> {
    match kind {
        EpKind::Cpu => Vec::new(),
        EpKind::CoreMl(units) => {
            let mut coreml = ep::CoreML::default()
                .with_model_format(ep::coreml::ModelFormat::MLProgram)
                .with_compute_units(units)
                .with_specialization_strategy(ep::coreml::SpecializationStrategy::FastPrediction);
            if let Some(cache) = coreml_cache_dir() {
                coreml = coreml.with_model_cache_dir(cache.to_string_lossy().to_string());
            }
            vec![coreml.build()]
        }
        EpKind::DirectMl => vec![ep::DirectML::default().build()],
        EpKind::OpenVino => vec![ep::OpenVINO::default().build()],
    }
}

/// A detected, aligned and embedded face in source-image coordinates.
#[derive(Debug, Clone)]
pub struct Face {
    /// Box in source-image pixels: `[x, y, w, h]`.
    pub bbox: [f32; 4],
    /// Five landmarks in source-image pixels.
    pub landmarks: [[f32; 2]; 5],
    pub score: f32,
    /// L2-normalised 128-d SFace embedding.
    pub embedding: Vec<f32>,
}

impl Face {
    pub fn bbox_center(&self) -> [f32; 2] {
        [
            self.bbox[0] + self.bbox[2] / 2.0,
            self.bbox[1] + self.bbox[3] / 2.0,
        ]
    }
}

/// Face assignment counts produced while clustering one scanned photo.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FaceAssignment {
    pub faces: usize,
    pub new_faces: usize,
    pub known_faces: usize,
}

/// Loaded YuNet + SFace sessions running on the CPU execution provider.
pub struct FaceEngine {
    environment: Environment,
    detector: Session,
    embedder: Session,
    max_edge: u32,
    detector_backend: &'static str,
    embedder_backend: &'static str,
}

impl FaceEngine {
    pub fn detector_backend(&self) -> &'static str {
        self.detector_backend
    }

    pub fn embedder_backend(&self) -> &'static str {
        self.embedder_backend
    }

    pub fn backend_summary(&self) -> String {
        format!(
            "detector {}, embedder {}",
            self.detector_backend, self.embedder_backend
        )
    }
}

/// Human-readable face inference backend status for Settings.
#[derive(Clone, Debug)]
pub struct BackendStatus {
    /// Raw `ASSETVAULT_FACE_BACKEND` value, if set and non-empty.
    pub env_value: Option<String>,
    pub requested: FaceBackend,
    /// Effective detector/embedder choices (or `unavailable` when runtime
    /// could not be loaded).
    pub detector: &'static str,
    pub embedder: &'static str,
    pub runtime_path: Option<PathBuf>,
    pub runtime_error: Option<String>,
}

impl BackendStatus {
    pub fn requested_label(&self) -> String {
        match (&self.env_value, self.requested) {
            (Some(raw), FaceBackend::Auto) => format!("{raw} (unrecognised — using auto)"),
            (Some(raw), _) => format!("{raw} ({})", self.requested.label()),
            (None, FaceBackend::Auto) => "not set — auto (default)".into(),
            (None, backend) => format!("not set — {}", backend.label()),
        }
    }

    pub fn runtime_label(&self) -> String {
        if let Some(path) = &self.runtime_path {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned())
        } else if let Some(error) = &self.runtime_error {
            error.clone()
        } else {
            "not loaded".into()
        }
    }
}

/// Reports the requested and effective face backend without loading any
/// models. Loads the ONNX Runtime dylib (if found) to query native EP support.
pub fn backend_status() -> BackendStatus {
    let env_value = std::env::var("ASSETVAULT_FACE_BACKEND")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let requested = FaceBackend::from_env();
    let runtime_path = find_ort_dylib(None);
    if runtime_path.is_none() {
        return BackendStatus {
            env_value,
            requested,
            detector: "unavailable",
            embedder: "unavailable",
            runtime_path: None,
            runtime_error: Some(format!(
                "ONNX Runtime library not found ({})",
                platform_dylib_name()
            )),
        };
    }
    if let Err(error) = shared_environment(None) {
        return BackendStatus {
            env_value,
            requested,
            detector: "unavailable",
            embedder: "unavailable",
            runtime_path,
            runtime_error: Some(error),
        };
    }
    let (_detector_ep, detector) = choose_ep(requested);
    let embedder_request = if requested == FaceBackend::Auto && cfg!(target_os = "macos") {
        FaceBackend::Cpu
    } else {
        requested
    };
    let (_embedder_ep, embedder) = choose_ep(embedder_request);
    BackendStatus {
        env_value,
        requested,
        detector,
        embedder,
        runtime_path,
        runtime_error: None,
    }
}

/// Cached backend status for repeated UI renders (environment is read once at
/// process start, so the result cannot change for the process lifetime).
pub fn backend_status_cached() -> &'static BackendStatus {
    static STATUS: OnceLock<BackendStatus> = OnceLock::new();
    STATUS.get_or_init(backend_status)
}

static SHARED_ENV: OnceLock<Result<Environment, String>> = OnceLock::new();

fn platform_dylib_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

/// Finds the ONNX Runtime dynamic library in the usual bundled locations.
///
/// Order: explicit path, `ASSETVAULT_ORT_DYLIB`, `ORT_DYLIB_PATH`, next to the
/// executable, macOS `Contents/Frameworks`, and the working directory.
fn find_ort_dylib(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = explicit
        && path.is_file()
    {
        return Some(path.to_path_buf());
    }
    for key in ["ASSETVAULT_ORT_DYLIB", "ORT_DYLIB_PATH"] {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let name = platform_dylib_name();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(name));
        candidates.push(dir.join("lib").join(name));
        #[cfg(target_os = "macos")]
        candidates.push(dir.join("../Frameworks").join(name));
    }
    candidates.push(PathBuf::from(name));
    candidates.push(PathBuf::from("assets/faces").join(name));
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for platform in ["macos-arm64", "macos-x64", "linux-x64", "windows-x64"] {
        candidates.push(
            manifest_dir
                .join("assets")
                .join("ort")
                .join(platform)
                .join(name),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Finds the directory containing the fetched/bundled face ONNX models.
///
/// Order: `ASSETVAULT_FACE_MODELS`, next to the executable (`faces/`,
/// `models/faces/`, macOS `../Resources/faces`), working directory
/// `assets/faces`, then the compile-time source tree `assets/faces`.
pub fn models_dir() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("ASSETVAULT_FACE_MODELS")
        && !value.is_empty()
    {
        let dir = PathBuf::from(value);
        if dir.join(YUNET_MODEL_FILE).is_file() && dir.join(SFACE_MODEL_FILE).is_file() {
            return Some(dir);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("faces"));
        candidates.push(dir.join("models").join("faces"));
        #[cfg(target_os = "macos")]
        candidates.push(dir.join("../Resources/faces"));
    }
    candidates.push(PathBuf::from("assets/faces"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/faces"));
    candidates
        .into_iter()
        .find(|dir| dir.join(YUNET_MODEL_FILE).is_file() && dir.join(SFACE_MODEL_FILE).is_file())
}

/// Crops a face from an RGB image and resizes it to a square RGB thumbnail.
pub fn face_crop_rgb(
    decoded: &image::RgbImage,
    bbox: [f32; 4],
    size: u32,
) -> Option<image::RgbImage> {
    let x = bbox[0].floor().max(0.0) as u32;
    let y = bbox[1].floor().max(0.0) as u32;
    let w = bbox[2].ceil().max(1.0) as u32;
    let h = bbox[3].ceil().max(1.0) as u32;
    if x >= decoded.width() || y >= decoded.height() {
        return None;
    }
    // Add a little breathing room around the detected box when possible.
    let pad = (w.max(h) as f32 * 0.15) as u32;
    let x0 = x.saturating_sub(pad);
    let y0 = y.saturating_sub(pad);
    let x1 = (x + w + pad).min(decoded.width());
    let y1 = (y + h + pad).min(decoded.height());
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let crop = image::imageops::crop_imm(decoded, x0, y0, x1 - x0, y1 - y0).to_image();
    let side = crop.width().max(crop.height()).max(1);
    let mut square = image::RgbImage::from_pixel(side, side, image::Rgb([0, 0, 0]));
    let ox = (side - crop.width()) / 2;
    let oy = (side - crop.height()) / 2;
    image::imageops::overlay(&mut square, &crop, ox as i64, oy as i64);
    Some(image::imageops::resize(
        &square,
        size.max(1),
        size.max(1),
        image::imageops::FilterType::Triangle,
    ))
}

/// Encodes an RGB image as JPEG (for encrypted vault face covers).
pub fn encode_jpeg(image: &image::RgbImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
    encoder.encode_image(image).ok()?;
    Some(out)
}

/// Crops a face from a plaintext image and resizes it to a square RGBA
/// thumbnail (for the native People cards). Best effort; unsupported images
/// return `None`.
pub fn face_crop_rgba(path: &Path, bbox: [f32; 4], size: u32) -> Option<image::RgbaImage> {
    let decoded = crate::media::thumb::decode_path_for_analysis(path, 1024)?.to_rgb8();
    let rgb = face_crop_rgb(&decoded, bbox, size)?;
    Some(image::DynamicImage::ImageRgb8(rgb).to_rgba8())
}

fn overlap_iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let ax1 = a[0];
    let ay1 = a[1];
    let ax2 = a[0] + a[2];
    let ay2 = a[1] + a[3];
    let bx1 = b[0];
    let by1 = b[1];
    let bx2 = b[0] + b[2];
    let by2 = b[1] + b[3];
    let w = (ax2.min(bx2) - ax1.max(bx1)).max(0.0);
    let h = (ay2.min(by2) - ay1.max(by1)).max(0.0);
    let inter = w * h;
    if inter <= 0.0 {
        0.0
    } else {
        let union = a[2] * a[3] + b[2] * b[3] - inter;
        if union <= 0.0 { 0.0 } else { inter / union }
    }
}

/// Re-detects and embeds the face nearest to a user-adjusted rectangle. Used
/// by the Gallery face-position editor to correct a misplaced/false capture.
pub fn recognize_corrected_face(
    image: &RgbImage,
    edited_bbox: [f32; 4],
) -> Result<Face, String> {
    let mut engine = FaceEngine::load_default()?;
    let faces = engine.analyze(image)?;
    let center = [
        edited_bbox[0] + edited_bbox[2] / 2.0,
        edited_bbox[1] + edited_bbox[3] / 2.0,
    ];
    let mut best: Option<(Face, f32)> = None;
    for face in faces {
        let iou = overlap_iou(face.bbox, edited_bbox);
        let cx_ok = center[0] >= face.bbox[0]
            && center[0] <= face.bbox[0] + face.bbox[2]
            && center[1] >= face.bbox[1]
            && center[1] <= face.bbox[1] + face.bbox[3];
        let inner_ok = face.bbox_center()[0] >= edited_bbox[0]
            && face.bbox_center()[0] <= edited_bbox[0] + edited_bbox[2]
            && face.bbox_center()[1] >= edited_bbox[1]
            && face.bbox_center()[1] <= edited_bbox[1] + edited_bbox[3];
        if iou < 0.05 && !cx_ok && !inner_ok {
            continue;
        }
        if best.as_ref().is_none_or(|(_, best_iou)| iou > *best_iou) {
            best = Some((face, iou));
        }
    }
    if let Some((mut face, _)) = best {
        // Keep the user's chosen rectangle; only the detector landmarks and
        // embedding are taken from the detected face.
        face.bbox = edited_bbox;
        return Ok(face);
    }
    // If the detector missed the face (profile, small or atypical photo),
    // still allow the user's manual crop by placing a standard five-point
    // template inside the rectangle and running the embedder on it.
    if edited_bbox[2] >= 12.0 && edited_bbox[3] >= 12.0 {
        let [x, y, w, h] = edited_bbox;
        let landmarks = [
            [x + 0.32 * w, y + 0.40 * h],
            [x + 0.68 * w, y + 0.40 * h],
            [x + 0.50 * w, y + 0.58 * h],
            [x + 0.36 * w, y + 0.78 * h],
            [x + 0.64 * w, y + 0.78 * h],
        ];
        let aligned = align_face(image, &landmarks);
        let embedding = sface::embed(&mut engine.embedder, &aligned)?;
        return Ok(Face {
            bbox: edited_bbox,
            landmarks,
            score: 0.9,
            embedding,
        });
    }
    Err(
        "The rectangle is too small to use as a face. Move or resize it onto a face and try again."
            .to_string(),
    )
}

fn shared_environment(dylib: Option<&Path>) -> Result<Environment, String> {
    SHARED_ENV
        .get_or_init(|| {
            let path = find_ort_dylib(dylib).ok_or_else(|| {
                format!(
                    "ONNX Runtime library not found. Set ASSETVAULT_ORT_DYLIB or ORT_DYLIB_PATH, \
                     or place {} next to the executable (and on macOS in Contents/Frameworks).",
                    platform_dylib_name()
                )
            })?;
            let builder =
                ort::init_from(&path).map_err(|e| format!("load {}: {e}", path.display()))?;
            builder
                .build()
                .map_err(|e| format!("initialise ONNX Runtime: {e}"))
        })
        .clone()
}

fn build_session(
    environment: &Environment,
    path: &Path,
    threads: usize,
    ep: EpKind,
) -> Result<Session, String> {
    let builder = Session::builder(environment)
        .map_err(|e| format!("ORT session builder: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::All)
        .map_err(|e| format!("ORT optimisation level: {e}"))?
        .with_intra_threads(threads.max(1))
        .map_err(|e| format!("ORT threads: {e}"))?;
    let eps = ep_dispatch(ep);
    let mut builder = if eps.is_empty() {
        builder
    } else {
        builder
            .with_execution_providers(eps)
            .map_err(|e| format!("register execution provider: {e}"))?
    };
    builder
        .commit_from_file(path)
        .map_err(|e| format!("load model {}: {e}", path.display()))
}

impl FaceEngine {
    /// Loads the models from the bundled/fetched models directory.
    pub fn load_default() -> Result<Self, String> {
        let dir = models_dir().ok_or_else(|| {
            "Face models not found. Run scripts/fetch-face-models.sh or bundle assets/faces."
                .to_string()
        })?;
        Self::load_from_dir(&dir)
    }

    /// Loads the models from `models_dir` using the default CPU threading.
    pub fn load_from_dir(models_dir: &Path) -> Result<Self, String> {
        Self::load_from_paths(
            &models_dir.join(YUNET_MODEL_FILE),
            &models_dir.join(SFACE_MODEL_FILE),
            None,
            None,
        )
    }

    /// Loads explicit model files, optionally overriding the ORT library and
    /// thread count (used by tests and by future EP configuration).
    pub fn load_from_paths(
        yunet_path: &Path,
        sface_path: &Path,
        dylib: Option<&Path>,
        threads: Option<usize>,
    ) -> Result<Self, String> {
        let environment = shared_environment(dylib)?;
        let threads = threads.unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(4)
        });
        let requested = FaceBackend::from_env();
        let (detector_ep, detector_backend) = choose_ep(requested);
        // Auto on Apple silicon keeps SFace on CPU (measured faster than
        // CoreML for the tiny 112x112 network); explicit gpu/ane uses CoreML
        // for both sessions.
        let embedder_request = if requested == FaceBackend::Auto && cfg!(target_os = "macos") {
            FaceBackend::Cpu
        } else {
            requested
        };
        let (embedder_ep, embedder_backend) = choose_ep(embedder_request);

        let (detector, detector_backend) = if detector_ep == EpKind::Cpu {
            (
                build_session(&environment, yunet_path, threads, EpKind::Cpu)?,
                detector_backend,
            )
        } else {
            match build_session(&environment, yunet_path, threads, detector_ep) {
                Ok(session) => (session, detector_backend),
                Err(error) => {
                    eprintln!(
                        "face detector {detector_backend} failed ({error}); falling back to CPU"
                    );
                    (
                        build_session(&environment, yunet_path, threads, EpKind::Cpu)?,
                        "CPU (fallback)",
                    )
                }
            }
        };
        let (embedder, embedder_backend) = if embedder_ep == EpKind::Cpu {
            (
                build_session(&environment, sface_path, threads, EpKind::Cpu)?,
                embedder_backend,
            )
        } else {
            match build_session(&environment, sface_path, threads, embedder_ep) {
                Ok(session) => (session, embedder_backend),
                Err(error) => {
                    eprintln!(
                        "face embedder {embedder_backend} failed ({error}); falling back to CPU"
                    );
                    (
                        build_session(&environment, sface_path, threads, EpKind::Cpu)?,
                        "CPU (fallback)",
                    )
                }
            }
        };
        Ok(Self {
            environment,
            detector,
            embedder,
            max_edge: DEFAULT_MAX_EDGE,
            detector_backend,
            embedder_backend,
        })
    }

    pub fn with_max_edge(mut self, max_edge: u32) -> Self {
        self.max_edge = max_edge.max(32);
        self
    }

    /// Detects faces in `image` (in source-image coordinates), without
    /// embedding them.
    pub fn detect(&mut self, image: &RgbImage) -> Result<Vec<Detection>, String> {
        let (work, scale_x, scale_y) = prepare_for_detection(image, self.max_edge);
        let raw = yunet::detect(&mut self.detector, &work)?;
        Ok(raw
            .into_iter()
            .map(|mut det| {
                det.bbox[0] *= scale_x;
                det.bbox[1] *= scale_y;
                det.bbox[2] *= scale_x;
                det.bbox[3] *= scale_y;
                for point in &mut det.landmarks {
                    point[0] *= scale_x;
                    point[1] *= scale_y;
                }
                det
            })
            .collect())
    }

    /// Detects, aligns and embeds every face in `image`.
    pub fn analyze(&mut self, image: &RgbImage) -> Result<Vec<Face>, String> {
        let detections = self.detect(image)?;
        let mut faces = Vec::with_capacity(detections.len());
        for detection in detections {
            let aligned = align_face(image, &detection.landmarks);
            let embedding = sface::embed(&mut self.embedder, &aligned)?;
            faces.push(Face {
                bbox: detection.bbox,
                landmarks: detection.landmarks,
                score: detection.score,
                embedding,
            });
        }
        Ok(faces)
    }
}

fn prepare_for_detection<'a>(image: &'a RgbImage, max_edge: u32) -> (Cow<'a, RgbImage>, f32, f32) {
    let width = image.width();
    let height = image.height();
    let longest = width.max(height);
    if longest <= max_edge || longest == 0 {
        return (Cow::Borrowed(image), 1.0, 1.0);
    }
    let scale = max_edge as f32 / longest as f32;
    let new_w = (width as f32 * scale).round().max(1.0) as u32;
    let new_h = (height as f32 * scale).round().max(1.0) as u32;
    let resized =
        image::imageops::resize(image, new_w, new_h, image::imageops::FilterType::Triangle);
    (
        Cow::Owned(resized),
        width as f32 / new_w as f32,
        height as f32 / new_h as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets_dir() -> Option<PathBuf> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/faces");
        if dir.join(YUNET_MODEL_FILE).is_file() && dir.join(SFACE_MODEL_FILE).is_file() {
            Some(dir)
        } else {
            None
        }
    }

    fn runtime_available() -> bool {
        find_ort_dylib(None).is_some()
            || std::env::var("ASSETVAULT_ORT_DYLIB").is_ok()
            || std::env::var("ORT_DYLIB_PATH").is_ok()
    }

    #[test]
    fn synthetic_blank_image_has_no_faces() {
        let (Some(dir), true) = (assets_dir(), runtime_available()) else {
            eprintln!(
                "skipping: fetch models with scripts/fetch-face-models.sh and provide ONNX Runtime"
            );
            return;
        };
        let mut engine = FaceEngine::load_from_dir(&dir).expect("load face engine");
        let image = RgbImage::from_pixel(128, 128, image::Rgb([200, 200, 200]));
        let faces = engine.detect(&image).expect("detect");
        assert!(
            faces.is_empty(),
            "blank image produced {} faces",
            faces.len()
        );
    }

    #[test]
    fn reference_image_is_detected_and_embedded() {
        let (Some(dir), true, Ok(path)) = (
            assets_dir(),
            runtime_available(),
            std::env::var("ASSETVAULT_FACE_TEST_IMAGE"),
        ) else {
            eprintln!("skipping: set ASSETVAULT_FACE_TEST_IMAGE to a test photo");
            return;
        };
        let mut engine = FaceEngine::load_from_dir(&dir).expect("load face engine");
        let image = image::open(&path).expect("open test image").to_rgb8();
        let faces = engine.analyze(&image).expect("analyze");
        assert!(!faces.is_empty(), "no faces detected in {path}");
        for face in &faces {
            assert_eq!(face.embedding.len(), EMBEDDING_DIM);
            let norm: f32 = face.embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((norm - 1.0).abs() < 1e-4, "embedding norm {norm}");
        }
        eprintln!(
            "detected {} face(s) in {}; first box {:?}, score {:.3}",
            faces.len(),
            path,
            faces[0].bbox,
            faces[0].score
        );
    }
}
