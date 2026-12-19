//! Local Danbooru tag prediction with the WD ViT Tagger v3 ONNX model
//! (SmilingWolf, Apache-2.0). Useful for Civitai JPGs whose EXIF metadata is
//! missing.
use image::RgbImage;
use ort::value::Tensor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub(crate) const MODEL_FILE: &str = "wd-vit-tagger-v3.onnx";
pub(crate) const TAGS_FILE: &str = "danbooru_tags.csv";
const INPUT_SIZE: u32 = 448;
const GENERAL_THRESHOLD: f32 = 0.35;
const CHARACTER_THRESHOLD: f32 = 0.85;
const MAX_GENERAL: usize = 40;
const MAX_CHARACTERS: usize = 12;

const KAOMOJIS: &[&str] = &[
    "0_0",
    "(o)_(o)",
    "+_+",
    "+_-",
    "._.",
    "<o>_<o>",
    "<|>_<|>",
    "=_=",
    ">_<",
    "3_3",
    "6_9",
    ">_o",
    "@_@",
    "^_^",
    "o_o",
    "u_u",
    "x_x",
    "|_|",
    "||_||",
];

#[derive(Debug, Clone)]
pub(crate) struct DanbooruTags {
    pub rating: String,
    pub rating_score: f32,
    pub general: Vec<(String, f32)>,
    pub characters: Vec<(String, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    General,
    Character,
    Rating,
    Other,
}

#[derive(Debug, Clone)]
struct TagInfo {
    name: String,
    category: Category,
}

struct Engine {
    session: ort::session::Session,
    tags: Vec<TagInfo>,
}

static ENGINE: OnceLock<Mutex<Option<Result<Engine, String>>>> = OnceLock::new();

fn tag_model_dir() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("ASSETVAULT_TAG_MODELS") {
        if !value.is_empty() {
            let dir = PathBuf::from(value);
            if dir.join(MODEL_FILE).is_file() && dir.join(TAGS_FILE).is_file() {
                return Some(dir);
            }
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("tags"));
            candidates.push(dir.join("models").join("tags"));
            #[cfg(target_os = "macos")]
            candidates.push(dir.join("../Resources/tags"));
        }
    }
    candidates.push(PathBuf::from("assets/tags"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/tags"));
    candidates
        .into_iter()
        .find(|dir| dir.join(MODEL_FILE).is_file() && dir.join(TAGS_FILE).is_file())
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    quoted = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    fields.push(current);
    fields
}

fn load_tags(path: &Path) -> Result<Vec<TagInfo>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if index == 0 || line.trim().is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        if fields.len() < 3 {
            continue;
        }
        let raw_name = &fields[1];
        let name = if KAOMOJIS.contains(&raw_name.as_str()) {
            raw_name.clone()
        } else {
            raw_name.replace('_', " ")
        };
        let category = match fields[2].trim() {
            "0" => Category::General,
            "4" => Category::Character,
            "9" => Category::Rating,
            _ => Category::Other,
        };
        out.push(TagInfo { name, category });
    }
    if out.is_empty() {
        return Err(format!("{} contains no tags", path.display()));
    }
    Ok(out)
}

fn load_engine() -> Result<Engine, String> {
    let dir = tag_model_dir().ok_or_else(|| {
        format!(
            "Danbooru tag model is missing. Run scripts/fetch-tag-models.sh to fetch {MODEL_FILE} and keep {TAGS_FILE} in assets/tags."
        )
    })?;
    let tags = load_tags(&dir.join(TAGS_FILE))?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(8))
        .unwrap_or(4);
    let session = crate::faces::build_auxiliary_session(&dir.join(MODEL_FILE), threads)?;
    Ok(Engine { session, tags })
}

fn preprocess(image: &RgbImage) -> Vec<f32> {
    let (w, h) = (image.width(), image.height());
    let side = w.max(h).max(1);
    let mut square = RgbImage::from_pixel(side, side, image::Rgb([255, 255, 255]));
    image::imageops::overlay(
        &mut square,
        image,
        ((side - w) / 2) as i64,
        ((side - h) / 2) as i64,
    );
    let resized = image::imageops::resize(
        &square,
        INPUT_SIZE,
        INPUT_SIZE,
        image::imageops::FilterType::CatmullRom,
    );
    let mut out = vec![0f32; (INPUT_SIZE * INPUT_SIZE * 3) as usize];
    for (x, y, pixel) in resized.enumerate_pixels() {
        let idx = ((y * INPUT_SIZE + x) * 3) as usize;
        out[idx] = pixel[2] as f32;
        out[idx + 1] = pixel[1] as f32;
        out[idx + 2] = pixel[0] as f32;
    }
    out
}

