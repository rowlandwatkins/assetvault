//! One request scope per generation; only virtualised rows schedule previews.
use super::*;
use std::ops::Range;
const MAX_PENDING: usize = 6;
const CACHE_TARGET: usize = 96;

fn preview_order(rows: Range<usize>, cols: usize, len: usize) -> impl Iterator<Item = usize> {
    let start = (rows.start * cols).min(len);
    let end = (rows.end * cols).min(len);
    (start..end)
        .chain(end..(end + cols).min(len))
        .chain(start.saturating_sub(cols)..start)
}
pub(crate) fn preview(url: &str, edge: u32) -> Option<Arc<gpui_kit::RenderImage>> {
    let bytes = ai_search::fetch_thumbnail_bytes(url)?;
    let (w, h) = media::thumb::memory_dimensions(&bytes)?;
    if u64::from(w) * u64::from(h) > 12_000_000 {
        return None;
    }
    let image = media::thumb::decode_oriented(&bytes)?;
    let decoded = if w.max(h) > edge {
        image.thumbnail(edge, edge)
    } else {
        image
    }
    .into_rgba8();
    render_image_from_rgba(decoded.width(), decoded.height(), decoded.into_raw())
}
impl PhotosApp {
    pub(super) fn request_ai_page(&mut self, delay: u64, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        if ai.library.active {
            return;
        }
        let generation = ai.search_generation;
        let (filters, query, field, tag_ids) = match &ai.feed_view {
            Some(FeedView::Tag(tag)) => (
                ai_search::filters::Filters::default(),
                String::new(),
                SearchType::User,
                Some(vec![tag.id]),
            ),
            Some(FeedView::User(username)) => (
                ai_search::filters::Filters::default(),
                username.clone(),
                SearchType::User,
                None,
            ),
            None => (
                ai.filters.applied.get(ai.browse).clone(),
                ai.search_query.clone(),
                ai.search_type,
                None,
            ),
        };
        let scope = ai_search::Discovery {
            filters,
            site: self.display.ai_site,
            ratings: self.display.ai_ratings,
            tab: ai.browse,
            field,
            query,
            sort: ai.sort,
            tag_ids,
        };
        let cursor = ai.cursor.clone();
        ai.loading = cursor.is_none();
        ai.loading_more = !ai.loading;
        ai.error = None;
        ai.auto_page = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            if delay > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
            }
            if !this
                .update(cx, |app, _| app.ai_browser.search_generation == generation)
                .unwrap_or(false)
            {
                return;
            }
            let token = cursor.clone();
            let result = cx
                .background_executor()
                .spawn(async move { scope.fetch(token.as_deref()) })
                .await;
            this.update(cx, |app, cx| {
                let ai = &mut app.ai_browser;
                if ai.search_generation != generation {
                    return;
                }
                ai.loading = false;
                ai.loading_more = false;
                match result {
                    Ok(page) => {
                        if let Some(c) = cursor {
                            ai.visited.insert(c);
                        } else if app.active_section == Section::AiBrowser {
                            ai.grid_scroll
                                .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                        }
                        let rows = Rc::make_mut(&mut ai.results);
                        let old = rows.len();
                        let mut seen: HashSet<_> = rows.iter().map(|r| r.key.clone()).collect();
                        rows.extend(
                            page.results
                                .into_iter()
                                .filter(|r| seen.insert(r.key.clone())),
                        );
                        ai.cursor = page.next.filter(|c| !ai.visited.contains(c));
                        ai.empty_pages = if rows.len() == old {
                            ai.empty_pages + 1
                        } else {
                            0
                        };
                        ai.auto_page = ai.cursor.is_some();
                        if ai.auto_page && ai.empty_pages > 0 {
                            // No new grid row may appear to trigger the next page.
                            if ai.empty_pages >= 3 {
                                ai.auto_page = false;
                                ai.error = Some(
                                    "No new results in three pages. Retry to continue.".into(),
                                );
                            } else if app.active_section == Section::AiBrowser && !ai.show_downloads
                            {
                                app.request_ai_page(350, cx);
                            }
                        }
                    }
                    Err(error) => {
                        ai.error = Some(error.message);
                        if let Some(seconds) = error.retry_after {
                            let action = if cursor.is_some() {
                                RetryAction::LoadMore
                            } else if ai.search_query.is_empty() {
                                RetryAction::Browse
                            } else {
                                RetryAction::Search
                            };
                            app.begin_rate_limit_countdown(action, seconds, cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    pub(crate) fn prepare_ai_rows(
        &mut self,
        rows: Range<usize>,
        cols: usize,
        cx: &mut Context<Self>,
    ) {
        if rows.is_empty()
            || self.active_section != Section::AiBrowser
            || self.ai_browser.library.active
            || self.ai_browser.show_downloads
        {
            return;
        }
        let len = self.ai_browser.results.len();
        if (rows.end + 1) * cols >= len {
            self.maybe_next_page(cx);
        }
        let ai = &self.ai_browser;
        let order = preview_order(rows, cols, len);
        let wanted = order
            .map(|i| &ai.results[i].thumb_url)
            .filter(|url| !url.is_empty())
            .cloned()
            .collect();
        self.schedule_previews(wanted, cx);
    }
    pub(super) fn maybe_next_page(&mut self, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        let generation = ai.search_generation;
        if ai.auto_page {
            ai.auto_page = false;
            let weak = cx.entity().downgrade();
            cx.defer(move |cx| {
                weak.update(cx, |app, cx| {
                    if app.active_section == Section::AiBrowser
                        && !app.ai_browser.show_downloads
                        && !app.ai_browser.library.active
                        && app.ai_browser.search_generation == generation
                    {
                        app.load_more_ai_results(cx);
                    }
                })
                .ok();
            });
        }
    }
    pub(crate) fn schedule_previews(&mut self, wanted: Vec<String>, cx: &mut Context<Self>) {
        let ai = &mut self.ai_browser;
        let generation = ai.search_generation;
        if ai.thumbs.len() > CACHE_TARGET {
            let keep: HashSet<_> = wanted.iter().collect();
            ai.thumbs.retain(|url, _| keep.contains(url));
        }
        for url in wanted {
            if ai.thumb_pending.len() >= MAX_PENDING {
                break;
            }
            if ai.thumbs.contains_key(&url)
                || ai.failed_previews.contains(&url)
                || !ai.thumb_pending.insert(url.clone())
            {
                continue;
            }
            cx.spawn(async move |this, cx| {
                let key = url.clone();
                let image = cx
                    .background_executor()
                    .spawn(async move { preview(&key, 512) })
                    .await;
                this.update(cx, |app, cx| {
                    let ai = &mut app.ai_browser;
                    ai.thumb_pending.remove(&url);
                    if ai.search_generation == generation {
                        if let Some(img) = image {
                            ai.thumbs.insert(url, img);
                        } else {
                            ai.failed_previews.insert(url);
                        }
                    }
                    if app.active_section == Section::AiBrowser {
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }
    pub(super) fn ai_sort_control(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.entity().downgrade();
        let tab = self.ai_browser.browse;
        let sort = self.ai_browser.sort;
        Button::new("ai-sort")
            .small()
            .outline()
            .label(sort)
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for &choice in tab.sorts() {
                    let weak = weak.clone();
                    menu = menu.item(PopupMenuItem::new(choice).checked(choice == sort).on_click(
                        move |_, _, cx| {
                            weak.update(cx, |app, cx| {
                                if app.ai_browser.browse == tab && app.ai_browser.sort != choice {
                                    app.ai_browser.sort = choice;
                                    app.start_ai_search_now(cx);
                                }
                            })
                            .ok();
                        },
                    ));
                }
                menu
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_window_is_bounded_and_visible_first() {
        assert_eq!(
            preview_order(3..5, 2, 2000).collect::<Vec<_>>(),
            [6, 7, 8, 9, 10, 11, 4, 5]
        );
        assert_eq!(
            preview_order(0..2, 4, 5).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4]
        );
    }
}
