//! Native People workspace: local face clusters for plaintext folders.
use super::*;
use crate::faces::index::{FaceIndex, NamedFace, PersonSummary, default_index_path, path_key};
use crate::faces::{face_crop_rgba, models_dir, scan};
use gpui_kit::component::{
    Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{IntoElement, ParentElement, Styled, div, img, px};

const PEOPLE_SCAN_CHUNK: usize = 6;

#[derive(Clone)]
pub(crate) struct PersonFilter {
    pub(crate) person_id: i64,
    pub(crate) label: String,
    /// Canonical path keys of photos containing this person.
    pub(crate) paths: HashSet<String>,
}

pub(crate) struct PeopleState {
    pub(crate) summaries: Vec<PersonSummary>,
    pub(crate) loaded_folder: Option<PathBuf>,
    pub(crate) scanning: bool,
    pub(crate) scan_generation: u64,
    pub(crate) scan_done: usize,
    pub(crate) scan_total: usize,
    pub(crate) scan_faces: usize,
    pub(crate) scan_error: Option<String>,
    pub(crate) scan_notes: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) covers: HashMap<i64, Arc<gpui_kit::RenderImage>>,
    pub(crate) cover_pending: HashSet<i64>,
    pub(crate) rename_target: Option<i64>,
    pub(crate) rename_input: Entity<InputState>,
    pub(crate) filter: Option<PersonFilter>,
    /// Cached face boxes for the image currently open in the plaintext viewer.
    pub(crate) overlay_cache: Option<(PathBuf, Vec<NamedFace>)>,
}

impl PeopleState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<PhotosApp>) -> Self {
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("Person name"));
        Self {
            summaries: Vec::new(),
            loaded_folder: None,
            scanning: false,
            scan_generation: 0,
            scan_done: 0,
            scan_total: 0,
            scan_faces: 0,
            scan_error: None,
            scan_notes: None,
            error: None,
            covers: HashMap::new(),
            cover_pending: HashSet::new(),
            rename_target: None,
            rename_input,
            filter: None,
            overlay_cache: None,
        }
    }
}

impl PhotosApp {
    pub(super) fn select_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_section == ai_browser::Section::People {
            return;
        }
        self.stop_video();
        self.active_section = ai_browser::Section::People;
        self.hovered_name = None;
        self.people.loaded_folder = None;
        self.people.error = None;
        self.people.scan_error = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn current_folder_key(&self) -> Option<PathBuf> {
        self.current_folder
            .and_then(|i| self.folders.get(i))
            .filter(|_| self.current_vault.is_none())
            .cloned()
    }

    fn current_folder_path_keys(&self) -> HashSet<String> {
        self.all_files.iter().map(|f| path_key(&f.path)).collect()
    }

    pub(super) fn clear_people_filter(&mut self, cx: &mut Context<Self>) {
        if self.people.filter.take().is_some() {
            self.apply_filter();
            self.scroll_handle
                .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            cx.notify();
        }
    }

