//! Native catalogue cards and inspector. Only provider IDs cross the boundary
//! into the existing folder downloader, and only after an explicit click.
use super::*;
use crate::ai_search::{Ratings, Resource, Site};

pub(crate) const MODEL_WIDTH: f32 = 220.;

fn media_tags_key(site: Site, ratings: Ratings, result: &AiResult) -> Option<String> {
    if matches!(result.resource, Resource::Model(_)) {
        return None;
    }
    result
        .id
        .parse::<u64>()
        .ok()
        .map(|id| format!("{}:{id}:{}", site.host(), u8::from(ratings)))
}

impl PhotosApp {
    pub(crate) fn request_ai_media_tags(
        &mut self,
        result: &AiResult,
        cx: &mut Context<Self>,
    ) {
        let site = self.display.ai_site;
        let ratings = self.display.ai_ratings;
        let Some(key) = media_tags_key(site, ratings, result) else {
            return;
        };
        let Ok(id) = result.id.parse::<u64>() else {
            return;
        };
        if self.ai_browser.media_tags.contains_key(&key) {
            return;
        }
        if self.ai_browser.media_tags.len() >= 512 {
            self.ai_browser.media_tags.clear();
        }
        self.ai_browser
            .media_tags
            .insert(key.clone(), MediaTags::Loading);
        cx.spawn(async move |this, cx| {
            let tags = cx
                .background_executor()
                .spawn(async move { crate::ai_search::fetch_image_tags(site, id, ratings) })
                .await;
            this.update(cx, |app, cx| {
                let state = match tags {
                    Ok(names) => MediaTags::Ready(names),
                    Err(_) => MediaTags::Failed,
                };
                app.ai_browser.media_tags.insert(key, state);
                if app.active_section == Section::AiBrowser {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
pub(crate) const MODEL_MIN: f32 = 160.;
pub(crate) const MODEL_MAX: f32 = 340.;

impl AiBrowserState {
    pub(crate) fn media_tags_state(
        &self,
        site: Site,
        ratings: Ratings,
        result: &AiResult,
    ) -> Option<&MediaTags> {
        let key = media_tags_key(site, ratings, result)?;
        self.media_tags.get(&key)
    }

    pub(crate) fn models_visible(&self) -> bool {
        self.results
            .first()
            .is_some_and(|r| matches!(r.resource, Resource::Model(_)))
    }

    pub(crate) fn loaded(&self) -> String {
        let n = self.results.len();
        if self.models_visible() {
            format!("{n} model{} loaded", if n == 1 { "" } else { "s" })
        } else {
            format!("{n} results loaded")
        }
    }
}

impl AiResult {
    fn media_target(&self, index: usize) -> Option<(Mode, u64)> {
        let Resource::Model(model) = &self.resource else {
            return None;
        };
        if model.versions.is_empty() {
            return Some((Mode::ModelId, model.id));
        }
        model
            .versions
            .get(index)
            .map(|v| (Mode::ModelVersion, v.id))
    }

    pub(crate) fn inspector_rows(
        &self,
        index: usize,
        media_tags: Option<&MediaTags>,
    ) -> Vec<MetaEntry> {
        use MetaEntry::{Heading, Row};
        let mut rows = vec![
            Heading(self.label.clone()),
            Row(format!("{} ID", self.resource.label()), self.id.clone()),
        ];
        if !self.username.is_empty() {
            rows.push(Row("Creator".into(), self.username.clone()));
        }
        if let Resource::Model(model) = &self.resource {
            rows.push(Row("Type".into(), model.kind.clone()));
            if let Some(count) = model.downloads {
                rows.push(Row("Downloads".into(), count.to_string()));
            }
            if let Some(v) = model.versions.get(index) {
                rows.push(Heading(v.name.clone()));
                rows.push(Row("Version ID".into(), v.id.to_string()));
                if let Some(base) = &v.base {
                    rows.push(Row("Base model".into(), base.clone()));
                }
                if !v.triggers.is_empty() {
                    rows.push(Row("Trigger words".into(), v.triggers.join(", ")));
                }
                if !v.files.is_empty() {
                    rows.push(Heading(format!("Files ({})", v.files.len())));
                }
                for file in &v.files {
                    rows.push(Row(
                        file.format.clone().unwrap_or_else(|| "File".into()),
                        file.name.clone(),
                    ));
                    if let Some(kb) = file.size_kb {
                        rows.push(Row("Size".into(), format_size((kb * 1024.) as u64)));
                    }
                    if let Some(hash) = &file.sha256 {
                        rows.push(Row("SHA-256".into(), hash.clone()));
                    }
                }
            }
            if let Some(text) = &model.description {
                rows.push(Heading("Overview".into()));
                rows.push(Row("Description".into(), text.clone()));
            }
        } else if let Some(name) = &self.model_name
            && matches!(self.resource, Resource::Image(_) | Resource::Video)
        {
            rows.push(Row("Base model".into(), name.clone()));
        }
        if !self.tags.is_empty() {
            rows.push(Row("Tags".into(), self.tags.join(", ")));
        } else if let Some(tags) = media_tags {
            match tags {
                MediaTags::Loading => rows.push(Row("Tags".into(), "Loading…".into())),
                MediaTags::Ready(tags) if !tags.is_empty() => {
                    rows.push(Row(
                        "Tags".into(),
                        tags.iter()
                            .map(|tag| tag.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", "),
                    ))
                }
                MediaTags::Ready(_) | MediaTags::Failed => {
                    rows.push(Row("Tags".into(), "Unavailable".into()))
                }
            }
        }
        if let Resource::Image(p) = &self.resource {
            if !p.generation.is_empty() {
                rows.push(Heading("Generation".into()));
                rows.extend(
                    p.generation
                        .iter()
                        .map(|(k, v)| Row((*k).into(), v.clone())),
                );
            }
        } else if let Some(text) = &self.prompt {
            rows.push(Row("Prompt".into(), text.clone()));
        }
        rows.push(Row("URL".into(), self.image_url.clone()));
        rows
    }
}

impl PhotosApp {
    pub(crate) fn model_controls(
        &self,
        result: &AiResult,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if matches!(result.resource, Resource::Video) && !self.ai_browser.detail.open {
            return Some(
                Button::new("play-video")
                    .small()
                    .primary()
                    .w_full()
                    .icon(Icon::new(gpui_kit::assets::IconName::Play))
                    .label("Play video")
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.focus_handle.focus(window, cx);
                        app.open_model_detail(cx);
                    }))
                    .into_any_element(),
            );
        }
        if matches!(result.resource, Resource::Image(_)) && !self.ai_browser.detail.open {
            return Some(
                Button::new("open-image")
                    .small()
                    .outline()
                    .w_full()
                    .label("Open gallery")
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.focus_handle.focus(window, cx);
                        app.open_model_detail(cx);
                    }))
                    .into_any_element(),
            );
        }
        let Resource::Model(model) = &result.resource else {
            return None;
        };
        let index = self.ai_browser.version_index;
        let (mode, id) = result.media_target(index)?;
        let mut controls = v_flex().w_full().gap_2();
        if !self.ai_browser.detail.open {
            controls = controls.child(
                Button::new("open-model")
                    .small()
                    .outline()
                    .w_full()
                    .label("Open model")
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.focus_handle.focus(window, cx);
                        app.open_model_detail(cx);
                    })),
            );
        }
        if let Some(current) = model.versions.get(index) {
            let model = model.clone();
            let weak = cx.entity().downgrade();
            controls=controls.child(Button::new("ai-version").small().outline().w_full()
                .label(format!("{} · {} of {}",current.name,index+1,model.versions.len()))
                .dropdown_caret(true).dropdown_menu(move |mut menu,_,_| {
                    for (i,v) in model.versions.iter().enumerate() {
                        let weak=weak.clone();
                        let model_id=model.id;
                        menu=menu.item(PopupMenuItem::new(format!("{} · #{}",v.name,v.id)).checked(i==index)
                            .on_click(move |_,_,cx| {
                                weak.update(cx,|app,cx| {
                                    let ai=&mut app.ai_browser;
                                    if let Some(r)=ai.selected_result.and_then(|s|ai.results.get(s))
                                      && matches!(&r.resource,Resource::Model(m) if m.id==model_id) {
                                        if ai.version_index!=i {
                                            ai.version_index=i;
                                            if ai.detail.open { ai.detail.change_version(i); }
                                        }
                                        cx.notify();
                                    }
                                }).ok();
                            }));
                    }
                    menu
                }));
            let archive_row = result.clone();
            controls = controls.child(
                Button::new("archive-model")
                    .small()
                    .primary()
                    .w_full()
                    .label("Archive model…")
                    .tooltip(
                        "Review metadata, previews and verified model files for a local library",
                    )
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.review_archive(archive_row.clone(), index, window, cx)
                    })),
            );
            let selected = result.clone();
            let site = self.display.ai_site;
            controls = controls.child(Button::new("save-model-record").small().outline().w_full()
                .label("Save model record…")
                .tooltip("Save this version’s metadata as unencrypted JSON in a folder. No weights or images are downloaded.")
                .on_click(cx.listener(move |app, _, _, cx| app.save_model_record(&selected, index, site, None, cx))));
            let files: Vec<_> = current
                .files
                .iter()
                .filter_map(|file| file.source.clone())
                .collect();
            if !files.is_empty() {
                let weak = cx.entity().downgrade();
                controls=controls.child(Button::new("ai-weights").small().outline().w_full()
                    .label("Download model file…").dropdown_caret(true)
                    .tooltip("Choose a SafeTensor file and destination folder. The file is not encrypted. Existing files are never replaced.")
                    .dropdown_menu(move |mut menu,_,_|{
                        for file in &files {
                            let weak=weak.clone();
                            let file=file.clone();
                            menu=menu.item(PopupMenuItem::new(format!("{} · {}",file.name,format_size(file.bytes)))
                                .on_click(move|_,_,cx|{weak.update(cx,|app,cx|app.choose_weight_folder(file.clone(),cx)).ok();}));
                        }
                        menu
                    }));
            }
        }
        Some(
            controls
                .child(
                    Button::new("ai-model-media")
                        .small()
                        .outline()
                        .w_full()
                        .label(if mode == Mode::ModelVersion {
                            "Download version media…"
                        } else {
                            "Download model media…"
                        })
                        .tooltip("Review image and video downloads to a folder. Not model weights.")
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.ai_browser.mode = mode;
                            app.ai_browser.identifier_input.update(cx, |field, cx| {
                                field.set_value(id.to_string(), window, cx)
                            });
                            app.ai_browser.show_downloads = true;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn model_card(
        &self,
        result: &AiResult,
        index: usize,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Resource::Model(model) = &result.resource else {
            unreachable!()
        };
        let selected = self.ai_browser.selected_result == Some(index);
        let cover = model
            .versions
            .iter()
            .find(|v| !v.previews.is_empty())
            .or_else(|| model.versions.first());
        let subtitle = match cover.and_then(|v| v.base.as_deref()) {
            Some(base) => format!("{} · {base}", model.kind),
            None => model.kind.clone(),
        };
        let preview = match self.ai_browser.thumbs.get(&result.thumb_url) {
            Some(image) => img(image.clone())
                .id(("model-cover", index))
                .size_full()
                .object_fit(gpui_kit::ObjectFit::Cover)
                .into_any_element(),
            None => Icon::new(gpui_kit::assets::IconName::Layers)
                .with_size(px(32.))
                .text_color(cx.theme().muted_foreground)
                .into_any_element(),
        };
        let accent = cx.theme().blue;
        div()
            .id(("model-card", index))
            .w(px(width))
            .h(px(height))
            .rounded(px(9.))
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .border_2()
            .border_color(if selected { accent } else { cx.theme().border })
            .cursor_pointer()
            .hover(move |s| s.border_color(accent))
            .child(
                div()
                    .w_full()
                    .h(px(height - 76.))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(preview),
            )
            .child(
                v_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(result.label.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_1()
                            .text_xs()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(result.username.clone()),
                            )
                            .children(model.downloads.map(|n| {
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("↓ {n}"))
                            })),
                    ),
            )
            .on_click(
                cx.listener(move |app, event: &gpui_kit::ClickEvent, window, cx| {
                    app.focus_handle.focus(window, cx);
                    if app.ai_browser.selected_result != Some(index) {
                        app.ai_browser.selected_result = Some(index);
                        app.ai_browser.version_index = 0;
                    }
                    if event.click_count() == 2 {
                        app.open_model_detail(cx);
                        return;
                    }
                    if !app.display.panels.show_inspector {
                        app.toggle_inspector(window, cx);
                    }
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downloader_uses_version_id_never_preview_id() {
        let data = serde_json::json!({"items":[{"id":8,"modelVersions":[{"id":42,"images":[{"id":55,"url":"preview"}]},{"id":43}]},{"id":9}]});
        let rows = ai_search::parse_models(&data);
        assert!(matches!(
            rows[0].media_target(1),
            Some((Mode::ModelVersion, 43))
        ));
        assert!(rows[0].media_target(2).is_none());
        assert!(matches!(rows[1].media_target(0), Some((Mode::ModelId, 9))));
    }
}
