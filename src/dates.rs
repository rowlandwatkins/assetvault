//! EXIF capture-date categories and background date indexing for Sources.
use super::*;
use chrono::{Datelike as _, Local, NaiveDate, NaiveDateTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DateCategory {
    NoDate,
    OnThisDay,
    Decade2000,
    Decade2010,
    Decade2020,
}

pub(crate) const DATE_CATEGORIES: [DateCategory; 5] = [
    DateCategory::NoDate,
    DateCategory::OnThisDay,
    DateCategory::Decade2000,
    DateCategory::Decade2010,
    DateCategory::Decade2020,
];

impl DateCategory {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NoDate => "No Date",
            Self::OnThisDay => "On This Day",
            Self::Decade2000 => "2000s",
            Self::Decade2010 => "2010s",
            Self::Decade2020 => "2020s",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::NoDate => "NoDate",
            Self::OnThisDay => "OnThisDay",
            Self::Decade2000 => "2000s",
            Self::Decade2010 => "2010s",
            Self::Decade2020 => "2020s",
        }
    }

    pub(crate) fn tree_id(self) -> String {
        format!("filter:date:{}", self.id())
    }

    pub(crate) fn from_tree_id(id: &str) -> Option<Self> {
        DATE_CATEGORIES
            .into_iter()
            .find(|category| category.tree_id() == id)
    }

    pub(crate) fn icon(self) -> gpui_kit::assets::IconName {
        match self {
            Self::NoDate => gpui_kit::assets::IconName::CalendarX,
            Self::OnThisDay => gpui_kit::assets::IconName::CalendarDays,
            Self::Decade2000 | Self::Decade2010 | Self::Decade2020 => {
                gpui_kit::assets::IconName::CalendarRange
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum CaptureDate {
    Date(NaiveDateTime),
    Missing,
    Unreadable,
}

fn from_status(status: Result<Option<NaiveDateTime>, String>) -> CaptureDate {
    match status {
        Ok(Some(date)) => CaptureDate::Date(date),
        Ok(None) => CaptureDate::Missing,
        Err(_) => CaptureDate::Unreadable,
    }
}

pub(crate) fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub(crate) fn matches(category: DateCategory, capture: CaptureDate, today: NaiveDate) -> bool {
    match category {
        DateCategory::NoDate => capture == CaptureDate::Missing,
        DateCategory::OnThisDay => match capture {
            CaptureDate::Date(date) => {
                date.month() == today.month()
                    && date.day() == today.day()
                    && (today.year() - 4..=today.year()).contains(&date.year())
            }
            CaptureDate::Missing | CaptureDate::Unreadable => false,
        },
        DateCategory::Decade2000 => match capture {
            CaptureDate::Date(date) => (2000..=2009).contains(&date.year()),
            CaptureDate::Missing | CaptureDate::Unreadable => false,
        },
        DateCategory::Decade2010 => match capture {
            CaptureDate::Date(date) => (2010..=2019).contains(&date.year()),
            CaptureDate::Missing | CaptureDate::Unreadable => false,
        },
        DateCategory::Decade2020 => match capture {
            CaptureDate::Date(date) => (2020..=2029).contains(&date.year()),
            CaptureDate::Missing | CaptureDate::Unreadable => false,
        },
    }
}

impl PhotosApp {
    pub(super) fn active_date_category(&self) -> Option<DateCategory> {
        match self.source_filter {
            SourceFilter::Date(category) => Some(category),
            _ => None,
        }
    }

    pub(super) fn date_unreadable_count(&self) -> usize {
        if let Some(session) = self.active_vault() {
            session.items.capture_date_unreadable()
        } else {
            self.all_files
                .iter()
                .filter(|file| {
                    self.capture_dates
                        .get(&inspector_preferences::path_key(&file.path))
                        == Some(&CaptureDate::Unreadable)
                })
                .count()
        }
    }

    pub(super) fn render_date_empty_state(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(category) = self.active_date_category() else {
            return div().into_any_element();
        };
        let (icon, title, subtitle) = if self.dates_loading {
            (
                gpui_kit::assets::IconName::LoaderCircle,
                "Reading capture dates…".to_string(),
                "EXIF metadata is read in the background.".to_string(),
            )
        } else {
            let mut subtitle = "No EXIF capture dates match this category.".to_string();
            let unreadable = self.date_unreadable_count();
            if unreadable > 0 {
                subtitle.push_str(&format!(
                    " {unreadable} unreadable {} excluded.",
                    if unreadable == 1 {
                        "item was"
                    } else {
                        "items were"
                    }
                ));
            }
            (
                category.icon(),
                format!("No images in {}", category.label()),
                subtitle,
            )
        };
        v_flex()
            .id("date-empty-state")
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                Icon::new(icon)
                    .with_size(px(36.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                Label::new(title)
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground),
            )
            .child(
                Label::new(subtitle)
                    .text_sm()
                    .text_center()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                Button::new("clear-date-filter")
                    .primary()
                    .label("Show All Items")
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.select_source_filter(SourceFilter::All, window, cx);
                    })),
            )
            .into_any_element()
    }

    pub(super) fn cancel_date_scan(&mut self) {
        self.date_generation = self.date_generation.wrapping_add(1);
        self.dates_loading = false;
    }

    pub(super) fn refresh_date_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.current_vault {
            self.start_vault_date_scan(index, cx);
            return;
        }
        let Some(folder) = self
            .current_folder
            .and_then(|index| self.folders.get(index))
            .cloned()
        else {
            self.cancel_date_scan();
            self.apply_filter();
            cx.notify();
            return;
        };
        let files = self.all_files.clone();
        self.start_folder_date_scan(folder, files, cx);
    }

    pub(super) fn start_folder_date_scan(
        &mut self,
        folder: PathBuf,
        files: Vec<media::scan::MediaFile>,
        cx: &mut Context<Self>,
    ) {
        self.date_generation = self.date_generation.wrapping_add(1);
        let generation = self.date_generation;
        let has_session_dates = !self.capture_dates.is_empty();
        let todo: Vec<_> = files
            .into_iter()
            .filter(|file| {
                media::scan::is_supported_image(&file.path)
                    && (!has_session_dates
                        || !self
                            .capture_dates
                            .contains_key(&inspector_preferences::path_key(&file.path)))
            })
            .collect();
        if todo.is_empty() {
            self.dates_loading = false;
            self.apply_filter();
            self.rebuild_source_tree(cx);
            cx.notify();
            return;
        }
        self.dates_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move { read_folder_dates(&todo) })
                .await;
            this.update(cx, |app, cx| {
                let current = app.current_folder.and_then(|index| app.folders.get(index));
                if app.date_generation != generation || current != Some(&folder) {
                    return;
                }
                app.capture_dates.extend(results);
                app.dates_loading = false;
                app.apply_filter();
                app.rebuild_source_tree(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn start_vault_date_scan(&mut self, index: usize, cx: &mut Context<Self>) {
        self.date_generation = self.date_generation.wrapping_add(1);
        let generation = self.date_generation;
        let Some(session) = self
            .vaults
            .get(index)
            .and_then(|slot| slot.session.as_ref())
        else {
            self.dates_loading = false;
            cx.notify();
            return;
        };
        let reader = session.reader.clone();
        let todo = session.items.missing_capture_date_ids();
        if todo.is_empty() {
            self.dates_loading = false;
            self.rebuild_source_tree(cx);
            cx.notify();
            return;
        }
        self.dates_loading = true;
        cx.notify();
        let scan_reader = reader.clone();
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move { read_vault_dates(&scan_reader, todo) })
                .await;
            this.update(cx, |app, cx| {
                if app.date_generation != generation {
                    return;
                }
                let Some(index) = app.current_vault else {
                    return;
                };
                let Some(session) = app
                    .vaults
                    .get_mut(index)
                    .and_then(|slot| slot.session.as_mut())
                else {
                    return;
                };
                if !Arc::ptr_eq(&session.reader, &reader) {
                    return;
                }
                session.items.set_capture_dates(results);
                app.dates_loading = false;
                let filter = app.source_filter;
                app.change_vault_view(VaultChange::SourceFilter(filter), cx);
                app.rebuild_source_tree(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

fn read_folder_dates(files: &[media::scan::MediaFile]) -> HashMap<String, CaptureDate> {
    files
        .iter()
        .filter(|file| media::scan::is_supported_image(&file.path))
        .map(|file| {
            (
                inspector_preferences::path_key(&file.path),
                from_status(media::metadata::capture_date_status(&file.path)),
            )
        })
        .collect()
}

fn read_vault_dates(
    reader: &vault::LibraryReader,
    ids: Vec<vault::ItemId>,
) -> HashMap<vault::ItemId, CaptureDate> {
    ids.into_iter()
        .map(|id| {
            let capture = match reader.bytes(&id) {
                Ok(bytes) => from_status(media::metadata::capture_date_status_bytes(&bytes)),
                Err(_) => CaptureDate::Unreadable,
            };
            (id, capture)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap()
    }

    #[test]
    fn categories_have_stable_labels_ids_and_icons() {
        let labels: Vec<_> = DATE_CATEGORIES
            .into_iter()
            .map(|category| category.label())
            .collect();
        assert_eq!(
            labels,
            ["No Date", "On This Day", "2000s", "2010s", "2020s"]
        );
        for category in DATE_CATEGORIES {
            assert_eq!(
                DateCategory::from_tree_id(&category.tree_id()),
                Some(category)
            );
        }
        assert_eq!(DateCategory::from_tree_id("filter:All"), None);
    }

    #[test]
    fn matching_uses_exif_dates_and_the_five_year_anniversary_window() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        assert!(matches(DateCategory::NoDate, CaptureDate::Missing, today));
        assert!(!matches(
            DateCategory::NoDate,
            CaptureDate::Unreadable,
            today
        ));
        assert!(!matches(
            DateCategory::NoDate,
            CaptureDate::Date(date(2026, 12, 24)),
            today
        ));
        for year in [2022, 2023, 2024, 2025, 2026] {
            assert!(matches(
                DateCategory::OnThisDay,
                CaptureDate::Date(date(year, 12, 24)),
                today
            ));
        }
        assert!(!matches(
            DateCategory::OnThisDay,
            CaptureDate::Date(date(2021, 12, 24)),
            today
        ));
        assert!(!matches(
            DateCategory::OnThisDay,
            CaptureDate::Date(date(2026, 12, 23)),
            today
        ));
        assert!(matches(
            DateCategory::Decade2000,
            CaptureDate::Date(date(2000, 1, 1)),
            today
        ));
        assert!(matches(
            DateCategory::Decade2000,
            CaptureDate::Date(date(2009, 12, 31)),
            today
        ));
        assert!(!matches(
            DateCategory::Decade2000,
            CaptureDate::Date(date(2010, 1, 1)),
            today
        ));
        assert!(matches(
            DateCategory::Decade2010,
            CaptureDate::Date(date(2015, 6, 15)),
            today
        ));
        assert!(matches(
            DateCategory::Decade2020,
            CaptureDate::Date(date(2025, 1, 1)),
            today
        ));
        assert!(!matches(
            DateCategory::Decade2020,
            CaptureDate::Date(date(2030, 1, 1)),
            today
        ));
    }

    #[test]
    fn folder_and_vault_scans_preserve_missing_and_unreadable_states() {
        let temp = tempfile::tempdir().unwrap();
        let dated_path = temp.path().join("dated.jpg");
        let missing_path = temp.path().join("missing.jpg");
        let unreadable_path = temp.path().join("unreadable.jpg");
        std::fs::write(
            &dated_path,
            include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg"),
        )
        .unwrap();
        std::fs::write(
            &missing_path,
            include_bytes!("../assets/guide/provenance/examples/07-transparent-logo.png"),
        )
        .unwrap();
        std::fs::write(&unreadable_path, b"not an image").unwrap();
        let files = vec![
            media::scan::MediaFile {
                path: dated_path,
                size: 1,
                mtime: std::time::UNIX_EPOCH,
            },
            media::scan::MediaFile {
                path: missing_path,
                size: 1,
                mtime: std::time::UNIX_EPOCH,
            },
            media::scan::MediaFile {
                path: unreadable_path,
                size: 1,
                mtime: std::time::UNIX_EPOCH,
            },
        ];
        let folder = read_folder_dates(&files);
        assert_eq!(
            folder.values().collect::<std::collections::HashSet<_>>(),
            std::collections::HashSet::from([
                &CaptureDate::Date(date(2026, 12, 16)),
                &CaptureDate::Missing,
                &CaptureDate::Unreadable,
            ])
        );

        let vault_path = temp.path().join("dates.pvlib");
        let mut library = vault::Library::create_with(
            &vault_path,
            "test",
            vault::crypto::KdfParams {
                m_cost: 8,
                t_cost: 1,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let dated = library
            .add(
                "dated.jpg",
                0,
                include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg"),
            )
            .unwrap();
        let missing = library
            .add(
                "missing.jpg",
                0,
                include_bytes!("../assets/guide/provenance/examples/07-transparent-logo.png"),
            )
            .unwrap();
        let unreadable = library.add("unreadable.jpg", 0, b"not an image").unwrap();
        let reader = library.reader().unwrap();
        let vault = read_vault_dates(&reader, vec![dated, missing, unreadable]);
        assert_eq!(vault[&dated], CaptureDate::Date(date(2026, 12, 16)));
        assert_eq!(vault[&missing], CaptureDate::Missing);
        assert_eq!(vault[&unreadable], CaptureDate::Unreadable);
    }
}
