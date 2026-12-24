//! One gallery for image results and model-version stills. The catalogue and its scroll handle stay
//! alive behind the page. New searches discard the forward entry.
use super::*;
use crate::panels::{Panel, STRIP_PADDING};
use ai_search::Resource;
use gpui_kit::assets::IconName as Glyph;

#[derive(Default)]
pub(crate) struct Detail {
    pub open: bool,
    pub forward: Option<usize>,
    version: usize,
    pub(crate) example: usize,
    hide_info: bool,
    loading: Option<String>,
    pending_metadata: Option<u64>,
    metadata: HashMap<u64, Result<ai_search::Generation, String>>,
    loaded: Option<(String, Option<Arc<gpui_kit::RenderImage>>)>,
}
impl Detail {
    fn enter(&mut self, index: usize, version: usize) {
        if self.forward != Some(index) || self.version != version {
            self.change_version(version);
        }
        self.forward = Some(index);
        self.open = true;
    }
    pub(super) fn change_version(&mut self, version: usize) {
        self.version = version;
        self.example = 0;
        self.loaded = None;
    }
    fn step(&mut self, delta: isize, count: usize) {
        self.example = self
            .example
            .saturating_add_signed(delta)
            .min(count.saturating_sub(1));
    }
}
fn strip_range(active: usize, count: usize, slots: usize) -> std::ops::Range<usize> {
    let start = active
        .saturating_sub(slots / 2)
        .min(count.saturating_sub(slots));
    start..(start + slots).min(count)
}
impl PhotosApp {
    pub(crate) fn open_model_detail(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.ai_browser.selected_result else {
            return;
        };
        let Some(resource) = self.ai_browser.results.get(index).map(|r| r.resource.clone()) else {
            return;
        };
        match resource {
            Resource::Model(_) => self
                .ai_browser
                .detail
                .enter(index, self.ai_browser.version_index),
            Resource::Image(_) => {
                self.ai_browser.detail.enter(index, 0);
                self.ai_browser.detail.example = index;
            }
            Resource::Video => {
                self.ai_browser.detail.enter(index, 0);
                let url = self.ai_browser.results[index].image_url.clone();
                if self
                    .video_player
                    .as_ref()
                    .is_none_or(|player| player.url != url)
                {
                    self.start_video(url, cx);
                }
            }
        }
        self.hovered_name = None;
        cx.notify();
    }
    pub(crate) fn model_back(&mut self, cx: &mut Context<Self>) {
        if self.ai_browser.browse == BrowseTab::Images {
            self.reveal_selection = true;
        }
        self.stop_video();
        let d = &mut self.ai_browser.detail;
        d.open = false;
        d.loaded = None;
        cx.notify();
    }

    // ── Native video playback (libmpv) ─────────────────────────────────────

