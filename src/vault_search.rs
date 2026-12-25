//! Session-only vault browsing. No filesystem, image decoder or vault reader is
//! needed to sort or filter. A view offset is never a catalogue offset.
use super::{
    Context, Entity, InputEvent, InputState, Path, PhotosApp, Rc, SortKey, SourceFilter, VaultItem,
    VaultSession, Window, dates, media, vault,
};
use gpui_kit::AppContext;
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub(super) struct VaultView {
    all: Rc<Vec<VaultItem>>,
    order: Rc<Vec<usize>>,
    visible: Rc<Vec<usize>>,
    query: String,
    person: Option<HashSet<vault::ItemId>>,
    show_hidden: bool,
    source_filter: SourceFilter,
    capture_dates: Rc<HashMap<vault::ItemId, dates::CaptureDate>>,
    pub key: SortKey,
    pub asc: bool,
}

impl VaultView {
    pub fn new(items: Vec<VaultItem>) -> Self {
        let mut view = Self {
            all: Rc::new(items),
            order: Default::default(),
            visible: Default::default(),
            query: String::new(),
            person: None,
            show_hidden: false,
            source_filter: SourceFilter::All,
            capture_dates: Default::default(),
            key: SortKey::Name,
            asc: true,
        };
        view.sort();
        view
    }

    pub fn all(&self) -> &[VaultItem] {
        &self.all
    }
    pub fn missing_capture_date_ids(&self) -> Vec<vault::ItemId> {
        self.all
            .iter()
            .filter(|item| {
                media::scan::is_supported_image(Path::new(&item.name))
                    && !self.capture_dates.contains_key(&item.id)
            })
            .map(|item| item.id)
            .collect()
    }
    pub fn set_capture_dates(
        &mut self,
        dates: HashMap<vault::ItemId, dates::CaptureDate>,
    ) {
        Rc::make_mut(&mut self.capture_dates).extend(dates);
        self.filter();
    }
    pub fn capture_date_unreadable(&self) -> usize {
        self.all
            .iter()
            .filter(|item| {
                self.capture_dates.get(&item.id) == Some(&dates::CaptureDate::Unreadable)
            })
            .count()
    }
    pub fn len(&self) -> usize {
        self.visible.len()
    }
    pub fn get(&self, position: usize) -> Option<&VaultItem> {
        self.visible.get(position).map(|&i| &self.all[i])
    }
    pub fn position(&self, id: vault::ItemId) -> Option<usize> {
        self.visible.iter().position(|&i| self.all[i].id == id)
    }
    pub fn count_label(&self) -> String {
        if !self.query.is_empty() || self.person.is_some() || self.len() != self.all.len() {
            format!("{} of {} items", self.len(), self.all.len())
        } else if self.len() == 1 {
            "1 item".into()
        } else {
            format!("{} items", self.len())
        }
    }
    pub fn replace(&mut self, items: Vec<VaultItem>) {
        self.all = Rc::new(items);
        self.sort();
    }
    pub fn set_show_hidden(&mut self, show: bool) {
        self.show_hidden = show;
        self.filter();
    }
    pub fn set_source_filter(&mut self, filter: SourceFilter) {
        self.source_filter = filter;
        self.filter();
    }
    fn sort(&mut self) {
        let mut order: Vec<_> = (0..self.all.len()).collect();
        order.sort_unstable_by(|&i, &j| {
            let (a, b) = (&self.all[i], &self.all[j]);
            let extension = |i: usize| {
                Path::new(&self.all[i].folded)
                    .extension()
                    .unwrap_or_default()
            };
            match self.key {
                SortKey::Name => std::cmp::Ordering::Equal,
                SortKey::Type => extension(i).cmp(extension(j)),
                SortKey::Size => a.size.cmp(&b.size),
                SortKey::Date => a.mtime.cmp(&b.mtime),
            }
            .then_with(|| a.folded.cmp(&b.folded))
            .then_with(|| a.id.cmp(&b.id))
        });
        if !self.asc {
            order.reverse();
        }
        self.order = Rc::new(order);
        self.filter();
    }
    fn filter(&mut self) {
        let today = dates::today();
        self.visible = Rc::new(
            self.order
                .iter()
                .copied()
                .filter(|&i| {
                    let item = &self.all[i];
                    (match self.source_filter {
                        SourceFilter::All => self.show_hidden || !item.hidden,
                        SourceFilter::Favorites => {
                            item.starred && (self.show_hidden || !item.hidden)
                        }
                        SourceFilter::Hidden => item.hidden,
                        SourceFilter::Date(category) => {
                            (self.show_hidden || !item.hidden)
                                && media::scan::is_supported_image(Path::new(&item.name))
                                && self.capture_dates.get(&item.id).is_some_and(|capture| {
                                    dates::matches(category, *capture, today)
                                })
                        }
                    })
                        && (self.query.is_empty() || item.folded.contains(&self.query))
                        && self
                            .person
                            .as_ref()
                            .is_none_or(|allowed| allowed.contains(&item.id))
                })
                .collect(),
        );
    }
    /// The global person chip is dismissed when a source is selected. Keep the
    /// session's own query and sort, but never leave an invisible restriction.
    pub(super) fn reset_person(&mut self) {
        if self.person.take().is_some() {
            self.filter();
        }
    }
    fn change(&mut self, change: Change, selection: &mut Option<usize>) {
        let id = selection.and_then(|i| self.get(i)).map(|item| item.id);
        match change {
            Change::Query(text) => {
                self.query = text.trim().to_lowercase();
                self.filter();
            }
            Change::Sort(key) => {
                if key == self.key {
                    return;
                }
                self.key = key;
                self.asc = key.default_asc();
                self.sort();
            }
            Change::Reverse => {
                self.asc = !self.asc;
                Rc::make_mut(&mut self.order).reverse();
                self.filter();
            }
            Change::Person(items) => {
                self.person = items;
                self.filter();
            }
            Change::ShowHidden(show) => {
                self.show_hidden = show;
                self.filter();
            }
            Change::Hidden(id, hidden) => {
                if let Some(item) = Rc::make_mut(&mut self.all)
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    item.hidden = hidden;
                }
                self.filter();
            }
            Change::Favorite(id, starred) => {
                if let Some(item) = Rc::make_mut(&mut self.all)
                    .iter_mut()
                    .find(|item| item.id == id)
                {
                    item.starred = starred;
                }
                self.filter();
            }
            Change::SourceFilter(filter) => {
                self.source_filter = filter;
                self.filter();
            }
        }
        *selection = id.and_then(|id| self.position(id));
    }
}

