//! The local half of AI Browser. No provider requests, downloader or on-disk index.
mod index;
#[cfg(test)]
mod tests;
use super::Record;
use crate::*;
use index::{Availability, Filter, Index};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

type Thumb = Arc<gpui_kit::RenderImage>;
pub(crate) struct Library {
    pub active: bool,
    pub search: Entity<InputState>,
    pub(crate) root: Option<PathBuf>,
    cancel: Arc<AtomicBool>,
    scanning: bool,
    index: Index,
    filter: Filter,
    groups: Vec<Vec<usize>>,
    positions: HashMap<usize, usize>,
    scroll: VirtualListScrollHandle,
    thumbs: HashMap<usize, Option<Thumb>>,
    pending: HashSet<usize>,
}
impl Library {
    pub fn new(window: &mut Window, cx: &mut Context<PhotosApp>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search local records…"));
        cx.subscribe(&search, |app, editor, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let lib = &mut app.ai_browser.library;
                lib.filter.query = editor.read(cx).value().to_lowercase();
                lib.apply();
                cx.notify();
            }
        })
        .detach();
        Self {
            // The Store edition only ever shows the local half.
            active: edition::is_store(),
            search,
            root: None,
            cancel: Arc::default(),
            scanning: false,
            index: Index::default(),
            filter: Filter::default(),
            groups: vec![],
            positions: HashMap::new(),
            scroll: VirtualListScrollHandle::new(),
            thumbs: HashMap::new(),
            pending: HashSet::new(),
        }
    }
    fn apply(&mut self) {
        self.groups = self.index.groups(&self.filter);
        self.positions.clear();
        self.scroll.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
    }
    fn current(&self, group: usize) -> Option<usize> {
        self.groups
            .get(group)?
            .get(*self.positions.get(&group).unwrap_or(&0))
            .copied()
    }
    fn reset(&mut self) {
        self.cancel.store(true, Relaxed);
        self.cancel = Arc::default();
        self.scanning = false;
        self.index = Index::default();
        self.thumbs.clear();
        self.pending.clear();
        self.apply();
    }
    fn status(&self) -> String {
        if self.scanning {
            return "Scanning local records…".into();
        }
        if self.root.is_none() {
            return "Offline library".into();
        }
        let versions = self.groups.len();
        let records = self.groups.iter().map(Vec::len).sum::<usize>();
        let mut text = format!(
            "{versions} version{} · {records} record{}",
            if versions == 1 { "" } else { "s" },
            if records == 1 { "" } else { "s" }
        );
        if self.index.file_count > 0 {
            text.push_str(&format!(
                " · Library: {} SafeTensor{} · {}",
                self.index.file_count,
                if self.index.file_count == 1 { "" } else { "s" },
                format_size(self.index.file_bytes)
            ));
        }
        if self.index.skipped > 0 {
            text.push_str(&format!(" · {} unreadable", self.index.skipped));
        }
        if self.index.limited {
            text.push_str(" · Scan limit reached — choose a smaller folder");
        }
        text
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}
impl PhotosApp {
    pub(crate) fn ai_mode_tabs(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        if edition::is_store() {
            return h_flex()
                .flex_1()
                .justify_center()
                .child("Model Library")
                .into_any_element();
        }
        let active = self.ai_browser.library.active;
        h_flex()
            .flex_1()
            .justify_center()
            .child(
                TabBar::new("ai-mode")
                    .segmented()
                    .selected_index(usize::from(active))
                    .on_click(cx.listener(|app, ix: &usize, window, cx| {
                        if *ix == 1 {
                            app.enter_model_library(window, cx);
                        } else if app.ai_browser.library.active {
                            app.ai_browser.library.active = false;
                            app.focus_handle.focus(window, cx);
                            app.select_ai_browser(cx);
                        }
                    }))
                    .child(Tab::new().label("Discover"))
                    .child(Tab::new().label("Library")),
            )
            .into_any_element()
    }
    fn choose_library(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Browse model records".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(root) = paths.into_iter().next()
            {
                this.update(cx, |app, cx| {
                    let lib = &mut app.ai_browser.library;
                    lib.root = Some(root);
                    lib.filter.base = None;
                    lib.filter.previews = false;
                    lib.filter.availability = Availability::All;
                    app.scan_library(cx);
                })
                .ok();
            }
        })
        .detach();
    }
    pub(crate) fn use_archive_library(
        &mut self,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lib = &mut self.ai_browser.library;
        if lib.root.as_deref() != Some(root) {
            lib.root = Some(root.to_owned());
            lib.filter = Filter::default();
            lib.search.update(cx, |s, cx| s.set_value("", window, cx));
            self.scan_library(cx);
        }
    }
    pub(crate) fn refresh_archive_library(&mut self, root: &Path, cx: &mut Context<Self>) {
        if self.ai_browser.library.root.as_deref() == Some(root) {
            self.scan_library(cx);
        }
    }
    fn scan_library(&mut self, cx: &mut Context<Self>) {
        let lib = &mut self.ai_browser.library;
        let Some(root) = lib.root.clone() else {
            return;
        };
        lib.reset();
        lib.scanning = true;
        let cancel = lib.cancel.clone();
        let token = cancel.clone();
        cx.spawn(async move |this, cx| {
            let index = cx
                .background_executor()
                .spawn(async move { Index::scan(&root, &cancel) })
                .await;
            this.update(cx, |app, cx| {
                let lib = &mut app.ai_browser.library;
                if !Arc::ptr_eq(&token, &lib.cancel) {
                    return;
                }
                lib.scanning = false;
                lib.index = index;
                if lib
                    .filter
                    .base
                    .as_ref()
                    .is_some_and(|b| !lib.index.bases.contains(b))
                {
                    lib.filter.base = None;
                }
                lib.apply();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
    fn library_thumbs(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let lib = &mut self.ai_browser.library;
        let visible: Vec<_> = range.filter_map(|i| lib.current(i)).collect();
        if lib.thumbs.len() > 80 {
            lib.thumbs.retain(|id, _| visible.contains(id));
        }
        for i in visible {
            if lib.pending.len() >= 4 {
                break;
            }
            let item = &lib.index.items[i];
            if !item.preview || lib.thumbs.contains_key(&i) || !lib.pending.insert(i) {
                continue;
            }
            let path = item.path.clone();
            let token = lib.cancel.clone();
            cx.spawn(async move |this, cx| {
                let thumb = cx
                    .background_executor()
                    .spawn(async move { Record::load(&path).ok()?.preview?.thumbnail() })
                    .await;
                this.update(cx, |app, cx| {
                    let lib = &mut app.ai_browser.library;
                    if Arc::ptr_eq(&lib.cancel, &token) {
                        lib.pending.remove(&i);
                        lib.thumbs.insert(i, thumb);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }
    fn library_card(
        &self,
        group: usize,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let lib = &self.ai_browser.library;
        let index = lib.current(group)?;
        let item = &lib.index.items[index];
        let path = item.path.clone();
        let position = lib.positions.get(&group).copied().unwrap_or(0);
        let count = lib.groups[group].len();
        let name = path
            .strip_prefix(lib.root.as_ref()?)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        let mut cover = div()
            .flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .bg(rgb(0x202125))
            .text_color(rgb(0xc9cbd1))
            .text_sm();
        cover = match lib.thumbs.get(&index) {
            Some(Some(image)) => cover.child(
                img(image.clone())
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Contain),
            ),
            Some(None) => cover.child("Preview unavailable"),
            None if item.preview => cover.child("Loading preview…"),
            None if item.local_bytes > 0 => cover.child("No preview"),
            None => cover.child("Metadata only"),
        };
        let kind = if item.base.is_empty() {
            item.kind.clone()
        } else {
            format!("{} · {}", item.kind, item.base)
        };
        let version = if item.creator.is_empty() {
            item.version.clone()
        } else {
            format!("{} · {}", item.creator, item.version)
        };
        let token = lib.cancel.clone();
        let content = v_flex()
            .id(("local-version", index))
            .flex_1()
            .min_h_0()
            .cursor_pointer()
            .child(cover)
            .child(
                v_flex()
                    .p_2()
                    .w_full()
                    .text_xs()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(item.title.clone()),
                    )
                    .child(div().truncate().child(version))
                    .child(
                        div()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(kind),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(if item.local_bytes > 0 {
                                format!("Local · {}", format_size(item.local_bytes))
                            } else {
                                item.availability().label().to_owned()
                            }),
                    ),
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                if !token.load(Relaxed) {
                    app.focus_handle.focus(window, cx);
                    app.open_model_record(path.clone(), cx);
                }
            }));
        let next = (count > 1).then(|| {
            Button::new(("next-snapshot", group))
                .xsmall()
                .outline()
                .label(format!("{} / {} →", position + 1, count))
                .tooltip("Next saved record for this version")
                .on_click(cx.listener(move |app, _, _, cx| {
                    let lib = &mut app.ai_browser.library;
                    lib.positions.insert(group, (position + 1) % count);
                    cx.notify();
                }))
        });
        Some(
            v_flex()
                .w(px(width))
                .h(px(height))
                .rounded(px(8.))
                .overflow_hidden()
                .border_1()
                .border_color(cx.theme().border)
                .child(content)
                .child(
                    h_flex()
                        .h(px(30.))
                        .items_center()
                        .gap_1()
                        .px_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(name),
                        )
                        .children(next),
                )
                .into_any_element(),
        )
    }
    fn library_grid(&self, width: f32, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let lib = &self.ai_browser.library;
        if lib.groups.is_empty() {
            let label = if lib.scanning {
                "Scanning local records…"
            } else if lib.root.is_none() {
                "Choose a folder of saved model records"
            } else if lib.index.items.is_empty() {
                "No readable .assetvault.json records found"
            } else {
                "No records match these filters"
            };
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .child(div().text_lg().child(label))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            "Library searches this folder and its subfolders without going online.",
                        ),
                )
                .children((lib.root.is_none()).then(|| {
                    Button::new("start-library")
                        .primary()
                        .label("Choose folder…")
                        .on_click(cx.listener(|app, _, _, cx| app.choose_library(cx)))
                }))
                .into_any_element();
        }
        let cell = self.display.model_size.min((width - 24.).max(120.));
        let height = (cell * 4. / 3.).round() + 128.;
        let cols = (((width - 24. + GAP) / (cell + GAP)).floor() as usize).clamp(1, 64);
        let inset = ((width + GAP - (cell + GAP) * cols as f32) / 2.)
            .floor()
            .max(0.);
        let sizes = Rc::new(vec![
            size(px(cell), px(height + GAP));
            lib.groups.len().div_ceil(cols)
        ]);
        let grid = v_virtual_list(
            cx.entity(),
            "library-grid",
            sizes,
            move |app, rows, _, cx| {
                app.library_thumbs(rows.start * cols..rows.end * cols, cx);
                rows.map(|r| {
                    h_flex()
                        .w_full()
                        .h(px(height + GAP))
                        .gap(px(GAP))
                        .items_center()
                        .children(
                            (0..cols)
                                .filter_map(|c| app.library_card(r * cols + c, cell, height, cx)),
                        )
                })
                .collect()
            },
        )
        .track_scroll(&lib.scroll)
        .px(px(inset))
        .py_4();
        v_flex()
            .relative()
            .size_full()
            .child(grid)
            .scrollbar(&lib.scroll, ScrollbarAxis::Vertical)
            .into_any_element()
    }
    pub(crate) fn render_model_library(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let width = window.viewport_size().width.as_f32()
            - self
                .display
                .panels
                .rail_width(window.viewport_size().width.as_f32());
        let lib = &self.ai_browser.library;
        let root = lib.root.as_ref().map(|p| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        });
        let top = gpui_kit::component::toolbar::Toolbar::new("library-toolbar")
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border);
        #[cfg(not(target_os = "macos"))]
        let top = top.child(self.activity_toggle(cx));
        let top = top
            .child(
                Button::new("library-folder")
                    .small()
                    .outline()
                    .icon(Icon::new(IconName::FolderOpen))
                    .label("Choose folder…")
                    .on_click(cx.listener(|app, _, _, cx| app.choose_library(cx))),
            )
            .content(self.ai_mode_tabs(cx))
            .child(
                Button::new("open-local-record")
                    .small()
                    .ghost()
                    .label("Open record…")
                    .on_click(cx.listener(|app, _, _, cx| app.pick_model_record(cx))),
            )
            .children(root.is_some().then(|| {
                Button::new("close-library")
                    .small()
                    .ghost()
                    .label("Close folder")
                    .on_click(cx.listener(|app, _, window, cx| {
                        let lib = &mut app.ai_browser.library;
                        lib.root = None;
                        lib.filter = Filter::default();
                        lib.reset();
                        lib.search.update(cx, |s, cx| s.set_value("", window, cx));
                        cx.notify();
                    }))
            }));
        #[cfg(not(target_os = "macos"))]
        let top = top.child(self.appearance_toggle(cx));
        let weak = cx.entity().downgrade();
        let base = lib.filter.base.clone();
        let choices = lib.index.bases.clone();
        let bases = Button::new("library-bases")
            .small()
            .outline()
            .label(base.clone().unwrap_or_else(|| "All base models".into()))
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for option in std::iter::once(None).chain(choices.iter().cloned().map(Some)) {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(
                            option.clone().unwrap_or_else(|| "All base models".into()),
                        )
                        .checked(option == base)
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |app, cx| {
                                let lib = &mut app.ai_browser.library;
                                lib.filter.base = option.clone();
                                lib.apply();
                                cx.notify();
                            })
                            .ok();
                        }),
                    );
                }
                menu
            });
        let selected = lib.filter.availability;
        let weak = cx.entity().downgrade();
        let availability = Button::new("library-availability")
            .small()
            .outline()
            .label(selected.label())
            .dropdown_caret(true)
            .tooltip("Local means listed SafeTensors are present, not hash verified")
            .dropdown_menu(move |mut menu, _, _| {
                for option in [
                    Availability::All,
                    Availability::Local,
                    Availability::PreviewOnly,
                    Availability::MetadataOnly,
                ] {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(option.label())
                            .checked(option == selected)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| {
                                    let lib = &mut app.ai_browser.library;
                                    lib.filter.availability = option;
                                    if option == Availability::MetadataOnly {
                                        lib.filter.previews = false;
                                    }
                                    lib.apply();
                                    cx.notify();
                                })
                                .ok();
                            }),
                    );
                }
                menu
            });
        let previews = Button::new("library-preview")
            .small()
            .label("With preview")
            .on_click(cx.listener(|app, _, _, cx| {
                let lib = &mut app.ai_browser.library;
                lib.filter.previews ^= true;
                if lib.filter.availability == Availability::MetadataOnly {
                    lib.filter.availability = Availability::All;
                }
                lib.apply();
                cx.notify();
            }));
        let tools = root.map(|name| {
            h_flex()
                .w_full()
                .flex_wrap()
                .gap_2()
                .items_center()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                .child(
                    div()
                        .w(px((width - 704.).clamp(185., 400.)))
                        .child(Input::new(&lib.search).cleanable(true)),
                )
                .child(bases)
                .child(availability)
                .child(if lib.filter.previews {
                    previews.primary()
                } else {
                    previews.outline()
                })
                .child(
                    Button::new("library-order")
                        .small()
                        .outline()
                        .label(if lib.filter.newest {
                            "Newest"
                        } else {
                            "Name A–Z"
                        })
                        .tooltip("Switch between title and newest saved record")
                        .on_click(cx.listener(|app, _, _, cx| {
                            let lib = &mut app.ai_browser.library;
                            lib.filter.newest ^= true;
                            lib.apply();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("library-refresh")
                        .small()
                        .outline()
                        .label("Refresh")
                        .disabled(lib.scanning)
                        .on_click(cx.listener(|app, _, _, cx| app.scan_library(cx))),
                )
        });
        let footer = StatusBar::new()
            .left(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(self.activity_button(cx))
                    .child(div().text_xs().child(lib.status())),
            )
            .right(self.grid_zoom_controls(width < 860., cx));
        let main = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        #[cfg(target_os = "macos")]
        let main = main.child(self.app_title_bar(window, cx));
        let main = main
            .child(top)
            .children(tools)
            .child(div().flex_1().min_h_0().child(self.library_grid(width, cx)))
            .children(self.activity_panel(window, cx))
            .child(footer);
        self.render_shell(main, window, cx)
    }
}
