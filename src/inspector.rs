//! Shared File tab. Never substitute thumbnail or downsampled preview dimensions.
use super::{MetaEntry, ai_indicator, format_size, format_time, media};
use gpui_kit::component::WindowExt as _;

pub(crate) fn meta_tab_spec(
    index: usize,
) -> (gpui_kit::assets::IconName, &'static str, &'static str) {
    match index {
        0 => (gpui_kit::assets::IconName::Info, "File", "File summary"),
        1 => (
            gpui_kit::assets::IconName::FileText,
            "EXIF",
            "EXIF metadata",
        ),
        2 => (gpui_kit::assets::IconName::Tags, "Tags", "Model tags"),
        _ => (gpui_kit::assets::IconName::User, "People", "People and faces"),
    }
}

pub(crate) fn meta_tab(index: usize) -> gpui_kit::component::tab::Tab {
    use super::*;
    let (icon, label, tooltip) = meta_tab_spec(index);
    Tab::new()
        .flex_1()
        .icon(Icon::new(icon))
        .aria_label(label)
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx)
        })
}

pub(crate) struct MetaSection {
    pub title: String,
    pub index: usize,
    pub first: bool,
    pub rows: Vec<gpui_kit::AnyElement>,
}

const SECTION_CHEVRON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12"><path d="M4.5 3 7.5 6 4.5 9" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

fn section_title(title: &str) -> String {
    title.to_uppercase()
}

fn chevron_angle(progress: f32) -> f32 {
    progress.clamp(0., 1.) * std::f32::consts::FRAC_PI_2
}

impl super::PhotosApp {
    pub(crate) fn render_meta_section(
        &self,
        section: MetaSection,
        window: &mut super::Window,
        cx: &mut super::Context<Self>,
    ) -> gpui_kit::AnyElement {
        use super::*;
        use gpui_kit::prelude::FluentBuilder as _;
        let collapsed = self
            .inspector_preferences
            .collapsed_sections
            .contains(&section.title);
        let motion_id = gpui_kit::ElementId::from(("meta-section", section.index));
        let progress = gpui_kit::base::spring(
            motion_id.clone(),
            if collapsed { 0. } else { 1. },
            cx.theme().motion_tokens().spring_control,
            window,
            cx,
        );
        let toggle = section.title.clone();
        let heading = div()
            .id(("meta-heading", section.index))
            .w_full()
            .pt(px(if section.first { 0. } else { 8. }))
            .pb(px(2.))
            .rounded(px(4.))
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().secondary))
            .text_xs()
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(cx.theme().muted_foreground)
            .aria_expanded(!collapsed)
            .on_click(cx.listener(move |app, _, _, cx| {
                if app
                    .inspector_preferences
                    .collapsed_sections
                    .contains(&toggle)
                {
                    app.inspector_preferences.collapsed_sections.remove(&toggle);
                } else {
                    app.inspector_preferences
                        .collapsed_sections
                        .insert(toggle.clone());
                }
                app.inspector_preferences.save();
                cx.notify();
            }))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        gpui_kit::svg()
                            .data(SECTION_CHEVRON)
                            .with_transformation(gpui_kit::Transformation::rotate(
                                gpui_kit::radians(chevron_angle(progress)),
                            ))
                            .w(px(12.))
                            .h(px(12.))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(div().flex_1().min_w_0().child(section_title(&section.title))),
            );
        let content = v_flex().w_full().gap_2().children(section.rows);
        v_flex()
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .pb_2()
            .child(heading)
            .child(
                gpui_kit::component::collapsible::Collapsible::new()
                    .motion_id(motion_id)
                    .open(!collapsed)
                    .opacity(progress)
                    .when(collapsed && progress <= 0.001, |this| this.invisible())
                    .content(content),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod section_tests {
    #[test]
    fn section_titles_are_uppercase_without_changing_punctuation() {
        assert_eq!(super::section_title("Camera & Lens"), "CAMERA & LENS");
        assert_eq!(super::section_title("Search model tags"), "SEARCH MODEL TAGS");
    }

    #[test]
    fn meta_tabs_have_icons_accessible_names_and_tooltips() {
        let people = super::meta_tab_spec(3);
        assert!(matches!(people.0, gpui_kit::assets::IconName::User));
        assert_eq!(people.1, "People");
        assert_eq!(people.2, "People and faces");
        let file = super::meta_tab_spec(0);
        assert!(matches!(file.0, gpui_kit::assets::IconName::Info));
        assert_eq!(file.1, "File");
        assert_eq!(file.2, "File summary");
        let exif = super::meta_tab_spec(1);
        assert!(matches!(exif.0, gpui_kit::assets::IconName::FileText));
        assert_eq!(exif.1, "EXIF");
        let tags = super::meta_tab_spec(2);
        assert!(matches!(tags.0, gpui_kit::assets::IconName::Tags));
        assert_eq!(tags.1, "Tags");
        assert_eq!(tags.2, "Model tags");
    }

    #[test]
    fn chevron_rotation_spans_right_to_down() {
        assert_eq!(super::chevron_angle(0.), 0.);
        assert_eq!(super::chevron_angle(0.5), std::f32::consts::FRAC_PI_4);
        assert_eq!(super::chevron_angle(1.), std::f32::consts::FRAC_PI_2);
        assert_eq!(super::chevron_angle(2.), std::f32::consts::FRAC_PI_2);
    }
}

fn metadata_text(entries: &[MetaEntry]) -> String {
    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            MetaEntry::Heading(text) => {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push(text.clone());
            }
            MetaEntry::Row(label, value) => lines.push(format!("{label}: {value}")),
            MetaEntry::Message(_) => {}
        }
    }
    lines.join("\n")
}

