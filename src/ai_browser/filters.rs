//! Session filters. Opening edits a snapshot; only Apply and Clear issue searches.
use super::*;
use ai_search::filters::{Filters, Options};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Applied([Filters; 3]);
impl Applied {
    pub(super) fn get(&self, tab: BrowseTab) -> &Filters {
        &self.0[tab as usize]
    }
    fn replace(&mut self, tab: BrowseTab, next: Filters) -> bool {
        let current = &mut self.0[tab as usize];
        if *current == next {
            return false;
        }
        *current = next;
        true
    }
}

#[cfg(test)]
#[test]
fn each_catalogue_keeps_its_own_filters() {
    use BrowseTab::*;
    let mut applied = Applied::default();
    for (tab, base, period) in [
        (Models, "Krea 2", "Month"),
        (Images, "SDXL 1.0", "Day"),
        (Videos, "Wan Video 3.0", "Week"),
    ] {
        let mut draft = applied.get(tab).clone();
        assert_eq!(draft.count(tab), 0);
        draft.bases.insert(base.into());
        draft.period = Some(period);
        assert!(applied.replace(tab, draft));
    }
    assert!(applied.replace(Images, Filters::default()));
    assert!(!applied.replace(Images, Filters::default()));
    assert_eq!(applied.get(Images).count(Images), 0);
    assert!(applied.get(Models).bases.contains("Krea 2"));
    assert_eq!(applied.get(Models).period, Some("Month"));
    assert!(applied.get(Videos).bases.contains("Wan Video 3.0"));
    assert_eq!(applied.get(Videos).period, Some("Week"));
}

pub(super) struct Panel {
    pub(super) applied: Applied,
    draft: Option<Filters>,
    options: Option<Result<Options, String>>,
    loading: bool,
    search: Entity<InputState>,
}
impl Panel {
    pub(super) fn new(window: &mut Window, cx: &mut Context<PhotosApp>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Find a base model, e.g. Flux or Krea…")
        });
        cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            applied: Applied::default(),
            draft: None,
            options: None,
            loading: false,
            search,
        }
    }
    pub(super) fn invalidate_options(&mut self) {
        self.options = None;
        self.loading = false;
        self.draft = None;
    }
}