pub(super) enum Change {
    Query(String),
    Sort(SortKey),
    Reverse,
    Person(Option<HashSet<vault::ItemId>>),
    ShowHidden(bool),
    Hidden(vault::ItemId, bool),
    Favorite(vault::ItemId, bool),
    SourceFilter(SourceFilter),
}

impl PhotosApp {
    // A fresh editor is allocated for every successful unlock, including reopens
    // of the same path. Its ID identifies the session without retaining it.
    pub(super) fn vault_session_index(&self, id: gpui_kit::EntityId) -> Option<usize> {
        self.vaults.iter().position(|slot| {
            slot.session
                .as_ref()
                .is_some_and(|s| s.search.entity_id() == id)
        })
    }
    pub(super) fn active_vault(&self) -> Option<&VaultSession> {
        self.vaults.get(self.current_vault?)?.session.as_ref()
    }
    pub(super) fn active_search(&self) -> Option<&Entity<InputState>> {
        match self.current_vault {
            Some(_) => self.active_vault().map(|session| &session.search),
            None => Some(&self.search_input),
        }
    }
    pub(super) fn change_vault_view(&mut self, change: Change, cx: &mut Context<Self>) {
        if self.gallery_open() && !matches!(&change, Change::Favorite(..)) {
            return;
        }
        let Some(session) = self
            .current_vault
            .and_then(|i| self.vaults.get_mut(i)?.session.as_mut())
        else {
            return;
        };
        session.items.change(change, &mut self.selected_vault_item);
        self.hovered_name = None;
        self.hovered_pin = None;
        self.scroll_handle
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    }
    // Each unlock owns its editor, including undo history. Never reuse a vault
    // editor for a folder, a different vault, or a subsequent unlock.
    pub(super) fn new_vault_search(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search vault…"));
        cx.subscribe(&input, |app, input, event: &InputEvent, cx| {
            if app.active_search() != Some(&input) {
                return;
            }
            if matches!(event, InputEvent::Change) {
                app.change_vault_view(Change::Query(input.read(cx).value().to_string()), cx);
            }
        })
        .detach();
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: u8, name: &str, size: u64, mtime: u64) -> VaultItem {
        VaultItem {
            id: [id; 16],
            name: name.into(),
            folded: name.to_lowercase(),
            size,
            mtime,
            added_at: mtime,
            starred: false,
            hidden: false,
        }
    }
    fn data() -> Vec<VaultItem> {
        vec![
            item(1, "Zürich.PNG", 3, 8),
            item(2, "Beach.jpg", 8, 2),
            item(3, "Zürich.PNG", 5, 1),
        ]
    }
    fn ids(view: &VaultView) -> Vec<u8> {
        (0..view.len())
            .map(|i| view.get(i).unwrap().id[0])
            .collect()
    }
    #[test]
    fn search_tracks_duplicate_names_by_id_and_clears_hidden_selection() {
        let mut view = VaultView::new(data());
        let mut sel = Some(2);
        view.change(Change::Query("  ZÜRICH.p  ".into()), &mut sel);
        assert_eq!(ids(&view), [1, 3]);
        assert_eq!(sel, Some(1));
        assert_eq!(view.count_label(), "2 of 3 items");
        view.change(Change::Reverse, &mut sel);
        assert_eq!(sel, Some(0));
        assert_eq!(view.get(0).unwrap().id, [3; 16]);
        view.change(Change::Query("none".into()), &mut sel);
        assert_eq!(sel, None);
        assert_eq!(view.count_label(), "0 of 3 items");
        assert!(view.get(0).is_none());
        view.change(Change::Query(String::new()), &mut sel);
        assert_eq!(ids(&view), [3, 1, 2]);
    }
    #[test]
    fn sort_directions_and_import_preserve_filtered_view() {
        let mut view = VaultView::new(data());
        let mut sel = None;
        view.change(Change::Sort(SortKey::Size), &mut sel);
        assert_eq!(ids(&view), [2, 3, 1]);
        view.change(Change::Sort(SortKey::Date), &mut sel);
        assert_eq!(ids(&view), [1, 2, 3]);
        view.change(Change::Sort(SortKey::Type), &mut sel);
        assert_eq!(ids(&view), [2, 1, 3]);
        view.change(Change::Query(".png".into()), &mut sel);
        let mut items = data();
        items.push(item(4, "A.png", 1, 4));
        items.push(item(5, "A.jpg", 1, 4));
        view.replace(items);
        assert_eq!(ids(&view), [4, 1, 3]);
        assert_eq!(view.position([1; 16]), Some(1));
        assert_eq!(view.all().len(), 5);
    }
    #[test]
    fn person_filter_combines_with_search_and_clears() {
        let mut view = VaultView::new(data());
        let mut sel = None;
        view.change(
            Change::Person(Some(HashSet::from([[1u8; 16], [3u8; 16]]))),
            &mut sel,
        );
        assert_eq!(ids(&view), [1, 3]);
        assert_eq!(view.count_label(), "2 of 3 items");
        view.change(Change::Query("zürich".into()), &mut sel);
        assert_eq!(ids(&view), [1, 3]);
        view.change(Change::Query("beach".into()), &mut sel);
        assert!(ids(&view).is_empty());
        view.change(Change::Query(String::new()), &mut sel);
        view.change(Change::Person(None), &mut sel);
        assert_eq!(ids(&view), [2, 1, 3]);
        assert_eq!(view.count_label(), "3 items");
    }

