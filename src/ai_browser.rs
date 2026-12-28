//! Civitai discovery and explicit folder-based media downloads.
pub(crate) mod catalogue;
mod detail;
mod discovery;
pub(crate) use discovery::preview as fetch_preview;
mod filters;
use super::*;
use crate::ai_search::{self, AiResult, BrowseTab, SearchType};
use crate::civitai_download::{Config, Event, Mode, Quality};
use gpui_kit::component::checkbox::Checkbox;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Images,
    AiBrowser,
    People,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FeedView {
    Tag(ai_search::MediaTag),
    User(String),
}

impl FeedView {
    pub(crate) fn title(&self) -> String {
        match self {
            Self::Tag(tag) => format!("Images tagged “{}”", tag.name),
            Self::User(username) => format!("Images by “{username}”"),
        }
    }
}

#[derive(Clone)]
struct FeedReturn {
    browse: BrowseTab,
    query: String,
    search_type: SearchType,
    sort: &'static str,
}

#[derive(Clone, Debug)]
pub(crate) enum MediaTags {
    Loading,
    Ready(Vec<ai_search::MediaTag>),
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RetryAction {
    Search,
    LoadMore,
    Browse,
}

pub(super) struct AiBrowserState {
    pub(super) browse: BrowseTab,
    pub(crate) library: model_record::library::Library,
    pub(super) version_index: usize,
    pub(super) detail: detail::Detail,
    pub(super) grid_scroll: VirtualListScrollHandle,
    pub(super) show_downloads: bool,
    pub(super) model_slider: Entity<SliderState>,
    pub(super) mode: Mode,
    pub(super) identifier_input: Entity<InputState>,
    pub(super) filter_tags_input: Entity<InputState>,
    pub(super) max_pages_input: Entity<InputState>,
    pub(super) max_images_input: Entity<InputState>,
    pub(super) output_dir_input: Entity<InputState>,
    pub(super) quality: Quality,
    pub(super) redownload: bool,
    pub(super) skip_videos: bool,
    pub(super) deep_scan: bool,
    pub(super) no_sort: bool,
    pub(super) running: bool,
    pub(super) cancel: Option<Arc<AtomicBool>>,
    pub(super) downloaded: u64,
    pub(super) skipped: u64,
    pub(super) api_items: u64,
    pub(super) current_status: String,
    pub(super) finished_status: Option<String>,
    pub(super) log: Vec<(String, String)>,
    // ── CivitAI live search ──
    pub(super) search_input: Entity<InputState>,
    pub(crate) feed_view: Option<FeedView>,
    feed_return: Option<FeedReturn>,
    pub(super) search_query: String,
    pub(super) search_type: SearchType,
    filters: filters::Panel,
    pub(super) search_generation: u64,
    pub(super) loading: bool,
    pub(super) loading_more: bool,
    pub(super) error: Option<String>,
    pub(super) results: Rc<Vec<AiResult>>,
    sort: &'static str,
    cursor: Option<String>,
    visited: HashSet<String>,
    auto_page: bool,
    refresh_pending: bool,
    empty_pages: u8,
    pub(crate) failed_previews: HashSet<String>,
    pub(super) selected_result: Option<usize>,
    pub(crate) media_tags: HashMap<String, MediaTags>,
    pub(super) thumbs: HashMap<String, Arc<gpui_kit::RenderImage>>,
    pub(super) thumb_pending: HashSet<String>,
    pub(super) retry_remaining: Option<u64>,
    pub(super) retry_action: Option<RetryAction>,
}

fn default_output_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CivitAI")
}

fn expand_path(input: &str) -> PathBuf {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    if trimmed == "~"
        && let Some(home) = dirs::home_dir()
    {
        return home;
    }
    PathBuf::from(trimmed)
}

fn download_limit(text: &str) -> Result<Option<u64>, ()> {
    match text.trim() {
        "" => Ok(None),
        s => s.parse::<u64>().ok().filter(|n| *n > 0).map(Some).ok_or(()),
    }
}

#[test]
fn only_blank_limits_are_unlimited() {
    assert_eq!(download_limit(" "), Ok(None));
    assert_eq!(download_limit(" 12 "), Ok(Some(12)));
    for bad in ["0", "-1", "1o", "18446744073709551616"] {
        assert!(download_limit(bad).is_err());
    }
}

fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Username => "User",
        Mode::ModelId => "Model ID",
        Mode::Tag => "Tag",
        Mode::ModelVersion => "Model Version",
    }
}

fn identifier_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Username => "Username(s)",
        Mode::ModelId => "Model ID(s)",
        Mode::Tag => "Tag(s)",
        Mode::ModelVersion => "Model version ID(s)",
    }
}

