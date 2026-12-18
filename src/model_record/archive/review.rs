use super::{Archive, Still, folder_name};
use crate::{
    ai_search::{AiResult, Resource, Site},
    model_record::Record,
    *,
};
use gpui_kit::component::checkbox::Checkbox;
use std::collections::BTreeSet;
const PAGE: usize = 6;

pub(crate) struct Review {
    row: AiResult,
    site: Site,
    version: usize,
    root: Option<PathBuf>,
    pub(super) files: BTreeSet<usize>,
    pub(super) previews: BTreeSet<usize>,
    pub(super) generation: bool,
    pub(super) update: bool,
    page: usize,
    token: Arc<()>,
}
fn toggle(set: &mut BTreeSet<usize>, i: usize) {
    if !set.remove(&i) {
        set.insert(i);
    }
}
impl Review {
    pub(super) fn new(row: AiResult, site: Site, version: usize, root: Option<PathBuf>) -> Self {
        Self {
            row,
            site,
            version,
            root,
            files: BTreeSet::new(),
            previews: BTreeSet::new(),
            generation: false,
            update: false,
            page: 0,
            token: Arc::new(()),
        }
    }
    pub(super) fn change_version(&mut self, i: usize) {
        if self.version != i {
            self.version = i;
            self.files.clear();
            self.previews.clear();
            self.page = 0;
            self.generation = false;
            self.update = false;
        }
    }
    pub(super) fn plan(&self) -> Option<Archive> {
        let Resource::Model(model) = &self.row.resource else {
            return None;
        };
        let version = model.versions.get(self.version)?;
        let files = self
            .files
            .iter()
            .map(|&i| version.files.get(i)?.source.clone())
            .collect::<Option<Vec<_>>>()?;
        let stills = self
            .previews
            .iter()
            .map(|&i| {
                let p = version.previews.get(i)?;
                Some(Still {
                    number: i + 1,
                    image_id: p.image_id,
                    url: p.large.clone(),
                    fields: if self.generation {
                        p.generation.clone()
                    } else {
                        vec![]
                    },
                    lookup: if self.generation { p.lookup_id } else { None },
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Archive {
            record: Record::capture(&self.row, self.version, self.site)?,
            root: self.root.clone()?,
            update: self.update,
            files,
            stills,
        })
    }
}
fn heading(label: impl Into<gpui_kit::SharedString>) -> impl IntoElement {
    div()
        .text_sm()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(label.into())
}
impl PhotosApp {
    pub(crate) fn review_archive(
        &mut self,
        row: AiResult,
        version: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut review = Review::new(
            row,
            self.display.ai_site,
            version,
            self.ai_browser.library.root.clone(),
        );
        if self.ai_browser.detail.open {
            review.page = self.ai_browser.detail.example / PAGE;
        }
        self.archive_review = Some(review);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }
    fn choose_archive_root(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.archive_review.as_ref().map(|r| r.token.clone()) else {
            return;
        };
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose library folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |app, cx| {
                    if let Some(r) = &mut app.archive_review
                        && Arc::ptr_eq(&r.token, &token)
                    {
                        r.root = Some(path);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }
    fn confirm_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.archive_review.as_ref().and_then(Review::plan) else {
            return;
        };
        self.archive_review = None;
        if self.ai_browser.detail.open {
            self.model_back(cx);
        }
        self.use_archive_library(&job.root, window, cx);
        self.enqueue_archive(job, cx);
        self.focus_handle.focus(window, cx);
    }
    pub(crate) fn render_archive_review(
        &mut self,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let review = self.archive_review.as_ref()?;
        let Resource::Model(model) = &review.row.resource else {
            return None;
        };
        let model = model.clone();
        let version = model.versions.get(review.version)?;
        let page = review.page;
        let first = page * PAGE;
        let urls = version
            .previews
            .iter()
            .skip(first)
            .take(PAGE)
            .map(|p| p.thumb.clone())
            .collect();
        self.schedule_previews(urls, cx);
        let review = self.archive_review.as_ref()?;
        let selected = review.version;
        let weak = cx.entity().downgrade();
        let versions = model.clone();
        let picker = Button::new("archive-version")
            .small()
            .outline()
            .w_full()
            .label(format!(
                "{} · {} · #{}",
                version.name,
                version.base.as_deref().unwrap_or(&model.kind),
                version.id
            ))
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (i, v) in versions.versions.iter().enumerate() {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(format!("{} · #{}", v.name, v.id))
                            .checked(selected == i)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| {
                                    if let Some(review) = &mut app.archive_review {
                                        review.change_version(i);
                                        cx.notify();
                                    }
                                })
                                .ok();
                            }),
                    );
                }
                menu
            });
        let muted = cx.theme().muted_foreground;
        let mut body = v_flex()
            .w_full()
            .pr_2()
            .gap_2()
            .child(heading(review.row.label.clone()))
            .child(picker)
            .child(div().text_xs().text_color(muted).child(format!(
                "{} · Version metadata and reported permissions are always saved.",
                review.site.host()
            )))
            .child(heading("Model files · SHA-256 required"));
        let mut total = 0u64;
        let mut available = 0;
        for (i, file) in version.files.iter().enumerate() {
            let Some(source) = &file.source else {
                continue;
            };
            available += 1;
            let checked = review.files.contains(&i);
            if checked {
                total = total.saturating_add(source.bytes);
            }
            body = body.child(
                Checkbox::new(("archive-file", i))
                    .label(format!("{} · {}", source.name, format_size(source.bytes)))
                    .checked(checked)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if let Some(review) = &mut app.archive_review {
                            toggle(&mut review.files, i);
                            cx.notify();
                        }
                    })),
            );
        }
        if available == 0 {
            body=body.child(div().text_xs().text_color(muted).child("No eligible SafeTensor files. You can still archive the record and available stills."));
        }
        let count = version.previews.len();
        if count > 0 {
            let mut strip = h_flex().gap_2().items_center();
            for (i, p) in version.previews.iter().enumerate().skip(first).take(PAGE) {
                let checked = review.previews.contains(&i);
                let mut card = v_flex()
                    .id(("archive-preview", i))
                    .w(px(90.))
                    .h(px(114.))
                    .cursor_pointer()
                    .items_center()
                    .rounded(px(6.))
                    .border_2()
                    .border_color(if checked {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .overflow_hidden();
                let mut frame = div()
                    .flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .bg(rgb(0x202125))
                    .text_xs()
                    .text_color(rgb(0xcccccc));
                frame = if let Some(image) = self.ai_browser.thumbs.get(&p.thumb) {
                    frame.child(
                        img(image.clone())
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Contain),
                    )
                } else if self.ai_browser.failed_previews.contains(&p.thumb) {
                    frame.child("Unavailable")
                } else {
                    frame.child("Loading…")
                };
                card = card
                    .child(frame)
                    .child(div().text_xs().py_1().child(format!(
                        "{}{}",
                        if checked { "✓ " } else { "" },
                        i + 1
                    )));
                strip = strip.child(card.on_click(cx.listener(move |app, _, _, cx| {
                    if let Some(review) = &mut app.archive_review {
                        toggle(&mut review.previews, i);
                        cx.notify();
                    }
                })));
            }
            body = body
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(heading(format!(
                            "Previews · {} of {count} selected",
                            review.previews.len()
                        )))
                        .child(div().flex_1())
                        .child(
                            Button::new("archive-prev")
                                .small()
                                .outline()
                                .label("Previous")
                                .disabled(page == 0)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    if let Some(r) = &mut app.archive_review {
                                        r.page = page.saturating_sub(1);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            Button::new("archive-next")
                                .small()
                                .outline()
                                .label("Next")
                                .disabled(first + PAGE >= count)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    if let Some(r) = &mut app.archive_review {
                                        r.page = page + 1;
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(strip)
                .child(
                    Checkbox::new("archive-generation")
                        .label(
                            "Include available generation fields and prompts for selected previews",
                        )
                        .checked(review.generation)
                        .on_click(cx.listener(|app, _, _, cx| {
                            if let Some(r) = &mut app.archive_review {
                                r.generation ^= true;
                                cx.notify();
                            }
                        })),
                );
        }
        let folder = folder_name(model.id, version.id);
        let target = review
            .root
            .as_ref()
            .map(|p| p.join(&folder).display().to_string())
            .unwrap_or_else(|| format!("Choose a library folder for {folder}"));
        let mut parts = vec![];
        if total > 0 {
            let n = review.files.len();
            parts.push(format!(
                "{n} file{} ({})",
                if n == 1 { "" } else { "s" },
                format_size(total)
            ));
        }
        if !review.previews.is_empty() {
            let n = review.previews.len();
            parts.push(format!("{n} preview{}", if n == 1 { "" } else { "s" }));
        }
        let size = if parts.is_empty() {
            if review.update {
                "Select items to add or check".to_owned()
            } else {
                "Metadata only".to_owned()
            }
        } else {
            parts.join(" + ")
        };
        let card=v_flex().id("archive-review").w(px(648.)).max_w_full().max_h(px((height-42.).max(280.))).p_4().gap_3().rounded(px(12.)).border_1().border_color(cx.theme().border).bg(cx.theme().background)
            .on_click(|_,_,cx|cx.stop_propagation())
            .child(div().text_lg().font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Archive model"))
            .child(div().id("archive-choices").min_h_0().overflow_y_scroll().child(body))
            .child(v_flex().flex_shrink_0().gap_2().pt_2().border_t_1().border_color(cx.theme().border)
                .child(h_flex().gap_2().items_center().child(heading("Library folder")).child(div().flex_1()).child(Button::new("archive-folder").small().outline().label("Choose folder…").on_click(cx.listener(|app,_,_,cx|app.choose_archive_root(cx)))))
                .child(div().text_sm().child(target))
                .child(Checkbox::new("archive-update").label("Add missing items to an existing archive").checked(review.update).on_click(cx.listener(|app,_,_,cx|if let Some(r)=&mut app.archive_review{r.update^=true;cx.notify();})))
                .child(div().text_xs().text_color(muted).child(if review.update{"Unencrypted Library. Existing previews are kept by image ID. Selected local weights must match SHA-256. Only missing items download; nothing is replaced."}else{"This folder becomes your Library. Archives are unencrypted and never replace an existing folder. Selected files and previews require network access."}))
                .child(h_flex().items_center().gap_2().child(div().flex_1().text_sm().child(size))
                    .child(Button::new("cancel-archive").small().outline().label("Cancel").on_click(cx.listener(|app,_,_,cx|{app.archive_review=None;cx.notify();})))
                    .child(Button::new("confirm-archive").small().primary().label(if review.update{"Start update"}else{"Start archive"}).disabled(review.root.is_none()||(review.update&&review.files.is_empty()&&review.previews.is_empty())).on_click(cx.listener(|app,_,window,cx|app.confirm_archive(window,cx))))));
        Some(
            div()
                .id("archive-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::rgba(0x00000070))
                .on_click(cx.listener(|app, _, _, cx| {
                    app.archive_review = None;
                    cx.notify();
                }))
                .child(card)
                .into_any_element(),
        )
    }
}
