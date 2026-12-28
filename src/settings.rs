//! Workspace settings and the Image Browser quick display menu.
use super::*;
use gpui_kit::component::checkbox::Checkbox;

type Field = fn(&mut DisplayOptions) -> &mut bool;
pub(super) const GRID_OPTIONS: [(&str, Field); 6] = [
    ("Show filenames", |p| &mut p.filenames),
    ("Show file extensions", |p| &mut p.extensions),
    ("Show format badges", |p| &mut p.formats),
    ("Show AI indicators", |p| &mut p.ai),
    ("Show location indicators", |p| &mut p.gps),
    ("Fit thumbnails without cropping", |p| &mut p.fit),
];

impl PhotosApp {
    pub(super) fn toggle_display(&mut self, field: Field, cx: &mut Context<Self>) {
        let old_height = self.label_height();
        let flag = field(&mut self.display);
        *flag = !*flag;
        self.display.save();
        if old_height != self.label_height() {
            self.rebuild_row_sizes();
            self.reveal_selection = true;
        }
        cx.notify();
    }

    pub(super) fn toggle_activity_names(&mut self, cx: &mut Context<Self>) {
        self.display.panels.hide_activity_names = !self.display.panels.hide_activity_names;
        self.display.save();
        self.rebuild_row_sizes();
        self.reveal_selection = true;
        cx.notify();
    }

    pub(super) fn toggle_auto_compact_activity_names(&mut self, cx: &mut Context<Self>) {
        self.display.panels.auto_compact_activity_names =
            !self.display.panels.auto_compact_activity_names;
        self.display.save();
        self.rebuild_row_sizes();
        self.reveal_selection = true;
        cx.notify();
    }