    #[test]
    fn reselecting_a_source_drops_only_the_person_restriction() {
        let mut view = VaultView::new(data());
        let mut selection = None;
        view.change(Change::Query("a".into()), &mut selection);
        let expected = ids(&view);
        assert!(!expected.is_empty());
        view.change(Change::Person(Some(HashSet::new())), &mut selection);
        assert_eq!(view.len(), 0);
        view.reset_person();
        assert_eq!(ids(&view), expected);
    }
    #[test]
    fn separate_and_reopened_views_start_unfiltered() {
        let mut first = VaultView::new(data());
        let other = VaultView::new(data());
        first.change(Change::Query("beach".into()), &mut None);
        assert_eq!(ids(&first), [2]);
        assert_eq!(other.len(), 3);
        drop(first);
        let reopened = VaultView::new(data());
        assert_eq!(reopened.count_label(), "3 items");
    }

    #[test]
    fn hidden_items_are_filtered_until_shown_and_can_be_restored() {
        let mut items = data();
        items[0].hidden = true;
        let mut view = VaultView::new(items);
        assert_eq!(ids(&view), [2, 3]);
        assert_eq!(view.count_label(), "2 of 3 items");
        view.set_show_hidden(true);
        assert_eq!(ids(&view), [2, 1, 3]);
        view.change(Change::ShowHidden(false), &mut None);
        assert_eq!(ids(&view), [2, 3]);
        view.change(Change::Hidden([1; 16], false), &mut None);
        assert_eq!(ids(&view), [2, 1, 3]);
        view.change(Change::Hidden([1; 16], true), &mut None);
        assert_eq!(ids(&view), [2, 3]);
    }

