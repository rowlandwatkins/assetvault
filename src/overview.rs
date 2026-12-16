//! Source-wide statistics. Build once per listing; never walk the source during a repaint.
use super::{MetaEntry, format_size};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub(super) struct Overview {
    items: usize,
    bytes: u64,
    formats: Vec<(String, usize)>,
    scanned: usize,
    geotagged: usize,
    ai: usize,
}

impl Overview {
    pub fn from_items<'a>(items: impl Iterator<Item = (&'a str, u64)>) -> Self {
        let mut counts = BTreeMap::new();
        let mut summary = Self::default();
        for (name, size) in items {
            let ext = Path::new(name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let format = match ext.to_ascii_uppercase().as_str() {
                "JPG" | "JPEG" => "JPEG".into(),
                "TIF" | "TIFF" => "TIFF".into(),
                "" => "Unknown".into(),
                other => other.to_string(),
            };
            *counts.entry(format).or_insert(0) += 1;
            summary.items += 1;
            summary.bytes = summary.bytes.saturating_add(size);
        }
        summary.formats = counts.into_iter().collect();
        summary
            .formats
            .sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        summary
    }

    pub fn record(&mut self, ai: bool, gps: bool) {
        self.scanned += 1;
        self.ai += usize::from(ai);
        self.geotagged += usize::from(gps);
    }

    pub fn entries(&self, title: String, vault: bool) -> Vec<MetaEntry> {
        use MetaEntry::{Heading, Message, Row};
        let mut rows = vec![
            Heading(title),
            Row(
                if vault { "Vault items" } else { "Folder items" }.into(),
                self.items.to_string(),
            ),
            Row("Total file size".into(), format_size(self.bytes)),
        ];
        if self.items > 0 {
            rows.push(Heading("File formats".into()));
            for (format, count) in &self.formats {
                let percent = *count as f64 * 100. / self.items as f64;
                rows.push(Row(format.clone(), format!("{count}  ·  {percent:.1}%")));
            }
            rows.push(Heading("Metadata".into()));
            if self.scanned < self.items {
                rows.push(Message(format!(
                    "Checked {} of {} items",
                    self.scanned, self.items
                )));
            }
            if self.scanned > 0 {
                rows.push(Row("Geotagged".into(), self.geotagged.to_string()));
                rows.push(Row("AI indicators".into(), self.ai.to_string()));
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_grouped_and_sorted_by_frequency() {
        let mut summary = Overview::from_items(
            [("one.jpg", 10), ("two.PNG", 15), ("three.JPEG", 25)].into_iter(),
        );
        assert_eq!(summary.bytes, 50);
        assert_eq!(summary.formats, [("JPEG".into(), 2), ("PNG".into(), 1)]);
        summary.record(false, true);
        summary.record(true, true);
        assert_eq!((summary.scanned, summary.ai, summary.geotagged), (2, 1, 2));
        assert!(
            summary
                .entries("Tests".into(), false)
                .iter()
                .any(|e| matches!(e, MetaEntry::Message(m) if m == "Checked 2 of 3 items"))
        );
    }

    #[test]
    fn empty_source_has_no_metadata_claims() {
        let summary = Overview::from_items(std::iter::empty());
        assert_eq!(summary.entries("Empty".into(), true).len(), 3);
    }
}