fn toggle(set: &mut BTreeSet<String>, name: &str) {
    if !set.remove(name) {
        set.insert(name.into());
    }
}
fn chip(
    id: (&'static str, usize),
    label: impl Into<gpui_kit::SharedString>,
    selected: bool,
    change: impl Fn(&mut Filters) + 'static,
    cx: &Context<PhotosApp>,
) -> Button {
    let btn = Button::new(id).small().label(label.into()).rounded(px(14.));
    let btn = if selected {
        btn.primary()
    } else {
        btn.outline()
    };
    btn.on_click(cx.listener(move |app, _, _, cx| {
        if let Some(draft) = app.ai_browser.filters.draft.as_mut() {
            change(draft);
            cx.notify();
        }
    }))
}
fn heading(title: &'static str) -> impl IntoElement {
    div()
        .text_sm()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(title)
}
impl PhotosApp {
    pub(crate) fn filters_open(&self) -> bool {
        self.ai_browser.filters.draft.is_some()
    }
    pub(crate) fn dismiss_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ai_browser.filters.draft = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }
    fn apply_filters(&mut self, clear: bool, window: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.ai_browser.filters;
        let Some(mut next) = panel.draft.take() else {
            return;
        };
        if clear {
            next.clear(self.ai_browser.browse);
        }
        if panel.applied.replace(self.ai_browser.browse, next) {
            self.start_ai_search_now(cx);
        }
        self.dismiss_filters(window, cx);
    }
    fn load_filter_choices(&mut self, cx: &mut Context<Self>) {
        let panel = &mut self.ai_browser.filters;
        if panel.loading || matches!(panel.options, Some(Ok(_))) {
            return;
        }
        panel.loading = true;
        panel.options = None;
        let site = self.display.ai_site;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { Options::load(site) })
                .await;
            this.update(cx, |app, cx| {
                if app.display.ai_site == site {
                    let panel = &mut app.ai_browser.filters;
                    panel.loading = false;
                    panel.options = Some(result);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
    pub(super) fn ai_filter_button(&self, cx: &Context<Self>) -> Button {
        let tab = self.ai_browser.browse;
        let n = self.ai_browser.filters.applied.get(tab).count(tab);
        let button = Button::new("ai-filters")
            .small()
            .icon(Icon::new(gpui_kit::assets::IconName::SlidersHorizontal));
        let button = if n == 0 {
            button.outline().label("Filters")
        } else {
            button.primary().label(format!("Filters · {n}"))
        };
        button.on_click(cx.listener(|app, _, window, cx| {
            let panel = &mut app.ai_browser.filters;
            panel.draft = Some(panel.applied.get(app.ai_browser.browse).clone());
            panel.search.update(cx, |s, cx| s.set_value("", window, cx));
            app.focus_handle.focus(window, cx);
            app.load_filter_choices(cx);
            cx.notify();
        }))
    }
    pub(crate) fn render_ai_filters(
        &self,
        height: f32,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let panel = &self.ai_browser.filters;
        let draft = panel.draft.as_ref()?;
        let tab = self.ai_browser.browse;
        let models = tab == BrowseTab::Models;
        let applied = panel.applied.get(tab);
        let changed = draft != applied;
        let options = panel.options.as_ref().and_then(|r| r.as_ref().ok());
        let query = panel.search.read(cx).value().trim().to_lowercase();
        let chips = || h_flex().w_full().flex_wrap().gap_1();
        let mut periods = chips();
        for (i, period) in ["Day", "Week", "Month", "Year", "All time"]
            .into_iter()
            .enumerate()
        {
            let choice = (period != "All time").then_some(period);
            periods = periods.child(chip(
                ("period", i),
                period,
                draft.period == choice,
                move |f| f.period = choice,
                cx,
            ));
        }
        let mut body = v_flex()
            .w_full()
            .gap_2()
            .pr_2()
            .child(heading("Time period · sort metrics"))
            .child(periods);
        if models {
            let m = &draft.models;
            body = body.child(heading("Model status")).child(
                chips()
                    .child(chip(
                        ("status", 0),
                        "On-site generation",
                        m.generation,
                        |f| f.models.generation ^= true,
                        cx,
                    ))
                    .child(chip(
                        ("status", 1),
                        "Made on-site",
                        m.platform,
                        |f| f.models.platform ^= true,
                        cx,
                    ))
                    .child(chip(
                        ("status", 2),
                        "Include early access",
                        m.early,
                        |f| f.models.early ^= true,
                        cx,
                    )),
            );
            let mut types = chips();
            let mut kinds = m.kinds.clone();
            if let Some(opts) = options {
                kinds.extend(opts.kinds.iter().cloned());
            }
            for (i, kind) in kinds.into_iter().enumerate() {
                let label = match kind.as_str() {
                    "LORA" => "LoRA",
                    "TextualInversion" => "Embedding",
                    "LoCon" => "LyCORIS",
                    "AestheticGradient" => "Aesthetic Gradient",
                    s => s,
                }
                .to_owned();
                types = types.child(chip(
                    ("kind", i),
                    label,
                    m.kinds.contains(&kind),
                    move |f| toggle(&mut f.models.kinds, &kind),
                    cx,
                ));
            }
            body = body.child(heading("Model types")).child(types);
        }
        body = body
            .child(heading("Base model"))
            .child(Input::new(&panel.search).cleanable(true));
        if let Some(Err(reason)) = &panel.options {
            body = body.child(div().text_sm().child(reason.clone())).child(
                Button::new("retry-filters")
                    .small()
                    .outline()
                    .label("Retry choices")
                    .on_click(cx.listener(|app, _, _, cx| app.load_filter_choices(cx))),
            );
        } else if panel.loading {
            body = body.child(div().text_sm().child("Loading choices…"));
        }
        let mut bases = chips();
        let available = options
            .into_iter()
            .flat_map(|o| &o.bases)
            .filter(|s| !draft.bases.contains(*s) && s.to_lowercase().contains(&query));
        let mut count = 0;
        for (i, base) in draft.bases.iter().chain(available).enumerate() {
            count += 1;
            let name = base.clone();
            let selected = draft.bases.contains(base);
            let label = if selected {
                format!("{name}  ×")
            } else {
                name.clone()
            };
            bases = bases.child(chip(
                ("base", i),
                label,
                selected,
                move |f| toggle(&mut f.bases, &name),
                cx,
            ));
        }
        body = body.child(bases);
        if options.is_some() && !query.is_empty() && count == draft.bases.len() {
            body = body.child(div().text_sm().child("No more matching base models"));
        }
        let card = v_flex()
            .id("filter-card")
            .w(px(580.))
            .max_w_full()
            .h(px((height - 96.).clamp(240., 650.)))
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .p_4()
            .gap_3()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(format!("{} · Filters", tab.label())),
                    )
                    .child(
                        Button::new("close-filters")
                            .small()
                            .ghost()
                            .label("Cancel")
                            .on_click(
                                cx.listener(|app, _, window, cx| app.dismiss_filters(window, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id("filter-choices")
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("clear-filters")
                            .outline()
                            .small()
                            .label("Clear all filters")
                            .disabled(applied.count(tab) == 0 && draft.count(tab) == 0)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.apply_filters(true, window, cx)
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("reset-filters")
                            .small()
                            .outline()
                            .label("Reset")
                            .disabled(!changed && query.is_empty())
                            .on_click(cx.listener(|app, _, window, cx| {
                                let panel = &mut app.ai_browser.filters;
                                panel.draft =
                                    Some(panel.applied.get(app.ai_browser.browse).clone());
                                panel.search.update(cx, |s, cx| s.set_value("", window, cx));
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("apply-filters")
                            .small()
                            .primary()
                            .label("Apply filters")
                            .disabled(!changed)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.apply_filters(false, window, cx)
                            })),
                    ),
            );
        Some(
            div()
                .id("filter-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::rgba(0x00000060))
                .on_click(cx.listener(|app, _, window, cx| app.dismiss_filters(window, cx)))
                .child(card)
                .into_any_element(),
        )
    }
}
