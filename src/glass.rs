//! Optional native navigation material for the Image Browser.
//!
//! The prototype is disabled by default. Non-macOS systems and unavailable or
//! accessibility-restricted native material keep the existing opaque UI.

use super::*;
use gpui_kit::{Bounds, Pixels, px, point, size};
#[cfg(target_os = "macos")]
use gpui_kit::component::ActiveTheme as _;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::NavigationGlass;

/// Intersect the requested navigation strip with the current GPUI clip.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn glass_region(
    bounds: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    width: f32,
) -> Option<Bounds<Pixels>> {
    if !width.is_finite() || width <= 0. {
        return None;
    }
    let requested = Bounds::new(
        point(bounds.origin.x, bounds.origin.y),
        size(px(width), bounds.size.height),
    );
    let clipped = requested.intersect(&visible);
    (clipped.size.width > px(0.) && clipped.size.height > px(0.)).then_some(clipped)
}

/// Convert a top-left GPUI y coordinate into the renderer's AppKit coordinate.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn native_y(renderer_height: f32, y: f32, height: f32, flipped: bool) -> f64 {
    if flipped {
        f64::from(y)
    } else {
        f64::from(renderer_height - y - height)
    }
}

#[cfg(target_os = "macos")]
impl PhotosApp {
    pub(super) fn navigation_glass_setting(
        &self,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        use gpui_kit::component::checkbox::Checkbox;
        let error = self.navigation_glass_error.clone();
        Some(
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    Checkbox::new("glass-navigation")
                        .label("Liquid Glass navigation (prototype)")
                        .checked(self.display.glass_navigation)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.toggle_navigation_glass(window, cx)
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Off by default. Uses NSGlassEffectView on macOS 26+ for the Image Browser activity rail and Sources panel. Reduce Transparency, Increase Contrast, other workspaces, and unavailable systems keep the opaque UI."),
                )
                .children(error.map(|message| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(message)
                        .into_any_element()
                }))
                .into_any_element(),
        )
    }

    pub(super) fn reset_navigation_glass(&mut self) {
        if let Some(host) = self.navigation_glass.take() {
            host.hide();
        }
        self.navigation_glass_error = None;
        self.glass_pending_active = false;
    }

    pub(super) fn toggle_navigation_glass(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.reset_navigation_glass();
        self.display.glass_navigation = !self.display.glass_navigation;
        self.display.save();
        // Transition and native work belongs to render/prepaint, not this action.
        cx.notify();
    }

    /// Width of the activity rail plus the currently visible Sources panel.
    pub(super) fn navigation_glass_width(&self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        if !self.display.glass_navigation
            || self.active_section != ai_browser::Section::Images
            || self.gallery_open()
        {
            return 0.;
        }
        let rail_progress = self.rail_progress(window, cx);
        let prefs = self.display.panels;
        let viewport_width = window.viewport_size().width.as_f32();
        let rail_width = prefs.activity_rail_width(viewport_width) * rail_progress;
        let sources_progress = gpui_kit::base::transition(
            "sources-panel-progress",
            if prefs.collapsed { 0_f32 } else { 1_f32 },
            gpui_kit::base::Transition::new(Duration::from_millis(SIDEBAR_ANIM_MS))
                .ease(ease_in_out_cubic),
            window,
            cx,
        );
        let layout = prefs.layout_with_rail(
            window.viewport_size().width.as_f32(),
            prefs.activity_rail_width(viewport_width) * rail_progress,
        );
        rail_width + layout.source_width * sources_progress
    }

    /// Reconcile native availability, window transparency, and the retained host.
    pub(super) fn update_navigation_glass(
        &mut self,
        window: &mut Window,
        _cx: &mut Context<Self>,
        width: f32,
    ) -> bool {
        let desired = width > 0.
            && self.display.glass_navigation
            && macos::system_glass_available(window);
        if desired && self.navigation_glass.is_none() && self.navigation_glass_error.is_none() {
            match macos::NavigationGlass::new(window) {
                Ok(host) => self.navigation_glass = Some(Rc::new(host)),
                Err(error) => {
                    eprintln!("Liquid Glass navigation unavailable: {error}");
                    self.navigation_glass_error = Some(error);
                }
            }
        }
        let active = desired
            && self.navigation_glass.is_some()
            && self.navigation_glass_error.is_none();
        if !active
            && let Some(host) = self.navigation_glass.take()
        {
            host.hide();
        }
        self.glass_pending_active = active;
        active
    }

    pub(super) fn navigation_glass_is_active(&self) -> bool {
        self.glass_pending_active
    }

    /// Override the presentation plugin's opaque root surface while the native
    /// underlay is active. Root instance styles refine plugin defaults, so this
    /// preserves every other root style and restores the original theme surface
    /// when Glass is disabled.
    pub(super) fn update_navigation_glass_root(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        active: bool,
    ) {
        if self.glass_root_active.get() == active {
            return;
        }
        let Some(root) = window.root::<gpui_kit::base::Root>().flatten() else {
            return;
        };
        self.glass_root_active.set(active);
        root.update(cx, |root, cx| {
            use gpui_kit::{Refineable as _, Styled as _};
            let background = if active {
                cx.theme().transparent.into()
            } else {
                cx.theme().tokens.background
            };
            root.style()
                .refine(&gpui_kit::StyleRefinement::default().bg(background));
            cx.notify();
        });
    }

    /// A non-interactive, full-window geometry canvas. It is inserted before
    /// the workspace so it cannot intercept pointer input.
    pub(super) fn navigation_glass_element(
        &self,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let host = self.navigation_glass.clone();
        let window_active = self.glass_window_active.clone();
        let pending_active = self.glass_pending_active;
        let entity_id = cx.entity().entity_id();
        Some(
            gpui_kit::canvas(
                |bounds, window, _| bounds.intersect(&window.content_mask().bounds),
                move |bounds, visible, window, cx| {
                    if window_active.get() != pending_active {
                        // GPUI permits transparency changes during paint, not from
                        // the settings action or render-tree construction.
                        window.set_background_appearance(if pending_active {
                            gpui_kit::WindowBackgroundAppearance::Transparent
                        } else {
                            gpui_kit::WindowBackgroundAppearance::Opaque
                        });
                        window_active.set(pending_active);
                        cx.notify(entity_id);
                    }
                    if let Some(host) = &host {
                        let dark = cx.theme().mode.is_dark();
                        host.update(bounds, visible, width, dark);
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }
}

#[cfg(not(target_os = "macos"))]
impl PhotosApp {
    pub(super) fn navigation_glass_setting(
        &self,
        _cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        None
    }

    pub(super) fn navigation_glass_element(
        &self,
        _width: f32,
        _cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    #[test]
    fn glass_region_clips_to_the_visible_strip() {
        let region = glass_region(bounds(0., 0., 800., 600.), bounds(0., 0., 800., 600.), 240.)
            .unwrap();
        assert_eq!(region.size.width, px(240.));
        assert_eq!(region.size.height, px(600.));
        let clipped = glass_region(
            bounds(0., 0., 800., 600.),
            bounds(100., 50., 100., 100.),
            240.,
        )
        .unwrap();
        assert_eq!(clipped.origin.x, px(100.));
        assert_eq!(clipped.origin.y, px(50.));
        assert_eq!(clipped.size.width, px(100.));
        assert_eq!(clipped.size.height, px(100.));
        assert!(glass_region(bounds(0., 0., 800., 600.), bounds(0., 0., 800., 600.), 0.).is_none());
    }

    #[test]
    fn native_y_handles_both_appkit_coordinate_directions() {
        assert_eq!(native_y(800., 20., 100., true), 20.);
        assert_eq!(native_y(800., 20., 100., false), 680.);
    }
}
