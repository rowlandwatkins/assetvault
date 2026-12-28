//! Shared folder and vault display settings. Never persist asset or vault data here.
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub const MIN_SIZE: f32 = 88.;
pub const MAX_SIZE: f32 = 240.;
pub const DEFAULT_SIZE: f32 = 120.;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct DisplayOptions {
    pub size: f32,
    pub model_size: f32,
    pub ai_site: crate::ai_search::Site,
    pub ai_ratings: crate::ai_search::Ratings,
    pub activity_height: f32,
    pub filenames: bool,
    pub extensions: bool,
    pub formats: bool,
    pub ai: bool,
    pub gps: bool,
    pub fit: bool,
    pub separate_search: bool,
    pub gallery_strip: bool,
    pub gallery_inspector: bool,
    pub face_overlays: bool,
    /// Show images hidden from the folder/vault grid without deleting them.
    pub show_hidden: bool,
    /// Optional native Image Browser navigation material (macOS only).
    pub glass_navigation: bool,
    /// Show clock times as 14:00 instead of 2 PM.
    pub clock_24h: bool,
    pub gallery_size: crate::panels::GallerySize,
    pub model_detail_size: crate::panels::GallerySize,
    pub panels: crate::panels::PanelPreferences,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            size: DEFAULT_SIZE,
            model_size: crate::ai_browser::catalogue::MODEL_WIDTH,
            ai_site: Default::default(),
            ai_ratings: Default::default(),
            activity_height: crate::activity::DEFAULT_HEIGHT,
            filenames: true,
            extensions: true,
            formats: true,
            ai: true,
            gps: true,
            fit: false,
            separate_search: false,
            gallery_strip: true,
            gallery_inspector: false,
            face_overlays: true,
            show_hidden: false,
            glass_navigation: false,
            clock_24h: false,
            gallery_size: Default::default(),
            model_detail_size: Default::default(),
            panels: Default::default(),
        }
    }
}

impl DisplayOptions {
    pub fn load() -> Self {
        let Some(dir) = dirs::config_dir() else {
            return Self::default();
        };
        // New location first; fall back to the pre-rename `AssetVault` path
        // until the one-time directory migration has run.
        fs::read(dir.join("assetvault/display.json"))
            .or_else(|_| fs::read(dir.join("AssetVault/display.json")))
            .map(|data| Self::decode(&data))
            .unwrap_or_default()
    }

    fn decode(data: &[u8]) -> Self {
        let mut options = serde_json::from_slice::<Self>(data).unwrap_or_default();
        options.size = options.size.round().clamp(MIN_SIZE, MAX_SIZE);
        use crate::ai_browser::catalogue::{MODEL_MAX, MODEL_MIN};
        options.model_size = options.model_size.round().clamp(MODEL_MIN, MODEL_MAX);
        options.panels.normalize();
        options.activity_height = crate::activity::height(options.activity_height, f32::MAX);
        options.gallery_size.normalize();
        options.model_detail_size.normalize();
        options
    }

    pub fn restore_layout(&mut self) {
        self.activity_height = crate::activity::DEFAULT_HEIGHT;
        self.panels = Default::default();
        self.separate_search = false;
        self.gallery_strip = true;
        self.gallery_inspector = false;
        self.glass_navigation = false;
        self.gallery_size = Default::default();
        self.model_detail_size = Default::default();
    }