    /// Start the native player for a Civitai video URL, replacing any current
    /// player and streaming its frames into this view.
    pub(crate) fn start_video(&mut self, url: String, cx: &mut Context<Self>) {
        self.stop_video();
        let (player, mut updates) = crate::video::VideoPlayer::open(url);
        let id = player.id;
        self.video_player = Some(player);
        cx.spawn(async move |this, cx| {
            while let Some(update) = updates.recv().await {
                if this
                    .update(cx, |app, cx| app.apply_video_update(id, update, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn stop_video(&mut self) {
        if let Some(mut player) = self.video_player.take() {
            player.stop();
        }
    }

    fn apply_video_update(
        &mut self,
        id: u64,
        update: crate::video::VideoUpdate,
        cx: &mut Context<Self>,
    ) {
        let Some(player) = self.video_player.as_mut() else {
            return;
        };
        if player.id != id {
            return;
        }
        let mut changed = false;
        if let Some(frame) = update.frame {
            player.frame = Some(frame);
            player.loading = false;
            changed = true;
        }
        if let Some(error) = update.error {
            player.error = Some(error);
            player.loading = false;
            changed = true;
        }
        if !player.dragging && (player.time - update.time).abs() > 0.001 {
            player.time = update.time;
            changed = true;
        }
        if (player.duration - update.duration).abs() > 0.001 {
            player.duration = update.duration;
            changed = true;
        }
        if player.paused != update.paused {
            player.paused = update.paused;
            changed = true;
        }
        if player.muted != update.muted {
            player.muted = update.muted;
            changed = true;
        }
        if player.ended != update.ended {
            player.ended = update.ended;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn toggle_video_pause(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = &self.video_player {
            player.toggle_pause();
            cx.notify();
        }
    }

    pub(crate) fn toggle_video_mute(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = &self.video_player {
            player.toggle_mute();
            cx.notify();
        }
    }

    pub(crate) fn seek_video(&mut self, delta: f64, cx: &mut Context<Self>) {
        let Some(player) = self.video_player.as_mut() else {
            return;
        };
        let max = if player.duration > 0.0 {
            player.duration
        } else {
            f64::MAX
        };
        let target = (player.time + delta).clamp(0.0, max);
        player.time = target;
        player.ended = false;
        player.seek(target);
        cx.notify();
    }
    pub(crate) fn model_forward(&mut self, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        if let Some(index) = ai.detail.forward {
            ai.selected_result = Some(index);
            ai.version_index = ai.detail.version;
            self.open_model_detail(cx);
        }
    }
    fn select_example(&mut self, index: usize, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        if ai.browse == BrowseTab::Images {
            if index >= ai.results.len() {
                return;
            }
            ai.selected_result = Some(index);
            ai.detail.forward = Some(index);
        }
        ai.detail.example = index;
        cx.notify();
    }
    fn step_example(&mut self, delta: isize, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        if ai.browse == BrowseTab::Images {
            let index = ai.detail.example.saturating_add_signed(delta);
            self.select_example(index, cx);
            return;
        }
        if let Some(Resource::Model(model)) = ai
            .selected_result
            .and_then(|i| ai.results.get(i))
            .map(|r| &r.resource)
            && let Some(v) = model.versions.get(ai.version_index)
        {
            ai.detail.step(delta, v.previews.len());
            cx.notify();
        }
    }
    pub(crate) fn model_key(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ai = &self.ai_browser;
        if ai.show_downloads
            || self.settings_open
            || self.about_open
            || self.guide_open
            || self.vault_prompt.is_some()
            || self.map_overlay.is_some()
            || ai.search_input.read(cx).focus_handle(cx).is_focused(window)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.platform || mods.control {
            match key {
                "[" if ai.detail.open => self.model_back(cx),
                "]" if !ai.detail.open => self.model_forward(cx),
                _ => {}
            }
        } else if ai.detail.open {
            let video = ai
                .selected_result
                .and_then(|i| ai.results.get(i))
                .is_some_and(|r| matches!(r.resource, Resource::Video));
            if video {
                match key {
                    "left" => self.seek_video(-5.0, cx),
                    "right" => self.seek_video(5.0, cx),
                    "space" => self.toggle_video_pause(cx),
                    _ => {}
                }
            } else {
                match key {
                    "left" => self.step_example(-1, cx),
                    "right" => self.step_example(1, cx),
                    "i" => {
                        self.ai_browser.detail.hide_info = !ai.detail.hide_info;
                        cx.notify();
                    }
                    "space" => self.model_back(cx),
                    _ => {}
                }
            }
        } else if matches!(key, "enter" | "space") {
            self.open_model_detail(cx);
        }
    }
    // Serialize large decodes even during rapid navigation. A result can only
    // be displayed for its exact URL; the next render picks the latest target.
    fn large_example(
        &mut self,
        url: &str,
        cx: &mut Context<Self>,
    ) -> Option<Option<Arc<gpui_kit::RenderImage>>> {
        let ai = &mut self.ai_browser;
        let d = &mut ai.detail;
        if let Some((key, image)) = &d.loaded
            && key == url
        {
            return Some(image.clone());
        }
        if d.loading.is_none() {
            let generation = ai.search_generation;
            let key = url.to_owned();
            d.loading = Some(key.clone());
            cx.spawn(async move |this, cx| {
                let url = key.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { discovery::preview(&url, 1600) })
                    .await;
                this.update(cx, |app, cx| {
                    let ai = &mut app.ai_browser;
                    if ai.search_generation != generation {
                        return;
                    }
                    ai.detail.loading = None;
                    if ai.detail.open {
                        ai.detail.loaded = Some((key, result));
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        None
    }
    // Listings often carry hasMeta without the prompt. Only fetch a visible
    // still's details, never an entire filmstrip or the grid. Serialize lookups.
    fn request_generation(&mut self, id: u64, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        if ai.detail.pending_metadata.is_some() || ai.detail.metadata.contains_key(&id) {
            return;
        }
        ai.detail.pending_metadata = Some(id);
        let site = self.display.ai_site;
        let ratings = if ai.browse == BrowseTab::Models {
            ai_search::Ratings::PG
        } else {
            self.display.ai_ratings
        };
        let generation = ai.search_generation;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ai_search::fetch_generation(site, id, ratings) })
                .await;
            this.update(cx, |app, cx| {
                let ai = &mut app.ai_browser;
                if ai.search_generation != generation {
                    return;
                }
                let detail = &mut ai.detail;
                detail.pending_metadata = None;
                if detail.metadata.len() >= 32 {
                    detail.metadata.clear();
                }
                detail.metadata.insert(id, result.map_err(|e| e.message));
                if detail.open {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The native video viewer: plays the selected Civitai clip via libmpv's
    /// frames rendered by [`crate::video`], with transport controls.
    pub(crate) fn render_video_detail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let row = self
            .ai_browser
            .selected_result
            .and_then(|i| self.ai_browser.results.get(i))?;
        if !matches!(&row.resource, Resource::Video) {
            return None;
        }
        let title = row.label.clone();
        let url = row.image_url.clone();

        let player = self.video_player.as_ref()?;
        let (frame, time, duration, paused, muted, loading, error, dragging) = (
            player.frame.clone(),
            player.time,
            player.duration,
            player.paused,
            player.muted,
            player.loading,
            player.error.clone(),
            player.dragging,
        );
        if player.url != url {
            return None;
        }

        // Keep the seek bar in step with playback unless the user is dragging.
        let slider = self.video_slider.clone();
        slider.update(cx, |state, cx| {
            let max = duration.max(0.1) as f32;
            if (state.max_value() - max).abs() > 0.01 {
                state.set_max(max, window, cx);
            }
            let want = time.clamp(0.0, duration.max(0.0)) as f32;
            if !dragging && (state.value().start() - want).abs() > 0.05 {
                state.set_value(want, window, cx);
            }
        });

        let mut header = h_flex()
            .w_full()
            .h(px(44.))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border);
        #[cfg(not(target_os = "macos"))]
        {
            header = header.child(self.activity_toggle(cx));
        }
        header = header
            .child(
                Button::new("video-back")
                    .small()
                    .ghost()
                    .icon(Icon::new(Glyph::ArrowLeft))
                    .tooltip("Back to results (Esc)")
                    .on_click(cx.listener(|app, _, _, cx| app.model_back(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Video"),
            );

        let mut stage = div()
            .id("video-stage")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(rgb(0x111113))
            .cursor_pointer()
            .on_click(cx.listener(|app, _, _, cx| {
                if app.video_player.as_ref().is_some_and(|p| p.error.is_none()) {
                    app.toggle_video_pause(cx);
                }
            }));

        if let Some(error) = &error {
            stage = stage.child(
                v_flex()
                    .gap_2()
                    .items_center()
                    .px_6()
                    .child(
                        Icon::new(Glyph::CircleAlert)
                            .with_size(px(34.))
                            .text_color(cx.theme().danger),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_center()
                            .text_color(cx.theme().foreground)
                            .child(error.clone()),
                    ),
            );
        } else if let Some(frame) = frame {
            stage = stage.child(
                img(frame)
                    .id("video-frame")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Contain)
                    .into_any_element(),
            );
            if paused {
                stage = stage.child(
                    div()
                        .absolute()
                        .size(px(64.))
                        .rounded_full()
                        .bg(gpui_kit::rgba(0x000000aa))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(Glyph::Play)
                                .with_size(px(30.))
                                .text_color(rgb(0xffffff)),
                        ),
                );
            }
        } else if loading {
            stage = stage.child(
                v_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(Glyph::LoaderCircle)
                            .with_size(px(28.))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("Loading video…"),
                    ),
            );
        } else {
            stage = stage.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No video frame"),
            );
        }

        let play_icon = if paused { Glyph::Play } else { Glyph::Pause };
        let play_tip = if paused { "Play (Space)" } else { "Pause (Space)" };
        let controls = h_flex()
            .w_full()
            .h(px(58.))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                Button::new("video-play")
                    .small()
                    .primary()
                    .icon(Icon::new(play_icon))
                    .tooltip(play_tip)
                    .on_click(cx.listener(|app, _, _, cx| app.toggle_video_pause(cx))),
            )
            .child(
                Button::new("video-back-5")
                    .small()
                    .ghost()
                    .label("−5s")
                    .on_click(cx.listener(|app, _, _, cx| app.seek_video(-5.0, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        gpui_kit::component::slider::Slider::new(&self.video_slider)
                            .accessibility_label("Video position")
                            .disabled(duration <= 0.0 || error.is_some()),
                    ),
            )
            .child(
                Button::new("video-fwd-5")
                    .small()
                    .ghost()
                    .label("+5s")
                    .on_click(cx.listener(|app, _, _, cx| app.seek_video(5.0, cx))),
            )
            .child(
                div()
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{} / {}",
                        crate::video::format_time(time),
                        crate::video::format_time(duration)
                    )),
            )
            .child(
                Button::new("video-mute")
                    .small()
                    .ghost()
                    .label(if muted { "Unmute" } else { "Mute" })
                    .on_click(cx.listener(|app, _, _, cx| app.toggle_video_mute(cx))),
            );

        // Use the shared chrome so the video header cannot cover macOS traffic lights.
        let page = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .on_drag_move::<crate::panels::Panel>(cx.listener(
                |app, event, window, cx| app.drag_panel(event, window, cx),
            ));
        #[cfg(target_os = "macos")]
        let page = page.child(self.app_title_bar(window, cx));
        Some(self.render_shell(
            page.child(header).child(stage).child(controls),
            window,
            cx,
        ))
    }

    pub(crate) fn render_model_detail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let ai = &self.ai_browser;
        let results = ai.results.clone();
        let row = results.get(ai.selected_result?)?;
        let version = ai.version_index;
        let index = ai.detail.example;
        let images = matches!(row.resource, Resource::Image(_));
        let previews = match &row.resource {
            Resource::Model(model) => model
                .versions
                .get(version)
                .map(|v| v.previews.as_slice())
                .unwrap_or_default(),
            Resource::Image(_) => &[],
            Resource::Video => return None,
        };
        let count = if images {
            results.len()
        } else {
            previews.len()
        };
        let preview_at = |i: usize| {
            if images {
                match &results.get(i)?.resource {
                    Resource::Image(p) => Some(p.as_ref()),
                    _ => None,
                }
            } else {
                previews.get(i)
            }
        };
        let active = preview_at(index);
        let width = window.viewport_size().width.as_f32()
            - self
                .display
                .panels
                .rail_width(window.viewport_size().width.as_f32());
        let size = self
            .display
            .model_detail_size
            .constrained(width, window.viewport_size().height.as_f32());
        let info_width = if ai.detail.hide_info {
            0.
        } else {
            size.inspector
        };
        let slots = (((width - info_width - 24.) / (size.thumbnail + 8.)).floor() as usize).max(1);
        let range = strip_range(index, count, slots);
        if images && range.end >= count.saturating_sub(1) {
            self.maybe_next_page(cx);
        }
        let mut header = h_flex()
            .w_full()
            .h(px(44.))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border);
        #[cfg(not(target_os = "macos"))]
        {
            header = header.child(self.activity_toggle(cx));
        }
        header = header
            .child(
                Button::new("model-back")
                    .small()
                    .ghost()
                    .icon(Icon::new(Glyph::ArrowLeft))
                    .tooltip("Back to results (Esc)")
                    .on_click(cx.listener(|app, _, _, cx| app.model_back(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(row.label.clone()),
            );
        if images {
            header = header.children(self.retry_ai_page(cx));
        }
        if count > 0 {
            header = header
                .child(
                    Button::new("example-prev")
                        .small()
                        .ghost()
                        .icon(Icon::new(Glyph::ChevronLeft))
                        .disabled(index == 0)
                        .tooltip("Previous preview (←)")
                        .on_click(cx.listener(|app, _, _, cx| app.step_example(-1, cx))),
                )
                .child(div().text_sm().child(format!("{} / {count}", index + 1)))
                .child(
                    Button::new("example-next")
                        .small()
                        .ghost()
                        .icon(Icon::new(Glyph::ChevronRight))
                        .disabled(index + 1 >= count)
                        .tooltip("Next preview (→)")
                        .on_click(cx.listener(|app, _, _, cx| app.step_example(1, cx))),
                );
        }
        header = header.child(
            Button::new("example-info")
                .small()
                .outline()
                .label("Details")
                .tooltip("Toggle details (I)")
                .on_click(cx.listener(|app, _, _, cx| {
                    app.ai_browser.detail.hide_info = !app.ai_browser.detail.hide_info;
                    cx.notify();
                })),
        );
        #[cfg(not(target_os = "macos"))]
        {
            header = header.child(self.appearance_toggle(cx));
        }
        let mut body = h_flex().w_full().flex_1().min_h_0().items_stretch();
        let mut canvas = v_flex().flex_1().min_w_0().bg(rgb(0x191b1f));
        let mut stage = div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_center()
            .justify_center()
            .p_3()
            .text_sm()
            .text_color(rgb(0xc6cbd2));
        if let Some(p) = active {
            let large = self.large_example(&p.large, cx);
            let fallback = self.ai_browser.thumbs.get(&p.thumb).cloned();
            let loading = large.is_none();
            if let Some(image) = large.flatten().or(fallback) {
                stage = stage.child(
                    img(image)
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Contain),
                );
            } else {
                stage = stage.child(if loading {
                    "Loading preview…"
                } else {
                    "Preview unavailable"
                });
            }
        } else {
            stage = stage.child("No still previews for this version");
        }
        canvas = canvas.child(stage);
        if count > 1 {
            let urls = range
                .clone()
                .filter_map(preview_at)
                .map(|p| p.thumb.clone())
                .collect();
            self.schedule_previews(urls, cx);
            let mut strip = h_flex()
                .w_full()
                .relative()
                .h(px(size.thumbnail + STRIP_PADDING))
                .flex_shrink_0()
                .bg(rgb(0x101215))
                .gap(px(8.))
                .items_center()
                .justify_center();
            for i in range {
                let mut slot = div()
                    .id(("example", i))
                    .size(px(size.thumbnail))
                    .rounded(px(5.))
                    .overflow_hidden()
                    .cursor_pointer()
                    .border_2()
                    .border_color(if i == index {
                        cx.theme().blue
                    } else {
                        rgb(0x363941).into()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(0xbfc5cc));
                if let Some(image) = self.ai_browser.thumbs.get(&preview_at(i)?.thumb) {
                    slot = slot.child(
                        img(image.clone())
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover),
                    );
                } else {
                    slot = slot.child((i + 1).to_string());
                }
                strip = strip.child(slot.on_click(cx.listener(move |app, _, _, cx| {
                    app.select_example(i, cx);
                })));
            }
            canvas = canvas.child(strip.child(self.resize_handle(Panel::ModelStrip, cx)));
        }
        body = body.child(canvas);
        if info_width > 0. {
            let mut entries = vec![];
            let mut save_preview = None;
            if let Some(p) = active {
                let mut fields = &p.generation;
                if let Some(id) = p.lookup_id {
                    self.request_generation(id, cx);
                    match self.ai_browser.detail.metadata.get(&id) {
                        Some(Ok(data)) => fields = data,
                        Some(Err(message)) => entries.push(MetaEntry::Message(format!(
                            "Generation unavailable: {message}"
                        ))),
                        None => {
                            entries.push(MetaEntry::Message("Loading generation details…".into()))
                        }
                    }
                }
                if !images {
                    // Never archive a filmstrip fallback or the previous still during navigation.
                    let detail = &self.ai_browser.detail;
                    let image = detail
                        .loaded
                        .as_ref()
                        .filter(|(url, _)| url == &p.large)
                        .and_then(|(_, image)| image.clone());
                    let pending = p
                        .lookup_id
                        .is_some_and(|id| !detail.metadata.contains_key(&id));
                    let row = row.clone();
                    let site = self.display.ai_site;
                    let fields = fields.clone();
                    let image_id = p.image_id;
                    save_preview = Some(Button::new("save-with-preview").small().outline().w_full()
                        .label("Save with preview…")
                        .disabled(image.is_none() || pending)
                        .tooltip("Save this model record with the displayed still and available generation fields, including prompts, as unencrypted JSON.")
                        .on_click(cx.listener(move|app,_,_,cx|{
                            if let Some(image)=image.clone(){
                                let still=crate::model_record::SelectedStill{image,image_id,number:index+1,fields:fields.clone()};
                                app.save_model_record(&row,version,site,Some(still),cx);
                            }
                        })));
                }
                if !fields.is_empty() && (!images || p.generation.is_empty()) {
                    entries.push(MetaEntry::Heading("Generation".into()));
                    entries.extend(
                        fields
                            .iter()
                            .map(|(k, v)| MetaEntry::Row((*k).into(), v.clone())),
                    );
                }
            }
            entries.extend(row.inspector_rows(version, None));
            let waiting = active
                .and_then(|p| p.lookup_id)
                .is_some_and(|id| !self.ai_browser.detail.metadata.contains_key(&id));
            let copy = self
                .copy_all_metadata(&entries, cx)
                .map(|button| button.disabled(waiting));
            let mut fields = v_flex().w_full().gap_3().p_3();
            for (i, entry) in entries.into_iter().enumerate() {
                match entry {
                    MetaEntry::Heading(text) | MetaEntry::Message(text) => {
                        fields = fields.child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(text),
                        )
                    }
                    MetaEntry::Row(label, value) => {
                        fields = fields.child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child(label),
                                        )
                                        .child(
                                            Button::new(("copy-detail", i))
                                                .xsmall()
                                                .ghost()
                                                .icon(Icon::new(Glyph::Copy))
                                                .tooltip("Copy value")
                                                .on_click(cx.listener({
                                                    let value = value.clone();
                                                    move |app, _, window, cx| {
                                                        app.copy_metadata_text(
                                                            value.clone(),
                                                            window,
                                                            cx,
                                                        )
                                                    }
                                                })),
                                        ),
                                )
                                .child(div().w_full().text_sm().child(value)),
                        );
                    }
                }
            }
            body = body.child(
                v_flex()
                    .relative()
                    .w(px(info_width))
                    .flex_shrink_0()
                    .h_full()
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .p_2()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .gap_2()
                            .children(copy)
                            .children(self.model_controls(row, cx))
                            .children(save_preview),
                    )
                    .child(
                        div()
                            .id(("model-facts", index))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(fields),
                    )
                    .child(self.resize_handle(Panel::ModelDetails, cx)),
            );
        }
        let page = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .on_drag_move::<Panel>(
                cx.listener(|app, event, window, cx| app.drag_panel(event, window, cx)),
            );
        #[cfg(target_os = "macos")]
        let page = page.child(self.app_title_bar(window, cx));
        Some(self.render_shell(page.child(header).child(body), window, cx))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strip_stays_in_bounds_and_keeps_selection() {
        assert_eq!(strip_range(0, 0, 5), 0..0);
        assert_eq!(strip_range(6, 20, 5), 4..9);
        assert_eq!(strip_range(19, 20, 5), 15..20);
        assert_eq!(strip_range(1, 2, 6), 0..2);
    }
    #[test]
    fn history_restores_example_and_version_changes_reset_it() {
        let mut d = Detail::default();
        d.enter(3, 2);
        d.step(-1, 4);
        assert_eq!(d.example, 0);
        d.step(5, 4);
        assert_eq!(d.example, 3);
        d.open = false;
        d.enter(3, 2);
        assert_eq!(d.example, 3);
        d.change_version(1);
        assert_eq!(d.example, 0);
        d.step(1, 3);
        d.open = false;
        d.enter(4, 1);
        assert_eq!(d.example, 0);
    }
}