/// Predicts Danbooru rating, general and character tags for an RGB image.
pub(crate) fn describe_rgb(image: &RgbImage) -> Result<DanbooruTags, String> {
    let mut guard = ENGINE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "Danbooru tag engine lock was poisoned".to_string())?;
    if guard.is_none() {
        *guard = Some(load_engine());
    }
    let engine = guard
        .as_mut()
        .expect("engine initialised")
        .as_mut()
        .map_err(|e| e.clone())?;

    let input = preprocess(image);
    let tensor = Tensor::from_array((
        [1usize, INPUT_SIZE as usize, INPUT_SIZE as usize, 3usize],
        input,
    ))
    .map_err(|e| format!("WD14 input tensor: {e}"))?;
    let outputs = engine
        .session
        .run(ort::inputs![tensor])
        .map_err(|e| format!("WD14 inference: {e}"))?;
    let (_, probs) = outputs["output"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("WD14 output: {e}"))?;
    if probs.len() < engine.tags.len() {
        return Err(format!(
            "WD14 returned {} scores for {} tags",
            probs.len(),
            engine.tags.len()
        ));
    }

    let mut ratings: Vec<(String, f32)> = Vec::new();
    let mut general: Vec<(String, f32)> = Vec::new();
    let mut characters: Vec<(String, f32)> = Vec::new();
    for (index, tag) in engine.tags.iter().enumerate() {
        let score = probs[index];
        match tag.category {
            Category::Rating => ratings.push((tag.name.clone(), score)),
            Category::General if score > GENERAL_THRESHOLD => {
                general.push((tag.name.clone(), score))
            }
            Category::Character if score > CHARACTER_THRESHOLD => {
                characters.push((tag.name.clone(), score))
            }
            _ => {}
        }
    }
    ratings.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    general.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    characters.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    general.truncate(MAX_GENERAL);
    characters.truncate(MAX_CHARACTERS);
    let (rating, rating_score) = ratings
        .first()
        .cloned()
        .unwrap_or_else(|| ("general".into(), 0.0));
    Ok(DanbooruTags {
        rating,
        rating_score,
        general,
        characters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parser_handles_quoted_fields_and_names() {
        let fields = parse_csv_line(r#"612924,"don't_say_""lazy""",0,1062"#);
        assert_eq!(fields.len(), 4);
        assert_eq!(fields[1], "don't_say_\"lazy\"");
        let tmp = std::env::temp_dir().join(format!(
            "danbooru-tags-{}.csv",
            std::process::id()
        ));
        std::fs::write(
            &tmp,
            "tag_id,name,category,count\n1,long_hair,0,10\n2,^_^,0,5\n3,hatsune_miku,4,7\n4,general,9,1\n",
        )
        .unwrap();
        let tags = load_tags(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(tags[0].name, "long hair");
        assert_eq!(tags[1].name, "^_^");
        assert_eq!(tags[2].category, Category::Character);
        assert_eq!(tags[3].category, Category::Rating);
    }

    #[test]
    fn predicts_danbooru_tags_when_models_are_available() {
        let Ok(path) = std::env::var("ASSETVAULT_TAG_TEST_IMAGE") else {
            eprintln!("skipping: set ASSETVAULT_TAG_TEST_IMAGE to a test photo");
            return;
        };
        if tag_model_dir().is_none() {
            eprintln!("skipping: run scripts/fetch-tag-models.sh first");
            return;
        }
        let bytes = std::fs::read(&path).unwrap();
        let decoded = crate::media::thumb::decode_bytes_for_analysis(&bytes, 1024)
            .unwrap()
            .to_rgb8();
        let tags = describe_rgb(&decoded).expect("describe danbooru");
        assert!(!tags.general.is_empty());
        for (label, score) in tags.general.iter().take(8) {
            eprintln!("{label}: {score:.3}");
        }
        eprintln!("rating: {} ({:.3})", tags.rating, tags.rating_score);
    }
}