impl super::PhotosApp {
    pub(crate) fn copy_all_metadata(
        &self,
        entries: &[MetaEntry],
        cx: &super::Context<Self>,
    ) -> Option<super::Button> {
        use super::*;
        if !entries.iter().any(|e| matches!(e, MetaEntry::Row(..))) {
            return None;
        }
        let text = metadata_text(entries);
        Some(
            Button::new("copy-all-metadata")
                .small()
                .outline()
                .w_full()
                .icon(Icon::new(gpui_kit::assets::IconName::Copy))
                .label("Copy all metadata")
                .tooltip("Copy all available fields in this inspector to the clipboard")
                .on_click(cx.listener(move |_, _, window, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.clone()));
                    window.push_notification(Notification::success("Metadata copied"), cx);
                })),
        )
    }
}

impl super::PhotosApp {
    pub(crate) fn is_favorite(
        &self,
        file: Option<&super::media::scan::MediaFile>,
        item: Option<&super::VaultItem>,
    ) -> bool {
        if let Some(item) = item {
            return self
                .current_vault
                .and_then(|index| self.vaults.get(index))
                .and_then(|slot| slot.session.as_ref())
                .and_then(|session| session.library.find(&item.id))
                .is_some_and(|entry| entry.starred);
        }
        file.is_some_and(|file| {
            super::inspector_preferences::path_set_contains(
                &self.inspector_preferences.favorite_paths,
                &file.path,
            )
        })
    }

    pub(crate) fn toggle_favorite(
        &mut self,
        file: Option<super::media::scan::MediaFile>,
        item: Option<super::VaultItem>,
        window: &mut super::Window,
        cx: &mut super::Context<Self>,
    ) {
        let starred = !self.is_favorite(file.as_ref(), item.as_ref());
        let vault_item_id = item.as_ref().map(|item| item.id);
        if let Some(item) = item {
            let result = self
                .current_vault
                .and_then(|index| self.vaults.get_mut(index))
                .and_then(|slot| slot.session.as_mut())
                .ok_or_else(|| "The vault is no longer unlocked.".to_string())
                .and_then(|session| {
                    session
                        .library
                        .set_star(&item.id, starred)
                        .map_err(|error| error.to_string())
                });
            if let Err(error) = result {
                window.push_notification(
                    super::Notification::error(format!("Could not update favourite: {error}")),
                    cx,
                );
                return;
            }
        } else if let Some(file) = file {
            let key = super::inspector_preferences::path_key(&file.path);
            if starred {
                self.inspector_preferences.favorite_paths.insert(key);
            } else {
                super::inspector_preferences::path_set_remove(
                    &mut self.inspector_preferences.favorite_paths,
                    &file.path,
                );
            }
            self.inspector_preferences.save();
        } else {
            return;
        }
        if let Some(id) = vault_item_id {
            self.change_vault_view(super::vault_search::Change::Favorite(id, starred), cx);
        } else if self.source_filter == super::SourceFilter::Favorites {
            self.apply_filter();
        }
        cx.notify();
    }
}

