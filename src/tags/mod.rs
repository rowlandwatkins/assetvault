//! Local semantic image tags using SigLIP 2 (`vision_model_fp16.onnx`) and a
//! precomputed label vocabulary (`labels.bin`, VLBL). Inference runs
//! in-process through the shared ONNX
//! Runtime dynamic library (CPU with native EP fallback).
//!
use super::*;
use crate::activity::{MlKind, MlState, StageUnit};
use crate::faces;
use crate::tags::labels::Vocabulary;
use image::RgbImage;
use ort::value::Tensor;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

pub(crate) mod danbooru;
pub(crate) mod labels;

pub(crate) const VISION_MODEL_FILE: &str = "vision_model_fp16.onnx";
pub(crate) const LABELS_FILE: &str = "labels.bin";
const IMAGE_SIZE: u32 = 256;
const TOP_TAGS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TagSource {
    File(PathBuf),
    Vault(vault::ItemId),
}

impl TagSource {
    pub(crate) fn key(&self) -> String {
        match self {
            Self::File(path) => format!("file:{}", path.to_string_lossy()),
            Self::Vault(id) => {
                let mut key = String::from("vault:");
                for byte in id {
                    key.push_str(&format!("{byte:02x}"));
                }
                key
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PhotoTags {
    pub(crate) semantic: Result<Vec<(String, f32)>, String>,
    /// `None` in the Store edition, which does not include the Danbooru model.
    pub(crate) danbooru: Option<Result<danbooru::DanbooruTags, String>>,
}

impl PhotoTags {
    fn failed(error: String) -> Self {
        Self {
            semantic: Err(error.clone()),
            danbooru: has_danbooru().then_some(Err(error)),
        }
    }
}

fn has_danbooru() -> bool {
    !crate::edition::is_store()
}

#[derive(Default)]
pub(crate) struct TagState {
    pub(crate) cache: HashMap<String, PhotoTags>,
    pub(crate) loading: HashSet<String>,
    pub(crate) ml_jobs: HashMap<String, usize>,
    pub(crate) generation: u64,
}

impl TagState {
    /// Clears the session cache and returns ML job ids that were still running.
    pub(crate) fn clear(&mut self) -> Vec<usize> {
        self.cache.clear();
        self.loading.clear();
        self.generation = self.generation.wrapping_add(1);
        self.ml_jobs.drain().map(|(_, id)| id).collect()
    }
}

struct TagEngine {
    session: ort::session::Session,
    vocabulary: Vocabulary,
}

static TAG_ENGINE: OnceLock<Mutex<Option<Result<TagEngine, String>>>> = OnceLock::new();

/// Locates the tag model directory (`vision_model_fp16.onnx` + `labels.bin`).
pub(crate) fn tag_models_dir() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("ASSETVAULT_TAG_MODELS")
        && !value.is_empty()
    {
        let dir = PathBuf::from(value);
        if dir.join(VISION_MODEL_FILE).is_file() && dir.join(LABELS_FILE).is_file() {
            return Some(dir);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("tags"));
        candidates.push(dir.join("models").join("tags"));
        #[cfg(target_os = "macos")]
        candidates.push(dir.join("../Resources/tags"));
    }
    candidates.push(PathBuf::from("assets/tags"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/tags"));
    candidates
        .into_iter()
        .find(|dir| dir.join(VISION_MODEL_FILE).is_file() && dir.join(LABELS_FILE).is_file())
}

fn load_engine() -> Result<TagEngine, String> {
    let dir = tag_models_dir().ok_or_else(|| {
        format!(
            "Semantic tag models are missing. Run scripts/fetch-tag-models.sh to fetch {VISION_MODEL_FILE} and keep {LABELS_FILE} in assets/tags."
        )
    })?;
    let vocabulary = Vocabulary::load_from(&dir.join(LABELS_FILE))
        .ok_or_else(|| format!("Could not read {}", dir.join(LABELS_FILE).display()))?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(8))
        .unwrap_or(4);
    let session = faces::build_auxiliary_session(&dir.join(VISION_MODEL_FILE), threads)?;
    Ok(TagEngine {
        session,
        vocabulary,
    })
}

/// Runs SigLIP 2 image embedding + label scoring, returning the top tags with
/// scores. The model is loaded lazily once per process and cached.
pub(crate) fn describe_rgb(image: &RgbImage) -> Result<Vec<(String, f32)>, String> {
    let mut guard = TAG_ENGINE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "tag engine lock was poisoned".to_string())?;
    if guard.is_none() {
        *guard = Some(load_engine());
    }
    let engine = guard
        .as_mut()
        .expect("engine initialised")
        .as_mut()
        .map_err(|e| e.clone())?;

    let input = preprocess(image);
    let tensor = Tensor::from_array(([1usize, 3, IMAGE_SIZE as usize, IMAGE_SIZE as usize], input))
        .map_err(|e| format!("SigLIP input tensor: {e}"))?;
    let outputs = engine
        .session
        .run(ort::inputs![tensor])
        .map_err(|e| format!("SigLIP inference: {e}"))?;
    let (_, data) = outputs["pooler_output"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("SigLIP output: {e}"))?;
    let mut vector = data.to_vec();
    let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > f32::EPSILON {
        for value in &mut vector {
            *value /= norm;
        }
    }
    Ok(engine
        .vocabulary
        .top(&vector, TOP_TAGS)
        .into_iter()
        .map(|tag| (tag.label.to_string(), tag.score))
        .collect())
}

pub(crate) fn describe_photo_encoded(bytes: &[u8]) -> PhotoTags {
    let Some(decoded) = crate::media::thumb::decode_bytes_for_analysis(bytes, 1024) else {
        let error = if crate::media::thumb::image_extension_hint(bytes) != "img" {
            crate::media::thumb::undecodable_message(crate::media::thumb::image_extension_hint(bytes))
                .to_string()
        } else {
            "Could not decode image for tagging.".to_string()
        };
        return PhotoTags::failed(error);
    };
    let rgb = decoded.to_rgb8();
    PhotoTags {
        semantic: describe_rgb(&rgb),
        danbooru: has_danbooru().then(|| danbooru::describe_rgb(&rgb)),
    }
}

fn preprocess(image: &RgbImage) -> Vec<f32> {
    let scaled = image::imageops::resize(
        image,
        IMAGE_SIZE,
        IMAGE_SIZE,
        image::imageops::FilterType::Triangle,
    );
    let plane = (IMAGE_SIZE * IMAGE_SIZE) as usize;
    let mut pixels = vec![0f32; 3 * plane];
    for (x, y, pixel) in scaled.enumerate_pixels() {
        for channel in 0..3 {
            let raw = pixel[channel] as f32 / 255.0;
            pixels[channel * plane + y as usize * IMAGE_SIZE as usize + x as usize] =
                (raw - 0.5) / 0.5;
        }
    }
    pixels
}

impl PhotosApp {
    /// Cancels in-flight tag jobs and clears the session tag cache.
    pub(super) fn clear_tags(&mut self) {
        for id in self.tags.clear() {
            self.activity.ml_finish(id, MlState::Cancelled, "Cancelled");
        }
    }

    /// Starts off-thread semantic tagging for the selected image if the result
    /// is not cached yet.
    pub(super) fn ensure_tags_for(&mut self, source: TagSource, cx: &mut Context<Self>) {
        let key = source.key();
        if self.tags.cache.contains_key(&key) || self.tags.loading.contains(&key) {
            return;
        }
        let generation = self.tags.generation;
        let reader = if matches!(source, TagSource::Vault(_)) {
            self.current_vault
                .and_then(|vi| self.vaults.get(vi))
                .and_then(|slot| slot.session.as_ref())
                .map(|session| session.reader.clone())
        } else {
            None
        };
        if matches!(source, TagSource::Vault(_)) && reader.is_none() {
            return;
        }
        let item_label = match &source {
            TagSource::File(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "image".into()),
            // Activity history outlives an unlocked session.
            TagSource::Vault(_) => "Encrypted image".into(),
        };
        let (models, status) = if has_danbooru() {
            (2, "Computing SigLIP + Danbooru tags…")
        } else {
            (1, "Computing SigLIP tags…")
        };
        let ml_job = self.ml_start(
            MlKind::Tags,
            format!("Tags · {item_label}"),
            status,
            Some(models),
            StageUnit::Operations,
        );
        self.activity.ml_work_start(ml_job, models);
        self.tags.ml_jobs.insert(key.clone(), ml_job);
        self.tags.loading.insert(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result: Result<PhotoTags, String> = cx
                .background_executor()
                .spawn(async move {
                    match source {
                        TagSource::File(path) => {
                            let bytes = std::fs::read(&path)
                                .map_err(|e| format!("Could not read image for tagging: {e}"))?;
                            Ok(describe_photo_encoded(&bytes))
                        }
                        TagSource::Vault(id) => {
                            let reader = reader.expect("checked above");
                            let bytes = reader
                                .bytes(&id)
                                .map_err(|e| format!("Could not decrypt image for tagging: {e}"))?;
                            Ok(describe_photo_encoded(&bytes))
                        }
                    }
                })
                .await;
            this.update(cx, |app, cx| {
                if app.tags.generation == generation {
                    app.tags.loading.remove(&key);
                    let ml_job = app.tags.ml_jobs.remove(&key);
                    let photo_tags = match result {
                        Ok(tags) => tags,
                        Err(error) => PhotoTags::failed(error),
                    };
                    if let Some(job) = ml_job {
                        let processed = usize::from(photo_tags.semantic.is_ok())
                            + usize::from(matches!(photo_tags.danbooru, Some(Ok(_))));
                        app.ml_progress(
                            job,
                            Some(models),
                            processed as u64,
                            models - processed as u64,
                            0,
                        );
                        let (state, detail) = match (&photo_tags.semantic, &photo_tags.danbooru) {
                            (Ok(_), None) => (MlState::Completed, "SigLIP tags ready".into()),
                            (Ok(_), Some(Ok(_))) => {
                                (MlState::Completed, "SigLIP + Danbooru tags ready".into())
                            }
                            (Ok(_), Some(Err(_))) => (
                                MlState::Completed,
                                "SigLIP tags ready · Danbooru unavailable".into(),
                            ),
                            (Err(_), Some(Ok(_))) => (
                                MlState::Completed,
                                "Danbooru tags ready · SigLIP unavailable".into(),
                            ),
                            (Err(error), _) => (MlState::Failed, error.clone()),
                        };
                        app.ml_finish(job, state, detail);
                    }
                    app.tags.cache.insert(key, photo_tags);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Builds Inspector entries for the Tags tab.
    pub(super) fn tag_entries_for(&self, source: &TagSource) -> Vec<MetaEntry> {
        let key = source.key();
        if self.tags.loading.contains(&key) && !self.tags.cache.contains_key(&key) {
            return vec![MetaEntry::Message("Computing model tags…".into())];
        }
        let Some(photo) = self.tags.cache.get(&key) else {
            return vec![MetaEntry::Message(
                "Open the Tags tab to describe this photo.".into(),
            )];
        };
        let mut entries = Vec::new();
        match &photo.semantic {
            Ok(tags) if !tags.is_empty() => {
                entries.push(MetaEntry::Heading("Search model tags".into()));
                for (label, score) in tags {
                    entries.push(MetaEntry::Row(label.clone(), format!("{score:.3}")));
                }
                entries.push(MetaEntry::Message(
                    "Local SigLIP 2 tag scores; higher is closer to the label.".into(),
                ));
            }
            Ok(_) => entries.push(MetaEntry::Message(
                "This photo could not be described by the semantic model.".into(),
            )),
            Err(error) => entries.push(MetaEntry::Message(error.clone())),
        }
        match &photo.danbooru {
            None => {}
            Some(Ok(tags)) => {
                entries.push(MetaEntry::Heading("Danbooru tags".into()));
                entries.push(MetaEntry::Row(
                    "Rating".into(),
                    format!("{} ({:.3})", tags.rating, tags.rating_score),
                ));
                if !tags.characters.is_empty() {
                    entries.push(MetaEntry::Heading("Characters".into()));
                    for (label, score) in &tags.characters {
                        entries.push(MetaEntry::Row(label.clone(), format!("{score:.3}")));
                    }
                }
                if !tags.general.is_empty() {
                    entries.push(MetaEntry::Heading("General tags".into()));
                    for (label, score) in &tags.general {
                        entries.push(MetaEntry::Row(label.clone(), format!("{score:.3}")));
                    }
                } else {
                    entries.push(MetaEntry::Message(
                        "No Danbooru general tags above the confidence threshold.".into(),
                    ));
                }
                entries.push(MetaEntry::Message(
                    "Local WD ViT Tagger v3 (Danbooru) tags; useful when EXIF metadata is missing."
                        .into(),
                ));
            }
            Some(Err(error)) => {
                entries.push(MetaEntry::Heading("Danbooru tags".into()));
                entries.push(MetaEntry::Message(error.clone()));
            }
        }
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_vectors_rank_the_matching_label_first() {
        let vocab = Vocabulary {
            dim: 2,
            entries: vec![
                ("a cat".into(), vec![1.0, 0.0]),
                ("a dog".into(), vec![0.0, 1.0]),
            ],
        };
        let top = vocab.top(&[0.0, 1.0], 1);
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].label, "a dog");
    }

    #[test]
    #[cfg_attr(feature = "app-store", ignore = "checks the ordinary edition")]
    fn the_store_edition_never_runs_the_danbooru_model() {
        let mut png = std::io::Cursor::new(vec![]);
        RgbImage::new(8, 8)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        for bytes in [png.into_inner(), b"not an image".to_vec()] {
            let store = crate::edition::as_store(|| describe_photo_encoded(&bytes));
            assert!(store.danbooru.is_none());
        }
        assert!(describe_photo_encoded(b"not an image").danbooru.is_some());
    }

    #[test]
    fn describes_a_reference_photo_when_models_are_available() {
        let Ok(path) = std::env::var("ASSETVAULT_TAG_TEST_IMAGE") else {
            eprintln!("skipping: set ASSETVAULT_TAG_TEST_IMAGE to a test photo");
            return;
        };
        if tag_models_dir().is_none() {
            eprintln!("skipping: run scripts/fetch-tag-models.sh first");
            return;
        }
        let bytes = std::fs::read(&path).unwrap();
        let tags = describe_photo_encoded(&bytes)
            .semantic
            .expect("describe image");
        assert!(!tags.is_empty());
        for (label, score) in &tags {
            eprintln!("{label}: {score:.3}");
            assert!(score.is_finite());
        }
    }
}
