//! Shared application chrome. Viewers and modal dialogs stay above the entire shell.
use std::time::Duration;

use super::{OpenSettings, PhotosApp, ToggleActivityBar, ToggleMetadata, ToggleSidebar, UserGuide};
use crate::panels;
use gpui_kit::component::animation::ease_in_out_cubic;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{Context, IntoElement, ParentElement, Styled, Window, div, px};
#[cfg(target_os = "macos")]
use gpui_kit::{InteractiveElement as _, StatefulInteractiveElement as _};

// Match GPUI's native traffic-light allowance on Mac. Elsewhere the OS
// title bar is outside the workspace, so the compact rail needs no inset.
#[cfg(target_os = "macos")]
pub const RAIL_WIDTH: f32 = 80.;
#[cfg(not(target_os = "macos"))]
pub const RAIL_WIDTH: f32 = 52.;
pub const MIN_WINDOW_WIDTH: f32 = RAIL_WIDTH + 428.;

pub(super) const TITLE_HEIGHT: f32 = if cfg!(target_os = "macos") { 51. } else { 0. };

#[cfg(target_os = "macos")]
pub fn window_options() -> gpui_kit::WindowOptions {
    use gpui_kit::component::TitleBar;
    gpui_kit::WindowOptions {
        titlebar: Some(gpui_kit::TitlebarOptions {
            traffic_light_position: Some(gpui_kit::point(px(12.), px((TITLE_HEIGHT - 14.) / 2.))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

#[cfg(not(target_os = "macos"))]
pub fn window_options() -> gpui_kit::WindowOptions {
    gpui_kit::WindowOptions::default()
}

impl PhotosApp {
    pub(super) fn toggle_activity_bar(&mut self, cx: &mut Context<Self>) {
        self.display.panels.hide_activity = !self.display.panels.hide_activity;
        self.display.save();
        self.reveal_selection = true;
        cx.notify();
    }

    pub(super) fn activity_toggle(&self, cx: &Context<Self>) -> Button {
        self.activity_toggle_sized(false, cx)
    }

    fn title_bar_icon(icon: IconName) -> Icon {
        Icon::new(icon).with_size(px(22.))
    }

    fn activity_toggle_sized(&self, large: bool, cx: &Context<Self>) -> Button {
        let (label, icon) = if self.display.panels.hide_activity {
            ("Show activity bar", IconName::PanelLeftOpen)
        } else {
            ("Hide activity bar", IconName::PanelLeftClose)
        };
        let button = if large {
            // Keep the 36 px hit target but match the rail's 22 px glyph.
            Button::new("toggle-activity-bar")
                .ghost()
                .with_size(px(36.))
                .rounded(px(9.))
                .child(Self::title_bar_icon(icon))
                .size(px(36.))
        } else {
            Button::new("toggle-activity-bar")
                .ghost()
                .small()
                .icon(Icon::new(icon))
        };
        button
            .accessibility_label(label)
            .tooltip_with_action(label, &ToggleActivityBar, None)
            .on_click(cx.listener(|app, _, _, cx| app.toggle_activity_bar(cx)))
    }

    pub(super) fn appearance_toggle(&self, cx: &Context<Self>) -> Button {
        let (label, icon) = if cx.theme().mode.is_dark() {
            ("Switch to light mode", IconName::Sun)
        } else {
            ("Switch to dark mode", IconName::Moon)
        };
        Button::new("toggle-appearance")
            .ghost()
            .w(px(36.))
            .h(px(36.))
            .rounded(px(8.))
            .icon(Icon::new(icon).with_size(px(20.)))
            .accessibility_label(label)
            .tooltip_with_action(label, &super::ToggleAppearance, None)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(super::ToggleAppearance), cx))
    }

    pub(super) fn rail_progress(&self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        gpui_kit::base::transition(
            "activity-rail-progress",
            if self.display.panels.hide_activity { 0_f32 } else { 1_f32 },
            gpui_kit::base::Transition::new(Duration::from_millis(180))
                .ease(ease_in_out_cubic),
            window,
            cx,
        )
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn metadata_toggle(&self, inspector: bool, cx: &Context<Self>) -> Button {
        self.metadata_toggle_sized(inspector, false, cx)
    }

    fn metadata_toggle_sized(&self, inspector: bool, large: bool, cx: &Context<Self>) -> Button {
        let (icon, label) = if inspector {
            (IconName::PanelRightClose, "Hide properties")
        } else {
            (IconName::PanelRightOpen, "Show properties")
        };
        let button = if large {
            Button::new("toolbar-toggle-metadata")
                .ghost()
                .with_size(px(36.))
                .rounded(px(9.))
                .child(Self::title_bar_icon(icon))
                .size(px(36.))
        } else {
            Button::new("toolbar-toggle-metadata")
                .ghost()
                .small()
                .icon(Icon::new(icon))
        };
        button
            .tooltip_with_action(label, &ToggleMetadata, None)
            .on_click(cx.listener(|app, _, window, cx| app.toggle_inspector(window, cx)))
    }

    // Keep Toolbar outside TitleBar: Toolbar consumes even blank mouse presses,
    // preventing GPUI from initiating a native window move.
    #[cfg(target_os = "macos")]
    pub(super) fn app_title_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.app_title_bar_with_inspector(None, window, cx)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn app_title_bar_with_inspector(
        &self,
        inspector: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // When the rail collapses the traffic lights still occupy the same
        // space; track the animated rail width so the title moves smoothly
        // while the rail's divider slides left underneath the lights.
        let rail_progress = self.rail_progress(window, cx);
        let inset = RAIL_WIDTH - RAIL_WIDTH * rail_progress;
        let glass_active = self.navigation_glass_is_active();
        let title_bar = gpui_kit::component::TitleBar::new()
            .pl(px(inset + 4.))
            .pr_0()
            .h(px(TITLE_HEIGHT))
            .flex_shrink_0()
            .child(
                div()
                    .id("titlebar-activity-guard")
                    .flex()
                    .items_center()
                    // Stop double-clicks on the toggle from reaching TitleBar's
                    // zoom-on-double-click handler.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.activity_toggle_sized(true, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .text_center()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(super::APP_NAME),
            )
            .child(
                h_flex()
                    .w(px(RAIL_WIDTH + 32.))
                    .pr_1()
                    .justify_end()
                    .children(inspector.map(|visible| {
                        div()
                            .id("titlebar-metadata-guard")
                            .flex()
                            .items_center()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(self.metadata_toggle_sized(visible, true, cx))
                    })),
            );
        if glass_active {
            title_bar.bg(cx.theme().transparent)
        } else {
            title_bar
        }
    }

    pub(super) fn toggle_inspector(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.gallery_open() {
            self.toggle_gallery_inspector(cx);
            return;
        }
        let width = window.viewport_size().width.as_f32();
        panels::toggle_inspector_preferences(
            &mut self.display.panels,
            width,
            &mut self.inspector_auto_opened,
        );
        self.display.save();
        cx.notify();
    }

    pub(super) fn toggle_sources(&mut self, cx: &mut Context<Self>) {
        panels::toggle_sources_preferences(
            &mut self.display.panels,
            &mut self.inspector_auto_opened,
        );
        self.display.save();
        cx.notify();
    }

    pub(super) fn show_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_prompt.is_none() && !self.settings_open {
            self.guide_open = true;
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
    }

    fn activity_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        #[cfg(target_os = "macos")]
        let glass_active = self.navigation_glass_is_active();
        #[cfg(not(target_os = "macos"))]
        let glass_active = false;
        let hint = if self.display.panels.collapsed {
            "Image Browser — show sources"
        } else {
            "Image Browser — hide sources"
        };
        let button = |id: &'static str, icon: IconName, name: &'static str| {
            Button::new(id)
                .ghost()
                .w(px(36.))
                .h(px(36.))
                .rounded(px(8.))
                .icon(Icon::new(icon).with_size(px(22.)))
                .accessibility_label(name)
        };
        v_flex()
            .w(px(RAIL_WIDTH))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .pt(px(TITLE_HEIGHT + 2.))
            .pb_2()
            .gap_1()
            .bg(if glass_active { cx.theme().transparent } else { cx.theme().background })
            .child(
                div()
                    .rounded(px(8.))
                    .bg(if self.active_section == super::ai_browser::Section::Images {
                        cx.theme().secondary
                    } else {
                        cx.theme().transparent
                    })
                    .child(
                        button("workspace-images", IconName::Images, hint)
                            .tooltip_with_action(hint, &ToggleSidebar, None)
                            .on_click(cx.listener(|app, _, _, cx| app.switch_to_images(cx))),
                    ),
            )
            .child(
                div()
                    .rounded(px(8.))
                    .bg(if self.active_section == super::ai_browser::Section::AiBrowser {
                        cx.theme().secondary
                    } else {
                        cx.theme().transparent
                    })
                    .child(
                        button("workspace-ai", IconName::Sparkles, "AI Browser")
                            .tooltip("AI Browser — CivitAI downloads")
                            .on_click(cx.listener(|app, _, _, cx| app.select_ai_browser(cx))),
                    ),
            )
            .child(
                div()
                    .rounded(px(8.))
                    .bg(if self.active_section == super::ai_browser::Section::People {
                        cx.theme().secondary
                    } else {
                        cx.theme().transparent
                    })
                    .child(
                        button("workspace-people", IconName::User, "People")
                            .tooltip("People — local face recognition")
                            .on_click(cx.listener(|app, _, window, cx| app.select_people(window, cx))),
                    ),
            )
            .child(div().flex_1())
            .child(
                button("activity-settings", IconName::Settings, "Settings")
                    .tooltip_with_action("Settings", &OpenSettings, None)
                    .on_click(cx.listener(|app, _, window, cx| app.show_settings(window, cx))),
            )
            .child(
                button("activity-help", IconName::CircleQuestionMark, "User Guide")
                    .tooltip_with_action("User Guide", &UserGuide, None)
                    .on_click(cx.listener(|app, _, window, cx| app.show_guide(window, cx))),
            )
            .child(self.appearance_toggle(cx))
    }

    pub(super) fn render_shell(
        &self,
        workspace: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let rail_progress = self.rail_progress(window, cx);
        let rail_width = RAIL_WIDTH * rail_progress;
        let show_rail = !self.display.panels.hide_activity || rail_progress > 0.001;
        #[cfg(target_os = "macos")]
        let glass_active = self.navigation_glass_is_active();
        #[cfg(not(target_os = "macos"))]
        let glass_active = false;
        h_flex()
            .size_full()
            .items_stretch()
            .children(show_rail.then(|| {
                div()
                    .relative()
                    .w(px(rail_width))
                    .h_full()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .bg(if glass_active { cx.theme().transparent } else { cx.theme().background })
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left(px(rail_width - RAIL_WIDTH))
                            .w(px(RAIL_WIDTH))
                            .h_full()
                            .child(self.activity_bar(cx)),
                    )
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(workspace),
            )
            .into_any_element()
    }
}
