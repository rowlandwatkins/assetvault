//! Shared File tab. Never substitute thumbnail or downsampled preview dimensions.
use super::{MetaEntry, ai_indicator, format_size, format_time, media};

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
    pub name: &'a str,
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
    pub fn entries(self) -> Vec<MetaEntry> {
        use MetaEntry::{Heading, Row};
        let format = Path::new(self.name)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| "File".into());
        let mut rows = vec![
            Row("Name".into(), self.name.into()),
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
            rows.push(Row("Added".into(), format_time(time)));
        }
        if let Some(time) = self.created {
            rows.push(Row("Created".into(), format_time(time)));
        }
        rows.push(Row("Modified".into(), format_time(self.modified)));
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
        let entries = FileDetails {
            name: "a.jpg",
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
        .entries();
        assert!(entries.iter().any(|entry| matches!(entry, MetaEntry::Row(label, _) if label == "Added")));
    }
}