fn identifier_hint(mode: Mode) -> &'static str {
    match mode {
        Mode::Username => "e.g. artist1, artist2",
        Mode::ModelId => "Numeric model IDs, comma-separated",
        Mode::Tag => "Tag(s), comma-separated (spaces become _)",
        Mode::ModelVersion => "Numeric model version IDs, comma-separated",
    }
}

impl AiBrowserState {
    pub(super) fn new(window: &mut Window, cx: &mut Context<PhotosApp>, model_size: f32) -> Self {
        let model_slider = cx.new(|_| {
            SliderState::new()
                .min(catalogue::MODEL_MIN)
                .max(catalogue::MODEL_MAX)
                .step(1.)
                .default_value(model_size)
        });
        cx.subscribe(
            &model_slider,
            |app, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    app.display.model_size = value.start().round();
                    cx.notify();
                }
                SliderEvent::Release(_) => app.display.save(),
            },
        )
        .detach();
        let output = default_output_dir();
        let identifier_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Username(s), comma-separated"));
        let filter_tags_input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Optional tag(s), comma-separated"));
        let max_pages_input = cx.new(|cx| InputState::new(window, cx).placeholder("Unlimited"));
        let max_images_input = cx.new(|cx| InputState::new(window, cx).placeholder("Unlimited"));
        let output_dir_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(output.to_string_lossy().to_string())
        });
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search CivitAI…"));
        cx.subscribe(
            &search_input,
            |app: &mut PhotosApp, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = app
                        .ai_browser
                        .search_input
                        .read(cx)
                        .value()
                        .trim()
                        .to_string();
                    if query != app.ai_browser.search_query {
                        app.ai_browser.search_query = query;
                        app.ai_browser.selected_result = None;
                        if app.ai_browser.search_query.is_empty() {
                            app.begin_browse_load(cx, 0);
                        } else {
                            app.schedule_ai_search(cx);
                        }
                    }
                }
            },
        )
        .detach();
        Self {
            browse: BrowseTab::Models,
            version_index: 0,
            detail: detail::Detail::default(),
            grid_scroll: VirtualListScrollHandle::new(),
            library: model_record::library::Library::new(window, cx),
            show_downloads: false,
            model_slider,
            mode: Mode::Username,
            identifier_input,
            filter_tags_input,
            max_pages_input,
            max_images_input,
            output_dir_input,
            quality: Quality::Sd,
            redownload: false,
            skip_videos: false,
            deep_scan: false,
            no_sort: false,
            running: false,
            cancel: None,
            downloaded: 0,
            skipped: 0,
            api_items: 0,
            current_status: String::new(),
            finished_status: None,
            log: Vec::new(),
            search_input,
            feed_view: None,
            feed_return: None,
            search_query: String::new(),
            search_type: SearchType::Model,
            filters: filters::Panel::new(window, cx),
            search_generation: 0,
            loading: false,
            loading_more: false,
            error: None,
            results: Rc::default(),
            sort: BrowseTab::Models.sorts()[0],
            cursor: None,
            visited: HashSet::new(),
            auto_page: false,
            refresh_pending: false,
            empty_pages: 0,
            failed_previews: HashSet::new(),
            selected_result: None,
            media_tags: HashMap::new(),
            thumbs: HashMap::new(),
            thumb_pending: HashSet::new(),
            retry_remaining: None,
            retry_action: None,
        }
    }
}

impl PhotosApp {
    pub(super) fn switch_to_images(&mut self, cx: &mut Context<Self>) {
        self.insights.open = false;
        if self.active_section != Section::Images {
            self.stop_video();
            self.active_section = Section::Images;
            cx.notify();
        } else {
            self.toggle_sources(cx);
        }
        self.rebuild_source_tree(cx);
    }

    pub(super) fn select_ai_browser(&mut self, cx: &mut Context<Self>) {
        if edition::is_store() {
            return;
        }
        self.insights.open = false;
        self.active_section = Section::AiBrowser;
        self.rebuild_source_tree(cx);
        self.ai_browser.show_downloads = false;
        self.hovered_name = None;
        if self.ai_browser.library.active {
            cx.notify();
            return;
        }
        if self.ai_browser.refresh_pending
            || self.ai_browser.search_query.trim().is_empty()
                && self.ai_browser.results.is_empty()
                && self.ai_browser.error.is_none()
                && self.ai_browser.cursor.is_none()
                && !self.ai_browser.loading
        {
            self.begin_browse_load(cx, 0);
        }
        cx.notify();
    }

