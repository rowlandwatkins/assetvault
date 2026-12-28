//! Focused view of the browser's current, ordered collection. Never construct
//! a slide (or request a full-resolution decode) for every item in the source.
use super::*;
use crate::people::PersonKey;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::{AnyElement, ImageSource, ObjectFit, assets::IconName as Glyph};

use gpui_kit::component::Selectable as _;
use gpui_kit::base::TestSupportExt as _;
use panels::{Panel, STRIP_PADDING};
const BAR: f32 = 44.;
const GAP: f32 = 8.;

// Animate visibility, never the user's drag coordinates.
fn reveal(id: &'static str, visible: bool, window: &mut Window, cx: &mut App) -> f32 {
    gpui_kit::base::transition(
        id,
        if visible { 1_f32 } else { 0. },
        gpui_kit::base::Transition::new(Duration::from_millis(180)),
        window,
        cx,
    )
}

fn grouped(n: usize) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{},{:03}", grouped(n / 1000), n % 1000)
    }
}

#[derive(Default)]
pub(super) struct Gallery {
    immersive: bool,
    dimensions: Option<(PathBuf, Option<(u32, u32)>)>,
    pub(super) native_zoom: Option<f32>,
    pub(super) actual_pixels: bool,
    idle: Option<gpui_kit::Task<()>>,
    controls: bool,
    scroll: f32,
    pub(super) reassign: Option<FaceReassignPrompt>,
}

