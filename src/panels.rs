//! Image Browser side panels. Store desired widths separately from viewport constraints.
use super::{
    META_PANEL_WIDTH, PhotosApp, SIDEBAR_WIDTH,
    shell::{LABELED_RAIL_WIDTH, RAIL_WIDTH},
};
use gpui_kit::component::resizable::{HandleEdge, resize_handle};
use gpui_kit::{
    AppContext, Axis, Context, IntoElement, Render, Window, base::InteractiveElementExt as _, div,
};
use serde::{Deserialize, Serialize};

const MIN_SOURCES: f32 = 140.;
const MIN_INSPECTOR: f32 = 260.;
const GRID_PADDING: f32 = 24.;
const MIN_GRID: f32 = 120.;
/// Below this viewport width the inspector yields space to the media grid.
/// The inspector button still opens it manually as a sources/inspector swap.
const AUTO_INSPECTOR_MAX_WIDTH: f32 = 1000.;
pub(crate) const AUTO_COMPACT_ACTIVITY_NAMES_MAX_WIDTH: f32 = 1000.;

/// Keep media cards near a comfortable 140 px before adding another column.
/// The offline Model Library deliberately does not use this helper.
pub fn responsive_grid_columns(grid_width: f32) -> usize {
    const TARGET_CELL: f32 = 140.;
    const GAP: f32 = 8.;
    if grid_width < 3. * TARGET_CELL + 2. * GAP {
        2
    } else if grid_width < 4. * TARGET_CELL + 3. * GAP {
        3
    } else if grid_width < 5. * TARGET_CELL + 4. * GAP {
        4
    } else {
        5
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct PanelPreferences {
    pub sources: f32,
    pub inspector: f32,
    pub hide_activity: bool,
    /// Keep the compact icon-only rail instead of showing activity names.
    pub hide_activity_names: bool,
    /// Automatically use the compact rail below the narrow-window threshold.
    pub auto_compact_activity_names: bool,
    pub collapsed: bool,
    pub show_inspector: bool,
    /// Session-only manual inspector opening at a narrow viewport.
    #[serde(skip)]
    pub inspector_overlay: bool,
}

impl Default for PanelPreferences {
    fn default() -> Self {
        Self {
            sources: SIDEBAR_WIDTH,
            inspector: META_PANEL_WIDTH,
            hide_activity: false,
            hide_activity_names: false,
            auto_compact_activity_names: true,
            collapsed: false,
            show_inspector: true,
            inspector_overlay: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub width: f32,
    pub inspector: bool,
    pub grid_width: f32,
    pub source_width: f32,
    pub inspector_width: f32,
}

impl Layout {
    /// Card width fills the available grid width continuously as panels,
    /// responsive column count, and window width change.
    pub fn fixed_grid_metrics(&self, cols: usize, gap: f32) -> (f32, f32) {
        let cols = cols.max(1) as f32;
        let cell = ((self.grid_width - (cols - 1.) * gap) / cols).max(1.);
        let used = cols * cell + (cols - 1.) * gap;
        let inset = ((self.grid_width + GRID_PADDING - used) / 2.)
            .floor()
            .max(0.);
        (cell, inset)
    }
}

impl PanelPreferences {
    pub fn normalize(&mut self) {
        self.sources = self.sources.round().clamp(MIN_SOURCES, 420.);
        self.inspector = self.inspector.round().clamp(MIN_INSPECTOR, 600.);
    }

    pub fn activity_names_hidden(self, viewport: f32) -> bool {
        self.hide_activity_names
            || (self.auto_compact_activity_names
                && viewport < AUTO_COMPACT_ACTIVITY_NAMES_MAX_WIDTH)
    }

    /// Selected width used by the animated shell, including while hiding.
    pub fn activity_rail_width(self, viewport: f32) -> f32 {
        if self.activity_names_hidden(viewport) {
            RAIL_WIDTH
        } else {
            LABELED_RAIL_WIDTH
        }
    }

    pub fn rail_width(self, viewport: f32) -> f32 {
        if self.hide_activity {
            0.
        } else {
            self.activity_rail_width(viewport)
        }
    }

    pub fn layout(self, viewport: f32) -> Layout {
        self.layout_with_rail(viewport, self.rail_width(viewport))
    }

    /// Layout using an explicit (possibly animated) activity-rail width.
    pub fn layout_with_rail(self, viewport: f32, rail_width: f32) -> Layout {
        let width = viewport - rail_width;
        let budget = width - GRID_PADDING - MIN_GRID;
        let inspector = self.show_inspector
            && (self.inspector_overlay
                || (viewport >= AUTO_INSPECTOR_MAX_WIDTH && budget >= MIN_SOURCES + MIN_INSPECTOR));
        let reserve = if inspector { MIN_INSPECTOR } else { 0. };
        let source_width = self.sources.min((budget - reserve).max(MIN_SOURCES));
        let occupied = if self.collapsed { 0. } else { source_width };
        let inspector_width = self.inspector.min((budget - occupied).max(MIN_INSPECTOR));
        let grid_width =
            width - GRID_PADDING - occupied - if inspector { inspector_width } else { 0. };
        Layout {
            width,
            inspector,
            grid_width,
            source_width,
            inspector_width,
        }
    }

    fn drag(&mut self, side: Side, viewport: f32, x: f32) {
        let layout = self.layout(viewport);
        let spare = layout.grid_width - MIN_GRID;
        match side {
            Side::Sources => {
                self.sources = (x - self.rail_width(viewport)).min(layout.source_width + spare)
            }
            Side::Inspector => self.inspector = (viewport - x).min(layout.inspector_width + spare),
        }
        self.normalize();
    }
}

/// Toggle the inspector while remembering whether sources were hidden only
/// to make room for a temporary narrow-window inspector.
pub fn toggle_inspector_preferences(
    prefs: &mut PanelPreferences,
    viewport: f32,
    auto_opened: &mut bool,
) {
    if prefs.layout(viewport).inspector {
        prefs.show_inspector = false;
        prefs.inspector_overlay = false;
        if *auto_opened {
            prefs.collapsed = false;
            *auto_opened = false;
        }
    } else {
        prefs.show_inspector = true;
        if !prefs.layout(viewport).inspector {
            // Only restore Sources later if this toggle hid them temporarily.
            *auto_opened = !prefs.collapsed;
            prefs.collapsed = true;
            prefs.inspector_overlay = true;
        }
    }
}

/// Reveal Sources after an explicit open/add action and cancel any temporary
/// narrow-window inspector displacement.
pub fn reveal_sources_preferences(prefs: &mut PanelPreferences, auto_opened: &mut bool) {
    prefs.collapsed = false;
    prefs.inspector_overlay = false;
    *auto_opened = false;
}

/// An explicit sources choice cancels any temporary inspector swap.
pub fn toggle_sources_preferences(prefs: &mut PanelPreferences, auto_opened: &mut bool) {
    prefs.collapsed = !prefs.collapsed;
    prefs.inspector_overlay = false;
    *auto_opened = false;
}

pub const STRIP_PADDING: f32 = 20.;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct GallerySize {
    pub thumbnail: f32,
    pub inspector: f32,
}

impl Default for GallerySize {
    fn default() -> Self {
        Self {
            thumbnail: 72.,
            inspector: META_PANEL_WIDTH,
        }
    }
}

impl GallerySize {
    pub fn normalize(&mut self) {
        self.thumbnail = self.thumbnail.round().clamp(48., 160.);
        self.inspector = self.inspector.round().clamp(MIN_INSPECTOR, 600.);
    }

    pub fn constrained(self, width: f32, height: f32) -> Self {
        Self {
            inspector: self.inspector.min((width - 200.).max(MIN_INSPECTOR)),
            thumbnail: self.thumbnail.min((height - 240. - STRIP_PADDING).max(48.)),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Side {
    Sources,
    Inspector,
}

#[derive(Clone, Copy)]
pub(super) enum Panel {
    Grid(Side),
    Gallery,
    Filmstrip,
    ModelDetails,
    ModelStrip,
    Activity,
}

// GPUI moves this empty preview; the actual panel is resized in place.
impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl PhotosApp {
    pub(super) fn restore_layout(&mut self, cx: &mut Context<Self>) {
        self.inspector_auto_opened = false;
        #[cfg(target_os = "macos")]
        self.reset_navigation_glass();
        self.display.restore_layout();
        self.display.save();
        self.reveal_selection = true;
        cx.notify();
    }

    pub(super) fn resize_handle(&self, panel: Panel, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let (id, edge) = match panel {
            Panel::Grid(Side::Sources) => ("resize-sources", HandleEdge::Trailing),
            Panel::Grid(Side::Inspector) => ("resize-inspector", HandleEdge::Leading),
            Panel::Gallery => ("resize-gallery", HandleEdge::Leading),
            Panel::Filmstrip => ("resize-filmstrip", HandleEdge::Leading),
            Panel::ModelDetails => ("resize-model-details", HandleEdge::Leading),
            Panel::ModelStrip => ("resize-model-strip", HandleEdge::Leading),
            Panel::Activity => ("resize-activity", HandleEdge::Leading),
        };
        let weak = cx.entity().downgrade();
        let reveal_grid = matches!(panel, Panel::Grid(_) | Panel::Gallery | Panel::Filmstrip);
        let axis = if matches!(
            panel,
            Panel::Filmstrip | Panel::ModelStrip | Panel::Activity
        ) {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        resize_handle(id, axis)
            .inside(edge)
            .on_double_click(cx.listener(move |app, _, _, cx| {
                match panel {
                    Panel::Activity => {
                        app.display.activity_height = crate::activity::DEFAULT_HEIGHT
                    }
                    Panel::Grid(Side::Sources) => app.display.panels.sources = SIDEBAR_WIDTH,
                    Panel::Grid(Side::Inspector) => app.display.panels.inspector = META_PANEL_WIDTH,
                    Panel::ModelDetails => {
                        app.display.model_detail_size.inspector = META_PANEL_WIDTH
                    }
                    Panel::ModelStrip => {
                        app.display.model_detail_size.thumbnail = GallerySize::default().thumbnail
                    }
                    Panel::Gallery => app.display.gallery_size.inspector = META_PANEL_WIDTH,
                    Panel::Filmstrip => {
                        app.display.gallery_size.thumbnail = GallerySize::default().thumbnail
                    }
                }
                app.display.save();
                if reveal_grid {
                    app.reveal_selection = true;
                }
                cx.notify();
            }))
            .on_drag(panel, move |drag, _, _, cx| {
                let weak = weak.clone();
                cx.new(|cx| {
                    // Only write once the drag has ended, never on every mouse move.
                    cx.on_release(move |_, cx| {
                        weak.update(cx, |app, cx| {
                            app.display.save();
                            if reveal_grid {
                                app.reveal_selection = true;
                            }
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                    *drag
                })
            })
            .into_any_element()
    }

    pub(super) fn drag_panel(
        &mut self,
        event: &gpui_kit::DragMoveEvent<Panel>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.display;
        let vp = window.viewport_size();
        let (w, h) = (vp.width.as_f32(), vp.height.as_f32());
        let p = event.event.position;
        let panel = *event.drag(cx);
        let (size, w) = if matches!(panel, Panel::ModelDetails | Panel::ModelStrip) {
            (
                &mut self.display.model_detail_size,
                w - self.display.panels.rail_width(w),
            )
        } else {
            (&mut self.display.gallery_size, w)
        };
        match panel {
            Panel::Activity => {
                let offset = if self.ai_browser.show_downloads
                    && self.active_section == crate::ai_browser::Section::AiBrowser
                {
                    0.
                } else {
                    32.
                };
                self.display.activity_height =
                    crate::activity::height(h - p.y.as_f32() - offset, h);
            }
            Panel::Grid(side) => self.display.panels.drag(side, w, p.x.as_f32()),
            Panel::Gallery | Panel::ModelDetails => {
                size.inspector = vp.width.as_f32() - p.x.as_f32();
                size.inspector = size.constrained(w, h).inspector;
            }
            Panel::Filmstrip | Panel::ModelStrip => {
                size.thumbnail = h - p.y.as_f32() - STRIP_PADDING;
                size.thumbnail = size.constrained(w, h).thumbnail;
            }
        }
        size.normalize();
        if before != self.display {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::MIN_WINDOW_WIDTH;

    fn compact_preferences() -> PanelPreferences {
        PanelPreferences {
            hide_activity_names: true,
            ..Default::default()
        }
    }

    #[test]
    fn gallery_dimensions_keep_preferences_when_viewport_shrinks() {
        let mut size = GallerySize {
            thumbnail: 999.,
            inspector: 999.,
        };
        size.normalize();
        let narrow = size.constrained(500., 360.);
        assert_eq!((narrow.thumbnail, narrow.inspector), (100., 300.));
        assert_eq!((size.thumbnail, size.inspector), (160., 600.));
        assert_eq!(size.constrained(1200., 800.), size);
    }

    #[test]
    fn grid_counts_only_internal_gaps_and_centres_complete_rows() {
        let prefs = compact_preferences();
        let viewport = RAIL_WIDTH + SIDEBAR_WIDTH + META_PANEL_WIDTH + 660.;
        let layout = prefs.layout(viewport);
        let (w1, inset1) = layout.fixed_grid_metrics(5, 8.);
        let wider = prefs.layout(viewport + 80.);
        let (w2, inset2) = wider.fixed_grid_metrics(5, 8.);
        assert!(w2 > w1);
        assert_eq!(inset1, 12.);
        assert_eq!(inset2, 12.);
        assert!((5. * w1 + 4. * 8. - layout.grid_width).abs() < 1.0);
    }

    #[test]
    fn dividers_measure_from_the_correct_edges() {
        let mut prefs = compact_preferences();
        prefs.drag(Side::Sources, 1200., RAIL_WIDTH + 201.);
        prefs.drag(Side::Inspector, 1200., 817.);
        let layout = prefs.layout(1200.);
        assert_eq!(layout.source_width, 201.);
        assert_eq!(layout.inspector_width, 383.);
        assert_eq!(
            layout.grid_width,
            1200. - RAIL_WIDTH - GRID_PADDING - 201. - 383.
        );
    }

    #[test]
    fn temporary_constraints_preserve_saved_widths() {
        let prefs = PanelPreferences {
            sources: 400.,
            inspector: 500.,
            ..Default::default()
        };
        for viewport in MIN_WINDOW_WIDTH as usize..1500 {
            let layout = prefs.layout(viewport as f32);
            assert!(layout.grid_width >= MIN_GRID);
            assert!(layout.source_width >= MIN_SOURCES);
            assert!(layout.inspector_width >= MIN_INSPECTOR);
        }
        let wide = prefs.layout(1400.);
        assert_eq!((wide.source_width, wide.inspector_width), (400., 500.));
    }

    #[test]
    fn limits_protect_the_grid_and_opposite_panel() {
        let mut prefs = PanelPreferences {
            sources: 420.,
            inspector: 600.,
            hide_activity_names: true,
            ..Default::default()
        };
        let automatic = prefs.layout(800.);
        assert!(!automatic.inspector);
        assert!(automatic.grid_width >= MIN_GRID);
        prefs.collapsed = true;
        prefs.inspector_overlay = true;
        assert_eq!(
            prefs.layout(800.).grid_width,
            (800. - RAIL_WIDTH - GRID_PADDING - 600.).max(MIN_GRID)
        );
        prefs.drag(Side::Sources, 800., -100.);
        prefs.drag(Side::Inspector, 800., 900.);
        assert_eq!(
            (prefs.sources, prefs.inspector),
            (MIN_SOURCES, MIN_INSPECTOR)
        );
    }

    #[test]
    fn hiding_activity_bar_reclaims_space_and_adjusts_drag_origin() {
        let mut prefs = compact_preferences();
        let before = prefs.layout(1200.);
        prefs.hide_activity = true;
        assert_eq!(
            prefs.layout(1200.).grid_width,
            before.grid_width + RAIL_WIDTH
        );
        prefs.drag(Side::Sources, 1200., 220.);
        assert_eq!(prefs.sources, 220.);
        assert!(!prefs.collapsed && prefs.show_inspector);
        prefs.hide_activity = false;
        assert_eq!(prefs.layout(1200.).source_width, 220.);
    }

    #[test]
    fn narrow_windows_hide_inspector_unless_manually_opened() {
        let mut prefs = compact_preferences();
        assert!(!prefs.layout(MIN_WINDOW_WIDTH).inspector);
        assert!(!prefs.layout(760.).inspector);
        assert!(prefs.layout(1200.).inspector);
        prefs.collapsed = true;
        assert!(!prefs.layout(MIN_WINDOW_WIDTH).inspector);
        assert!(!prefs.layout(760.).inspector);
        prefs.inspector_overlay = true;
        assert!(prefs.layout(MIN_WINDOW_WIDTH).inspector);
        assert!(prefs.layout(760.).inspector);
        assert!(prefs.layout(MIN_WINDOW_WIDTH).grid_width >= MIN_GRID);
        prefs.show_inspector = false;
        assert_eq!(
            prefs.layout(MIN_WINDOW_WIDTH).grid_width,
            MIN_WINDOW_WIDTH - RAIL_WIDTH - GRID_PADDING
        );
    }

    #[test]
    fn temporary_narrow_inspector_restores_sources_when_closed() {
        let mut prefs = PanelPreferences::default();
        let mut auto_opened = false;
        assert!(!prefs.layout(760.).inspector);
        toggle_inspector_preferences(&mut prefs, 760., &mut auto_opened);
        assert!(auto_opened && prefs.collapsed && prefs.show_inspector);
        assert!(prefs.inspector_overlay && prefs.layout(760.).inspector);
        toggle_inspector_preferences(&mut prefs, 760., &mut auto_opened);
        assert!(!auto_opened && !prefs.collapsed && !prefs.show_inspector);
        assert!(!prefs.inspector_overlay);
        assert!(!prefs.layout(760.).inspector);
    }

    #[test]
    fn explicit_sources_choice_is_not_undone_by_inspector_close() {
        let mut prefs = PanelPreferences {
            collapsed: true,
            ..Default::default()
        };
        let mut auto_opened = false;
        assert!(!prefs.layout(760.).inspector);
        toggle_inspector_preferences(&mut prefs, 760., &mut auto_opened);
        assert!(prefs.layout(760.).inspector && !auto_opened);
        toggle_inspector_preferences(&mut prefs, 760., &mut auto_opened);
        assert!(prefs.collapsed && !prefs.show_inspector && !auto_opened);
        assert!(!prefs.inspector_overlay);

        let mut prefs = PanelPreferences::default();
        toggle_inspector_preferences(&mut prefs, 760., &mut auto_opened);
        assert!(auto_opened);
        toggle_sources_preferences(&mut prefs, &mut auto_opened);
        assert!(!auto_opened && !prefs.collapsed && !prefs.inspector_overlay);
        assert!(!prefs.layout(760.).inspector);
    }

    #[test]
    fn opened_source_reveals_panel_and_cancels_temporary_inspector() {
        let mut prefs = PanelPreferences {
            collapsed: true,
            inspector_overlay: true,
            show_inspector: true,
            ..Default::default()
        };
        let mut auto_opened = true;
        reveal_sources_preferences(&mut prefs, &mut auto_opened);
        assert!(!prefs.collapsed);
        assert!(!prefs.inspector_overlay);
        assert!(!auto_opened);
        assert!(!prefs.layout(760.).inspector);
    }

    #[test]
    fn temporary_inspector_overlay_is_not_persisted() {
        let prefs = PanelPreferences {
            inspector_overlay: true,
            ..Default::default()
        };
        let encoded = serde_json::to_vec(&prefs).unwrap();
        let decoded: PanelPreferences = serde_json::from_slice(&encoded).unwrap();
        assert!(!decoded.inspector_overlay);
    }

    #[test]
    fn activity_names_control_width_and_persist() {
        let mut prefs = PanelPreferences::default();
        assert!(!prefs.hide_activity_names);
        assert!(prefs.auto_compact_activity_names);
        assert_eq!(prefs.rail_width(1200.), LABELED_RAIL_WIDTH);
        assert_eq!(prefs.rail_width(760.), RAIL_WIDTH);
        prefs.hide_activity_names = true;
        assert_eq!(prefs.rail_width(1200.), RAIL_WIDTH);
        let decoded: PanelPreferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(decoded.hide_activity_names);
        assert!(decoded.auto_compact_activity_names);
        prefs.hide_activity = true;
        assert_eq!(prefs.rail_width(1200.), 0.);
        assert_eq!(prefs.activity_rail_width(1200.), RAIL_WIDTH);
        let existing: PanelPreferences = serde_json::from_str("{}").unwrap();
        assert!(!existing.hide_activity_names);
        assert!(existing.auto_compact_activity_names);
        let labeled_narrow = PanelPreferences {
            auto_compact_activity_names: false,
            ..Default::default()
        };
        assert_eq!(labeled_narrow.rail_width(760.), LABELED_RAIL_WIDTH);
    }

    #[test]
    fn responsive_columns_follow_available_grid_width() {
        assert_eq!(responsive_grid_columns(435.), 2);
        assert_eq!(responsive_grid_columns(436.), 3);
        assert_eq!(responsive_grid_columns(583.), 3);
        assert_eq!(responsive_grid_columns(584.), 4);
        assert_eq!(responsive_grid_columns(731.), 4);
        assert_eq!(responsive_grid_columns(732.), 5);
    }
}
