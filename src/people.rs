//! Native People workspace: local face clusters for folders and unlocked
//! vaults. Folder data lives in the local SQLite index; vault data lives only
//! in encrypted `.pvlib` embeddings loaded into memory while unlocked.
use super::*;
use crate::activity::{MlKind, MlState, StageUnit};
use crate::faces::index::{FaceIndex, NamedFace, PersonSummary, default_index_path, path_key};
use crate::faces::vault::{VaultFaceIndex, VaultScanReport, persist_item, scan_vault_chunk};
use crate::faces::{face_crop_rgba, models_dir, scan};
use crate::vault::ItemId;
use crate::vault::format::PersonDetails;
use crate::vault_search::Change as VaultChange;
use gpui_kit::SharedString;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{ContextMenuExt as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::{IntoElement, ParentElement, Styled, div, img, px};

const PEOPLE_SCAN_CHUNK: usize = 6;
const VAULT_SCAN_CHUNK: usize = 3;
/// Portraits made at once. Each may convert a whole HEIC photo, so making them
/// all together starves the thumbnails and metadata work of threads.
const COVER_WORKERS: usize = 3;
mod scan_progress;
const ICON_PENCIL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>"#;
const FACE_REMOVAL_MESSAGE: &str = "Removed face from image. The original photo is unchanged.";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum PersonKey {
    Folder(i64),
    Vault(u64),
}

#[derive(Clone)]
pub(crate) enum PersonCover {
    File(PathBuf, [f32; 4]),
    Jpeg,
    None,
}

#[derive(Clone)]
pub(crate) struct PersonCard {
    pub(crate) key: PersonKey,
    pub(crate) name: Option<String>,
    pub(crate) details: PersonDetails,
    pub(crate) face_count: usize,
    pub(crate) photo_count: usize,
    pub(crate) cover: PersonCover,
}

#[derive(Clone)]
pub(crate) struct PersonFilter {
    pub(crate) label: String,
    /// Folder filter: canonical path keys of matching photos.
    pub(crate) paths: HashSet<String>,
    /// Vault filter: matching vault item ids.
    pub(crate) vault_items: HashSet<ItemId>,
}

#[derive(Clone)]
struct DraggedPerson {
    key: PersonKey,
    label: String,
}

struct PersonDragPreview {
    label: String,
}

impl Render for PersonDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .child(self.label.clone())
    }
}

pub(crate) struct PeopleState {
    pub(crate) summaries: Vec<PersonCard>,
    pub(crate) loaded_folder: Option<PathBuf>,
    pub(super) pending_folder: Option<PathBuf>,
    folder_refresh_generation: u64,
    pub(crate) loaded_vault: Option<PathBuf>,
    pub(crate) scanning: bool,
    pub(crate) scan_generation: u64,
    pub(crate) scan_owner: Option<gpui_kit::EntityId>,
    pub(crate) scan_done: usize,
    pub(crate) scan_total: usize,
    pub(crate) scan_processed: usize,
    pub(crate) scan_skipped: usize,
    pub(crate) scan_failed: usize,
    pub(crate) scan_faces: usize,
    pub(crate) scan_new_faces: usize,
    pub(crate) scan_known_faces: usize,
    pub(crate) scan_error: Option<String>,
    pub(crate) scan_notes: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) covers: HashMap<PersonKey, Arc<gpui_kit::RenderImage>>,
    pub(crate) profile_covers: HashSet<PersonKey>,
    pub(crate) cover_pending: HashSet<PersonKey>,
    cover_queue: std::collections::VecDeque<(PersonKey, PathBuf, [f32; 4])>,
    cover_workers: usize,
    pub(crate) rename_target: Option<PersonKey>,
    pub(crate) inline_rename: Option<PersonKey>,
    pub(crate) rename_input: Entity<InputState>,
    pub(crate) birth_date_input: Entity<InputState>,
    pub(crate) death_date_input: Entity<InputState>,
    pub(crate) profile_image: Option<Vec<u8>>,
    pub(crate) profile_image_loading: bool,
    pub(crate) filter: Option<PersonFilter>,
    /// Cached face boxes for the image currently open in the plaintext viewer.
    pub(crate) overlay_cache: Option<(PathBuf, Vec<NamedFace>)>,
    /// Cached face boxes for the vault item currently open in the vault viewer.
    pub(crate) vault_overlay_cache: Option<(ItemId, Vec<NamedFace>)>,
}

impl PeopleState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<PhotosApp>) -> Self {
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("Person name"));
        let birth_date_input = cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD"));
        let death_date_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD (optional)"));
        Self {
            summaries: Vec::new(),
            loaded_folder: None,
            pending_folder: None,
            folder_refresh_generation: 0,
            loaded_vault: None,
            scanning: false,
            scan_generation: 0,
            scan_owner: None,
            scan_done: 0,
            scan_total: 0,
            scan_processed: 0,
            scan_skipped: 0,
            scan_failed: 0,
            scan_faces: 0,
            scan_new_faces: 0,
            scan_known_faces: 0,
            scan_error: None,
            scan_notes: None,
            error: None,
            covers: HashMap::new(),
            profile_covers: HashSet::new(),
            cover_pending: HashSet::new(),
            cover_queue: std::collections::VecDeque::new(),
            cover_workers: 0,
            rename_target: None,
            inline_rename: None,
            rename_input,
            birth_date_input,
            death_date_input,
            profile_image: None,
            profile_image_loading: false,
            filter: None,
            overlay_cache: None,
            vault_overlay_cache: None,
        }
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) enum PropertyFaceKey {
    Folder(i64),
    Vault(ItemId, usize),
}

#[derive(Clone)]
pub(crate) struct PropertyFace {
    key: PropertyFaceKey,
    person: Option<PersonKey>,
    name: Option<String>,
    score: f32,
    image: Option<Arc<gpui_kit::RenderImage>>,
    folder: Option<(PathBuf, i64)>,
}

fn property_text(text: impl Into<String>, cx: &Context<PhotosApp>) -> gpui_kit::AnyElement {
    div()
        .w_full()
        .py(px(2.))
        .text_sm()
        .text_color(cx.theme().secondary_foreground)
        .child(text.into())
        .into_any_element()
}

fn property_heading(text: impl Into<String>, cx: &Context<PhotosApp>) -> gpui_kit::AnyElement {
    div()
        .w_full()
        .pt_1()
        .pb_1()
        .text_base()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
        .into_any_element()
}

fn property_secondary(text: impl Into<String>, cx: &Context<PhotosApp>) -> gpui_kit::AnyElement {
    div()
        .w_full()
        .pb_2()
        .text_xs()
        .whitespace_normal()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
        .into_any_element()
}

fn property_link(
    label: impl Into<SharedString>,
    id: impl Into<gpui_kit::ElementId>,
    tooltip: impl Into<SharedString>,
    on_click: impl Fn(&mut PhotosApp, &mut Window, &mut Context<PhotosApp>) + 'static,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    Button::new(id)
        .small()
        .ghost()
        .label(label)
        .tooltip(tooltip)
        .on_click(cx.listener(move |app, _, window, cx| on_click(app, window, cx)))
        .into_any_element()
}

fn property_button(
    label: impl Into<SharedString>,
    id: impl Into<gpui_kit::ElementId>,
    primary: bool,
    tooltip: impl Into<SharedString>,
    disabled: bool,
    on_click: impl Fn(&mut PhotosApp, &mut Window, &mut Context<PhotosApp>) + 'static,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    let button = Button::new(id)
        .small()
        .label(label)
        .tooltip(tooltip)
        .disabled(disabled)
        .on_click(cx.listener(move |app, _, window, cx| on_click(app, window, cx)));
    if primary {
        button.primary().into_any_element()
    } else {
        button.outline().into_any_element()
    }
}

fn supported_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or_default();
    matches!(
        ext,
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif" | "avif" | "gif"
    )
}

impl PhotosApp {
    pub(super) fn select_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insights.open = false;
        if self.active_section == ai_browser::Section::People {
            return;
        }
        self.stop_video();
        self.active_section = ai_browser::Section::People;
        self.rebuild_source_tree(cx);
        self.hovered_name = None;
        self.people.loaded_folder = None;
        self.people.loaded_vault = None;
        self.people.error = None;
        self.people.scan_error = None;
        self.people.scan_notes = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn current_folder_key(&self) -> Option<PathBuf> {
        self.current_folder
            .and_then(|i| self.folders.get(i))
            .filter(|_| self.current_vault.is_none())
            .cloned()
    }

    pub(super) fn people_text_entry_active(&self) -> bool {
        self.people.rename_target.is_some()
            || self.people.inline_rename.is_some()
            || self.gallery.reassign.is_some()
    }