    pub(super) fn select_ai_browse_tab(
        &mut self,
        browse: BrowseTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ai_browser.browse == browse
            && self.ai_browser.feed_view.is_none()
            && self.ai_browser.search_query.trim().is_empty()
            && !self.ai_browser.results.is_empty()
        {
            return;
        }
        self.ai_browser.feed_view = None;
        self.ai_browser.feed_return = None;
        if self.ai_browser.browse != browse {
            self.ai_browser.browse = browse;
            self.ai_browser.sort = browse.sorts()[0];
            self.ai_browser.search_type = browse.fields()[0];
            self.ai_browser.search_input.update(cx, |input, cx| {
                input.set_placeholder(
                    if browse == BrowseTab::Models {
                        "Search CivitAI…"
                    } else {
                        "Creator username…"
                    },
                    window,
                    cx,
                )
            });
        }
        self.ai_browser.search_query.clear();
        if !self.ai_browser.search_input.read(cx).value().is_empty() {
            self.ai_browser
                .search_input
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.begin_browse_load(cx, 0);
    }

    pub(crate) fn open_tag_viewer(
        &mut self,
        tag: ai_search::MediaTag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_feed_view(FeedView::Tag(tag), window, cx);
    }

    pub(crate) fn open_user_viewer(
        &mut self,
        username: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !username.trim().is_empty() {
            self.open_feed_view(FeedView::User(username.trim().to_string()), window, cx);
        }
    }

    fn open_feed_view(&mut self, view: FeedView, window: &mut Window, cx: &mut Context<Self>) {
        if edition::is_store() {
            return;
        }
        self.stop_video();
        if self.ai_browser.feed_view.is_none() {
            self.ai_browser.feed_return = Some(FeedReturn {
                browse: self.ai_browser.browse,
                query: self.ai_browser.search_query.clone(),
                search_type: self.ai_browser.search_type,
                sort: self.ai_browser.sort,
            });
        }
        self.active_section = Section::AiBrowser;
        self.ai_browser.library.active = false;
        self.ai_browser.show_downloads = false;
        self.ai_browser.detail = detail::Detail::default();
        self.ai_browser.browse = BrowseTab::Images;
        self.ai_browser.sort = BrowseTab::Images.sorts()[0];
        self.ai_browser.search_type = SearchType::User;
        self.ai_browser.search_query.clear();
        self.ai_browser.search_input.update(cx, |input, cx| {
            input.set_placeholder("Creator username…", window, cx);
            input.set_value("", window, cx);
        });
        self.ai_browser.feed_view = Some(view);
        self.hovered_name = None;
        self.begin_ai_search(cx, 0);
    }

    pub(crate) fn close_feed_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_browser.feed_view.take().is_none() {
            return;
        }
        let Some(ret) = self.ai_browser.feed_return.take() else {
            self.begin_browse_load(cx, 0);
            cx.notify();
            return;
        };
        self.ai_browser.browse = ret.browse;
        self.ai_browser.sort = ret.sort;
        self.ai_browser.search_type = ret.search_type;
        self.ai_browser.search_query = ret.query.clone();
        let placeholder = if ret.browse == BrowseTab::Models {
            "Search CivitAI…"
        } else {
            "Creator username…"
        };
        self.ai_browser.search_input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(ret.query, window, cx);
        });
        self.begin_browse_load(cx, 0);
        cx.notify();
    }

    pub(super) fn begin_browse_load(&mut self, cx: &mut Context<Self>, debounce_ms: u64) {
        self.begin_ai_search(cx, debounce_ms);
    }

    pub(super) fn set_ai_search_type(&mut self, search_type: SearchType, cx: &mut Context<Self>) {
        if self.ai_browser.search_type != search_type {
            self.ai_browser.search_type = search_type;
            if !self.ai_browser.search_query.trim().is_empty() {
                self.ai_browser.selected_result = None;
                self.schedule_ai_search(cx);
            } else {
                cx.notify();
            }
        }
    }

    pub(super) fn schedule_ai_search(&mut self, cx: &mut Context<Self>) {
        self.begin_ai_search(cx, 350);
    }

    pub(super) fn start_ai_search_now(&mut self, cx: &mut Context<Self>) {
        self.begin_ai_search(cx, 0);
    }

    pub(crate) fn change_ai_preferences(
        &mut self,
        site: ai_search::Site,
        ratings: ai_search::Ratings,
        cx: &mut Context<Self>,
    ) {
        let refresh = site != self.display.ai_site
            || (ratings != self.display.ai_ratings && self.ai_browser.browse != BrowseTab::Models);
        if site != self.display.ai_site {
            self.ai_browser.filters.invalidate_options();
        }
        self.display.ai_site = site;
        self.display.ai_ratings = ratings;
        self.display.save();
        if refresh {
            self.clear_ai_results();
            self.ai_browser.thumbs.clear();
            self.ai_browser.refresh_pending = true;
            self.refresh_ai_if_visible(cx);
        }
        cx.notify();
    }

    pub(crate) fn refresh_ai_if_visible(&mut self, cx: &mut Context<Self>) {
        if self.ai_browser.refresh_pending
            && !self.settings_open
            && self.active_section == Section::AiBrowser
            && !self.ai_browser.show_downloads
            && !self.ai_browser.library.active
        {
            self.start_ai_search_now(cx);
        }
    }

    fn clear_ai_results(&mut self) {
        let ai = &mut self.ai_browser;
        ai.loading = false;
        ai.loading_more = false;
        ai.error = None;
        ai.search_generation = ai.search_generation.wrapping_add(1);
        ai.detail = detail::Detail::default();
        ai.results = Rc::default();
        ai.selected_result = None;
        ai.cursor = None;
        ai.visited.clear();
        ai.auto_page = false;
        ai.empty_pages = 0;
        ai.retry_remaining = None;
        ai.retry_action = None;
        ai.failed_previews.clear();
    }

    pub(crate) fn enter_model_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Records come from the AI Browser, which the Store edition lacks.
        if edition::is_store()
            || self.archive_review.is_some()
            || self.model_record.is_some()
            || self.settings_open
            || self.vault_prompt.is_some()
            || self.map_overlay.is_some()
            || self.about_open
            || self.guide_open
            || self.filters_open()
        {
            return;
        }
        if self.gallery_open() {
            self.close_viewer(cx);
        }
        let ai = &mut self.ai_browser;
        // Invalidate pending searches, paging and retries. No local query ever
        // enters the Discover editor, including when switching back.
        if ai.loading || ai.loading_more || ai.retry_remaining.is_some() || ai.detail.open {
            self.clear_ai_results();
            self.ai_browser.refresh_pending = true;
        }
        self.active_section = Section::AiBrowser;
        self.ai_browser.show_downloads = false;
        self.ai_browser.library.active = true;
        self.hovered_name = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }
    fn begin_ai_search(&mut self, cx: &mut Context<Self>, debounce_ms: u64) {
        if self.ai_browser.library.active {
            self.ai_browser.refresh_pending = true;
            return;
        }
        self.clear_ai_results();
        self.ai_browser.refresh_pending = false;
        self.request_ai_page(debounce_ms, cx);
    }

    fn begin_rate_limit_countdown(
        &mut self,
        action: RetryAction,
        seconds: u64,
        cx: &mut Context<Self>,
    ) {
        self.ai_browser.retry_action = Some(action);
        self.ai_browser.retry_remaining = Some(seconds);
        let generation = self.ai_browser.search_generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let done = this
                    .update(cx, |app, cx| {
                        if app.ai_browser.search_generation != generation {
                            return true;
                        }
                        let Some(remaining) = app.ai_browser.retry_remaining else {
                            return true;
                        };
                        if remaining <= 1 {
                            app.ai_browser.retry_remaining = None;
                            let action = app.ai_browser.retry_action.take();
                            app.ai_browser.error = None;
                            match action {
                                Some(RetryAction::Search) => app.start_ai_search_now(cx),
                                Some(RetryAction::LoadMore) => app.load_more_ai_results(cx),
                                Some(RetryAction::Browse) => app.begin_browse_load(cx, 0),
                                None => {
                                    cx.notify();
                                }
                            }
                            true
                        } else {
                            app.ai_browser.retry_remaining = Some(remaining - 1);
                            cx.notify();
                            false
                        }
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn load_more_ai_results(&mut self, cx: &mut Context<Self>) {
        let ai = &self.ai_browser;
        if !ai.loading && !ai.loading_more && ai.cursor.is_some() && ai.retry_remaining.is_none() {
            self.request_ai_page(0, cx);
        }
    }

    pub(super) fn ai_search_controls(
        &self,
        cx: &mut Context<Self>,
        width: f32,
    ) -> gpui_kit::AnyElement {
        let tab = self.ai_browser.browse;
        let current_type = self.ai_browser.search_type;
        let weak = cx.entity().downgrade();
        let type_button = Button::new("ai-search-type")
            .outline()
            .small()
            .label(current_type.label())
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for &option in tab.fields() {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(option.label())
                            .checked(option == current_type)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| app.set_ai_search_type(option, cx))
                                    .ok();
                            }),
                    );
                }
                menu
            });
        let site = self.display.ai_site;
        let weak = cx.entity().downgrade();
        let site_picker = Button::new("ai-site")
            .xsmall()
            .ghost()
            .label(site.host())
            .dropdown_caret(true)
            .tooltip("Catalogue site — switching repeats this search on the chosen site")
            .dropdown_menu(move |mut menu, _, _| {
                for choice in [ai_search::Site::Red, ai_search::Site::Com] {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(choice.host())
                            .checked(site == choice)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| {
                                    if app.display.ai_site != choice {
                                        app.change_ai_preferences(
                                            choice,
                                            app.display.ai_ratings,
                                            cx,
                                        );
                                    }
                                })
                                .ok();
                            }),
                    );
                }
                menu
            });
        let mut row = h_flex()
            .flex_wrap()
            .justify_center()
            .min_w_0()
            .gap_2()
            .items_center()
            .child(
                div().w(px(width)).child(
                    Input::new(&self.ai_browser.search_input)
                        .cleanable(true)
                        .prefix(site_picker),
                ),
            )
            .children((tab == BrowseTab::Models).then_some(type_button))
            .child(self.ai_sort_control(cx))
            .child(self.ai_filter_button(cx));
        if let Some(retry) = self.retry_ai_page(cx) {
            row = row.child(retry);
        } else {
            row = row.child(
                Button::new("refresh-ai")
                    .small()
                    .outline()
                    .label(if self.ai_browser.error.is_some() {
                        "Retry"
                    } else {
                        "Refresh"
                    })
                    .disabled(self.ai_browser.loading || self.ai_browser.retry_remaining.is_some())
                    .on_click(cx.listener(|app, _, _, cx| app.start_ai_search_now(cx))),
            );
        }
        row.into_any_element()
    }

    fn retry_ai_page(&self, cx: &Context<Self>) -> Option<Button> {
        self.ai_browser.cursor.as_ref()?;
        let error = self.ai_browser.error.as_ref()?;
        Some(
            Button::new("ai-retry-page")
                .small()
                .outline()
                .label("Retry page")
                .tooltip(error.clone())
                .disabled(self.ai_browser.retry_remaining.is_some())
                .on_click(cx.listener(|app, _, _, cx| {
                    app.ai_browser.empty_pages = 0;
                    app.load_more_ai_results(cx);
                })),
        )
    }
    pub(super) fn start_ai_download(&mut self, cx: &mut Context<Self>) {
        let mode = self.ai_browser.mode;
        let raw_ids = self
            .ai_browser
            .identifier_input
            .read(cx)
            .value()
            .to_string();
        let identifiers: Vec<String> = raw_ids
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if identifiers.is_empty() {
            self.ai_browser.finished_status = Some(format!(
                "Enter at least one {}.",
                identifier_label(mode).to_lowercase()
            ));
            cx.notify();
            return;
        }
        if matches!(mode, Mode::ModelId | Mode::ModelVersion) {
            let valid = identifiers.iter().all(|id| {
                id.chars().all(|c| c.is_ascii_digit()) && id.parse::<u64>().is_ok_and(|n| n > 0)
            });
            if !valid {
                self.ai_browser.finished_status =
                    Some("Model IDs must be positive numbers.".to_string());
                cx.notify();
                return;
            }
        }

        let output = expand_path(&self.ai_browser.output_dir_input.read(cx).value());
        if output.as_os_str().is_empty() {
            self.ai_browser.finished_status = Some("Choose an output folder.".to_string());
            cx.notify();
            return;
        }

        let mut config = Config::new(mode, identifiers);
        config.output_dir = output;
        config.quality = self.ai_browser.quality;
        config.allow_redownload = self.ai_browser.redownload;
        config.skip_videos = self.ai_browser.skip_videos;
        config.no_sort = self.ai_browser.no_sort;
        config.deep_scan = self.ai_browser.deep_scan;
        let (Ok(pages), Ok(images)) = (
            download_limit(&self.ai_browser.max_pages_input.read(cx).value()),
            download_limit(&self.ai_browser.max_images_input.read(cx).value()),
        ) else {
            self.ai_browser.finished_status = Some(
                "Enter positive whole numbers for limits, or leave blank for unlimited.".into(),
            );
            cx.notify();
            return;
        };
        config.max_pages = pages;
        config.max_images = images;
        if matches!(mode, Mode::Username | Mode::ModelVersion) {
            let raw_tags = self
                .ai_browser
                .filter_tags_input
                .read(cx)
                .value()
                .to_string();
            let tags: Vec<String> = raw_tags
                .split(',')
                .map(|t| t.trim().replace(' ', "_"))
                .filter(|t| !t.is_empty())
                .collect();
            if !tags.is_empty() {
                config.filter_tags = Some(tags);
            }
        }
        let db_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("assetvault");
        let _ = std::fs::create_dir_all(&db_dir);
        config.db_path = db_dir.join("civitai-tracking.sqlite");
        self.enqueue_download(config, cx);
    }

    pub(crate) fn run_download(&mut self, config: Config, cx: &mut Context<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.ai_browser.cancel = Some(Arc::clone(&cancel));
        self.ai_browser.running = true;
        self.ai_browser.downloaded = 0;
        self.ai_browser.skipped = 0;
        self.ai_browser.api_items = 0;
        self.ai_browser.current_status = "Starting…".to_string();
        self.ai_browser.finished_status = None;
        self.ai_browser.log.clear();
        self.activity.begin_transfer_stage(
            activity::TaskStage::Downloads,
            None,
            activity::StageUnit::Files,
        );
        cx.notify();

        let (tx, rx) = mpsc::channel::<Event>();
        let thread_tx = tx.clone();
        let worker = std::thread::spawn(move || {
            let observer: crate::civitai_download::EventSink = Arc::new(move |event: Event| {
                let _ = thread_tx.send(event);
            });
            match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime
                    .block_on(crate::civitai_download::run_with_observer(
                        config, observer, cancel,
                    ))
                    .map_err(|e| e.to_string()),
                Err(e) => Err(format!("Failed to start download runtime: {e}")),
            }
        });
        drop(tx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let mut events = Vec::new();
                // A failed downloader setup can leave a log observer holding a sender.
                let finished = worker.is_finished();
                while let Ok(event) = rx.try_recv() {
                    events.push(event);
                }
                if !events.is_empty() {
                    this.update(cx, |app, cx| app.apply_ai_events(events, cx))
                        .ok();
                }
                if finished {
                    let outcome = worker
                        .join()
                        .unwrap_or_else(|_| Err("Download worker stopped unexpectedly".into()));
                    this.update(cx, |app, cx| {
                        let warning = outcome
                            .as_ref()
                            .map(|s| s.output_warning())
                            .unwrap_or_default();
                        let state = match &outcome {
                            _ if app
                                .ai_browser
                                .cancel
                                .as_ref()
                                .is_some_and(|c| c.load(Ordering::Relaxed)) =>
                            {
                                activity::Outcome::Cancelled
                            }
                            Ok(summary) if summary.success => activity::Outcome::Completed,
                            _ => activity::Outcome::Failed,
                        };
                        app.ai_browser.finished_status = Some(
                            match outcome {
                                Err(error) => format!("Download failed: {error}"),
                                Ok(_)
                                    if app
                                        .ai_browser
                                        .cancel
                                        .as_ref()
                                        .is_some_and(|c| c.load(Ordering::Relaxed)) =>
                                {
                                    "Cancelled".into()
                                }
                                Ok(summary) if summary.success => "Completed".into(),
                                Ok(_) => "Finished with errors".into(),
                            } + &warning,
                        );
                        app.finish_ai_worker(cx);
                        app.finish_download(state, &warning, cx);
                    })
                    .ok();
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn cancel_ai_download(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.ai_browser.cancel {
            cancel.store(true, Ordering::Relaxed);
            self.ai_browser.finished_status = Some("Cancelling…".to_string());
            cx.notify();
        }
    }

    fn apply_ai_events(&mut self, events: Vec<Event>, cx: &mut Context<Self>) {
        for event in events {
            match event {
                Event::Log { level, message } => {
                    self.ai_browser.log.push((level, message));
                    if self.ai_browser.log.len() > 500 {
                        let excess = self.ai_browser.log.len() - 500;
                        self.ai_browser.log.drain(0..excess);
                    }
                }
                Event::Progress {
                    downloaded,
                    skipped,
                    api_items,
                } => {
                    self.ai_browser.downloaded = downloaded;
                    self.ai_browser.skipped = skipped;
                    self.ai_browser.api_items = api_items;
                    self.activity
                        .update_transfer_progress(downloaded, 0, skipped);
                }
                Event::Status { status } => {
                    self.ai_browser.current_status = status;
                }
                Event::Finished {
                    downloaded,
                    skipped,
                    no_meta: _,
                    api_items,
                    success,
                } => {
                    self.ai_browser.downloaded = downloaded;
                    self.ai_browser.skipped = skipped;
                    self.ai_browser.api_items = api_items;
                    self.activity
                        .update_transfer_progress(downloaded, 0, skipped);
                    self.ai_browser.finished_status = Some(if success {
                        "Completed".to_string()
                    } else {
                        "Finished with errors".to_string()
                    });
                }
            }
        }
        cx.notify();
    }

    fn finish_ai_worker(&mut self, cx: &mut Context<Self>) {
        self.ai_browser.running = false;
        self.ai_browser.cancel = None;
        if self.ai_browser.finished_status.is_none()
            || self.ai_browser.finished_status.as_deref() == Some("Cancelling…")
        {
            self.ai_browser.finished_status = Some(if self.ai_browser.current_status.is_empty() {
                "Finished".to_string()
            } else {
                self.ai_browser.current_status.clone()
            });
        }
        cx.notify();
    }

    pub(super) fn open_ai_output(&mut self, cx: &mut Context<Self>) {
        let dir = expand_path(&self.ai_browser.output_dir_input.read(cx).value());
        if !dir.is_dir() {
            self.ai_browser.finished_status = Some(format!("Folder not found: {}", dir.display()));
            cx.notify();
            return;
        }
        let index = match self.folders.iter().position(|p| p == &dir) {
            Some(i) => i,
            None => {
                self.folders.push(dir);
                self.folders.len() - 1
            }
        };
        self.active_section = Section::Images;
        self.vault_focus_pending = self.current_vault.is_some();
        self.current_vault = None;
        self.selected_vault_item = None;
        self.selected = None;
        self.meta_cache = None;
        self.meta_created = None;
        self.current_folder = Some(index);
        self.load_current_folder(cx);
        self.scroll_handle
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    }

    pub(super) fn render_ai_downloads(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let mode = self.ai_browser.mode;
        let quality = self.ai_browser.quality;
        let running = self.ai_browser.running;
        let redownload = self.ai_browser.redownload;
        let skip_videos = self.ai_browser.skip_videos;
        let deep_scan = self.ai_browser.deep_scan;
        let no_sort = self.ai_browser.no_sort;
        let downloaded = self.ai_browser.downloaded;
        let skipped = self.ai_browser.skipped;
        let api_items = self.ai_browser.api_items;
        let current_status = self.ai_browser.current_status.clone();
        let finished_status = self.ai_browser.finished_status.clone();
        let output_text = self
            .ai_browser
            .output_dir_input
            .read(cx)
            .value()
            .to_string();
        let output_exists = expand_path(&output_text).is_dir();
        let log_tail: Vec<(String, String)> = {
            let log = &self.ai_browser.log;
            let start = log.len().saturating_sub(16);
            log[start..].to_vec()
        };

        let heading = |title: &'static str| {
            div()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(title)
        };

        let mode_button = |m: Mode, cx: &mut Context<Self>| {
            let selected = m == mode;
            let id = match m {
                Mode::Username => "ai-mode-user",
                Mode::ModelId => "ai-mode-model",
                Mode::Tag => "ai-mode-tag",
                Mode::ModelVersion => "ai-mode-model-version",
            };
            let button = Button::new(id).small().label(mode_label(m));
            let button = if selected {
                button.primary()
            } else {
                button.outline()
            };
            button.on_click(cx.listener(move |app, _, _, cx| {
                app.ai_browser.mode = m;
                cx.notify();
            }))
        };

        let quality_button = |q: Quality, label: &'static str, cx: &mut Context<Self>| {
            let selected = q == quality;
            let id = match q {
                Quality::Sd => "ai-quality-sd",
                Quality::Hd => "ai-quality-hd",
            };
            let button = Button::new(id).small().label(label);
            let button = if selected {
                button.primary()
            } else {
                button.outline()
            };
            button.on_click(cx.listener(move |app, _, _, cx| {
                app.ai_browser.quality = q;
                cx.notify();
            }))
        };

        let form = v_flex()
            .w_full()
            .max_w(px(760.))
            .gap_3()
            .p_4()
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(heading("Download images and videos from Civitai"))
            .child(div().text_sm().child("The folder downloader uses civitai.com independently of the search site. Media only, not model weights. Files and metadata are saved unencrypted with a local tracking database. Results may include mature content. Review the limits before starting."))
            .child(
                v_flex().gap_2()
                    .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Source"))
                    .child(
                        h_flex().gap_1().flex_wrap()
                            .child(mode_button(Mode::Username, cx))
                            .child(mode_button(Mode::ModelId, cx))
                            .child(mode_button(Mode::Tag, cx))
                            .child(mode_button(Mode::ModelVersion, cx))
                    )
            )
            .child(
                v_flex().gap_1()
                    .child(div().text_xs().text_color(cx.theme().muted_foreground)
                        .child(identifier_label(mode)))
                    .child(
                        Input::new(&self.ai_browser.identifier_input)
                            .cleanable(true)
                    )
                    .child(div().text_xs().text_color(cx.theme().muted_foreground)
                        .child(identifier_hint(mode)))
            )
            .children(matches!(mode, Mode::Username | Mode::ModelVersion).then(|| {
                v_flex().gap_1()
                    .child(div().text_xs().text_color(cx.theme().muted_foreground)
                        .child("Filter tags (optional)"))
                    .child(Input::new(&self.ai_browser.filter_tags_input).cleanable(true))
            }))
            .child(
                h_flex().gap_4().items_start().flex_wrap()
                    .child(
                        v_flex().gap_2()
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Quality"))
                            .child(
                                h_flex().gap_1()
                                    .child(quality_button(Quality::Sd, "SD", cx))
                                    .child(quality_button(Quality::Hd, "HD", cx))
                            )
                    )
                    .child(
                        v_flex().gap_1()
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Max pages"))
                            .child(div().w(px(120.)).child(Input::new(&self.ai_browser.max_pages_input)))
                    )
                    .child(
                        v_flex().gap_1()
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Max images"))
                            .child(div().w(px(120.)).child(Input::new(&self.ai_browser.max_images_input)))
                    )
            )
            .child(
                h_flex().gap_4().flex_wrap()
                    .child(Checkbox::new("ai-redownload").label("Allow re-download").checked(redownload)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.ai_browser.redownload = !app.ai_browser.redownload;
                            cx.notify();
                        })))
                    .child(Checkbox::new("ai-skip-videos").label("Skip videos").checked(skip_videos)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.ai_browser.skip_videos = !app.ai_browser.skip_videos;
                            cx.notify();
                        })))
                    .child(Checkbox::new("ai-deep-scan").label("Deep scan").checked(deep_scan)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.ai_browser.deep_scan = !app.ai_browser.deep_scan;
                            cx.notify();
                        })))
                    .child(Checkbox::new("ai-no-sort").label("Don't sort into model folders").checked(no_sort)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.ai_browser.no_sort = !app.ai_browser.no_sort;
                            cx.notify();
                        })))
            )
            .child(
                v_flex().gap_1()
                    .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Output folder"))
                    .child(Input::new(&self.ai_browser.output_dir_input).cleanable(true))
            )
            .child(
                h_flex().gap_2().items_center().flex_wrap()
                    .child(
                        Button::new("ai-start").small().primary()
                            .icon(Icon::new(gpui_kit::assets::IconName::Play))
                            .label(if running { "Add to queue" } else { "Start Download" })
                            .on_click(cx.listener(|app, _, _, cx| app.start_ai_download(cx)))
                    )
                    .children(running.then(|| {
                        Button::new("ai-cancel").small().outline()
                            .icon(Icon::new(gpui_kit::assets::IconName::Square))
                            .label("Cancel")
                            .on_click(cx.listener(|app, _, _, cx| app.cancel_ai_download(cx)))
                    }))
                    .children((!running && output_exists).then(|| {
                        Button::new("ai-open-output").small().outline()
                            .icon(Icon::new(gpui_kit::assets::IconName::FolderOpen))
                            .label("Open in PrismVault")
                            .on_click(cx.listener(|app, _, _, cx| app.open_ai_output(cx)))
                    }))
            )
            .child(
                v_flex().gap_1()
                    .child(
                        div().text_xs().text_color(cx.theme().secondary_foreground)
                            .child(format!(
                                "Downloaded {downloaded} · Skipped {skipped} · API items {api_items}"
                            ))
                    )
                    .children((!current_status.is_empty()).then(|| {
                        div().text_xs().text_color(cx.theme().muted_foreground)
                            .child(format!("Status: {current_status}"))
                    }))
                    .children(finished_status.map(|s| {
                        div().text_xs().font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(s)
                    }))
            );

        let log_card =
            v_flex()
                .w_full()
                .max_w(px(760.))
                .gap_2()
                .p_4()
                .rounded(px(12.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(heading("Transfer log"))
                .child(v_flex().id("ai-log").gap_1().min_h(px(60.)).children(
                    if log_tail.is_empty() {
                        vec![
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("No activity yet.")
                                .into_any_element(),
                        ]
                    } else {
                        log_tail
                            .iter()
                            .map(|(level, message)| {
                                let color = if level == "ERROR" {
                                    cx.theme().danger
                                } else if level == "WARNING" {
                                    cx.theme().blue
                                } else {
                                    cx.theme().muted_foreground
                                };
                                div()
                                    .text_xs()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(color)
                                    .child(message.clone())
                                    .into_any_element()
                            })
                            .collect()
                    },
                ));

        let body = v_flex()
            .id("ai-browser-body")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .bg(cx.theme().background)
            .p_4()
            .gap_4()
            .child(h_flex().w_full().justify_center().child(form))
            .child(h_flex().w_full().justify_center().child(log_card));

        let header = h_flex()
            .flex_shrink_0()
            .w_full()
            .h(px(46.))
            .px_4()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .children((cfg!(not(target_os = "macos"))).then(|| self.activity_toggle(cx)))
            .child(
                Button::new("ai-back-to-catalogue")
                    .small()
                    .ghost()
                    .label(if self.ai_browser.detail.open {
                        "← Model"
                    } else {
                        "← Browse"
                    })
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.ai_browser.show_downloads = false;
                        app.refresh_ai_if_visible(cx);
                        app.focus_handle.focus(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Media downloads"),
            )
            .child(div().flex_1())
            .children(running.then(|| {
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        Icon::new(gpui_kit::assets::IconName::LoaderCircle)
                            .with_size(px(14.))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Downloading…"),
                    )
            }));

        let main = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .on_drag_move::<panels::Panel>(
                cx.listener(|app, event, window, cx| app.drag_panel(event, window, cx)),
            );
        #[cfg(target_os = "macos")]
        let main = main.child(self.app_title_bar(window, cx));
        main.child(header.child(self.activity_button(cx)))
            .child(body)
            .children(self.activity_panel(window, cx))
            .into_any_element()
    }
}
