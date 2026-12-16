//! Image Browser settings and the corresponding quick display menu.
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

    pub(super) fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_prompt.is_some() {
            return;
        }
        self.settings_open = true;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn render_settings(
        &self,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.settings_open {
            return None;
        }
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
        let body = v_flex()
            .id("browser-settings-body")
            .min_h_0()
            .overflow_y_scroll()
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
            .child(checkbox(
                "Put search and sort on a second bar",
                |p| &mut p.separate_search,
            ))
            .child(heading("Thumbnails"))
            .child(self.grid_zoom_controls(false, cx))
            .children(GRID_OPTIONS.map(|(label, field)| checkbox(label, field)));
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
                    .child("Settings · Image Browser"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Changes are saved automatically for folders and vaults."),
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
                                app.display = DisplayOptions::default();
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