impl Gallery {
    pub(super) fn start_item(&mut self) {
        self.dimensions = None;
        self.native_zoom = None;
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum FaceEditSource {
    Folder { path: PathBuf, face_id: i64 },
    Vault { item: vault::ItemId, index: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FaceDragKind {
    Move,
    Resize(ResizeHandle),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResizeHandle {
    Nw,
    Ne,
    Sw,
    Se,
}

#[derive(Clone)]
struct FaceDrag {
    kind: FaceDragKind,
    last: [f32; 2],
}

pub(super) struct FaceEdit {
    pub(super) source: FaceEditSource,
    bbox: [f32; 4],
    #[allow(dead_code, reason = "intentionally retained for face-edit reset state")]
    original: [f32; 4],
    name: Option<String>,
    image_size: (u32, u32),
    scale: (f32, f32),
    drag: Option<FaceDrag>,
    saving: Option<Arc<()>>,
    error: Option<String>,
}

impl FaceEdit {
    fn is_new(&self) -> bool {
        match &self.source {
            FaceEditSource::Folder { face_id, .. } => *face_id < 0,
            FaceEditSource::Vault { index, .. } => *index == usize::MAX,
        }
    }
}

#[derive(Clone)]
pub(super) struct FaceReassignPrompt {
    source: FaceEditSource,
    current_person: Option<PersonKey>,
    label: String,
    error: Option<String>,
    saving: bool,
}

#[derive(Clone, Copy)]
struct OverlayGeometry {
    nw: f32,
    nh: f32,
    dw: f32,
    dh: f32,
}

#[derive(Clone)]
enum OverlaySource {
    Folder { path: PathBuf },
    Vault { item: vault::ItemId },
}

impl OverlaySource {
    fn matches_edit(&self, edit: &FaceEdit) -> bool {
        match (self, &edit.source) {
            (OverlaySource::Folder { path }, FaceEditSource::Folder { path: p, .. }) => path == p,
            (OverlaySource::Vault { item }, FaceEditSource::Vault { item: i, .. }) => item == i,
            _ => false,
        }
    }

    fn face_source(&self, face: &crate::faces::index::NamedFace) -> Option<FaceEditSource> {
        match self {
            OverlaySource::Folder { path } => face.id.map(|face_id| FaceEditSource::Folder {
                path: path.clone(),
                face_id,
            }),
            OverlaySource::Vault { item } => Some(FaceEditSource::Vault {
                item: *item,
                index: face.index,
            }),
        }
    }
}

fn visible_range(index: usize, total: usize, width: f32, thumbnail: f32) -> std::ops::Range<usize> {
    let count = (((width - GAP) / (thumbnail + GAP)) as usize)
        .max(1)
        .min(total);
    let start = index.saturating_sub(count / 2).min(total - count);
    start..start + count
}

fn step(index: usize, total: usize, by: isize) -> Option<usize> {
    (total > 0).then(|| (index as isize + by).rem_euclid(total as isize) as usize)
}

fn tool(id: &'static str, icon: Glyph, hint: &'static str) -> Button {
    // GPUI sizes a button icon to 75% of an explicit button size.
    Button::new(id)
        .with_size(px(24.))
        .ghost()
        .icon(Icon::new(icon))
        .tooltip(hint)
        .accessibility_label(hint)
}

impl PhotosApp {
    pub(super) fn gallery_inspector_progress(&self, window: &mut Window, cx: &mut App) -> f32 {
        reveal(
            "gallery-inspector-reveal",
            !self.gallery.immersive && self.display.gallery_inspector,
            window,
            cx,
        )
    }

    pub(super) fn gallery_open(&self) -> bool {
        self.viewer.is_some() || self.vault_viewer.is_some()
    }

    pub(super) fn begin_vault_gallery(&mut self, vi: usize, index: usize, cx: &mut Context<Self>) {
        self.gallery.start_item();
        self.face_edit = None;
        self.gallery.reassign = None;
        self.vault_viewer = Some((vi, index));
        self.selected_vault_item = Some(index);
        self.model_view = None;
        self.hovered_name = None;
        self.vault_view_image = None;
        self.vault_view_error = None;
        self.reset_image_view();
        cx.notify();
    }

    fn gallery_position(&self) -> Option<(usize, usize, String)> {
        if let Some((vi, index)) = self.vault_viewer {
            let items = &self.vaults.get(vi)?.session.as_ref()?.items;
            return Some((index, items.len(), items.get(index)?.name.clone()));
        }
        let index = self.viewer?;
        Some((
            index,
            self.files.len(),
            self.files.get(index)?.display_name(),
        ))
    }

    fn gallery_select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.face_edit = None;
        self.gallery.reassign = None;
        if let Some((_, current)) = self.vault_viewer {
            if current == index {
                return;
            }
            self.selected_vault_item = Some(index);
        } else {
            if self.viewer == Some(index) {
                return;
            }
            self.selected = Some(index);
        }
        self.open_selected(window, cx);
    }

    fn gallery_step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((index, total, _)) = self.gallery_position()
            && let Some(next) = step(index, total, by)
        {
            self.gallery_select(next, window, cx);
        }
    }

    fn gallery_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.face_edit = None;
        self.gallery.reassign = None;
        self.close_viewer(cx);
        self.focus_handle.focus(window, cx);
    }

    fn toggle_strip(&mut self, cx: &mut Context<Self>) {
        self.gallery.immersive = false;
        self.display.gallery_strip = !self.display.gallery_strip;
        self.display.save();
        cx.notify();
    }

    pub(super) fn toggle_face_overlays(&mut self, cx: &mut Context<Self>) {
        self.display.face_overlays = !self.display.face_overlays;
        if !self.display.face_overlays {
            self.face_edit = None;
        }
        self.display.save();
        self.show_controls(cx);
        cx.notify();
    }

    pub(super) fn begin_face_edit(
        &mut self,
        source: FaceEditSource,
        face: crate::faces::index::NamedFace,
        cx: &mut Context<Self>,
    ) {
        self.face_edit = Some(FaceEdit {
            source,
            bbox: face.bbox,
            original: face.bbox,
            name: face.name,
            image_size: (0, 0),
            scale: (1.0, 1.0),
            drag: None,
            saving: None,
            error: None,
        });
        self.show_controls(cx);
        cx.notify();
    }

    pub(super) fn begin_missing_face_edit(
        &mut self,
        source: FaceEditSource,
        cx: &mut Context<Self>,
    ) {
        self.begin_face_edit(
            source,
            crate::faces::index::NamedFace {
                id: None,
                index: 0,
                person_id: None,
                bbox: [0.0; 4],
                score: 1.0,
                name: None,
            },
            cx,
        );
    }

    pub(super) fn cancel_face_edit(&mut self, cx: &mut Context<Self>) {
        if self.face_edit.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn request_person_rename_for_face(
        &mut self,
        key: PersonKey,
        cx: &mut Context<Self>,
    ) {
        self.gallery.reassign = None;
        self.people.loaded_folder = None;
        self.people.loaded_vault = None;
        self.refresh_people(cx);
        self.pending_people_rename = Some(key);
        cx.notify();
    }

    pub(super) fn begin_face_reassign(
        &mut self,
        source: FaceEditSource,
        current_person: Option<PersonKey>,
        label: String,
        cx: &mut Context<Self>,
    ) {
        self.people.loaded_folder = None;
        self.people.loaded_vault = None;
        self.refresh_people(cx);
        self.gallery.reassign = Some(FaceReassignPrompt {
            source,
            current_person,
            label,
            error: None,
            saving: false,
        });
        cx.notify();
    }

    pub(super) fn close_face_reassign(&mut self, cx: &mut Context<Self>) {
        if self.gallery.reassign.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn reassign_face_to(
        &mut self,
        source: FaceEditSource,
        target: Option<PersonKey>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .gallery
            .reassign
            .as_ref()
            .is_some_and(|prompt| prompt.saving)
        {
            return;
        }
        let result: Result<(), String> = match &source {
            FaceEditSource::Folder { path, face_id } => {
                let target_id = match target {
                    Some(PersonKey::Folder(id)) => Some(id),
                    Some(PersonKey::Vault(_)) => {
                        return;
                    }
                    None => None,
                };
                crate::faces::index::FaceIndex::open_default().and_then(|mut index| {
                    index.move_face_to_person(
                        &crate::faces::index::path_key(path),
                        *face_id,
                        target_id,
                    )
                })
            }
            FaceEditSource::Vault { item, index } => {
                let target_id = match target {
                    Some(PersonKey::Vault(id)) => Some(id),
                    Some(PersonKey::Folder(_)) => return,
                    None => None,
                };
                if let Some(prompt) = self.gallery.reassign.as_mut() {
                    prompt.saving = true;
                    prompt.error = None;
                }
                cx.notify();
                self.edit_vault_faces(|faces| faces.move_face_to_person(*item, *index, target_id))
            }
        };
        match result {
            Ok(()) => {
                self.gallery.reassign = None;
                self.face_edit = None;
                self.people.overlay_cache = None;
                self.people.vault_overlay_cache = None;
                self.people.loaded_folder = None;
                self.people.loaded_vault = None;
                self.refresh_people(cx);
                window.push_notification(Notification::success("Face reassigned"), cx);
                cx.notify();
            }
            Err(error) => {
                if let Some(prompt) = self.gallery.reassign.as_mut() {
                    prompt.saving = false;
                    prompt.error = Some(error);
                }
                cx.notify();
            }
        }
    }

    pub(super) fn render_face_reassign_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let prompt = self.gallery.reassign.as_ref()?;
        let choices: Vec<(PersonKey, String)> = self
            .people
            .summaries
            .iter()
            .filter(|summary| Some(summary.key) != prompt.current_person)
            .map(|summary| {
                (
                    summary.key,
                    summary
                        .name
                        .clone()
                        .unwrap_or_else(|| "Unnamed person".into()),
                )
            })
            .collect();
        let source = prompt.source.clone();
        let error = prompt.error.clone();
        let label = prompt.label.clone();
        let saving = prompt.saving;
        Some(
            div()
                .id("face-reassign-modal")
                .absolute()
                .inset_0()
                .occlude()
                .bg(gpui_kit::rgba(0x000000cc))
                .on_click(cx.listener(|app, _, _, cx| app.close_face_reassign(cx)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .id("face-reassign-card")
                                .w(px(420.))
                                .max_h(px(520.))
                                .p_5()
                                .rounded(px(8.))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .flex()
                                .flex_col()
                                .gap_3()
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child(format!("Move face from “{label}”")),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Choose the correct person for this face only. The other faces in the current person are unchanged; the face's box, embedding and cover are updated."),
                                )
                                .children(error.map(|error| {
                                    div()
                                        .text_xs()
                                        .text_color(gpui_kit::rgb(0xb45309))
                                        .child(error)
                                }))
                                .child(
                                    div()
                                        .id("face-reassign-list")
                                        .w_full()
                                        .max_h(px(280.))
                                        .overflow_y_scroll()
                                        .on_scroll(|_: &gpui_kit::ScrollEvent, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .child(
                                            v_flex().w_full().p_1().gap_1().children(
                                                choices.into_iter().enumerate().map(
                                                    |(idx, (key, name))| {
                                                        let source = source.clone();
                                                        let row = div()
                                                            .id(("face-reassign-choice", idx))
                                                            .w_full()
                                                            .px_2()
                                                            .py_1()
                                                            .rounded(px(4.))
                                                            .text_sm()
                                                            .text_color(cx.theme().foreground);
                                                        let row = if saving {
                                                            row.opacity(0.5)
                                                        } else {
                                                            row.cursor_pointer()
                                                                .hover(|style| {
                                                                    style.bg(cx.theme().secondary)
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |app,
                                                                          _,
                                                                          window,
                                                                          cx| {
                                                                        cx.stop_propagation();
                                                                        app.reassign_face_to(
                                                                            source.clone(),
                                                                            Some(key),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                        };
                                                        row.child(name).into_any_element()
                                                    },
                                                ),
                                            ),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            Button::new("face-reassign-new")
                                                .outline()
                                                .small()
                                                .label("Move to new unnamed person")
                                                .disabled(saving)
                                                .on_click(cx.listener(
                                                    move |app, _, window, cx| {
                                                        cx.stop_propagation();
                                                        app.reassign_face_to(
                                                            source.clone(),
                                                            None,
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                        )
                                        .child(
                                            Button::new("face-reassign-cancel")
                                                .ghost()
                                                .small()
                                                .label("Cancel")
                                                .on_click(cx.listener(|app, _, _, cx| {
                                                    cx.stop_propagation();
                                                    app.close_face_reassign(cx);
                                                })),
                                        ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn start_face_drag(&mut self, kind: FaceDragKind, position: [f32; 2]) {
        if let Some(edit) = &mut self.face_edit
            && edit.saving.is_none()
        {
            edit.drag = Some(FaceDrag {
                kind,
                last: position,
            });
        }
    }

    fn face_edit_drag(&mut self, position: [f32; 2]) -> bool {
        let Some(edit) = &mut self.face_edit else {
            return false;
        };
        let Some(drag) = &mut edit.drag else {
            return false;
        };
        let dx = position[0] - drag.last[0];
        let dy = position[1] - drag.last[1];
        drag.last = position;
        if dx == 0.0 && dy == 0.0 {
            return true;
        }
        let (sx, sy) = edit.scale;
        if sx <= 0.0 || sy <= 0.0 {
            return true;
        }
        let dx_img = dx / sx;
        let dy_img = dy / sy;
        let (img_w, img_h) = (edit.image_size.0 as f32, edit.image_size.1 as f32);
        let min_size = 12.0f32;
        let [x, y, w, h] = edit.bbox;
        let new_bbox = match drag.kind {
            FaceDragKind::Move => {
                let nx = (x + dx_img).clamp(0.0, (img_w - w).max(0.0));
                let ny = (y + dy_img).clamp(0.0, (img_h - h).max(0.0));
                [nx, ny, w, h]
            }
            FaceDragKind::Resize(handle) => {
                let (mut x0, mut y0, mut x1, mut y1) = (x, y, x + w, y + h);
                match handle {
                    ResizeHandle::Nw => {
                        x0 = (x0 + dx_img).clamp(0.0, (x1 - min_size).max(0.0));
                        y0 = (y0 + dy_img).clamp(0.0, (y1 - min_size).max(0.0));
                    }
                    ResizeHandle::Ne => {
                        x1 = (x1 + dx_img).clamp((x0 + min_size).min(img_w), img_w);
                        y0 = (y0 + dy_img).clamp(0.0, (y1 - min_size).max(0.0));
                    }
                    ResizeHandle::Sw => {
                        x0 = (x0 + dx_img).clamp(0.0, (x1 - min_size).max(0.0));
                        y1 = (y1 + dy_img).clamp((y0 + min_size).min(img_h), img_h);
                    }
                    ResizeHandle::Se => {
                        x1 = (x1 + dx_img).clamp((x0 + min_size).min(img_w), img_w);
                        y1 = (y1 + dy_img).clamp((y0 + min_size).min(img_h), img_h);
                    }
                }
                [x0, y0, (x1 - x0).max(min_size), (y1 - y0).max(min_size)]
            }
        };
        edit.bbox = new_bbox;
        true
    }

    fn end_face_drag(&mut self) -> bool {
        self.face_edit
            .as_mut()
            .and_then(|edit| edit.drag.take())
            .is_some()
    }

    pub(super) fn confirm_face_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.face_edit.as_mut() else {
            return;
        };
        if edit.saving.is_some() {
            return;
        }
        if edit.image_size == (0, 0) {
            edit.error = Some("Preparing preview… try again when the image appears.".into());
            cx.notify();
            return;
        }
        let adding = edit.is_new();
        let source = edit.source.clone();
        let bbox = edit.bbox;
        let image_size = edit.image_size;
        let reader = match &source {
            FaceEditSource::Folder { .. } => None,
            FaceEditSource::Vault { .. } => self
                .current_vault
                .and_then(|vi| self.vaults.get(vi))
                .and_then(|slot| slot.session.as_ref())
                .map(|session| session.reader.clone()),
        };
        if matches!(source, FaceEditSource::Vault { .. }) && reader.is_none() {
            if let Some(edit) = &mut self.face_edit {
                edit.error = Some("The vault is locked or closed.".into());
            }
            cx.notify();
            return;
        }
        let request = Arc::new(());
        if let Some(edit) = &mut self.face_edit {
            edit.saving = Some(request.clone());
            edit.error = None;
            edit.drag = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let source_bg = source.clone();
            let reader_bg = reader.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let (bytes, path_for_fallback) = match &source_bg {
                        FaceEditSource::Folder { path, .. } => {
                            let bytes = std::fs::read(path)
                                .map_err(|e| format!("Could not read image: {e}"))?;
                            (bytes, Some(path.clone()))
                        }
                        FaceEditSource::Vault { item, .. } => {
                            let reader = reader_bg.as_ref().expect("checked above");
                            let bytes = reader
                                .bytes(item)
                                .map_err(|e| format!("Could not decrypt image: {e}"))?;
                            (bytes, None)
                        }
                    };
                    let decoded = if let Some(path) = &path_for_fallback {
                        crate::media::thumb::decode_path_bytes_for_analysis(
                            path,
                            &bytes,
                            crate::media::thumb::PREVIEW_MAX,
                        )
                    } else {
                        crate::media::thumb::decode_bytes_for_analysis(
                            &bytes,
                            crate::media::thumb::PREVIEW_MAX,
                        )
                        .or_else(|| {
                            let reader = reader_bg.as_ref()?;
                            let item = match &source_bg {
                                FaceEditSource::Vault { item, .. } => item,
                                _ => return None,
                            };
                            let thumb = reader.thumbnail_bytes(item)?;
                            crate::media::thumb::decode_oriented(&thumb)
                        })
                    };
                    let decoded = decoded.ok_or_else(|| {
                        "Could not decode image for face correction. The file format may be unsupported or its preview is unavailable."
                            .to_string()
                    })?;
                    let rgb = decoded.to_rgb8();
                    let (viewer_w, viewer_h) = (image_size.0.max(1) as f32, image_size.1.max(1) as f32);
                    let sx = rgb.width() as f32 / viewer_w;
                    let sy = rgb.height() as f32 / viewer_h;
                    let analysis_bbox = [
                        bbox[0] * sx,
                        bbox[1] * sy,
                        bbox[2] * sx,
                        bbox[3] * sy,
                    ];
                    let mut face =
                        crate::faces::recognize_corrected_face(&rgb, analysis_bbox)?;
                    let crop = crate::faces::face_crop_rgb(&rgb, face.bbox, 96)
                        .and_then(|crop| crate::faces::encode_jpeg(&crop, 80))
                        .unwrap_or_default();
                    // Persist the rectangle in the viewer's coordinate space.
                    face.bbox = bbox;
                    Ok::<(crate::faces::Face, Vec<u8>), String>((face, crop))
                })
                .await;
            this.update_in(cx, |app, window, cx| {
                if !app.face_edit.as_ref().and_then(|edit| edit.saving.as_ref())
                    .is_some_and(|pending| Arc::ptr_eq(pending, &request))
                {
                    return;
                }
                let applied: Result<(), String> = match result {
                    Ok((face, crop)) => match &source {
                        FaceEditSource::Folder { path, face_id } => {
                            crate::faces::index::FaceIndex::open_default().and_then(|mut index| {
                                if *face_id < 0 {
                                    index
                                        .add_face(&crate::faces::index::path_key(path), &face)
                                        .map(|_| ())
                                } else {
                                    index.replace_face(
                                        &crate::faces::index::path_key(path),
                                        *face_id,
                                        &face,
                                    )
                                }
                            })
                        }
                        FaceEditSource::Vault { item, index } => {
                            if app.active_vault().zip(reader.as_ref()).is_some_and(|(session, owner)| {
                                Arc::ptr_eq(&session.reader, owner)
                            }) {
                                app.edit_vault_faces(|faces| {
                                    if *index == usize::MAX {
                                        faces.add_face(*item, &face, crop)
                                    } else {
                                        faces.replace_face(*item, *index, &face, crop)
                                    }
                                })
                            } else {
                                Err("The active vault changed during the update.".into())
                            }
                        }
                    },
                    Err(error) => Err(error),
                };
                match applied {
                    Ok(()) => {
                        app.face_edit = None;
                        app.people.overlay_cache = None;
                        app.people.vault_overlay_cache = None;
                        app.people.loaded_folder = None;
                        app.people.loaded_vault = None;
                        app.refresh_people(cx);
                        window.push_notification(
                            Notification::success(if adding {
                                "Face added"
                            } else {
                                "Face position updated"
                            }),
                            cx,
                        );
                    }
                    Err(error) => {
                        if let Some(edit) = &mut app.face_edit {
                            edit.saving = None;
                            edit.error = Some(error);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn toggle_gallery_inspector(&mut self, cx: &mut Context<Self>) {
        self.gallery.immersive = false;
        self.display.gallery_inspector = !self.display.gallery_inspector;
        self.display.save();
        cx.notify();
    }

    fn show_controls(&mut self, cx: &mut Context<Self>) {
        if !self.gallery.controls {
            self.gallery.controls = true;
            cx.notify();
        }
        let delay = cx.background_executor().timer(Duration::from_millis(1600));
        self.gallery.idle = Some(cx.spawn(async move |this, cx| {
            delay.await;
            let _ = this.update(cx, |app, cx| {
                app.gallery.controls = false;
                cx.notify();
            });
        }));
    }

    fn immersive(&mut self, cx: &mut Context<Self>) {
        self.gallery.immersive = !self.gallery.immersive;
        self.show_controls(cx);
        cx.notify();
    }

    pub(super) fn actual_size(&mut self, cx: &mut Context<Self>) {
        if let Some(native) = self.gallery.native_zoom {
            self.reset_image_view();
            self.gallery.actual_pixels = true;
            self.img_zoom = native;
            cx.notify();
        }
    }

    fn gallery_zoom(&mut self, delta: f32, cx: &mut Context<Self>) {
        if self.model_view.is_some() {
            self.zoom_model(delta);
        } else {
            self.zoom_image(delta);
        }
        cx.notify();
    }

    pub(super) fn gallery_key(
        &mut self,
        e: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.people_text_entry_active() {
            return;
        }
        if self.map_overlay.is_some()
            || self.settings_open
            || self.about_open
            || self.guide_open
            || self.vault_prompt.is_some()
        {
            return;
        }
        let key = e.keystroke.key.as_str();
        let mods = &e.keystroke.modifiers;
        if (mods.platform || mods.control || mods.alt)
            && !matches!(key, "0" | "1" | "+" | "=" | "-")
        {
            return;
        }
        match key {
            "space" => self.gallery_back(window, cx),
            "left" => self.gallery_step(-1, window, cx),
            "right" => self.gallery_step(1, window, cx),
            "i" => self.toggle_gallery_inspector(cx),
            "t" => self.toggle_strip(cx),
            "f" => self.immersive(cx),
            "b" => self.toggle_face_overlays(cx),
            "0" => {
                self.reset_image_view();
                cx.notify();
            }
            "1" => self.actual_size(cx),
            "=" | "+" => self.gallery_zoom(-110., cx),
            "-" => self.gallery_zoom(110., cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn strip_source(&mut self, index: usize) -> Option<ImageSource> {
        if let Some((vi, _)) = self.vault_viewer {
            let id = self.vaults.get(vi)?.session.as_ref()?.items.get(index)?.id;
            return self.vault_thumb(vi, &id).map(Into::into);
        }
        let path = &self.files.get(index)?.path;
        self.thumb_ready
            .get(path)
            .cloned()
            .or_else(|| media::cache::thumb_path(path))
            .map(Into::into)
    }

    fn filmstrip(
        &mut self,
        index: usize,
        total: usize,
        width: f32,
        thumbnail: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let pitch = thumbnail + GAP;
        let accent = cx.theme().blue;
        let cells = visible_range(index, total, width, thumbnail).map(|i| {
            let content = match self.strip_source(i) {
                Some(src) => img(src)
                    .id(("film-image", i))
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => div()
                    .text_xs()
                    .text_color(rgb(0xcccccc))
                    .child((i + 1).to_string())
                    .into_any_element(),
            };
            div()
                .id(("film", i))
                .size(px(thumbnail))
                .p(px(2.))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(0x303033))
                .rounded(px(5.))
                .overflow_hidden()
                .border_2()
                .border_color(if i == index {
                    accent
                } else {
                    cx.theme().transparent
                })
                .opacity(if i == index { 1. } else { 0.74 })
                .hover(|s| s.opacity(1.))
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, window, cx| app.gallery_select(i, window, cx)))
                .child(content)
        });
        h_flex()
            .h(px(thumbnail + STRIP_PADDING))
            .w_full()
            .justify_center()
            .gap(px(GAP))
            .flex_shrink_0()
            .bg(rgb(0x1c1c1e))
            .on_scroll(
                cx.listener(move |app, e: &gpui_kit::ScrollEvent, window, cx| {
                    let (x, y) = match e.delta {
                        gpui_kit::ScrollDelta::Pixels(p) => (p.x.as_f32(), p.y.as_f32()),
                        gpui_kit::ScrollDelta::Lines(p) => (p.x * pitch, p.y * pitch),
                    };
                    app.gallery.scroll -= if x.abs() > y.abs() { x } else { y };
                    if app.gallery.scroll.abs() >= pitch {
                        let by = app.gallery.scroll.signum() as isize;
                        app.gallery.scroll = 0.;
                        app.gallery_step(by, window, cx);
                    }
                    cx.stop_propagation();
                }),
            )
            .children(cells)
            .into_any_element()
    }

    fn gallery_image(&mut self) -> Option<(ImageSource, Option<(u32, u32)>)> {
        if let Some((vi, index)) = self.vault_viewer {
            let id = self.vaults.get(vi)?.session.as_ref()?.items.get(index)?.id;
            if let Some(model) = self
                .model_view
                .as_ref()
                .filter(|m| m.vault_item == Some((vi, id)))
            {
                return Some((model.image.clone().into(), None));
            }
            let (_, image) = self
                .vault_view_image
                .as_ref()
                .filter(|(key, _)| *key == id)?;
            let s = image.size(0);
            return Some((
                image.clone().into(),
                Some((s.width.0 as u32, s.height.0 as u32)),
            ));
        }
        let file = self.files.get(self.viewer?)?;
        if let Some(model) = self.model_view.as_ref().filter(|m| m.path == file.path) {
            return Some((model.image.clone().into(), None));
        }
        if file.is_3d() {
            return None;
        }
        let path = if media::thumb::needs_preview(&file.path) {
            match media::cache::preview_path(&file.path) {
                Some(path) => path,
                None => return Some((media::cache::thumb_path(&file.path)?.into(), None)),
            }
        } else {
            file.path.clone()
        };
        let dims = &mut self.gallery.dimensions;
        if dims.as_ref().is_none_or(|(p, _)| p != &path) {
            *dims = Some((path.clone(), media::thumb::oriented_dimensions(&path)));
        }
        Some((path.into(), dims.as_ref()?.1))
    }

    fn gallery_content(
        &mut self,
        w: f32,
        h: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.gallery.native_zoom = None;
        let Some((src, dims)) = self.gallery_image() else {
            return div()
                .text_sm()
                .text_color(rgb(0xd0d0d0))
                .child(self.vault_view_error.clone().unwrap_or_else(|| {
                    if self.vault_viewer.is_some()
                        || self
                            .viewer
                            .and_then(|i| self.files.get(i))
                            .is_some_and(|f| self.preview_pending.contains(&f.path))
                    {
                        "Preparing preview…".into()
                    } else {
                        self.viewer
                            .and_then(|i| self.files.get(i))
                            .filter(|f| media::thumb::needs_sips(&f.path))
                            .and_then(|f| f.path.extension()?.to_str())
                            .map_or("Preview unavailable", media::thumb::undecodable_message)
                            .into()
                    }
                }))
                .into_any_element();
        };
        let image = img(src)
            .id((
                "gallery-image",
                self.viewer.or(self.selected_vault_item).unwrap_or(0),
            ))
            .size_full()
            .object_fit(ObjectFit::Contain);
        // Plaintext folder photos: load indexed face boxes for the current
        // viewer image (vault items stay out of the plaintext index).
        if self.display.face_overlays && self.vault_viewer.is_none() {
            if let Some(file) = self.viewer.and_then(|i| self.files.get(i)) {
                let path = file.path.clone();
                let needs_load = self
                    .people
                    .overlay_cache
                    .as_ref()
                    .is_none_or(|(cached, _)| cached != &path);
                if needs_load {
                    let key = crate::faces::index::path_key(&path);
                    let faces = crate::faces::index::FaceIndex::open_default()
                        .and_then(|index| index.named_faces_for_path(&key))
                        .unwrap_or_default();
                    self.people.overlay_cache = Some((path.clone(), faces));
                }
            } else {
                self.people.overlay_cache = None;
            }
        } else if self.display.face_overlays && let Some((vi, index)) = self.vault_viewer {
            let item_id = self
                .vaults
                .get(vi)
                .and_then(|slot| slot.session.as_ref())
                .and_then(|session| session.items.get(index))
                .map(|item| item.id);
            if let Some(item_id) = item_id {
                let needs_load = self
                    .people
                    .vault_overlay_cache
                    .as_ref()
                    .is_none_or(|(cached, _)| *cached != item_id);
                if needs_load {
                    if let Some(session) = self
                        .vaults
                        .get_mut(vi)
                        .and_then(|slot| slot.session.as_mut())
                    {
                        if !session.vault_faces_loaded
                            && let Ok(index) = crate::faces::vault::VaultFaceIndex::load(
                                &session.library,
                                &session.reader,
                            )
                        {
                            session.vault_faces = index;
                            session.vault_faces_loaded = true;
                        }
                        let faces = session.vault_faces.overlay_for_item(&item_id);
                        self.people.vault_overlay_cache = Some((item_id, faces));
                    } else {
                        self.people.vault_overlay_cache = None;
                    }
                }
            }
        }
        let overlay_source = if self.vault_viewer.is_none() {
            self.viewer
                .and_then(|i| self.files.get(i))
                .map(|file| OverlaySource::Folder {
                    path: file.path.clone(),
                })
        } else {
            self.vault_viewer.and_then(|(vi, index)| {
                let session = self.vaults.get(vi)?.session.as_ref()?;
                let item = session.items.get(index)?;
                Some(OverlaySource::Vault { item: item.id })
            })
        };
        if let Some(edit) = &self.face_edit
            && !overlay_source
                .as_ref()
                .is_some_and(|source| source.matches_edit(edit))
        {
            self.face_edit = None;
        }
        if let Some((nw, nh)) = dims {
            let (nw, nh) = (nw as f32, nh as f32);
            let native = 1. / (scale * (w / nw).min(h / nh));
            self.gallery.native_zoom = Some(native);
            // Fit follows the viewport. Actual pixels must stay 1:1 even if the
            // filmstrip changes height or the window moves to a Retina display.
            if self.gallery.actual_pixels {
                self.img_zoom = native;
            }
            let zoomed = zoomed_image_rect(nw, nh, w, h, self.img_zoom, self.img_pan);
            let (left, top, dw, dh) = zoomed.unwrap_or_else(|| {
                let fit = (w / nw).min(h / nh);
                let dw = nw * fit;
                let dh = nh * fit;
                ((w - dw) / 2.0, (h - dh) / 2.0, dw, dh)
            });
            let faces: Vec<crate::faces::index::NamedFace> = if !self.display.face_overlays {
                Vec::new()
            } else if self.vault_viewer.is_none() {
                self.people
                    .overlay_cache
                    .as_ref()
                    .filter(|(path, _)| {
                        self.viewer
                            .and_then(|i| self.files.get(i))
                            .is_some_and(|f| &f.path == path)
                    })
                    .map(|(_, faces)| faces.clone())
                    .unwrap_or_default()
            } else {
                let current_id = self.vault_viewer.and_then(|(vi, index)| {
                    self.vaults
                        .get(vi)
                        .and_then(|slot| slot.session.as_ref())
                        .and_then(|session| session.items.get(index))
                        .map(|item| item.id)
                });
                match (current_id, self.people.vault_overlay_cache.as_ref()) {
                    (Some(id), Some((cached, faces))) if id == *cached => faces.clone(),
                    _ => Vec::new(),
                }
            };
            let boxes = if faces.is_empty() && self.face_edit.is_none() {
                Vec::new()
            } else {
                self.face_overlay_elements(
                    &faces,
                    OverlayGeometry { nw, nh, dw, dh },
                    overlay_source.as_ref(),
                    cx,
                )
            };
            if zoomed.is_some() || !boxes.is_empty() {
                return div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(dw))
                    .h(px(dh))
                    .child(image)
                    .children(boxes)
                    .into_any_element();
            }
        }
        image.into_any_element()
    }

    fn gallery_bar(
        &self,
        index: usize,
        total: usize,
        name: String,
        compact: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let native = self.gallery.native_zoom;
        let label = native
            .map(|n| format!("{:.0}%", 100. * self.img_zoom / n))
            .unwrap_or_else(|| "—".into());
        let separator = || div().mx_1().w(px(1.)).h(px(18.)).bg(cx.theme().border);
        let fit = native.is_some() && self.img_zoom == 1. && !self.gallery.actual_pixels;
        h_flex()
            .h(px(BAR))
            .w_full()
            .flex_shrink_0()
            .px_2()
            .gap_1()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                tool("gallery-back", Glyph::ArrowLeft, "Back to browser (Esc)")
                    .on_click(cx.listener(|app, _, w, cx| app.gallery_back(w, cx))),
            )
            .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{} of {}", grouped(index + 1), grouped(total))),
            )
            .children((!compact).then(separator))
            .child(
                tool("gallery-minus", Glyph::Minus, "Zoom out (−)")
                    .on_click(cx.listener(|app, _, _, cx| app.gallery_zoom(110., cx))),
            )
            .child(
                Button::new("gallery-percentage")
                    .small()
                    .ghost()
                    .label(label)
                    .tooltip("Fit to window (0)")
                    .disabled(native.is_none())
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.reset_image_view();
                        cx.notify();
                    })),
            )
            .child(
                tool("gallery-plus", Glyph::Plus, "Zoom in (+)")
                    .on_click(cx.listener(|app, _, _, cx| app.gallery_zoom(-110., cx))),
            )
            .child(
                Button::new("gallery-fit")
                    .small()
                    .ghost()
                    .label("Fit")
                    .tooltip("Fit to window (0)")
                    .selected(fit)
                    .toggled(fit)
                    .disabled(native.is_none())
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.reset_image_view();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("gallery-actual")
                    .small()
                    .ghost()
                    .label("1:1")
                    .tooltip("Actual pixels (1)")
                    .selected(self.gallery.actual_pixels)
                    .toggled(self.gallery.actual_pixels)
                    .disabled(native.is_none())
                    .on_click(cx.listener(|app, _, _, cx| app.actual_size(cx))),
            )
            .children((!compact).then(separator))
            .child(
                tool("gallery-strip", Glyph::Film, "Toggle filmstrip (T)")
                    .selected(self.display.gallery_strip)
                    .toggled(self.display.gallery_strip)
                    .on_click(cx.listener(|app, _, _, cx| app.toggle_strip(cx))),
            )
            .child(
                tool(
                    "gallery-faces",
                    if self.display.face_overlays {
                        Glyph::Eye
                    } else {
                        Glyph::EyeOff
                    },
                    "Toggle face boxes (B)",
                )
                .selected(self.display.face_overlays)
                .toggled(self.display.face_overlays)
                .on_click(cx.listener(|app, _, _, cx| app.toggle_face_overlays(cx))),
            )
            .child(
                tool("gallery-info", Glyph::PanelRight, "Toggle inspector (I)")
                    .selected(self.display.gallery_inspector)
                    .toggled(self.display.gallery_inspector)
                    .on_click(cx.listener(|app, _, _, cx| app.toggle_gallery_inspector(cx))),
            )
            .children((!compact).then(separator))
            .child(
                tool("gallery-immersive", Glyph::Maximize, "Immersive view (F)")
                    .on_click(cx.listener(|app, _, _, cx| app.immersive(cx))),
            )
            .into_any_element()
    }

    pub(super) fn render_gallery(
        &mut self,
        inspector: Option<(AnyElement, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((index, total, name)) = self.gallery_position() else {
            self.close_viewer(cx);
            return div().into_any_element();
        };
        self.ensure_people_loaded(cx);
        let immersive = self.gallery.immersive;
        let strip = reveal(
            "filmstrip-reveal",
            !immersive && self.display.gallery_strip,
            window,
            cx,
        );
        let (panel, inspector_width) = inspector.unzip();
        let vp = window.viewport_size();
        let width = vp.width.as_f32();
        let thumbnail = self
            .display
            .gallery_size
            .constrained(width, vp.height.as_f32())
            .thumbnail;
        let strip_height = strip * (thumbnail + STRIP_PADDING);
        let inspector_width = inspector_width.unwrap_or_default();
        let w = (width - inspector_width).max(1.);
        let h = (vp.height.as_f32()
            - if immersive {
                0.
            } else {
                BAR + shell::TITLE_HEIGHT
            }
            - strip_height)
            .max(1.);
        let content = self.gallery_content(w, h, window.scale_factor(), cx);
        let opacity = gpui_kit::base::transition(
            "gallery-controls",
            if self.gallery.controls { 1_f32 } else { 0. },
            gpui_kit::base::Transition::new(Duration::from_millis(170)),
            window,
            cx,
        );
        let mut stage = div()
            .id("gallery-canvas")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(rgb(0x111113))
            .on_mouse_move(cx.listener(|app, e: &gpui_kit::MouseMoveEvent, _, cx| {
                let pos = (e.position.x.as_f32(), e.position.y.as_f32());
                if e.pressed_button == Some(gpui_kit::MouseButton::Left)
                    && app.face_edit_drag([pos.0, pos.1])
                {
                    app.show_controls(cx);
                    cx.notify();
                    return;
                }
                if e.pressed_button.is_none() {
                    app.show_controls(cx);
                }
                let prev = if let Some(model) = &mut app.model_view {
                    model.last_pos.replace(pos)
                } else {
                    app.img_drag.replace(pos)
                };
                if let Some((x, y)) = prev {
                    let (dx, dy) = (pos.0 - x, pos.1 - y);
                    match e.pressed_button {
                        Some(gpui_kit::MouseButton::Left) if app.model_view.is_none() => {
                            app.pan_image(dx, dy)
                        }
                        Some(gpui_kit::MouseButton::Left) if !e.modifiers.shift => {
                            app.rotate_model(dx, dy)
                        }
                        Some(gpui_kit::MouseButton::Left | gpui_kit::MouseButton::Right)
                            if app.model_view.is_some() =>
                        {
                            app.pan_model(dx, dy)
                        }
                        _ => return,
                    }
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|app, e: &gpui_kit::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    if app.img_zoom == 1. {
                        app.actual_size(cx);
                    } else {
                        app.reset_image_view();
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                gpui_kit::MouseButton::Left,
                cx.listener(|app, _, _, cx| {
                    if app.end_face_drag() {
                        cx.notify();
                    }
                }),
            )
            .on_scroll(cx.listener(|app, e: &gpui_kit::ScrollEvent, _, cx| {
                if app.settings_open
                    || app.about_open
                    || app.guide_open
                    || app.vault_prompt.is_some()
                    || app.archive_review.is_some()
                    || app.model_record.is_some()
                    || app.people.rename_target.is_some()
                    || app.gallery.reassign.is_some()
                {
                    cx.stop_propagation();
                    return;
                }
                let dy = match e.delta {
                    gpui_kit::ScrollDelta::Pixels(p) => p.y.as_f32(),
                    gpui_kit::ScrollDelta::Lines(p) => p.y * 20.,
                };
                app.gallery_zoom(dy, cx);
            }))
            .child(content);
        if let Some(edit) = &self.face_edit {
            let saving = edit.saving.is_some();
            let ready = edit.image_size != (0, 0);
            let error = edit.error.clone();
            let mut bar = v_flex()
                .absolute()
                .bottom(px(14.))
                .left(px(0.))
                .right(px(0.))
                .items_center()
                .gap_1();
            if let Some(error) = error {
                bar = bar.child(
                    div()
                        .max_w(px(500.))
                        .px_2()
                        .py_1()
                        .rounded(px(6.))
                        .bg(gpui_kit::rgba(0x7f1d1dcc))
                        .text_color(rgb(0xffffff))
                        .text_xs()
                        .child(error),
                );
            }
            bar = bar.child(
                h_flex()
                    .gap_2()
                    .p_2()
                    .rounded(px(8.))
                    .bg(gpui_kit::rgba(0x000000cc))
                    .child(
                        Button::new("face-edit-cancel")
                            .outline()
                            .small()
                            .label("Cancel")
                            .disabled(saving)
                            .on_click(cx.listener(|app, _, _, cx| {
                                cx.stop_propagation();
                                app.cancel_face_edit(cx);
                            })),
                    )
                    .child(
                        Button::new("face-edit-confirm")
                            .primary()
                            .small()
                            .label(if saving {
                                "Saving…"
                            } else if edit.is_new() {
                                "Add face"
                            } else {
                                "Confirm position"
                            })
                            .disabled(saving || !ready)
                            .on_click(cx.listener(|app, _, _, cx| {
                                cx.stop_propagation();
                                app.confirm_face_edit(cx);
                            })),
                    ),
            );
            stage = stage.child(bar);
        }
        if opacity > 0. {
            if total > 1 {
                for (id, by, icon) in [
                    ("previous", -1, Glyph::ChevronLeft),
                    ("next", 1, Glyph::ChevronRight),
                ] {
                    let button = div()
                        .id(id)
                        .absolute()
                        .top(px(h / 2. - 18.))
                        .size(px(36.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .opacity(opacity)
                        .bg(gpui_kit::rgba(0x00000088))
                        .text_color(rgb(0xffffff))
                        .hover(|s| s.bg(gpui_kit::rgba(0x000000bb)))
                        .on_click(cx.listener(move |app, _, w, cx| {
                            cx.stop_propagation();
                            app.gallery_step(by, w, cx);
                        }))
                        .child(Icon::new(icon));
                    stage = stage.child(if by < 0 {
                        button.left(px(12.))
                    } else {
                        button.right(px(12.))
                    });
                }
            }
            if immersive {
                stage = stage.child(
                    div()
                        .absolute()
                        .top_2()
                        .right_3()
                        .rounded_md()
                        .opacity(opacity)
                        .bg(cx.theme().background)
                        .child(
                            tool(
                                "restore-gallery",
                                Glyph::Minimize,
                                "Exit immersive view (F)",
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                cx.stop_propagation();
                                app.immersive(cx);
                            })),
                        ),
                )
            }
        }
        let root = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .on_drag_move::<Panel>(
                cx.listener(|app, event, window, cx| app.drag_panel(event, window, cx)),
            );
        let root = if self.map_overlay.is_none() {
            root.track_focus(&self.viewer_focus)
        } else {
            root
        };
        #[cfg(target_os = "macos")]
        let root = root.children((!immersive).then(|| {
            gpui_kit::component::TitleBar::new()
                .h(px(shell::TITLE_HEIGHT))
                .flex_shrink_0()
                .pl(px(shell::RAIL_WIDTH))
                .child(div().flex_1().text_center().text_sm().child(APP_NAME))
                .child(
                    div()
                        .w(px(shell::RAIL_WIDTH))
                        .flex()
                        .justify_end()
                        .child(self.appearance_toggle(cx)),
                )
        }));
        root.children((!immersive).then(|| self.gallery_bar(index, total, name, width < 620., cx)))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(stage)
                    .children(panel.map(|body| {
                        div()
                            .relative()
                            .flex_shrink_0()
                            .overflow_hidden()
                            .h_full()
                            .w(px(inspector_width))
                            .child(body)
                            .child(self.resize_handle(Panel::Gallery, cx))
                    })),
            )
            .children((strip_height > 0.).then(|| {
                div()
                    .relative()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .w_full()
                    .h(px(strip_height))
                    .child(self.filmstrip(index, total, width, thumbnail, cx))
                    .child(self.resize_handle(Panel::Filmstrip, cx))
            }))
            .into_any_element()
    }
}

/// Builds native GPUI face boxes/labels positioned over the displayed image,
/// plus the editable box when a face is being corrected.
impl PhotosApp {
    fn face_overlay_elements(
        &mut self,
        faces: &[crate::faces::index::NamedFace],
        geometry: OverlayGeometry,
        source: Option<&OverlaySource>,
        cx: &mut Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let OverlayGeometry { nw, nh, dw, dh } = geometry;
        if nw <= 0.0 || nh <= 0.0 {
            return Vec::new();
        }
        let sx = dw / nw;
        let sy = dh / nh;
        if let (Some(edit), Some(source)) = (self.face_edit.as_mut(), source)
            && source.matches_edit(edit)
        {
            if edit.is_new() && edit.image_size == (0, 0) {
                edit.bbox = [nw * 0.3, nh * 0.25, nw * 0.4, nh * 0.5];
                edit.original = edit.bbox;
            }
            edit.scale = (sx, sy);
            edit.image_size = (nw as u32, nh as u32);
        }
        let mut elements = Vec::new();
        for (index, face) in faces
            .iter()
            .filter(|face| face.score >= 0.6)
            .enumerate()
        {
            let face_source = source.and_then(|source| source.face_source(face));
            if self
                .face_edit
                .as_ref()
                .is_some_and(|edit| Some(&edit.source) == face_source.as_ref())
            {
                continue;
            }
            let accessibility_label = face.name.as_deref().map_or_else(
                || format!("Face {}", index + 1),
                |name| format!("Face {}: {name}", index + 1),
            );
            let left = (face.bbox[0] * sx).max(0.0);
            let top = (face.bbox[1] * sy).max(0.0);
            let width = (face.bbox[2] * sx).max(1.0).min(dw - left);
            let height = (face.bbox[3] * sy).max(1.0).min(dh - top);
            let mut el = div()
                .id(("face-box-content", index))
                .w_full()
                .h_full()
                .group("face-box")
                .border_2()
                .border_color(rgb(0x38bdf8))
                .rounded(px(3.))
                .hover(|style| style.border_color(rgb(0x7dd3fc)));
            if let Some(source) = face_source.clone() {
                let face_clone = face.clone();
                el = el.on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.begin_face_edit(source.clone(), face_clone.clone(), cx);
                }));
            }
            if let Some(name) = face.name.as_deref().filter(|n| !n.trim().is_empty()) {
                let label_top = if top >= 35.0 { -33.0 } else { 2.0 };
                el = el.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .top(px(label_top))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px(px(5.))
                                .py(px(2.))
                                .rounded(px(3.))
                                .bg(gpui_kit::rgba(0x000000cc))
                                .text_color(rgb(0xffffff))
                                .text_xs()
                                .whitespace_nowrap()
                                .opacity(0.0)
                                .group_hover("face-box", |style| style.opacity(1.0))
                                .child(name.to_string()),
                        ),
                );
            }
            let person_key = match (source, face.person_id) {
                (Some(OverlaySource::Folder { .. }), Some(id)) => {
                    Some(PersonKey::Folder(id as i64))
                }
                (Some(OverlaySource::Vault { .. }), Some(id)) => Some(PersonKey::Vault(id)),
                _ => None,
            };
            let weak_menu = cx.entity().downgrade();
            let label = face
                .name
                .clone()
                .unwrap_or_else(|| "Unnamed person".into());
            let source_for_menu = face_source.clone();
            let remove_source = face_source.clone();
            let element = div()
                .id(("face-box", index))
                .test_support()
                .role(gpui_kit::Role::Button)
                .aria_label(accessibility_label)
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .h(px(height))
                .child(
                    el.context_menu(move |menu, _, _| {
                    let mut menu = menu;
                    let mut has_items = false;
                    if let Some(key) = person_key {
                        let weak = weak_menu.clone();
                        menu = menu.item(
                            PopupMenuItem::new("Rename person…").on_click(move |_, _, cx| {
                                let weak = weak.clone();
                                weak.update(cx, |app, cx| {
                                    app.request_person_rename_for_face(key, cx);
                                })
                                .ok();
                            }),
                        );
                        has_items = true;
                        if let Some(source) = source_for_menu.clone() {
                            let weak = weak_menu.clone();
                            let label = label.clone();
                            menu = menu.separator().item(
                                PopupMenuItem::new("Move face to another person…").on_click(
                                    move |_, _, cx| {
                                        let weak = weak.clone();
                                        let source = source.clone();
                                        let label = label.clone();
                                        weak.update(cx, |app, cx| {
                                            app.begin_face_reassign(source, Some(key), label, cx);
                                        })
                                        .ok();
                                    },
                                ),
                            );
                        }
                    }
                    if let Some(source) = remove_source.clone() {
                        let weak = weak_menu.clone();
                        if has_items {
                            menu = menu.separator();
                        }
                        menu = menu.item(
                            PopupMenuItem::new("Remove face from image")
                                .danger()
                                .on_click(move |_, window, cx| {
                                    let weak = weak.clone();
                                    let source = source.clone();
                                    weak.update(cx, |app, cx| {
                                        app.remove_face_from_image(source, window, cx);
                                    })
                                    .ok();
                                }),
                        );
                    }
                            menu
                        }),
                )
                .into_any_element();
            elements.push(element);
        }
        if let Some(edit) = self.face_edit.as_ref()
            && source.is_some_and(|source| source.matches_edit(edit))
        {
            elements.push(Self::face_edit_element(edit, nw, nh, dw, dh, cx));
        }
        elements
    }

    fn face_edit_element(
        edit: &FaceEdit,
        nw: f32,
        nh: f32,
        dw: f32,
        dh: f32,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let sx = dw / nw;
        let sy = dh / nh;
        let left = (edit.bbox[0] * sx).max(0.0);
        let top = (edit.bbox[1] * sy).max(0.0);
        let width = (edit.bbox[2] * sx).max(12.0).min(dw - left);
        let height = (edit.bbox[3] * sy).max(12.0).min(dh - top);
        let handle = |kind: FaceDragKind,
                      id: &'static str,
                      corner: ResizeHandle| {
            let element = div()
                .id(id)
                .absolute()
                .size(px(10.))
                .rounded(px(2.))
                .bg(rgb(0x22c55e))
                .border_1()
                .border_color(rgb(0xffffff))
                .cursor_move()
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(move |app, event: &gpui_kit::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        app.start_face_drag(
                            kind,
                            [event.position.x.as_f32(), event.position.y.as_f32()],
                        );
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|app, event: &gpui_kit::MouseMoveEvent, _, cx| {
                    if event.pressed_button == Some(gpui_kit::MouseButton::Left) {
                        let pos = [event.position.x.as_f32(), event.position.y.as_f32()];
                        if app.face_edit_drag(pos) {
                            cx.notify();
                        }
                    }
                }));
            match corner {
                ResizeHandle::Nw => element.left(px(-5.)).top(px(-5.)),
                ResizeHandle::Ne => element.right(px(-5.)).top(px(-5.)),
                ResizeHandle::Sw => element.left(px(-5.)).bottom(px(-5.)),
                ResizeHandle::Se => element.right(px(-5.)).bottom(px(-5.)),
            }
            .into_any_element()
        };
        let label = if edit.is_new() {
            "Add missing person"
        } else {
            edit
                .name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("Face position")
        };
        let label_top = if top >= 35.0 { -33.0 } else { 2.0 };
        div()
            .id("face-edit-box")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .border_2()
            .border_color(rgb(0x22c55e))
            .rounded(px(3.))
            .cursor_move()
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|app, event: &gpui_kit::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    app.start_face_drag(
                        FaceDragKind::Move,
                        [event.position.x.as_f32(), event.position.y.as_f32()],
                    );
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|app, event: &gpui_kit::MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(gpui_kit::MouseButton::Left) {
                    let pos = [event.position.x.as_f32(), event.position.y.as_f32()];
                    if app.face_edit_drag(pos) {
                        cx.notify();
                    }
                }
            }))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .top(px(label_top))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px(px(5.))
                            .py(px(2.))
                            .rounded(px(3.))
                            .bg(gpui_kit::rgba(0x14532dcc))
                            .text_color(rgb(0xffffff))
                            .text_xs()
                            .whitespace_nowrap()
                            .child(format!("{label} · drag to move")),
                    ),
            )
            .children([
                handle(
                    FaceDragKind::Resize(ResizeHandle::Nw),
                    "face-handle-nw",
                    ResizeHandle::Nw,
                ),
                handle(
                    FaceDragKind::Resize(ResizeHandle::Ne),
                    "face-handle-ne",
                    ResizeHandle::Ne,
                ),
                handle(
                    FaceDragKind::Resize(ResizeHandle::Sw),
                    "face-handle-sw",
                    ResizeHandle::Sw,
                ),
                handle(
                    FaceDragKind::Resize(ResizeHandle::Se),
                    "face-handle-se",
                    ResizeHandle::Se,
                ),
            ])
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strip_stays_bounded_and_follows_selection() {
        assert_eq!(visible_range(0, 0, 900., 72.), 0..0);
        assert_eq!(visible_range(1, 3, 900., 72.), 0..3);
        assert_eq!(visible_range(0, 1463, 680., 72.), 0..8);
        assert_eq!(visible_range(100, 1463, 680., 160.), 98..102);
        assert_eq!(visible_range(1462, 1463, 680., 48.), 1451..1463);
    }

    #[test]
    fn collection_counts_use_thousands_separators() {
        assert_eq!(grouped(7), "7");
        assert_eq!(grouped(1463), "1,463");
        assert_eq!(grouped(1000003), "1,000,003");
    }
    #[test]
    fn actual_pixels_below_fit_and_zoomed_pan_limits() {
        assert_eq!(
            zoomed_image_rect(200., 100., 800., 600., 0.25, (80., 60.)),
            Some((300., 250., 200., 100.))
        );
        assert_eq!(
            zoomed_image_rect(200., 100., 800., 600., 2., (999., -999.)),
            Some((0., -200., 1600., 800.))
        );
        assert!(zoomed_image_rect(200., 100., 800., 600., 1., (0., 0.)).is_none());
    }

    #[test]
    fn navigation_wraps_in_current_result_set() {
        assert_eq!(step(0, 0, 1), None);
        assert_eq!(step(0, 1, -1), Some(0));
        assert_eq!(step(0, 5, -1), Some(4));
        assert_eq!(step(4, 5, 1), Some(0));
    }
}
