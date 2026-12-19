//! Focused view of the browser's current, ordered collection. Never construct
//! a slide (or request a full-resolution decode) for every item in the source.
use super::*;
use gpui_kit::{AnyElement, ImageSource, ObjectFit, assets::IconName as Glyph};

use gpui_kit::component::Selectable as _;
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
}

impl Gallery {
    pub(super) fn start_item(&mut self) {
        self.dimensions = None;
        self.native_zoom = None;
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
            self.files.get(index)?.name().to_string(),
        ))
    }

    fn gallery_select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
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
        self.display.save();
        self.show_controls(cx);
        cx.notify();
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
        if media::thumb::is_3d(&file.path) {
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

    fn gallery_content(&mut self, w: f32, h: f32, scale: f32) -> AnyElement {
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
                        "Preview unavailable".into()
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
                        if !session.vault_faces_loaded {
                            if let Ok(index) = crate::faces::vault::VaultFaceIndex::load(
                                &session.library,
                                &session.reader,
                            ) {
                                session.vault_faces = index;
                                session.vault_faces_loaded = true;
                            }
                        }
                        let faces = session.vault_faces.overlay_for_item(&item_id);
                        self.people.vault_overlay_cache = Some((item_id, faces));
                    } else {
                        self.people.vault_overlay_cache = None;
                    }
                }
            }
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
            let boxes = if !self.display.face_overlays {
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
                    .map(|(_, faces)| face_overlay_elements(faces, nw, nh, dw, dh))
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
                    (Some(id), Some((cached, faces))) if id == *cached => {
                        face_overlay_elements(faces, nw, nh, dw, dh)
                    }
                    _ => Vec::new(),
                }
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
        let content = self.gallery_content(w, h, window.scale_factor());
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
            .on_scroll(cx.listener(|app, e: &gpui_kit::ScrollEvent, _, cx| {
                let dy = match e.delta {
                    gpui_kit::ScrollDelta::Pixels(p) => p.y.as_f32(),
                    gpui_kit::ScrollDelta::Lines(p) => p.y * 20.,
                };
                app.gallery_zoom(dy, cx);
            }))
            .child(content);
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

/// Builds native GPUI face boxes/labels positioned over the displayed image.
fn face_overlay_elements(
    faces: &[crate::faces::index::NamedFace],
    nw: f32,
    nh: f32,
    dw: f32,
    dh: f32,
) -> Vec<gpui_kit::AnyElement> {
    if nw <= 0.0 || nh <= 0.0 {
        return Vec::new();
    }
    faces
        .iter()
        .filter(|face| face.score >= 0.6)
        .enumerate()
        .map(|(index, face)| {
            let sx = dw / nw;
            let sy = dh / nh;
            let left = (face.bbox[0] * sx).max(0.0);
            let top = (face.bbox[1] * sy).max(0.0);
            let width = (face.bbox[2] * sx).max(1.0).min(dw - left);
            let height = (face.bbox[3] * sy).max(1.0).min(dh - top);
            let mut el = div()
                .id(("face-box", index))
                .group("face-box")
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .h(px(height))
                .border_2()
                .border_color(rgb(0x38bdf8))
                .rounded(px(3.))
                .hover(|style| style.border_color(rgb(0x7dd3fc)));
            if let Some(name) = face.name.as_deref().filter(|n| !n.trim().is_empty()) {
                // Keep the label on one line and centred over the face box:
                // the box can be much narrower than the name, so a shrink-to-fit
                // absolute label would wrap vertically. The full-width wrapper
                // centres the pill above the box (raised a further 10 px) without clipping.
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
            el.into_any_element()
        })
        .collect()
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
