//! Editable image captions and keywords for folders and encrypted vaults.

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write as _,
    path::{Path, PathBuf},
};

pub(crate) const CAPTION_PREFIX: &str = "caption:";
pub(crate) const MAX_CAPTION_BYTES: usize = 256;
pub(crate) const MAX_KEYWORD_BYTES: usize = 64;
pub(crate) const MAX_KEYWORDS: usize = 32;
const CAPTION_CHUNK_BYTES: usize = 51;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct ImageText {
    #[serde(default = "schema_version")]
    pub(crate) version: u32,
    pub(crate) caption: String,
    pub(crate) keywords: BTreeSet<String>,
}

const fn schema_version() -> u32 {
    1
}

impl Default for ImageText {
    fn default() -> Self {
        Self {
            version: schema_version(),
            caption: String::new(),
            keywords: BTreeSet::new(),
        }
    }
}

impl ImageText {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.version != schema_version() {
            return Err(format!(
                "Unsupported image-text sidecar version {}.",
                self.version
            ));
        }
        if self.caption.len() > MAX_CAPTION_BYTES {
            return Err(format!(
                "Caption is limited to {MAX_CAPTION_BYTES} UTF-8 bytes."
            ));
        }
        if self.keywords.len() > MAX_KEYWORDS {
            return Err(format!("Use at most {MAX_KEYWORDS} keywords."));
        }
        for keyword in &self.keywords {
            if keyword.is_empty() {
                return Err("Keywords cannot be empty.".into());
            }
            if keyword.len() > MAX_KEYWORD_BYTES {
                return Err(format!(
                    "Each keyword is limited to {MAX_KEYWORD_BYTES} UTF-8 bytes."
                ));
            }
            if keyword.starts_with(CAPTION_PREFIX) {
                return Err(format!(
                    "Keywords cannot use the reserved {CAPTION_PREFIX} prefix."
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn concepts(&self) -> Result<BTreeSet<String>, String> {
        self.validate()?;
        let mut concepts = self.keywords.clone();
        for (index, chunk) in caption_chunks(&self.caption).into_iter().enumerate() {
            concepts.insert(format!("{CAPTION_PREFIX}{index:04}:{chunk}"));
        }
        Ok(concepts)
    }

    pub(crate) fn from_concepts(concepts: &BTreeSet<String>) -> Result<Self, String> {
        let mut chunks = BTreeMap::new();
        let mut keywords = BTreeSet::new();
        for concept in concepts {
            if let Some(rest) = concept.strip_prefix(CAPTION_PREFIX) {
                let bytes = rest.as_bytes();
                if bytes.len() < 5
                    || !bytes[..4].iter().all(|byte| byte.is_ascii_digit())
                    || bytes[4] != b':'
                {
                    return Err("Invalid caption concept index.".into());
                }
                let index = std::str::from_utf8(&bytes[..4])
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                    .ok_or_else(|| "Invalid caption index.".to_string())?;
                let chunk = rest
                    .get(5..)
                    .ok_or_else(|| "Invalid caption chunk.".to_string())?;
                if chunks.insert(index, chunk.to_string()).is_some() {
                    return Err("Duplicate caption concept index.".into());
                }
            } else {
                keywords.insert(concept.clone());
            }
        }
        for (expected, index) in chunks.keys().enumerate() {
            if *index != expected {
                return Err("Caption concept indices are not contiguous.".into());
            }
        }
        let text = Self {
            caption: chunks.into_values().collect(),
            keywords,
            ..Default::default()
        };
        text.validate()?;
        Ok(text)
    }
}

fn caption_chunks(caption: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for character in caption.chars() {
        if current.len() + character.len_utf8() > CAPTION_CHUNK_BYTES {
            chunks.push(std::mem::take(&mut current));
        }
        current.push(character);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

pub(crate) fn sidecar_path(image: &Path) -> PathBuf {
    let extension = image
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("asset");
    image.with_extension(format!("{extension}.assetvault-meta.json"))
}

pub(crate) fn load_folder(image: &Path) -> Result<ImageText, String> {
    let path = sidecar_path(image);
    if !path.exists() {
        return Ok(ImageText::default());
    }
    let data = fs::read(&path).map_err(|error| format!("Could not read image text: {error}"))?;
    let text: ImageText = serde_json::from_slice(&data)
        .map_err(|error| format!("Could not decode image text: {error}"))?;
    text.validate()?;
    Ok(text)
}

pub(crate) fn save_folder(image: &Path, text: &ImageText) -> Result<(), String> {
    text.validate()?;
    let path = sidecar_path(image);
    let parent = path
        .parent()
        .ok_or_else(|| "Image has no parent directory.".to_string())?;
    let data = serde_json::to_vec_pretty(text).map_err(|error| error.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("Could not create image-text temporary file: {error}"))?;
    tmp.write_all(&data)
        .map_err(|error| format!("Could not write image text: {error}"))?;
    tmp.persist(&path)
        .map_err(|error| format!("Could not publish image text: {}", error.error))?;
    Ok(())
}

pub(crate) fn concept_changes(
    current: &BTreeSet<String>,
    desired: &BTreeSet<String>,
) -> Vec<(String, bool)> {
    current
        .union(desired)
        .filter(|concept| current.contains(*concept) != desired.contains(*concept))
        .map(|concept| (concept.clone(), desired.contains(concept)))
        .collect()
}

use super::*;

pub(crate) struct ImageTextEdit {
    pub(crate) file: Option<media::scan::MediaFile>,
    pub(crate) item: Option<VaultItem>,
    pub(crate) caption: Entity<InputState>,
    pub(crate) keywords: Entity<InputState>,
    pub(crate) error: Option<String>,
}

fn parse_keywords(raw: &str) -> BTreeSet<String> {
    raw.split([',', '\n'])
        .map(str::trim)
        .filter(|keyword| !keyword.is_empty())
        .map(str::to_string)
        .collect()
}

impl PhotosApp {
    pub(crate) fn current_image_text(
        &self,
        file: Option<&media::scan::MediaFile>,
        item: Option<&VaultItem>,
    ) -> Result<ImageText, String> {
        if let Some(item) = item {
            let concepts = self
                .current_vault
                .and_then(|index| self.vaults.get(index))
                .and_then(|slot| slot.session.as_ref())
                .and_then(|session| session.library.find(&item.id))
                .map(|entry| entry.concepts.iter().cloned().collect())
                .unwrap_or_default();
            return ImageText::from_concepts(&concepts);
        }
        if let Some(file) = file {
            return load_folder(&file.path);
        }
        Ok(ImageText::default())
    }

    fn save_image_text(
        &mut self,
        file: Option<media::scan::MediaFile>,
        item: Option<VaultItem>,
        text: &ImageText,
    ) -> Result<(), String> {
        if let Some(item) = item {
            let desired = text.concepts()?;
            let session = self
                .current_vault
                .and_then(|index| self.vaults.get_mut(index))
                .and_then(|slot| slot.session.as_mut())
                .ok_or_else(|| "The vault is no longer unlocked.".to_string())?;
            let current = session
                .library
                .find(&item.id)
                .map(|entry| entry.concepts.iter().cloned().collect())
                .unwrap_or_default();
            let changes = concept_changes(&current, &desired);
            return session
                .library
                .set_concepts(&item.id, &changes)
                .map_err(|error| error.to_string());
        }
        if let Some(file) = file {
            return save_folder(&file.path, text);
        }
        Err("Select an image before editing text.".into())
    }

    pub(crate) fn open_image_text_editor(
        &mut self,
        file: Option<media::scan::MediaFile>,
        item: Option<VaultItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = match self.current_image_text(file.as_ref(), item.as_ref()) {
            Ok(current) => current,
            Err(error) => {
                window.push_notification(Notification::error(error), cx);
                return;
            }
        };
        let caption = cx.new(|cx| InputState::new(window, cx).placeholder("Caption (optional)"));
        let keywords =
            cx.new(|cx| InputState::new(window, cx).placeholder("Keywords, separated by commas"));
        caption.update(cx, |state, cx| {
            state.set_value(current.caption, window, cx);
        });
        keywords.update(cx, |state, cx| {
            state.set_value(
                current.keywords.into_iter().collect::<Vec<_>>().join(", "),
                window,
                cx,
            );
        });
        caption.update(cx, |state, cx| state.focus(window, cx));
        self.image_text_edit = Some(ImageTextEdit {
            file,
            item,
            caption,
            keywords,
            error: None,
        });
        cx.notify();
    }

    pub(crate) fn close_image_text_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.image_text_edit = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn save_image_text_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.image_text_edit.as_ref() else {
            return;
        };
        let file = edit.file.clone();
        let item = edit.item.clone();
        let caption = edit.caption.read(cx).value().trim().to_string();
        let keywords = parse_keywords(&edit.keywords.read(cx).value());
        let text = ImageText {
            caption,
            keywords,
            ..Default::default()
        };
        if let Err(error) = text.validate() {
            if let Some(edit) = self.image_text_edit.as_mut() {
                edit.error = Some(error);
            }
            cx.notify();
            return;
        }
        match self.save_image_text(file, item, &text) {
            Ok(()) => {
                self.image_text_edit = None;
                self.focus_handle.focus(window, cx);
                window.push_notification(Notification::success("Image text saved"), cx);
            }
            Err(error) => {
                if let Some(edit) = self.image_text_edit.as_mut() {
                    edit.error = Some(error);
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn image_text_edit_button(
        &self,
        file: Option<media::scan::MediaFile>,
        item: Option<VaultItem>,
        cx: &Context<Self>,
    ) -> Button {
        Button::new("edit-image-text")
            .small()
            .outline()
            .w_full()
            .icon(Icon::new(IconName::FileText))
            .label("Edit image text & keywords")
            .tooltip("Edit caption and comma-separated keywords")
            .on_click(cx.listener(move |app, _, window, cx| {
                app.open_image_text_editor(file.clone(), item.clone(), window, cx);
            }))
    }

    pub(crate) fn render_image_text_editor(
        &self,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let edit = self.image_text_edit.as_ref()?;
        Some(
            div()
                .id("image-text-editor")
                .absolute()
                .inset_0()
                .occlude()
                .bg(gpui_kit::rgba(0x000000cc))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            v_flex()
                                .w(px(440.))
                                .p_6()
                                .rounded(px(8.))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .gap_3()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child("Image text & keywords"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(if edit.item.is_some() {
                                            "Saved as encrypted concepts inside this vault."
                                        } else {
                                            "Saved in a versioned sidecar next to the image."
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Caption"),
                                )
                                .child(Input::new(&edit.caption))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Keywords (comma separated)"),
                                )
                                .child(Input::new(&edit.keywords))
                                .children(edit.error.clone().map(|error| {
                                    div()
                                        .text_xs()
                                        .text_color(gpui_kit::rgb(0xdc2626))
                                        .child(error)
                                        .into_any_element()
                                }))
                                .child(
                                    h_flex()
                                        .justify_end()
                                        .gap_2()
                                        .child(
                                            Button::new("image-text-cancel")
                                                .outline()
                                                .small()
                                                .label("Cancel")
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.close_image_text_editor(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("image-text-save")
                                                .primary()
                                                .small()
                                                .label("Save text")
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.save_image_text_editor(window, cx);
                                                })),
                                        ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_chunks_are_utf8_safe_and_round_trip() {
        let text = ImageText {
            caption: "London 🌉 bridge".repeat(10),
            keywords: BTreeSet::from(["city".into(), "river".into()]),
            ..Default::default()
        };
        let concepts = text.concepts().unwrap();
        assert!(concepts.len() > 2);
        assert!(
            concepts
                .iter()
                .all(|concept| concept.len() <= MAX_KEYWORD_BYTES)
        );
        assert_eq!(ImageText::from_concepts(&concepts).unwrap(), text);
    }

    #[test]
    fn folder_sidecar_round_trip_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("london.jpg");
        fs::write(&image, b"image").unwrap();
        let text = ImageText {
            caption: "A synthetic caption".into(),
            keywords: BTreeSet::from(["london".into()]),
            ..Default::default()
        };
        save_folder(&image, &text).unwrap();
        assert_eq!(load_folder(&image).unwrap(), text);
        let invalid = ImageText {
            caption: String::new(),
            keywords: BTreeSet::from(["caption:0000:not-a-keyword".into()]),
            ..Default::default()
        };
        assert!(save_folder(&image, &invalid).is_err());
    }

    #[test]
    fn sidecar_version_is_explicit_and_backward_compatible() {
        let text = ImageText::default();
        assert_eq!(text.version, 1);
        assert_eq!(serde_json::to_value(&text).unwrap()["version"], 1);
        let legacy: ImageText =
            serde_json::from_str(r#"{"caption":"Legacy","keywords":[]}"#).unwrap();
        assert_eq!(legacy.version, 1);
        let unsupported: ImageText = serde_json::from_str(r#"{"version":2}"#).unwrap();
        assert!(unsupported.validate().is_err());
    }

    #[test]
    fn concept_diff_adds_and_removes_only_changes() {
        let current = BTreeSet::from(["old".to_string(), "same".to_string()]);
        let desired = BTreeSet::from(["new".to_string(), "same".to_string()]);
        assert_eq!(
            concept_changes(&current, &desired),
            vec![("new".into(), true), ("old".into(), false)]
        );
    }
}