#[test]
fn metadata_copy_preserves_groups_multiline_values_and_duplicate_fields() {
    use MetaEntry::*;
    let entries = [
        Message("Loading…".into()),
        Heading("Generation".into()),
        Row("Prompt".into(), "first\nsecond".into()),
        Heading("Files".into()),
        Row("File".into(), "a".into()),
        Row("File".into(), "b".into()),
    ];
    assert_eq!(
        metadata_text(&entries),
        "Generation\nPrompt: first\nsecond\n\nFiles\nFile: a\nFile: b"
    );
}
use std::{path::Path, time::SystemTime};

pub(super) struct FileDetails<'a> {
    pub name: String,
    pub size: u64,
    pub dimensions: Option<(u32, u32)>,
    pub lines: &'a [String],
    pub ai: Option<bool>,
    pub point: Option<media::geo::GeoPoint>,
    pub added: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub modified: SystemTime,
    pub storage: (&'static str, String),
}

fn aspect(w: u32, h: u32) -> String {
    let (mut a, mut b) = (w, h);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    format!("{}:{}", w / a, h / a)
}

// ImageIO-only formats may expose just the recorded EXIF dimensions.
fn recorded_size(lines: &[String]) -> Option<(u32, u32)> {
    let value = |key: &str| {
        lines
            .iter()
            .find_map(|s| s.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    Some((value("PixelXDimension: ")?, value("PixelYDimension: ")?))
}

impl FileDetails<'_> {
    pub fn entries(self, clock_24h: bool) -> Vec<MetaEntry> {
        use MetaEntry::{Heading, Row};
        let format = Path::new(&self.name)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| "File".into());
        let mut rows = vec![
            Row("Name".into(), self.name),
            Row("Format".into(), format),
        ];
        if let Some((w, h)) = self
            .dimensions
            .or_else(|| recorded_size(self.lines))
            .filter(|&(w, h)| w > 0 && h > 0)
        {
            let label = if self.dimensions.is_some() {
                "Dimensions"
            } else {
                "EXIF pixels"
            };
            rows.push(Row(label.into(), format!("{w} × {h}")));
            rows.push(Row("Aspect ratio".into(), aspect(w, h)));
        }
        rows.push(Row("File size".into(), format_size(self.size)));
        rows.push(Heading("Metadata".into()));
        rows.push(Row("AI indicators".into(), ai_indicator(self.ai).into()));
        if let Some(point) = self.point {
            rows.push(Row("Location".into(), point.coords_text()));
            if let Some(alt) = point.alt {
                rows.push(Row("Altitude".into(), format!("{alt:.0} m")));
            }
        }
        rows.push(Heading("Dates".into()));
        if let Some(time) = self.added {
            rows.push(Row("Added".into(), format_time(time, clock_24h)));
        }
        if let Some(time) = self.created {
            rows.push(Row("Created".into(), format_time(time, clock_24h)));
        }
        rows.push(Row("Modified".into(), format_time(self.modified, clock_24h)));
        rows.push(Heading("Storage".into()));
        rows.push(Row(self.storage.0.into(), self.storage.1));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aspect_preserves_portrait_and_landscape_order() {
        assert_eq!(aspect(4032, 3024), "4:3");
        assert_eq!(aspect(1080, 1920), "9:16");
        assert_eq!(aspect(512, 512), "1:1");
    }
    #[test]
    fn recorded_dimensions_require_both_exif_fields() {
        let fields = [
            "PixelYDimension: 3000 pixels".into(),
            "PixelXDimension: 4000".into(),
        ];
        assert_eq!(recorded_size(&fields), Some((4000, 3000)));
        assert_eq!(recorded_size(&fields[1..]), None);
    }

    #[test]
    fn added_date_is_listed_in_dates() {
        use std::time::{Duration, UNIX_EPOCH};
        let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let entries = |clock_24h| FileDetails {
            name: "a.jpg".into(),
            size: 1,
            dimensions: Some((10, 10)),
            lines: &[],
            ai: None,
            point: None,
            added: Some(now),
            created: None,
            modified: now,
            storage: ("Path", "/tmp/a.jpg".into()),
        }
        .entries(clock_24h);
        for (clock_24h, expected) in [
            (false, "2023-11-14 10:13:20 PM UTC"),
            (true, "2023-11-14 22:13:20 UTC"),
        ] {
            for name in ["Added", "Modified"] {
                assert!(entries(clock_24h).iter().any(|entry| matches!(
                    entry,
                    MetaEntry::Row(label, value) if label == name && value == expected
                )));
            }
        }
    }
}