    pub(super) fn people_source_loaded(&self) -> bool {
        if self.scanning || self.people.error.is_some() {
            return false;
        }
        if let Some(index) = self.current_vault {
            let Some(path) = self.vaults.get(index).map(|slot| slot.path.clone()) else {
                return false;
            };
            self.people.loaded_vault.as_ref() == Some(&path)
        } else {
            let Some(folder) = self.current_folder_key() else {
                return false;
            };
            self.people.loaded_folder.as_ref() == Some(&folder)
        }
    }

    fn current_folder_path_keys(&self) -> HashSet<String> {
        self.all_files.iter().map(|f| path_key(&f.path)).collect()
    }

    pub(super) fn clear_people_filter(&mut self, cx: &mut Context<Self>) {
        if self.people.filter.take().is_some() {
            if self.current_vault.is_some() {
                self.change_vault_view(VaultChange::Person(None), cx);
            } else {
                self.apply_filter();
                self.scroll_handle
                    .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            }
            cx.notify();
        }
    }

    pub(super) fn open_person_filter(
        &mut self,
        key: PersonKey,
        label: String,
        cx: &mut Context<Self>,
    ) {
        match key {
            PersonKey::Folder(person_id) => {
                let paths = match FaceIndex::open_default() {
                    Ok(index) => match index.photo_paths_for_person(person_id) {
                        Ok(paths) => paths,
                        Err(e) => {
                            self.people.error = Some(e);
                            cx.notify();
                            return;
                        }
                    },
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                        return;
                    }
                };
                if paths.is_empty() {
                    return;
                }
                self.people.filter = Some(PersonFilter {
                    label: label.clone(),
                    paths,
                    vault_items: HashSet::new(),
                });
                self.active_section = ai_browser::Section::Images;
                self.selected = None;
                self.meta_cache = None;
                self.apply_filter();
                self.scroll_handle
                    .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            }
            PersonKey::Vault(person_id) => {
                let Some(vi) = self.current_vault else { return };
                let item_ids = match self.vaults.get(vi).and_then(|slot| slot.session.as_ref()) {
                    Some(session) => session.vault_faces.item_ids_for_person(person_id),
                    None => return,
                };
                if item_ids.is_empty() {
                    return;
                }
                self.people.filter = Some(PersonFilter {
                    label: label.clone(),
                    paths: HashSet::new(),
                    vault_items: item_ids.clone(),
                });
                self.active_section = ai_browser::Section::Images;
                self.selected_vault_item = None;
                self.change_vault_view(VaultChange::Person(Some(item_ids)), cx);
                self.scroll_handle
                    .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            }
        }
        cx.notify();
    }

    /// Loads people summaries for the current folder or unlocked vault and
    /// lazily generates face cover crops.
    pub(super) fn ensure_people_loaded(&mut self, cx: &mut Context<Self>) {
        if let Some(vi) = self.current_vault {
            let Some(vault_path) = self.vaults.get(vi).map(|slot| slot.path.clone()) else {
                return;
            };
            if self
                .vaults
                .get(vi)
                .and_then(|slot| slot.session.as_ref())
                .is_none()
            {
                self.people.summaries.clear();
                self.people.loaded_vault = None;
                return;
            }
            if self.people.loaded_vault.as_ref() != Some(&vault_path) {
                self.people.loaded_vault = Some(vault_path);
                self.people.loaded_folder = None;
                self.people.summaries.clear();
                self.people.covers.clear();
                self.people.error = None;
                self.refresh_people(cx);
            }
            return;
        }
        let Some(folder) = self.current_folder_key() else {
            self.people.summaries.clear();
            self.people.loaded_folder = None;
            return;
        };
        if self.people.loaded_folder.as_ref() == Some(&folder) {
            self.ensure_people_covers(cx);
            return;
        }
        if self.scanning || self.people.pending_folder.as_ref() == Some(&folder) {
            return;
        }
        self.people.pending_folder = Some(folder.clone());
        self.people.loaded_vault = None;
        self.people.folder_refresh_generation =
            self.people.folder_refresh_generation.wrapping_add(1);
        let refresh = self.people.folder_refresh_generation;
        let scan = self.scan_generation;
        let paths: Vec<_> = self
            .all_files
            .iter()
            .map(|file| file.path.clone())
            .collect();
        let task = cx.background_executor().spawn(async move {
            let keys = paths.iter().map(|path| path_key(path)).collect();
            FaceIndex::open_default().and_then(|index| index.summaries(Some(&keys)))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |app, cx| {
                if app.scan_generation != scan || app.people.folder_refresh_generation != refresh {
                    return;
                }
                app.people.pending_folder = None;
                if app.current_folder_key().as_ref() != Some(&folder) {
                    return;
                }
                app.people.loaded_folder = Some(folder);
                app.apply_folder_people(result, cx);
            })
            .ok();
        })
        .detach();
    }

    fn load_current_vault_faces(&mut self) -> bool {
        let Some(vi) = self.current_vault else {
            return false;
        };
        let result = {
            let Some(session) = self
                .vaults
                .get_mut(vi)
                .and_then(|slot| slot.session.as_mut())
            else {
                return false;
            };
            if session.vault_faces_loaded {
                Ok(())
            } else {
                VaultFaceIndex::load(&session.library, &session.reader).map(|index| {
                    session.vault_faces = index;
                    session.vault_faces_loaded = true;
                })
            }
        };
        match result {
            Ok(()) => true,
            Err(e) => {
                self.people.error = Some(e);
                false
            }
        }
    }

    pub(super) fn refresh_people(&mut self, cx: &mut Context<Self>) {
        self.people.folder_refresh_generation =
            self.people.folder_refresh_generation.wrapping_add(1);
        self.people.pending_folder = None;
        if self.current_vault.is_some() {
            if !self.load_current_vault_faces() {
                self.people.summaries.clear();
                self.rebuild_source_tree(cx);
                cx.notify();
                return;
            }
            let (cards, covers) = {
                let Some(session) = self
                    .current_vault
                    .and_then(|vi| self.vaults.get(vi))
                    .and_then(|slot| slot.session.as_ref())
                else {
                    return;
                };
                let mut cards = Vec::new();
                let mut covers = Vec::new();
                for summary in session.vault_faces.summaries() {
                    let key = PersonKey::Vault(summary.id);
                    let (cover, image) = match summary.cover_jpeg {
                        Some(bytes) => match decode_image(&bytes) {
                            Some(image) => (PersonCover::Jpeg, Some((key, image))),
                            None => (PersonCover::None, None),
                        },
                        None => (PersonCover::None, None),
                    };
                    if let Some(entry) = image {
                        covers.push(entry);
                    }
                    cards.push(PersonCard {
                        key,
                        name: summary.name,
                        details: summary.details,
                        face_count: summary.face_count,
                        photo_count: summary.photo_count,
                        cover,
                    });
                }
                (cards, covers)
            };
            self.people.summaries = cards;
            self.refresh_profile_covers();
            for (key, image) in covers {
                self.people.covers.entry(key).or_insert(image);
            }
            self.people
                .covers
                .retain(|key, _| self.people.summaries.iter().any(|s| &s.key == key));
            self.people
                .profile_covers
                .retain(|key| self.people.summaries.iter().any(|s| s.key == *key));
            self.people.error = None;
            self.rebuild_source_tree(cx);
            cx.notify();
            return;
        }

        let keys = self.current_folder_path_keys();
        let result = FaceIndex::open_default().and_then(|index| index.summaries(Some(&keys)));
        self.apply_folder_people(result, cx);
    }

    fn apply_folder_people(
        &mut self,
        result: Result<Vec<PersonSummary>, String>,
        cx: &mut Context<Self>,
    ) {
        let cards = match result {
            Ok(summaries) => {
                self.people.error = None;
                summaries
                    .into_iter()
                    .map(|summary| PersonCard {
                        key: PersonKey::Folder(summary.id),
                        name: summary.name,
                        details: summary.details,
                        face_count: summary.face_count,
                        photo_count: summary.photo_count,
                        cover: summary
                            .cover
                            .map(|(path, bbox)| PersonCover::File(path, bbox))
                            .unwrap_or(PersonCover::None),
                    })
                    .collect()
            }
            Err(e) => {
                self.people.error = Some(e);
                Vec::new()
            }
        };
        self.people.summaries = cards;
        self.refresh_profile_covers();
        self.people
            .covers
            .retain(|key, _| self.people.summaries.iter().any(|s| &s.key == key));
        self.people
            .profile_covers
            .retain(|key| self.people.summaries.iter().any(|s| s.key == *key));
        self.ensure_people_covers(cx);
        self.rebuild_source_tree(cx);
        cx.notify();
    }

    fn refresh_profile_covers(&mut self) {
        let active: HashSet<PersonKey> = self
            .people
            .summaries
            .iter()
            .filter(|summary| summary.details.profile_image.is_some())
            .map(|summary| summary.key)
            .collect();
        let stale: Vec<PersonKey> = self
            .people
            .profile_covers
            .difference(&active)
            .copied()
            .collect();
        for key in stale {
            self.people.covers.remove(&key);
        }
        self.people.profile_covers = active;
        for summary in &self.people.summaries {
            if let Some(bytes) = &summary.details.profile_image
                && let Some(image) = decode_image(bytes)
            {
                self.people.covers.insert(summary.key, image);
            }
        }
    }

    fn ensure_people_covers(&mut self, cx: &mut Context<Self>) {
        // Replacing the queue drops portraits a previous folder no longer needs.
        self.people.cover_queue = self
            .people
            .summaries
            .iter()
            .filter_map(|summary| {
                if summary.details.profile_image.is_some() {
                    return None;
                }
                let PersonCover::File(path, bbox) = &summary.cover else {
                    return None;
                };
                if self.people.covers.contains_key(&summary.key)
                    || self.people.cover_pending.contains(&summary.key)
                {
                    return None;
                }
                Some((summary.key, path.clone(), *bbox))
            })
            .collect();
        let wanted = self.people.cover_queue.len().min(COVER_WORKERS);
        while self.people.cover_workers < wanted {
            self.people.cover_workers += 1;
            self.start_cover_worker(cx);
        }
    }

    fn start_cover_worker(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while let Some((key, path, bbox)) = this
                .update(cx, |app, _| {
                    let job = app.people.cover_queue.pop_front();
                    match &job {
                        Some((key, ..)) => {
                            app.people.cover_pending.insert(*key);
                        }
                        None => app.people.cover_workers -= 1,
                    }
                    job
                })
                .ok()
                .flatten()
            {
                let crop = cx
                    .background_executor()
                    .spawn(async move { face_crop_rgba(&path, bbox, 192) })
                    .await;
                this.update(cx, |app, cx| {
                    app.people.cover_pending.remove(&key);
                    if let Some(crop) = crop {
                        let (w, h) = (crop.width(), crop.height());
                        if let Some(image) = render_image_from_rgba(w, h, crop.into_raw()) {
                            app.people.covers.insert(key, image);
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Add people through the existing local face-detection workflow. With no
    /// source selected, first ask the user to open a folder or vault.
    pub(super) fn add_person(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.current_vault.is_none() && self.current_folder_key().is_none() {
            self.open(window, cx);
        } else {
            self.start_people_scan(cx);
        }
    }

    /// Starts a background face scan of the current folder or unlocked vault.
    pub(super) fn start_people_scan(&mut self, cx: &mut Context<Self>) {
        if self.people.scanning {
            return;
        }
        if self.current_vault.is_some() {
            self.start_vault_people_scan(cx);
            return;
        }
        let Some(_folder) = self.current_folder_key() else {
            self.people.scan_error =
                Some("Open a folder or vault before scanning for faces.".into());
            cx.notify();
            return;
        };
        let Some(models) = models_dir() else {
            self.people.scan_error = Some(
                "Face models are missing. Run scripts/fetch-face-models.sh to fetch YuNet and SFace."
                    .into(),
            );
            cx.notify();
            return;
        };
        let paths: Vec<PathBuf> = self
            .all_files
            .iter()
            .filter(|f| supported_image_name(f.name()))
            .map(|f| f.path.clone())
            .collect();
        if paths.is_empty() {
            self.people.scan_error = Some("This folder has no supported images to scan.".into());
            cx.notify();
            return;
        }
        self.people.scan_owner = None;
        let folder_label = self
            .current_folder_key()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "Folder".into());
        let ml_job = self.ml_start(
            MlKind::Faces,
            format!("Faces · {folder_label}"),
            format!("0/{} photos", paths.len()),
            Some(paths.len() as u64),
            StageUnit::Files,
        );
        self.people.scan_generation = self.people.scan_generation.wrapping_add(1);
        let generation = self.people.scan_generation;
        self.people.scanning = true;
        self.people.scan_done = 0;
        self.people.scan_total = paths.len();
        self.people.scan_processed = 0;
        self.people.scan_skipped = 0;
        self.people.scan_failed = 0;
        self.people.scan_faces = 0;
        self.people.scan_new_faces = 0;
        self.people.scan_known_faces = 0;
        self.people.scan_error = None;
        self.people.scan_notes = None;
        self.people.error = None;
        cx.notify();

        let db_path = default_index_path();
        cx.spawn(async move |this, cx| {
            let chunks: Vec<Vec<PathBuf>> = paths
                .chunks(PEOPLE_SCAN_CHUNK)
                .map(|chunk| chunk.to_vec())
                .collect();
            let mut failed = false;
            for chunk in chunks {
                if failed {
                    break;
                }
                let models = models.clone();
                let db_path = db_path.clone();
                let len = chunk.len();
                let res = cx
                    .background_executor()
                    .spawn(async move { scan::scan_chunk(&chunk, &db_path, Some(&models)) })
                    .await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        if app.people.scan_generation != generation {
                            return false;
                        }
                        match res {
                            Ok(report) => {
                                app.people.scan_done += len;
                                app.people.scan_processed += report.analyzed;
                                app.people.scan_skipped += report.skipped;
                                app.people.scan_failed += report.errors;
                                app.people.scan_faces += report.faces;
                                app.people.scan_new_faces += report.new_faces;
                                app.people.scan_known_faces += report.known_faces;
                                app.ml_work_start(ml_job, len as u64);
                                app.ml_progress(
                                    ml_job,
                                    Some(app.people.scan_total as u64),
                                    app.people.scan_processed as u64,
                                    app.people.scan_failed as u64,
                                    app.people.scan_skipped as u64,
                                );
                                app.ml_update(
                                    ml_job,
                                    format!(
                                        "{}/{} photos · {} faces ({} new, {} known)",
                                        app.people.scan_done,
                                        app.people.scan_total,
                                        app.people.scan_faces,
                                        app.people.scan_new_faces,
                                        app.people.scan_known_faces
                                    ),
                                );
                                if report.errors > 0 {
                                    app.people.scan_notes = Some(format!(
                                        "{} file(s) could not be decoded for face scanning.",
                                        report.errors
                                    ));
                                }
                            }
                            Err(e) => {
                                app.people.scanning = false;
                                app.ml_finish(ml_job, MlState::Failed, e.clone());
                                app.people.scan_error = Some(e);
                                failed = true;
                            }
                        }
                        cx.notify();
                        !failed && app.people.scan_generation == generation
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
            this.update(cx, |app, cx| {
                if app.people.scan_generation == generation {
                    app.people.scanning = false;
                    let state = if app.people.scan_failed > 0 {
                        if app.people.scan_processed > 0 {
                            MlState::Partial
                        } else {
                            MlState::Failed
                        }
                    } else {
                        MlState::Completed
                    };
                    app.ml_finish(
                        ml_job,
                        state,
                        format!(
                            "{} photos · {} faces ({} new, {} known)",
                            app.people.scan_done,
                            app.people.scan_faces,
                            app.people.scan_new_faces,
                            app.people.scan_known_faces
                        ),
                    );
                    app.property_face_generation = app.property_face_generation.wrapping_add(1);
                    app.property_face_crops
                        .retain(|key, _| !matches!(key, PropertyFaceKey::Folder(_)));
                    app.people.loaded_folder = None;
                    app.people.overlay_cache = None;
                    app.refresh_people(cx);
                } else {
                    app.ml_finish(ml_job, MlState::Cancelled, "Superseded");
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn start_vault_people_scan(&mut self, cx: &mut Context<Self>) {
        let Some(vi) = self.current_vault else { return };
        if self.active_vault().is_none() {
            self.people.scan_error = Some("Unlock this vault before scanning for faces.".into());
            cx.notify();
            return;
        }
        if !self.load_current_vault_faces() {
            cx.notify();
            return;
        }
        let Some(models) = models_dir() else {
            self.people.scan_error = Some(
                "Face models are missing. Run scripts/fetch-face-models.sh to fetch YuNet and SFace."
                    .into(),
            );
            cx.notify();
            return;
        };
        let (todo, reader, owner) = {
            let Some(session) = self.vaults.get(vi).and_then(|slot| slot.session.as_ref()) else {
                return;
            };
            let todo: Vec<ItemId> = session
                .items
                .all()
                .iter()
                .filter(|item| {
                    supported_image_name(&item.name)
                        && !session.vault_faces.scanned.contains(&item.id)
                })
                .map(|item| item.id)
                .collect();
            (todo, session.reader.clone(), session.search.entity_id())
        };
        if todo.is_empty() {
            self.people.scan_notes =
                Some("All supported photos in this vault are already scanned for faces.".into());
            self.people.scan_error = None;
            cx.notify();
            return;
        }
        let ml_job = self.ml_start(
            MlKind::Faces,
            "Faces · Encrypted vault",
            format!("0/{} photos", todo.len()),
            Some(todo.len() as u64),
            StageUnit::Files,
        );
        self.people.scan_owner = Some(owner);
        self.people.scan_generation = self.people.scan_generation.wrapping_add(1);
        let generation = self.people.scan_generation;
        self.people.scanning = true;
        self.people.scan_done = 0;
        self.people.scan_total = todo.len();
        self.people.scan_processed = 0;
        self.people.scan_skipped = 0;
        self.people.scan_failed = 0;
        self.people.scan_faces = 0;
        self.people.scan_new_faces = 0;
        self.people.scan_known_faces = 0;
        self.people.scan_error = None;
        self.people.scan_notes = None;
        self.people.error = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let mut progress = scan_progress::Progress::default();
            for items in todo.chunks(VAULT_SCAN_CHUNK) {
                let chunk = items.to_vec();
                let work = items.len() as u64;
                let models = models.clone();
                let chunk_reader = reader.clone();
                let res: Result<VaultScanReport, String> = cx
                    .background_executor()
                    .spawn(async move { scan_vault_chunk(chunk_reader, chunk, Some(&models)) })
                    .await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        if app.people.scan_generation != generation {
                            return false;
                        }
                        let Some(session) = app
                            .vaults
                            .iter_mut()
                            .filter_map(|slot| slot.session.as_mut())
                            .find(|session| Arc::ptr_eq(&session.reader, &reader))
                        else {
                            progress.error = Some("The vault was closed during scanning.".into());
                            return false;
                        };
                        match res {
                            Ok(report) => progress.commit_chunk(
                                &mut session.vault_faces,
                                report,
                                |id, records| {
                                    persist_item(&mut session.library, &reader, id, records)
                                },
                            ),
                            Err(error) => progress.error = Some(error),
                        }
                        app.people.scan_done = progress.saved;
                        app.people.scan_processed = progress.saved;
                        app.people.scan_skipped = 0;
                        app.people.scan_failed =
                            progress.skipped + usize::from(progress.error.is_some());
                        app.people.scan_faces = progress.faces;
                        app.people.scan_new_faces = progress.new_faces;
                        app.people.scan_known_faces = progress.known_faces;
                        app.ml_work_start(ml_job, work);
                        app.ml_progress(
                            ml_job,
                            Some(todo.len() as u64),
                            progress.saved as u64,
                            app.people.scan_failed as u64,
                            0,
                        );
                        app.ml_update(ml_job, progress.summary(todo.len()));
                        cx.notify();
                        progress.error.is_none()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
            this.update(cx, |app, cx| {
                if app.people.scan_generation == generation {
                    app.people.scanning = false;
                    let summary = progress.summary(todo.len());
                    app.ml_finish(ml_job, progress.state(), summary.clone());
                    // A scan may finish after switching to another vault or folder.
                    if app
                        .active_vault()
                        .is_some_and(|s| Arc::ptr_eq(&s.reader, &reader))
                    {
                        if progress.state() != MlState::Completed {
                            app.people.scan_notes = Some(summary);
                        }
                        app.people.scan_error = progress.error;
                        app.people.vault_overlay_cache = None;
                        app.property_face_generation = app.property_face_generation.wrapping_add(1);
                        app.property_face_crops
                            .retain(|key, _| !matches!(key, PropertyFaceKey::Vault(..)));
                        app.refresh_people(cx);
                    }
                } else {
                    app.ml_finish(ml_job, MlState::Cancelled, "Superseded");
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn face_removal_succeeded(
        &mut self,
        in_vault: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.face_edit = None;
        self.gallery.reassign = None;
        self.people.rename_target = None;
        self.people.inline_rename = None;
        self.property_face_generation = self.property_face_generation.wrapping_add(1);
        if in_vault {
            self.property_face_crops
                .retain(|key, _| !matches!(key, PropertyFaceKey::Vault(..)));
            self.people.loaded_vault = None;
            self.people.vault_overlay_cache = None;
        } else {
            self.property_face_crops
                .retain(|key, _| !matches!(key, PropertyFaceKey::Folder(_)));
            self.people.loaded_folder = None;
            self.people.overlay_cache = None;
        }
        self.people.scan_notes = Some(FACE_REMOVAL_MESSAGE.into());
        self.refresh_people(cx);
        window.push_notification(
            Notification::success("").content(|_, _, _| {
                Label::new(FACE_REMOVAL_MESSAGE)
                    .text_sm()
                    .into_any_element()
            }),
            cx,
        );
    }

    /// Removes one selected detection from an image without altering the
    /// original photo or vault item bytes.
    pub(super) fn remove_face_from_image(
        &mut self,
        source: gallery::FaceEditSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match source {
            gallery::FaceEditSource::Folder { path, face_id } => {
                let key = path_key(&path);
                match FaceIndex::open_default()
                    .and_then(|mut index| index.remove_face(&key, face_id))
                {
                    Ok(_) => self.face_removal_succeeded(false, window, cx),
                    Err(error) => {
                        self.people.error = Some(error);
                        cx.notify();
                    }
                }
            }
            gallery::FaceEditSource::Vault { item, index } => {
                let person = match self.vault_face_person(item, index) {
                    Ok(person) => person,
                    Err(error) => {
                        self.people.error = Some(error);
                        cx.notify();
                        return;
                    }
                };
                match self.edit_vault_faces(|faces| faces.remove_face(item, index)) {
                    Ok(_) => {
                        let person_removed = self
                            .current_vault
                            .and_then(|vi| self.vaults.get(vi))
                            .and_then(|slot| slot.session.as_ref())
                            .is_some_and(|session| {
                                !session.vault_faces.people.contains_key(&person)
                            });
                        if person_removed
                            && let Err(error) = self.remove_vault_person_details(person)
                        {
                            self.people.error = Some(error);
                            cx.notify();
                            return;
                        }
                        self.face_removal_succeeded(true, window, cx);
                    }
                    Err(error) => {
                        self.people.error = Some(error);
                        cx.notify();
                    }
                }
            }
        }
    }

    /// Removes the cover face capture shown on a person card (or every face
    /// of the person when `all` is true). Original photos are untouched.
    pub(super) fn remove_person_faces(
        &mut self,
        key: PersonKey,
        all: bool,
        cx: &mut Context<Self>,
    ) {
        match key {
            PersonKey::Folder(id) => {
                let result = FaceIndex::open_default().and_then(|mut index| {
                    if all {
                        index.remove_person(id)
                    } else {
                        index.remove_cover_face(id).map(|_| 1)
                    }
                });
                match result {
                    Ok(removed) => {
                        self.people.rename_target = None;
                        self.people.inline_rename = None;
                        self.property_face_generation =
                            self.property_face_generation.wrapping_add(1);
                        self.property_face_crops
                            .retain(|key, _| !matches!(key, PropertyFaceKey::Folder(_)));
                        self.people.loaded_folder = None;
                        self.people.overlay_cache = None;
                        self.people.scan_notes = Some(if all {
                            format!("Removed {removed} face capture(s) from People.")
                        } else {
                            "Removed this face capture from People.".into()
                        });
                        self.refresh_people(cx);
                    }
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                    }
                }
            }
            PersonKey::Vault(id) => {
                match self.edit_vault_faces(|index| {
                    Ok(if all {
                        index.remove_person(id)
                    } else {
                        index.remove_cover_face(id)
                    })
                }) {
                    Ok(()) => {
                        let remove_details = all
                            || self
                                .current_vault
                                .and_then(|vi| self.vaults.get(vi))
                                .and_then(|slot| slot.session.as_ref())
                                .is_some_and(|session| {
                                    !session.vault_faces.people.contains_key(&id)
                                });
                        if remove_details && let Err(error) = self.remove_vault_person_details(id) {
                            self.people.error = Some(error);
                            cx.notify();
                            return;
                        }
                        self.people.rename_target = None;
                        self.people.inline_rename = None;
                        self.people.vault_overlay_cache = None;
                        self.people.scan_notes = Some(if all {
                            "Removed all face captures for this person.".into()
                        } else {
                            "Removed this face capture from People.".into()
                        });
                        self.refresh_people(cx);
                    }
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                    }
                }
            }
        }
    }

    pub(super) fn begin_people_inline_rename(
        &mut self,
        key: PersonKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .people
            .summaries
            .iter()
            .find(|s| s.key == key)
            .and_then(|s| s.name.clone())
            .unwrap_or_default();
        self.people.rename_target = None;
        self.people.inline_rename = Some(key);
        self.people.rename_input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    fn details_for_person(&mut self, key: PersonKey) -> PersonDetails {
        match key {
            PersonKey::Folder(id) => {
                match FaceIndex::open_default().and_then(|index| index.person_details(id)) {
                    Ok(details) => details,
                    Err(error) => {
                        self.people.error = Some(error);
                        PersonDetails::default()
                    }
                }
            }
            PersonKey::Vault(id) => self
                .current_vault
                .and_then(|index| self.vaults.get(index))
                .and_then(|slot| slot.session.as_ref())
                .map(|session| session.vault_faces.person_details(id))
                .unwrap_or_default(),
        }
    }

    fn details_from_inputs(&self, cx: &App) -> PersonDetails {
        let birth_date = self
            .people
            .birth_date_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let death_date = self
            .people
            .death_date_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        PersonDetails {
            birth_date: (!birth_date.is_empty()).then_some(birth_date),
            death_date: (!death_date.is_empty()).then_some(death_date),
            profile_image: self.people.profile_image.clone(),
        }
    }

    fn vault_face_person(&self, item: ItemId, index: usize) -> Result<u64, String> {
        self.current_vault
            .and_then(|vi| self.vaults.get(vi))
            .and_then(|slot| slot.session.as_ref())
            .ok_or("The vault face index is no longer available.")?
            .vault_faces
            .face_person(item, index)
    }

    fn set_vault_person_details(
        &mut self,
        person_id: u64,
        details: PersonDetails,
    ) -> Result<(), String> {
        let session = self
            .current_vault
            .and_then(|index| self.vaults.get_mut(index))
            .and_then(|slot| slot.session.as_mut())
            .ok_or("The vault face index is no longer available.")?;
        session
            .library
            .set_person_details(person_id, details.clone())
            .map_err(|error| error.to_string())?;
        session.vault_faces.set_person_details(person_id, details)
    }

    fn remove_vault_person_details(&mut self, person_id: u64) -> Result<(), String> {
        let session = self
            .current_vault
            .and_then(|index| self.vaults.get_mut(index))
            .and_then(|slot| slot.session.as_mut())
            .ok_or("The vault face index is no longer available.")?;
        session
            .library
            .remove_person_details(person_id)
            .map_err(|error| error.to_string())?;
        session.vault_faces.remove_person_details(person_id);
        Ok(())
    }

    fn persist_vault_details_merge(&mut self, from: u64, into: u64) -> Result<(), String> {
        let session = self
            .current_vault
            .and_then(|index| self.vaults.get_mut(index))
            .and_then(|slot| slot.session.as_mut())
            .ok_or("The vault face index is no longer available.")?;
        let merged = session.vault_faces.person_details(into);
        session
            .library
            .set_person_details(into, merged)
            .map_err(|error| error.to_string())?;
        session
            .library
            .remove_person_details(from)
            .map_err(|error| error.to_string())?;
        session.vault_faces.remove_person_details(from);
        Ok(())
    }

    pub(super) fn begin_people_rename(
        &mut self,
        key: PersonKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .people
            .summaries
            .iter()
            .find(|s| s.key == key)
            .and_then(|s| s.name.clone())
            .unwrap_or_default();
        let details = self.details_for_person(key);
        self.people.inline_rename = None;
        self.people.rename_target = Some(key);
        self.people.profile_image = details.profile_image;
        self.people.profile_image_loading = false;
        self.people.rename_input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.focus(window, cx);
        });
        self.people.birth_date_input.update(cx, |state, cx| {
            state.set_value(details.birth_date.unwrap_or_default(), window, cx);
        });
        self.people.death_date_input.update(cx, |state, cx| {
            state.set_value(details.death_date.unwrap_or_default(), window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_people_rename(&mut self, cx: &mut Context<Self>) {
        let had =
            self.people.rename_target.take().is_some() | self.people.inline_rename.take().is_some();
        self.people.profile_image = None;
        self.people.profile_image_loading = false;
        if had {
            cx.notify();
        }
    }

    pub(super) fn edit_vault_faces(
        &mut self,
        edit: impl FnOnce(&mut VaultFaceIndex) -> Result<Vec<ItemId>, String>,
    ) -> Result<(), String> {
        let session = self
            .current_vault
            .and_then(|vi| self.vaults.get_mut(vi)?.session.as_mut())
            .filter(|session| session.vault_faces_loaded)
            .ok_or("The vault face index is no longer available.")?;
        let result = session
            .vault_faces
            .commit_edit(&mut session.library, &session.reader, edit);
        if result.is_ok() {
            self.property_face_generation = self.property_face_generation.wrapping_add(1);
            self.property_face_crops
                .retain(|key, _| !matches!(key, PropertyFaceKey::Vault(..)));
        }
        result
    }

    pub(super) fn save_people_rename(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.people.rename_target.or(self.people.inline_rename) else {
            return;
        };
        let editing_details = self.people.rename_target.is_some();
        let details = editing_details.then(|| self.details_from_inputs(cx));
        if let Some(details) = &details
            && let Err(error) = details.validate()
        {
            self.people.error = Some(error.to_string());
            cx.notify();
            return;
        }
        let name = self.people.rename_input.read(cx).value().to_string();
        match key {
            PersonKey::Folder(id) => {
                let result = FaceIndex::open_default().and_then(|mut index| {
                    index.rename_person(id, Some(&name))?;
                    if let Some(details) = &details {
                        index.set_person_details(id, details.clone())?;
                    }
                    Ok(())
                });
                match result {
                    Ok(()) => {
                        self.people.rename_target = None;
                        self.people.inline_rename = None;
                        self.people.loaded_folder = None;
                        self.people.overlay_cache = None;
                        self.refresh_people(cx);
                    }
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                    }
                }
            }
            PersonKey::Vault(id) => {
                let result = self
                    .edit_vault_faces(|index| {
                        if name.trim().len() > u16::MAX as usize {
                            return Err("Face name is too long to save in the vault.".into());
                        }
                        Ok(index.rename_person(id, Some(&name)))
                    })
                    .and_then(|_| {
                        if let Some(details) = &details {
                            self.set_vault_person_details(id, details.clone())?;
                        }
                        Ok(())
                    });
                match result {
                    Ok(()) => {
                        self.people.rename_target = None;
                        self.people.inline_rename = None;
                        self.people.vault_overlay_cache = None;
                        self.refresh_people(cx);
                    }
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                    }
                }
            }
        }
    }

    pub(super) fn choose_profile_image(&mut self, cx: &mut Context<Self>) {
        if self.people.profile_image_loading {
            return;
        }
        self.people.profile_image_loading = true;
        cx.notify();
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a profile image".into()),
        });
        cx.spawn(async move |this, cx| {
            let selected = match rx.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            if let Some(path) = selected {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let bytes = std::fs::read(&path)
                            .map_err(|error| format!("Could not read profile image: {error}"))?;
                        person_details::normalize_profile_image(&bytes)
                    })
                    .await;
                this.update(cx, |app, cx| {
                    app.people.profile_image_loading = false;
                    match result {
                        Ok(image) => app.people.profile_image = Some(image),
                        Err(error) => app.people.error = Some(error),
                    }
                    cx.notify();
                })
                .ok();
            } else {
                this.update(cx, |app, cx| {
                    app.people.profile_image_loading = false;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn remove_profile_image(&mut self, cx: &mut Context<Self>) {
        self.people.profile_image = None;
        cx.notify();
    }

    pub(super) fn merge_people_into(
        &mut self,
        from: PersonKey,
        into: PersonKey,
        cx: &mut Context<Self>,
    ) {
        if from == into {
            return;
        }
        match (from, into) {
            (PersonKey::Folder(from_id), PersonKey::Folder(into_id)) => {
                match FaceIndex::open_default()
                    .and_then(|mut index| index.merge_people(from_id, into_id))
                {
                    Ok(()) => {
                        self.people.rename_target = None;
                        self.people.inline_rename = None;
                        self.people.loaded_folder = None;
                        self.people.overlay_cache = None;
                        self.refresh_people(cx);
                    }
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                    }
                }
            }
            (PersonKey::Vault(from_id), PersonKey::Vault(into_id)) => {
                match self.edit_vault_faces(|index| Ok(index.merge_people(from_id, into_id))) {
                    Ok(()) => {
                        if let Err(error) = self.persist_vault_details_merge(from_id, into_id) {
                            self.people.error = Some(error);
                            cx.notify();
                            return;
                        }
                        if self
                            .people
                            .filter
                            .as_ref()
                            .is_some_and(|f| !f.vault_items.is_empty())
                        {
                            self.clear_people_filter(cx);
                        }
                        self.people.rename_target = None;
                        self.people.inline_rename = None;
                        self.people.vault_overlay_cache = None;
                        self.refresh_people(cx);
                    }
                    Err(e) => {
                        self.people.error = Some(e);
                        cx.notify();
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn render_people_rename_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let target = self.people.rename_target?;
        let current = self.people.summaries.iter().find(|s| s.key == target);
        let current_name = current
            .and_then(|s| s.name.clone())
            .unwrap_or_else(|| "Unnamed person".into());
        let others: Vec<(PersonKey, String)> = self
            .people
            .summaries
            .iter()
            .filter(|s| s.key != target)
            .enumerate()
            .map(|(idx, s)| {
                (
                    s.key,
                    s.name
                        .clone()
                        .unwrap_or_else(|| format!("Unnamed person {}", idx + 1)),
                )
            })
            .collect();
        let error = self.people.error.clone();
        let profile_image = self
            .people
            .profile_image
            .as_ref()
            .and_then(|bytes| decode_image(bytes));
        Some(
            div()
                .id("people-rename-modal")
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
                            div()
                                .id("people-details-form")
                                .w(px(420.))
                                .max_h_full()
                                .overflow_y_scroll()
                                .p_6()
                                .rounded(px(8.))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(
                                    Label::new(format!("Person details · {current_name}"))
                                        .text_lg()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(cx.theme().foreground),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().secondary_foreground)
                                        .child(if self.current_vault.is_some() {
                                            "Names and merges are stored encrypted inside this vault."
                                        } else {
                                            "Names and merges stay on this computer in the local face index."
                                        }),
                                )
                                .child(Input::new(&self.people.rename_input))
                                .child(
                                    Label::new("Date of birth (YYYY-MM-DD)")
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(Input::new(&self.people.birth_date_input))
                                .child(
                                    Label::new("Date died (optional, YYYY-MM-DD)")
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground),
                                )
                                .child(Input::new(&self.people.death_date_input))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .gap_3()
                                        .children(profile_image.map(|image| {
                                            img(image)
                                                .w(px(64.))
                                                .h(px(64.))
                                                .rounded_full()
                                                .object_fit(gpui_kit::ObjectFit::Cover)
                                                .into_any_element()
                                        }))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_1()
                                                .child(
                                                    Label::new("Profile image")
                                                        .text_sm()
                                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                        .text_color(cx.theme().foreground),
                                                )
                                                .child(
                                                    h_flex()
                                                        .gap_2()
                                                        .child(
                                                            Button::new("profile-image-choose")
                                                                .outline()
                                                                .small()
                                                                .label(if self.people.profile_image_loading {
                                                                    "Loading…"
                                                                } else {
                                                                    "Choose image…"
                                                                })
                                                                .disabled(self.people.profile_image_loading)
                                                                .on_click(cx.listener(|app, _, _, cx| {
                                                                    app.choose_profile_image(cx);
                                                                })),
                                                        )
                                                        .children(self.people.profile_image.is_some().then(|| {
                                                            Button::new("profile-image-remove")
                                                                .ghost()
                                                                .small()
                                                                .label("Remove")
                                                                .on_click(cx.listener(|app, _, _, cx| {
                                                                    app.remove_profile_image(cx);
                                                                }))
                                                        })),
                                                ),
                                        ),
                                )
                                .children(error.map(|e| {
                                    div()
                                        .text_xs()
                                        .text_color(gpui_kit::rgb(0xdc2626))
                                        .child(e)
                                }))
                                .child(
                                    h_flex()
                                        .justify_end()
                                        .gap_2()
                                        .child(
                                            Button::new("people-rename-cancel")
                                                .outline()
                                                .small()
                                                .label("Cancel")
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.close_people_rename(cx);
                                                    app.focus_handle.focus(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("people-rename-save")
                                                .primary()
                                                .small()
                                                .label("Save details")
                                                .disabled(self.people.profile_image_loading)
                                                .on_click(cx.listener(|app, _, _, cx| {
                                                    app.save_people_rename(cx);
                                                })),
                                        ),
                                )
                                .children((!others.is_empty()).then(|| {
                                    v_flex()
                                        .border_t_1()
                                        .border_color(cx.theme().border)
                                        .pt_3()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().muted_foreground)
                                                .child("Merge this person into another"),
                                        )
                                        .child(
                                            div()
                                                .id("people-merge-list")
                                                .w_full()
                                                .max_h(px(220.))
                                                .overflow_y_scroll()
                                                .on_scroll(|_: &gpui_kit::ScrollEvent, _, cx| {
                                                    cx.stop_propagation()
                                                })
                                                .rounded(px(6.))
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .child(
                                                    v_flex().w_full().p_1().gap_1().children(
                                                        others.into_iter().enumerate().map(
                                                            |(idx, (other_key, other_name))| {
                                                                div()
                                                                    .id(("people-merge", idx))
                                                                    .w_full()
                                                                    .px_2()
                                                                    .py_1()
                                                                    .rounded(px(4.))
                                                                    .cursor_pointer()
                                                                    .text_sm()
                                                                    .text_color(cx.theme().foreground)
                                                                    .hover(|style| {
                                                                        style.bg(cx.theme().secondary)
                                                                    })
                                                                    .child(other_name)
                                                                    .on_click(cx.listener(
                                                                        move |app, _, _, cx| {
                                                                            app.merge_people_into(
                                                                                target, other_key, cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .into_any_element()
                                                            },
                                                        ),
                                                    ),
                                                ),
                                        )
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_people_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        self.ensure_people_loaded(cx);
        let in_vault = self.current_vault.is_some();
        let source_name = if in_vault {
            self.current_vault
                .and_then(|vi| self.vaults.get(vi))
                .map(|slot| slot.name.clone())
                .unwrap_or_else(|| "Vault".into())
        } else {
            self.current_folder_key()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "No folder selected".into())
        };
        let scanning = self.people.scanning;
        let scan_done = self.people.scan_done;
        let scan_total = self.people.scan_total;
        let scan_faces = self.people.scan_faces;
        let scan_new_faces = self.people.scan_new_faces;
        let scan_known_faces = self.people.scan_known_faces;
        let scan_error = self.people.scan_error.clone();
        let mut error = self.people.error.clone();
        let summaries = self.people.summaries.clone();
        // A failed edit leaves valid cards and an inline editor to retry.
        // Don't replace them with the scan setup screen.
        let edit_error = if in_vault && !summaries.is_empty() {
            error.take()
        } else {
            None
        };
        let scan_notes = self.people.scan_notes.clone();
        let person_count = summaries.len();
        let dark = cx.theme().mode.is_dark();

        let top_bar = h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(format!("People · {source_name}")),
            )
            .child(
                Button::new("people-scan")
                    .primary()
                    .small()
                    .icon(Icon::new(IconName::User))
                    .label(if scanning {
                        "Scanning…"
                    } else {
                        "Scan faces"
                    })
                    .disabled(scanning)
                    .on_click(cx.listener(|app, _, _, cx| app.start_people_scan(cx))),
            );

        let status = if let Some(message) = edit_error {
            Some(
                div()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(message)
                    .into_any_element(),
            )
        } else if scanning {
            let pct = (scan_done * 100)
                .checked_div(scan_total)
                .unwrap_or(0)
                .min(100);
            let where_text = if in_vault {
                "Scanning faces inside the unlocked vault on this computer"
            } else {
                "Scanning faces on this computer"
            };
            Some(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().secondary_foreground)
                    .child(format!(
                        "{where_text} · {scan_done}/{scan_total} photos · {scan_faces} faces · {scan_new_faces} new · {scan_known_faces} known · {pct}%"
                    ))
                    .into_any_element(),
            )
        } else {
            scan_notes.as_ref().map(|note| {
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        Label::new(note.clone())
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .into_any_element()
            })
        };

        let body: gpui_kit::AnyElement = if let Some(err) = scan_error.or(error) {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(
                    Icon::new(IconName::CircleAlert)
                        .with_size(px(36.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child("Face scanning is not ready"),
                )
                .child(
                    div()
                        .max_w(px(520.))
                        .text_sm()
                        .text_color(cx.theme().secondary_foreground)
                        .child(err),
                )
                .child(
                    Button::new("people-scan-retry")
                        .outline()
                        .label("Try again")
                        .on_click(cx.listener(|app, _, _, cx| app.start_people_scan(cx))),
                )
                .into_any_element()
        } else if summaries.is_empty() {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(
                    Icon::new(IconName::User)
                        .with_size(px(40.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Label::new(if scanning {
                        "Looking for faces…".to_string()
                    } else {
                        "No People Yet".to_string()
                    })
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground),
                )
                .child(
                    Label::new(if scanning {
                        "Detecting faces and grouping them into people on this computer."
                            .to_string()
                    } else {
                        "Add your first person to get started".to_string()
                    })
                    .max_w(px(560.))
                    .text_sm()
                    .text_center()
                    .text_color(cx.theme().secondary_foreground),
                )
                .children((!scanning).then(|| {
                    Button::new("people-add-empty")
                        .primary()
                        .label("Add Person...")
                        .tooltip("Detect faces and add people from this source")
                        .on_click(cx.listener(|app, _, window, cx| app.add_person(window, cx)))
                }))
                .into_any_element()
        } else {
            let weak_menu = cx.entity().downgrade();
            let cards = summaries.into_iter().enumerate().map(|(idx, summary)| {
                let key = summary.key;
                let label = summary
                    .name
                    .clone()
                    .unwrap_or_else(|| "Unnamed person".into());
                let subtitle = format!(
                    "{} photo{} · {} face{}",
                    summary.photo_count,
                    if summary.photo_count == 1 { "" } else { "s" },
                    summary.face_count,
                    if summary.face_count == 1 { "" } else { "s" }
                );
                let lifespan =
                    person_details::lifespan_label(&summary.details, person_details::today());
                let cover = self.people.covers.get(&key).cloned();
                let has_cover = cover.is_some();
                let filter_label = label.clone();
                let editing = self.people.inline_rename == Some(key);
                let unnamed = summary.name.is_none();
                let face_count = summary.face_count;
                let card = v_flex()
                    .id(("person-card", idx))
                    .w(px(184.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .overflow_hidden()
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(184.))
                            .bg(if dark {
                                gpui_kit::rgb(0x27272a)
                            } else {
                                gpui_kit::rgb(0xe4e4e7)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(cover.map(|image| {
                                img(image)
                                    .size_full()
                                    .object_fit(gpui_kit::ObjectFit::Cover)
                            }))
                            .children((!has_cover).then(|| {
                                Icon::new(IconName::User)
                                    .with_size(px(48.))
                                    .text_color(cx.theme().muted_foreground)
                            }))
                            .child(
                                div().absolute().top(px(6.)).right(px(6.)).child(
                                    Button::new(("person-edit", idx))
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Ellipsis))
                                        .tooltip("Rename or merge")
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            cx.stop_propagation();
                                            app.begin_people_rename(key, window, cx);
                                        })),
                                ),
                            ),
                    )
                    .child(if editing {
                        v_flex()
                            .id(("person-inline-form", idx))
                            .p_2()
                            .gap_1()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(Input::new(&self.people.rename_input))
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_1()
                                    .child(
                                        Button::new(("person-inline-cancel", idx))
                                            .ghost()
                                            .xsmall()
                                            .label("Cancel")
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                cx.stop_propagation();
                                                app.close_people_rename(cx);
                                                app.focus_handle.focus(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new(("person-inline-save", idx))
                                            .primary()
                                            .xsmall()
                                            .label("Save")
                                            .on_click(cx.listener(|app, _, _, cx| {
                                                cx.stop_propagation();
                                                app.save_people_rename(cx);
                                            })),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        v_flex()
                            .p_2()
                            .gap_1()
                            .child(
                                h_flex()
                                    .id(("person-name", idx))
                                    .w_full()
                                    .items_center()
                                    .gap_1()
                                    .rounded(px(4.))
                                    .px(px(4.))
                                    .py(px(2.))
                                    .cursor_pointer()
                                    .hover(|style| style.bg(cx.theme().secondary))
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        cx.stop_propagation();
                                        app.begin_people_inline_rename(key, window, cx);
                                    }))
                                    .child(
                                        Label::new(crate::middle_ellipsis(&label, 24))
                                            .flex_1()
                                            .min_w_0()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .whitespace_normal()
                                            .text_color(if unnamed {
                                                cx.theme().muted_foreground
                                            } else {
                                                cx.theme().foreground
                                            }),
                                    )
                                    .child(svg_icon(ICON_PENCIL, 13., cx.theme().muted_foreground)),
                            )
                            .child(
                                v_flex()
                                    .px(px(4.))
                                    .gap_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(subtitle.clone()),
                                    )
                                    .children(lifespan.map(|text| {
                                        Label::new(text)
                                            .text_xs()
                                            .text_color(cx.theme().secondary_foreground)
                                            .into_any_element()
                                    }))
                                    .children(unnamed.then(|| {
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().blue)
                                            .child("New identity · click the name to edit")
                                            .into_any_element()
                                    })),
                            )
                            .into_any_element()
                    })
                    .drag_over::<DraggedPerson>(move |style, dragged, _, cx| {
                        if dragged.key != key {
                            style.border_color(cx.theme().blue).bg(cx.theme().secondary)
                        } else {
                            style
                        }
                    })
                    .on_drop(cx.listener(move |app, dragged: &DraggedPerson, _, cx| {
                        app.merge_people_into(dragged.key, key, cx);
                    }));
                let card = if editing {
                    card
                } else {
                    card.on_drag(
                        DraggedPerson {
                            key,
                            label: label.clone(),
                        },
                        |dragged: &DraggedPerson, _, _, cx| {
                            cx.new(|_| PersonDragPreview {
                                label: dragged.label.clone(),
                            })
                        },
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.open_person_filter(key, filter_label.clone(), cx)
                    }))
                };
                let weak_remove = weak_menu.clone();
                let card = card.context_menu(move |menu, _, _| {
                    let weak = weak_remove.clone();
                    let mut menu = menu.item(
                        PopupMenuItem::new("Remove this face capture")
                            .danger()
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| app.remove_person_faces(key, false, cx))
                                    .ok();
                            }),
                    );
                    if face_count > 1 {
                        let weak = weak_remove.clone();
                        menu = menu.separator().item(
                            PopupMenuItem::new(format!(
                                "Remove all {face_count} faces in this person"
                            ))
                            .danger()
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| app.remove_person_faces(key, true, cx))
                                    .ok();
                            }),
                        );
                    }
                    menu
                });
                card.into_any_element()
            });
            v_flex()
                .id("people-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_4()
                .child(h_flex().gap_4().flex_wrap().children(cards))
                .into_any_element()
        };

        let main = v_flex().size_full().bg(cx.theme().background);
        #[cfg(target_os = "macos")]
        let main = main.child(self.app_title_bar(window, cx));
        let merge_hint = (person_count > 1 && !scanning).then(|| {
            div()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Drag a person card onto another card to merge them; right-click a card to remove a false capture.")
                .into_any_element()
        });
        let main = main
            .child(top_bar)
            .children(merge_hint)
            .children(status)
            .child(body);
        self.render_shell(main, window, cx)
    }
}

impl PhotosApp {
    fn schedule_property_crop(
        &mut self,
        key: PropertyFaceKey,
        path: PathBuf,
        bbox: [f32; 4],
        cx: &mut Context<Self>,
    ) {
        if self.property_face_crops.contains_key(&key)
            || !self.property_face_pending.insert(key.clone())
        {
            return;
        }
        let generation = self.property_face_generation;
        cx.spawn(async move |this, cx| {
            let crop = cx
                .background_executor()
                .spawn(async move { face_crop_rgba(&path, bbox, 96) })
                .await;
            this.update(cx, |app, cx| {
                app.property_face_pending.remove(&key);
                if generation != app.property_face_generation {
                    cx.notify();
                    return;
                }
                if let Some(crop) = crop {
                    let (width, height) = (crop.width(), crop.height());
                    if let Some(image) = render_image_from_rgba(width, height, crop.into_raw()) {
                        app.property_face_crops.insert(key, image);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn property_faces(
        &mut self,
        meta_file: Option<&media::scan::MediaFile>,
        vault_sel: Option<&(String, VaultItem, Vec<String>)>,
        cx: &mut Context<Self>,
    ) -> Vec<PropertyFace> {
        if let Some((_, item, _)) = vault_sel {
            if !self.load_current_vault_faces() {
                return Vec::new();
            }
            let records = self
                .current_vault
                .and_then(|vi| self.vaults.get(vi))
                .and_then(|slot| slot.session.as_ref())
                .map(|session| session.vault_faces.records_for_item(&item.id).to_vec())
                .unwrap_or_default();
            return records
                .into_iter()
                .enumerate()
                .map(|(index, record)| {
                    let key = PropertyFaceKey::Vault(item.id, index);
                    let image = if let Some(image) = self.property_face_crops.get(&key) {
                        Some(image.clone())
                    } else if record.crop_jpeg.is_empty() {
                        None
                    } else {
                        decode_image(&record.crop_jpeg)
                    };
                    if let Some(image) = &image {
                        self.property_face_crops.insert(key.clone(), image.clone());
                    }
                    PropertyFace {
                        image,
                        key,
                        person: Some(PersonKey::Vault(record.person_id)),
                        name: record.label,
                        score: record.score,
                        folder: None,
                    }
                })
                .collect();
        }
        let Some(file) = meta_file else {
            return Vec::new();
        };
        let key = path_key(&file.path);
        let faces =
            match FaceIndex::open_default().and_then(|index| index.named_faces_for_path(&key)) {
                Ok(faces) => faces,
                Err(error) => {
                    self.people.error = Some(error);
                    return Vec::new();
                }
            };
        let mut output = Vec::new();
        for face in faces {
            let Some(id) = face.id else {
                continue;
            };
            let key = PropertyFaceKey::Folder(id);
            self.schedule_property_crop(key.clone(), file.path.clone(), face.bbox, cx);
            output.push(PropertyFace {
                image: self.property_face_crops.get(&key).cloned(),
                key,
                person: face.person_id.map(|id| PersonKey::Folder(id as i64)),
                name: face.name,
                score: face.score,
                folder: Some((file.path.clone(), id)),
            });
        }
        output
    }

    fn render_property_face(
        &self,
        face: &PropertyFace,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let thumbnail = div()
            .w(px(48.))
            .h(px(48.))
            .flex_shrink_0()
            .rounded(px(8.))
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .children(face.image.clone().map(|image| {
                img(image)
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Cover)
                    .into_any_element()
            }))
            .children(face.image.is_none().then(|| {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(IconName::User)
                            .with_size(px(24.))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .into_any_element()
            }));
        let display_name = face.name.clone().unwrap_or_else(|| {
            if face.person.is_some() {
                "Unnamed person".into()
            } else {
                "Unknown person".into()
            }
        });
        let details = v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .truncate()
                    .child(display_name),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Detection score {:.2}", face.score)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if face.person.is_some() {
                        "Assigned person"
                    } else {
                        "Not assigned"
                    }),
            );
        let action = if let Some(person) = face.person {
            property_button(
                "Edit person",
                format!("property-edit-{:?}", face.key),
                false,
                "Name or merge this person",
                false,
                move |app, window, cx| app.begin_people_rename(person, window, cx),
                cx,
            )
        } else if let Some((path, id)) = face.folder.clone() {
            property_button(
                "Add to Person",
                format!("property-add-{:?}", face.key),
                true,
                "Create a person for this face, then name it",
                false,
                move |app, window, cx| {
                    app.add_property_face_to_person(path.clone(), id, window, cx)
                },
                cx,
            )
        } else {
            div().into_any_element()
        };
        h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .py(px(4.))
            .child(thumbnail)
            .child(details)
            .child(action)
            .into_any_element()
    }

    pub(super) fn render_property_people(
        &mut self,
        meta_file: Option<&media::scan::MediaFile>,
        vault_sel: Option<&(String, VaultItem, Vec<String>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let has_selection = meta_file.is_some() || vault_sel.is_some();
        if !has_selection {
            return vec![self.render_meta_section(
                inspector::MetaSection {
                    title: "People".into(),
                    index: 9_000,
                    first: true,
                    rows: vec![
                        property_heading("No image selected", cx),
                        property_secondary("Select an image to see detected faces and people.", cx),
                        property_link(
                            "Open People",
                            "property-open-people-empty",
                            "Open the full People workspace",
                            |app, window, cx| app.select_people(window, cx),
                            cx,
                        ),
                    ],
                },
                window,
                cx,
            )];
        }

        let faces = self.property_faces(meta_file, vault_sel, cx);
        let mut people_rows = Vec::new();
        let mut face_rows = Vec::new();
        if faces.is_empty() {
            let scanning = self.people.scanning;
            people_rows.push(property_heading(
                if scanning {
                    "Scanning for faces…"
                } else {
                    "No faces found"
                },
                cx,
            ));
            people_rows.push(property_secondary(
                if scanning {
                    "Detection runs locally on this computer. Results will appear here."
                } else {
                    "No faces are indexed for this image. Start a local scan or manage existing people."
                },
                cx,
            ));
            people_rows.push(property_button(
                if scanning {
                    "Scanning…"
                } else {
                    "Scan faces"
                },
                "property-scan-faces",
                true,
                "Detect faces in the current folder or unlocked vault",
                scanning,
                |app, _, cx| app.start_people_scan(cx),
                cx,
            ));
            people_rows.push(property_link(
                "Open People",
                "property-open-people",
                "Open the full People workspace",
                |app, window, cx| app.select_people(window, cx),
                cx,
            ));
            face_rows.push(property_secondary(
                if scanning {
                    "Progress and detected faces will appear here."
                } else {
                    "Detected faces and assignments will appear here after a scan."
                },
                cx,
            ));
        } else {
            let named = faces.iter().filter(|face| face.name.is_some()).count();
            let unknown = faces.len() - named;
            people_rows.push(property_text(
                format!(
                    "{} face{} · {} named · {} unknown",
                    faces.len(),
                    if faces.len() == 1 { "" } else { "s" },
                    named,
                    unknown
                ),
                cx,
            ));
            people_rows.push(property_button(
                "Open People",
                "property-open-people",
                false,
                "Open the full People workspace",
                false,
                |app, window, cx| app.select_people(window, cx),
                cx,
            ));
            if let Some(face) = faces.iter().find(|face| face.person.is_some()) {
                let person = face.person.expect("checked person");
                let label = face.name.clone().unwrap_or_else(|| "Unknown person".into());
                people_rows.push(property_button(
                    format!("{label} →"),
                    "property-person-filter",
                    false,
                    "Show photos of this person",
                    false,
                    move |app, _, cx| app.open_person_filter(person, label.clone(), cx),
                    cx,
                ));
            }
            face_rows.extend(faces.iter().map(|face| self.render_property_face(face, cx)));
        }

        let missing_file = meta_file.cloned();
        let missing_item = vault_sel.map(|(_, item, _)| item.clone());
        people_rows.push(property_button(
            "Add missing person…",
            "property-add-missing-person",
            false,
            "Draw a new face box, then detect and name the person",
            self.people.scanning,
            move |app, window, cx| {
                app.add_missing_person(missing_file.clone(), missing_item.clone(), window, cx);
            },
            cx,
        ));

        vec![
            self.render_meta_section(
                inspector::MetaSection {
                    title: "People".into(),
                    index: 9_000,
                    first: true,
                    rows: people_rows,
                },
                window,
                cx,
            ),
            self.render_meta_section(
                inspector::MetaSection {
                    title: "Faces".into(),
                    index: 9_001,
                    first: false,
                    rows: face_rows,
                },
                window,
                cx,
            ),
        ]
    }

    pub(super) fn add_missing_person(
        &mut self,
        file: Option<media::scan::MediaFile>,
        item: Option<VaultItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(item) = item {
            let Some(vault_index) = self.current_vault else {
                return;
            };
            let Some(item_index) = self.selected_vault_item else {
                return;
            };
            self.show_vault_image(vault_index, item_index, window, cx);
            self.begin_missing_face_edit(
                gallery::FaceEditSource::Vault {
                    item: item.id,
                    index: usize::MAX,
                },
                cx,
            );
        } else if let Some(file) = file {
            let Some(index) = self.meta_index() else {
                return;
            };
            self.open_viewer(index, window, cx);
            self.begin_missing_face_edit(
                gallery::FaceEditSource::Folder {
                    path: file.path,
                    face_id: -1,
                },
                cx,
            );
        }
    }

    fn add_property_face_to_person(
        &mut self,
        path: PathBuf,
        face_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = path_key(&path);
        if let Err(error) = FaceIndex::open_default()
            .and_then(|mut index| index.move_face_to_person(&key, face_id, None))
        {
            self.people.error = Some(error);
            cx.notify();
            return;
        }
        self.people.loaded_folder = None;
        self.refresh_people(cx);
        let person_id = FaceIndex::open_default()
            .ok()
            .and_then(|index| index.faces_for_path(&key).ok())
            .and_then(|faces| {
                faces
                    .into_iter()
                    .find(|face| face.id == face_id)
                    .and_then(|face| face.person_id)
            });
        if let Some(person_id) = person_id {
            self.begin_people_rename(PersonKey::Folder(person_id), window, cx);
        } else {
            self.people.error = Some("Could not create a person for this face.".into());
            cx.notify();
        }
    }
}