    pub(super) fn open_person_filter(
        &mut self,
        person_id: i64,
        label: String,
        cx: &mut Context<Self>,
    ) {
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
            person_id,
            label: label.clone(),
            paths,
        });
        self.active_section = ai_browser::Section::Images;
        self.selected = None;
        self.meta_cache = None;
        self.apply_filter();
        self.scroll_handle
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    }

    /// Loads people summaries for the current folder and lazily generates
    /// cover crops in the background.
    pub(super) fn ensure_people_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.current_folder_key() else {
            self.people.summaries.clear();
            self.people.loaded_folder = None;
            return;
        };
        if self.people.loaded_folder.as_ref() == Some(&folder) {
            self.ensure_people_covers(cx);
            return;
        }
        self.people.loaded_folder = Some(folder);
        self.refresh_people(cx);
    }

    pub(super) fn refresh_people(&mut self, cx: &mut Context<Self>) {
        let keys = self.current_folder_path_keys();
        match FaceIndex::open_default() {
            Ok(index) => match index.summaries(Some(&keys)) {
                Ok(summaries) => {
                    self.people.summaries = summaries;
                    self.people.error = None;
                }
                Err(e) => {
                    self.people.summaries.clear();
                    self.people.error = Some(e);
                }
            },
            Err(e) => {
                self.people.summaries.clear();
                self.people.error = Some(e);
            }
        }
        self.people
            .covers
            .retain(|id, _| self.people.summaries.iter().any(|s| s.id == *id));
        self.ensure_people_covers(cx);
        cx.notify();
    }

    fn ensure_people_covers(&mut self, cx: &mut Context<Self>) {
        let jobs: Vec<(i64, PathBuf, [f32; 4])> = self
            .people
            .summaries
            .iter()
            .filter_map(|summary| {
                let (path, bbox) = summary.cover.clone()?;
                if self.people.covers.contains_key(&summary.id)
                    || self.people.cover_pending.contains(&summary.id)
                {
                    return None;
                }
                Some((summary.id, path, bbox))
            })
            .collect();
        for (id, path, bbox) in jobs {
            self.people.cover_pending.insert(id);
            cx.spawn(async move |this, cx| {
                let crop = cx
                    .background_executor()
                    .spawn(async move { face_crop_rgba(&path, bbox, 192) })
                    .await;
                this.update(cx, |app, cx| {
                    app.people.cover_pending.remove(&id);
                    if let Some(crop) = crop {
                        let (w, h) = (crop.width(), crop.height());
                        if let Some(image) = render_image_from_rgba(w, h, crop.into_raw()) {
                            app.people.covers.insert(id, image);
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Starts a background face scan of the current folder. Files already
    /// indexed with the current model revision and unchanged mtime/size are
    /// skipped. Progress is shown in the People workspace.
    pub(super) fn start_people_scan(&mut self, cx: &mut Context<Self>) {
        if self.people.scanning {
            return;
        }
        let Some(_folder) = self.current_folder_key() else {
            self.people.scan_error = Some("Open a folder before scanning for faces.".into());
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
            .filter(|f| {
                let ext = f.extension().unwrap_or_default().to_ascii_lowercase();
                matches!(
                    ext.as_str(),
                    "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff"
                )
            })
            .map(|f| f.path.clone())
            .collect();
        if paths.is_empty() {
            self.people.scan_error = Some("This folder has no supported images to scan.".into());
            cx.notify();
            return;
        }
        self.people.scan_generation = self.people.scan_generation.wrapping_add(1);
        let generation = self.people.scan_generation;
        self.people.scanning = true;
        self.people.scan_done = 0;
        self.people.scan_total = paths.len();
        self.people.scan_faces = 0;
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
                                app.people.scan_faces += report.faces;
                                if report.errors > 0 {
                                    app.people.scan_notes = Some(format!(
                                        "{} file(s) could not be decoded for face scanning.",
                                        report.errors
                                    ));
                                }
                            }
                            Err(e) => {
                                app.people.scanning = false;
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
                    app.people.loaded_folder = None;
                    app.people.overlay_cache = None;
                    app.refresh_people(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn begin_people_rename(
        &mut self,
        person_id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .people
            .summaries
            .iter()
            .find(|s| s.id == person_id)
            .and_then(|s| s.name.clone())
            .unwrap_or_default();
        self.people.rename_target = Some(person_id);
        self.people.rename_input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_people_rename(&mut self, cx: &mut Context<Self>) {
        if self.people.rename_target.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn save_people_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.people.rename_target else {
            return;
        };
        let name = self.people.rename_input.read(cx).value().to_string();
        match FaceIndex::open_default().and_then(|index| index.rename_person(id, Some(&name))) {
            Ok(()) => {
                self.people.rename_target = None;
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

    pub(super) fn merge_people_into(&mut self, from: i64, into: i64, cx: &mut Context<Self>) {
        if from == into {
            return;
        }
        match FaceIndex::open_default().and_then(|mut index| index.merge_people(from, into)) {
            Ok(()) => {
                if self
                    .people
                    .filter
                    .as_ref()
                    .is_some_and(|f| f.person_id == from || f.person_id == into)
                {
                    self.people.filter = None;
                }
                self.people.rename_target = None;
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

    pub(super) fn render_people_rename_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let target = self.people.rename_target?;
        let current = self.people.summaries.iter().find(|s| s.id == target);
        let current_name = current
            .and_then(|s| s.name.clone())
            .unwrap_or_else(|| "Unnamed person".into());
        let others: Vec<(i64, String)> = self
            .people
            .summaries
            .iter()
            .filter(|s| s.id != target)
            .map(|s| {
                (
                    s.id,
                    s.name
                        .clone()
                        .unwrap_or_else(|| format!("Unnamed person {}", s.id)),
                )
            })
            .collect();
        let error = self.people.error.clone();
        Some(
            div()
                .id("people-rename-modal")
                .absolute()
                .inset_0()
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
                                .w(px(420.))
                                .p_6()
                                .rounded(px(8.))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(cx.theme().foreground)
                                        .child(format!("Name or merge · {current_name}")),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().secondary_foreground)
                                        .child("Names and merges stay on this computer in the local face index."),
                                )
                                .child(Input::new(&self.people.rename_input))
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
                                                .label("Save name")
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
                                            h_flex().gap_2().flex_wrap().children(others.into_iter().map(
                                                |(other_id, other_name)| {
                                                    Button::new(("people-merge", other_id as usize))
                                                        .outline()
                                                        .xsmall()
                                                        .label(other_name)
                                                        .on_click(cx.listener(move |app, _, _, cx| {
                                                            app.merge_people_into(target, other_id, cx);
                                                        }))
                                                },
                                            )),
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
        let folder_name = self
            .current_folder_key()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "No folder selected".into());
        let scanning = self.people.scanning;
        let scan_done = self.people.scan_done;
        let scan_total = self.people.scan_total;
        let scan_faces = self.people.scan_faces;
        let scan_error = self.people.scan_error.clone();
        let scan_notes = self.people.scan_notes.clone();
        let error = self.people.error.clone();
        let summaries = self.people.summaries.clone();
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
                    .child(format!("People · {folder_name}")),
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

        let status = if scanning {
            let pct = if scan_total > 0 {
                (scan_done * 100 / scan_total).min(100)
            } else {
                0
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
                        "Scanning faces on this computer · {scan_done}/{scan_total} photos · {scan_faces} face(s) · {pct}%"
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
                    .child(note.clone())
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
                    div()
                        .text_lg()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(if scanning {
                            "Looking for faces…"
                        } else {
                            "No people indexed in this folder"
                        }),
                )
                .child(
                    div()
                        .max_w(px(520.))
                        .text_sm()
                        .text_color(cx.theme().secondary_foreground)
                        .child("Scan this folder to detect faces, group them into people and give them names. Everything runs locally on this computer; nothing is uploaded."),
                )
                .children((!scanning).then(|| {
                    Button::new("people-scan-empty")
                        .primary()
                        .label("Scan faces")
                        .on_click(cx.listener(|app, _, _, cx| app.start_people_scan(cx)))
                }))
                .into_any_element()
        } else {
            let cards = summaries.into_iter().map(|summary| {
                let id = summary.id;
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
                let cover = self.people.covers.get(&id).cloned();
                let has_cover = cover.is_some();
                let filter_label = label.clone();
                v_flex()
                    .id(("person-card", id as usize))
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
                                    Button::new(("person-edit", id as usize))
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Ellipsis))
                                        .tooltip("Rename or merge")
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            cx.stop_propagation();
                                            app.begin_people_rename(id, window, cx);
                                        })),
                                ),
                            ),
                    )
                    .child(
                        v_flex()
                            .p_2()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_ellipsis()
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(subtitle),
                            ),
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.open_person_filter(id, filter_label.clone(), cx)
                    }))
                    .into_any_element()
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

        let mut main = v_flex().size_full().bg(cx.theme().background);
        #[cfg(target_os = "macos")]
        {
            main = main.child(self.app_title_bar(cx));
        }
        let main = main.child(top_bar).children(status).child(body);
        self.render_shell(main, cx)
    }
}