    pub(super) fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_prompt.is_some() {
            return;
        }
        self.settings_ai =
            !edition::is_store() && self.active_section == ai_browser::Section::AiBrowser;
        self.settings_open = true;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.refresh_ai_if_visible(cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn render_settings(
        &self,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.settings_open {
            return None;
        }
        let clock_progress =
            clock::roll_progress("settings-clock-roll", self.display.clock_24h, window, cx);
        let checkbox = |label: &'static str, field: Field| {
            let mut options = self.display;
            Checkbox::new(label)
                .label(label)
                .checked(*field(&mut options))
                .on_click(cx.listener(move |app, _, _, cx| app.toggle_display(field, cx)))
        };
        let heading = |title: &'static str| {
            div()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(title)
        };
        let face_status = faces::backend_status_cached();
        let face_env = face_status.requested_label();
        let face_runtime = face_status.runtime_label();
        let face_detector = face_status.detector;
        let face_embedder = face_status.embedder;
        let face_runtime_error = face_status.runtime_error.clone();
        let face_row = |name: &'static str, value: String| {
            h_flex()
                .w_full()
                .items_start()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(name),
                )
                .child(
                    div()
                        .flex_1()
                        .text_xs()
                        .text_right()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(value),
                )
        };
        let body = if self.settings_ai {
            use ai_search::{Ratings, Site};
            let ratings = self.display.ai_ratings;
            let site = self.display.ai_site;
            let note = |s: &'static str| {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(s)
            };
            let sites = TabBar::new("settings-site")
                .segmented()
                .selected_index(usize::from(site == Site::Com))
                .on_click(cx.listener(|app, ix: &usize, _, cx| {
                    let site = if *ix == 0 { Site::Red } else { Site::Com };
                    app.change_ai_preferences(site, app.display.ai_ratings, cx);
                }))
                .child(Tab::new().label(Site::Red.host()))
                .child(Tab::new().label(Site::Com.host()));
            let levels = Ratings::LEVELS.map(|(bit, label)| {
                Checkbox::new(label)
                    .label(label)
                    .checked(ratings.contains(bit))
                    .disabled(ratings == Ratings::from(bit))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.change_ai_preferences(
                            app.display.ai_site,
                            app.display.ai_ratings.toggle(bit),
                            cx,
                        );
                    }))
            });
            let presets =
                [("PG only", Ratings::PG), ("NSFW only", Ratings::NSFW)].map(|(name, value)| {
                    Button::new(name)
                        .small()
                        .outline()
                        .label(name)
                        .disabled(value == ratings)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.change_ai_preferences(app.display.ai_site, value, cx)
                        }))
                });
            v_flex()
                .id("ai-settings-body")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.settings_scroll_handle)
                .scrollbar(&self.settings_scroll_handle, ScrollbarAxis::Vertical)
                .gap_3()
                .py_2()
                .child(heading("Catalogue site"))
                .child(sites)
                .child(note("Switching sites repeats the current search there when browsing resumes."))
                .child(heading("Images and Videos · Content ratings"))
                .child(note("Select one or more ratings. R, X and XXX are for adults only. Civitai’s access limits still apply."))
                .children(levels)
                .child(h_flex().gap_2().children(presets))
                .child(note("Model previews stay PG. The folder downloader has separate content rules and uses civitai.com."))
        } else {
            v_flex()
                .id("browser-settings-body")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.settings_scroll_handle)
                .scrollbar(&self.settings_scroll_handle, ScrollbarAxis::Vertical)
                .gap_3()
                .py_2()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(heading("Layout"))
                        .child(
                            Button::new("restore-layout")
                                .ghost()
                                .small()
                                .label("Restore Default Layout")
                                .tooltip("Reset side panels and toolbar only")
                                .on_click(cx.listener(|app, _, _, cx| app.restore_layout(cx))),
                        ),
                )
                .child(checkbox("Put search and sort on a second bar", |p| {
                    &mut p.separate_search
                }))
                .child(
                    Checkbox::new("hide-activity-names")
                        .label("Hide activity names")
                        .checked(self.display.panels.hide_activity_names)
                        .on_click(cx.listener(|app, _, _, cx| app.toggle_activity_names(cx))),
                )
                .child(
                    Checkbox::new("auto-compact-activity-names")
                        .label("Automatically hide names on narrow windows")
                        .checked(self.display.panels.auto_compact_activity_names)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.toggle_auto_compact_activity_names(cx);
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Names are shown by default. Hide them manually or automatically below 1000 px. Disable automatic mode to keep labels at any width."),
                )
                .children(self.navigation_glass_setting(cx))
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(heading("Time format"))
                        .child(
                            // The real times are dimmed behind this window.
                            clock::roll(
                                [false, true].map(|h24| clock::format_hour(14, h24)),
                                clock_progress,
                                14.,
                                20.,
                                clock::Align::Right,
                                window,
                            )
                            .text_color(cx.theme().blue),
                        ),
                )
                .child(
                    TabBar::new("settings-clock")
                        .segmented()
                        .selected_index(usize::from(self.display.clock_24h))
                        .on_click(cx.listener(|app, ix: &usize, _, cx| {
                            app.display.clock_24h = *ix == 1;
                            app.display.save();
                            cx.notify();
                        }))
                        .child(Tab::new().label("12-hour"))
                        .child(Tab::new().label("24-hour")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Used in Insights and for file dates in the side panel."),
                )
                .child(heading("Thumbnails"))
                .child(self.grid_zoom_controls(false, cx))
                .children(GRID_OPTIONS.map(|(label, field)| checkbox(label, field)))
                .child(
                    Checkbox::new("show-hidden-images")
                        .label("Show hidden images")
                        .checked(self.display.show_hidden)
                        .on_click(cx.listener(|app, _, _, cx| app.toggle_show_hidden(cx))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Hidden images stay in their folder or encrypted vault. Hiding never deletes the original."),
                )
                .child(checkbox(
                    "Show face boxes in the gallery (B)",
                    |p| &mut p.face_overlays,
                ))
                .child(heading("Face recognition"))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Faces are detected and matched locally on this computer using YuNet + SFace via ONNX Runtime. Nothing is uploaded. Folder scans store embeddings in a local SQLite index; vault face bundles stay encrypted inside .pvlib and are loaded only while unlocked."),
                )
                .child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .p_2()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(face_row("ASSETVAULT_FACE_BACKEND", face_env))
                        .child(face_row("Detector", face_detector.to_string()))
                        .child(face_row("Embedder", face_embedder.to_string()))
                        .child(face_row("ONNX Runtime", face_runtime))
                        .children(face_runtime_error.map(|error| {
                            div()
                                .text_xs()
                                .text_color(gpui_kit::rgb(0xb45309))
                                .child(error)
                        }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Read at startup. Set ASSETVAULT_FACE_BACKEND to auto, cpu, gpu or ane before launching PrismVault; restart to apply changes."),
                        ),
                )
                .child(
                    Button::new("settings-open-people")
                        .outline()
                        .small()
                        .icon(Icon::new(IconName::User))
                        .label("Open People")
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.dismiss_settings(window, cx);
                            app.select_people(window, cx);
                        })),
                )
                .child(heading("Updates"))
                .child(self.update_settings_ui(cx))
        };
        let card = v_flex()
            .id("browser-settings-card")
            .w(px(428.))
            .max_h(px(height - 32.))
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .p_4()
            .gap_3()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .children((!edition::is_store()).then(|| {
                TabBar::new("settings-workspace")
                    .segmented()
                    .selected_index(usize::from(self.settings_ai))
                    .on_click(cx.listener(|app, ix: &usize, _, cx| {
                        app.settings_ai = *ix == 1;
                        cx.notify();
                    }))
                    .child(Tab::new().label("Image Browser"))
                    .child(Tab::new().label("AI Browser"))
            }))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Changes are saved automatically. Scroll for more options ↓."),
            )
            .child(body)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .flex_shrink_0()
                    .child(
                        Button::new("restore-browser-defaults")
                            .ghost()
                            .small()
                            .label("Restore Defaults")
                            .on_click(cx.listener(|app, _, window, cx| {
                                if app.settings_ai {
                                    app.change_ai_preferences(
                                        Default::default(),
                                        Default::default(),
                                        cx,
                                    );
                                    return;
                                }
                                app.display = DisplayOptions {
                                    model_size: app.display.model_size,
                                    ai_site: app.display.ai_site,
                                    ai_ratings: app.display.ai_ratings,
                                    activity_height: app.display.activity_height,
                                    model_detail_size: app.display.model_detail_size,
                                    ..DisplayOptions::default()
                                };
                                app.inspector_auto_opened = false;
                                #[cfg(target_os = "macos")]
                                app.reset_navigation_glass();
                                app.rebuild_row_sizes();
                                app.reveal_selection = true;
                                app.set_card_size(DEFAULT_SIZE, window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("settings-done")
                            .primary()
                            .small()
                            .label("Done")
                            .on_click(
                                cx.listener(|app, _, window, cx| app.dismiss_settings(window, cx)),
                            ),
                    ),
            );
        Some(
            div()
                .id("settings-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::rgba(0x00000080))
                .on_click(cx.listener(|app, _, window, cx| app.dismiss_settings(window, cx)))
                .child(card)
                .into_any_element(),
        )
    }
}