    #[test]
    fn date_filters_use_known_capture_dates_and_exclude_unreadable_and_non_images() {
        fn capture(year: i32, month: u32, day: u32) -> chrono::NaiveDateTime {
            chrono::NaiveDate::from_ymd_opt(year, month, day)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap()
        }

        let today = dates::today();
        let mut items = data();
        items[1].hidden = true;
        items.push(item(4, "movie.mp4", 1, 1));
        items.push(item(5, "unreadable.jpg", 1, 1));
        items.push(item(6, "new.jpg", 1, 1));
        let mut view = VaultView::new(items);
        assert_eq!(
            view.missing_capture_date_ids(),
            vec![[1; 16], [2; 16], [3; 16], [5; 16], [6; 16]]
        );
        view.set_capture_dates(HashMap::from([
            ([1; 16], dates::CaptureDate::Missing),
            (
                [2; 16],
                dates::CaptureDate::Date(capture(
                    chrono::Datelike::year(&today),
                    chrono::Datelike::month(&today),
                    chrono::Datelike::day(&today),
                )),
            ),
            ([3; 16], dates::CaptureDate::Date(capture(2015, 6, 15))),
            ([4; 16], dates::CaptureDate::Missing),
            ([5; 16], dates::CaptureDate::Unreadable),
        ]));
        assert_eq!(view.missing_capture_date_ids(), vec![[6; 16]]);
        assert_eq!(view.capture_date_unreadable(), 1);

        view.set_source_filter(SourceFilter::Date(dates::DateCategory::NoDate));
        assert_eq!(ids(&view), [1], "unknown and non-image items are not No Date");
        view.set_source_filter(SourceFilter::Date(dates::DateCategory::OnThisDay));
        assert!(ids(&view).is_empty(), "hidden anniversaries stay hidden");
        view.set_show_hidden(true);
        assert_eq!(ids(&view), [2]);
        view.set_source_filter(SourceFilter::Date(dates::DateCategory::Decade2000));
        assert!(ids(&view).is_empty());
        view.set_source_filter(SourceFilter::Date(dates::DateCategory::Decade2010));
        assert_eq!(ids(&view), [3]);
        if (2020..=2029).contains(&chrono::Datelike::year(&today)) {
            view.set_source_filter(SourceFilter::Date(dates::DateCategory::Decade2020));
            assert_eq!(ids(&view), [2]);
        }
    }

    #[test]
    fn smart_filters_combine_favorites_hidden_and_search() {
        let mut items = data();
        items[0].hidden = true;
        items[0].starred = true;
        items[1].starred = true;
        let mut view = VaultView::new(items);
        assert_eq!(ids(&view), [2, 3]);
        view.set_source_filter(SourceFilter::Favorites);
        assert_eq!(ids(&view), [2]);
        view.set_show_hidden(true);
        assert_eq!(ids(&view), [2, 1]);
        view.set_source_filter(SourceFilter::Hidden);
        assert_eq!(ids(&view), [1]);
        view.change(Change::Query("beach".into()), &mut None);
        assert!(ids(&view).is_empty());
        view.change(Change::Query(String::new()), &mut None);
        view.set_source_filter(SourceFilter::All);
        assert_eq!(ids(&view), [2, 1, 3]);
        view.change(Change::Favorite([2; 16], false), &mut None);
        view.set_source_filter(SourceFilter::Favorites);
        assert_eq!(ids(&view), [1]);
    }
}