    pub fn save(&self) {
        let Some(dir) = dirs::config_dir() else {
            return;
        };
        let dir = dir.join("assetvault");
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&dir)?;
            let tmp = dir.join(format!("display-{}.tmp", std::process::id()));
            fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(tmp, dir.join("display.json"))
        };
        if let Err(err) = write() {
            eprintln!("Cannot save display preferences: {err}");
        }
    }

    pub fn caption(&self, name: &str) -> String {
        if !self.filenames {
            return String::new();
        }
        let caption = if self.extensions {
            name
        } else {
            Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(name)
        };
        super::middle_ellipsis(caption, 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_size_limits() {
        let defaults = DisplayOptions::default();
        assert_eq!(DisplayOptions::decode(b"bad json"), defaults);
        assert_eq!(DisplayOptions::decode(b"{}"), defaults);
        assert_eq!(DisplayOptions::decode(br#"{"size":500}"#).size, MAX_SIZE);
        assert_eq!(DisplayOptions::decode(br#"{"size":-2}"#).size, MIN_SIZE);
    }

    #[test]
    fn browser_defaults_and_existing_preferences() {
        let d = DisplayOptions::default();
        assert!(d.filenames && d.extensions && d.formats && d.ai && d.gps);
        assert!(!d.fit && !d.separate_search);
        assert!(d.face_overlays);
        assert!(!d.show_hidden);
        assert!(!d.panels.hide_activity_names);
        let saved = DisplayOptions::decode(br#"{"formats":false,"size":168}"#);
        assert!(!saved.formats && !saved.separate_search);
        assert_eq!(saved.size, 168.);
    }

    #[test]
    fn layout_reset_preserves_thumbnail_choices() {
        let mut d = DisplayOptions::decode(br#"{"size":173,"formats":false,"separate_search":true,"panels":{"sources":230,"inspector":405,"collapsed":true,"hide_activity_names":true}}"#);
        assert!(d.panels.hide_activity_names);
        assert_eq!(d.panels.sources, 230.);
        assert_eq!(d.panels.inspector, 405.);
        assert!(d.panels.collapsed && d.panels.show_inspector);
        assert_eq!(DisplayOptions::decode(&serde_json::to_vec(&d).unwrap()), d);
        d.restore_layout();
        assert_eq!(d.panels, DisplayOptions::default().panels);
        assert!(!d.panels.hide_activity_names);
        assert!(!d.separate_search && !d.formats);
        assert_eq!(d.size, 173.);
    }

    #[test]
    fn site_persists_and_is_not_a_layout_preference() {
        use crate::ai_search::Site;
        let mut d = DisplayOptions::decode(b"{}");
        assert_eq!(d.ai_site, Site::Red);
        assert_eq!(d.ai_ratings, crate::ai_search::Ratings::PG);
        d.ai_ratings = crate::ai_search::Ratings::NSFW;
        d.ai_site = Site::Com;
        d.activity_height = 250.;
        let mut saved = DisplayOptions::decode(&serde_json::to_vec(&d).unwrap());
        assert_eq!(saved.activity_height, 250.);
        saved.restore_layout();
        assert_eq!(saved.ai_site, Site::Com);
        assert_eq!(saved.ai_ratings, crate::ai_search::Ratings::NSFW);
        assert_eq!(saved.activity_height, crate::activity::DEFAULT_HEIGHT);
    }

    #[test]
    fn model_detail_dimensions_are_independent_and_reset_with_layout() {
        let mut d = DisplayOptions::default();
        d.model_detail_size.thumbnail = 136.;
        d.model_detail_size.inspector = 412.;
        let saved: DisplayOptions =
            serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(saved.model_detail_size, d.model_detail_size);
        assert_eq!(saved.gallery_size, Default::default());
        d.restore_layout();
        assert_eq!(d.model_detail_size, Default::default());
    }

    #[test]
    fn gallery_layout_is_independent_and_resets_with_panels() {
        let mut d = DisplayOptions::decode(br#"{"panels":{"show_inspector":true}}"#);
        assert!(d.gallery_strip && !d.gallery_inspector);
        d.gallery_size.thumbnail = 116.;
        d.gallery_size.inspector = 388.;
        d.gallery_strip = false;
        d.gallery_inspector = true;
        d.panels.show_inspector = false;
        assert_eq!(DisplayOptions::decode(&serde_json::to_vec(&d).unwrap()), d);
        d.restore_layout();
        assert!(d.gallery_strip && !d.gallery_inspector && d.panels.show_inspector);
        assert_eq!(d.gallery_size, Default::default());
    }

    #[test]
    fn independent_options_round_trip() {
        let options = DisplayOptions {
            size: 137.,
            formats: false,
            separate_search: true,
            ai: false,
            gps: false,
            fit: true,
            ..Default::default()
        };
        assert_eq!(
            DisplayOptions::decode(&serde_json::to_vec(&options).unwrap()),
            options
        );
    }

    #[test]
    fn caption_only_hides_final_extension() {
        let mut options = DisplayOptions::default();
        assert_eq!(options.caption("one.two.jpg"), "one.two.jpg");
        options.extensions = false;
        assert_eq!(options.caption("one.two.jpg"), "one.two");
        assert_eq!(options.caption(".hidden"), ".hidden");
        options.filenames = false;
        assert_eq!(options.caption("one.two.jpg"), "");
    }

    #[test]
    fn show_hidden_is_opt_in_and_layout_reset_preserves_it() {
        let defaults = DisplayOptions::default();
        assert!(!defaults.show_hidden);
        let saved = DisplayOptions::decode(br#"{"show_hidden":true}"#);
        assert!(saved.show_hidden);
        let mut reset = saved;
        reset.restore_layout();
        assert!(reset.show_hidden);
    }

    #[test]
    fn glass_navigation_is_opt_in_and_reset() {
        let defaults = DisplayOptions::default();
        assert!(!defaults.glass_navigation);
        let saved = DisplayOptions::decode(br#"{"glass_navigation":true}"#);
        assert!(saved.glass_navigation);
        assert_eq!(
            DisplayOptions::decode(&serde_json::to_vec(&saved).unwrap()),
            saved
        );
        let mut reset = saved;
        reset.restore_layout();
        assert!(!reset.glass_navigation);
    }

    #[test]
    fn clock_starts_at_12_hours_and_survives_a_layout_reset() {
        assert!(!DisplayOptions::decode(b"{}").clock_24h);
        let mut saved = DisplayOptions::decode(br#"{"clock_24h":true}"#);
        assert!(saved.clock_24h);
        saved.restore_layout();
        let again = DisplayOptions::decode(&serde_json::to_vec(&saved).unwrap());
        assert!(again.clock_24h);
    }

    #[test]
    fn long_captions_keep_the_middle_and_extension() {
        let options = DisplayOptions::default();
        let caption = options.caption("abcdefghijklmnopqrstuvwxyz0123456789-long-name.jpg");
        assert_eq!(caption.chars().count(), 32);
        assert!(caption.starts_with("abcdefghijklmnop"));
        assert!(caption.ends_with("long-name.jpg"));
        assert!(caption.contains('…'));
    }
}
