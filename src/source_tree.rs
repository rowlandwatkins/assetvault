//! GPUI-kit Tree model and rendering for the Library/Sources navigation panel.
use super::*;
use gpui_kit::WeakEntity;
use gpui_kit::component::{
    list::ListItem,
    menu::PopupMenu,
    progress::ProgressCircle,
    tree::{self, TreeEntry, TreeItem},
};

const SOURCE_TREE_ANIMATION_MS: u64 = 180;
pub(super) const SOURCE_SECTIONS: [&str; 5] = ["LIBRARY", "SOURCES", "DATES", "PEOPLE", "PLACES"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceCreationAction {
    Chapter,
    Person,
    Group,
    Location,
    Source,
}

impl SourceCreationAction {
    fn label(self) -> &'static str {
        match self {
            Self::Chapter => "New Chapter…",
            Self::Person => "New Person…",
            Self::Group => "New Group…",
            Self::Location => "New Location…",
            Self::Source => "New Source…",
        }
    }

    fn enabled(self) -> bool {
        matches!(self, Self::Source)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceCreationMenuItem {
    action: SourceCreationAction,
    separator_before: bool,
}

pub(super) const SOURCE_CREATION_MENU: [SourceCreationMenuItem; 5] = [
    SourceCreationMenuItem {
        action: SourceCreationAction::Chapter,
        separator_before: false,
    },
    SourceCreationMenuItem {
        action: SourceCreationAction::Person,
        separator_before: true,
    },
    SourceCreationMenuItem {
        action: SourceCreationAction::Group,
        separator_before: false,
    },
    SourceCreationMenuItem {
        action: SourceCreationAction::Location,
        separator_before: true,
    },
    SourceCreationMenuItem {
        action: SourceCreationAction::Source,
        separator_before: true,
    },
];

pub(super) fn source_creation_menu(mut menu: PopupMenu, app: WeakEntity<PhotosApp>) -> PopupMenu {
    for entry in SOURCE_CREATION_MENU {
        if entry.separator_before {
            menu = menu.separator();
        }
        let action = entry.action;
        let item = PopupMenuItem::new(action.label()).disabled(!action.enabled());
        menu = match action {
            SourceCreationAction::Source => {
                let app = app.clone();
                menu.item(item.on_click(move |_, _, cx| {
                    app.update(cx, |app, cx| app.add_folder(cx)).ok();
                }))
            }
            _ => menu.item(item),
        };
    }
    menu
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceProgress {
    done: usize,
    total: usize,
    operation: &'static str,
    source_name: String,
}

impl SourceProgress {
    fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.
        } else {
            (self.done as f32 / self.total as f32).clamp(0., 1.)
        }
    }

    fn percent(&self) -> u32 {
        (self.fraction() * 100.).floor() as u32
    }

    fn accessibility_label(&self) -> String {
        format!(
            "{} — {} · {}/{} · {}%",
            self.source_name,
            self.operation,
            self.done,
            self.total,
            self.percent()
        )
    }
}

pub(super) struct PendingSourceRemoval {
    item: TreeItem,
    index: usize,
    is_vault: bool,
}

pub(super) fn filter_tree_id(filter: SourceFilter) -> String {
    let label = match filter {
        SourceFilter::All => "All",
        SourceFilter::Favorites => "Favorites",
        SourceFilter::Hidden => "Hidden",
        SourceFilter::Date(category) => return category.tree_id(),
    };
    format!("filter:{label}")
}

fn person_tree_id(key: people::PersonKey) -> String {
    match key {
        people::PersonKey::Folder(id) => format!("person:folder:{id}"),
        people::PersonKey::Vault(id) => format!("person:vault:{id}"),
    }
}

fn parse_person_id(id: &str) -> Option<people::PersonKey> {
    if let Some(id) = id.strip_prefix("person:folder:") {
        return id.parse().ok().map(people::PersonKey::Folder);
    }
    id.strip_prefix("person:vault:")
        .and_then(|id| id.parse().ok())
        .map(people::PersonKey::Vault)
}

pub(super) fn folder_tree_id(index: usize, path: &Path) -> String {
    format!("folder:{index}:{}", inspector_preferences::path_key(path))
}

pub(super) fn vault_tree_id(index: usize, path: &Path) -> String {
    format!("vault:{index}:{}", path.to_string_lossy())
}

fn parse_indexed_id<'a>(id: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
    let rest = id.strip_prefix(prefix)?;
    let (index, path) = rest.split_once(':')?;
    Some((index.parse().ok()?, path))
}

fn tree_indent(depth: usize) -> f32 {
    8. + depth as f32 * 16.
}

fn disclosure_icon(expanded: bool) -> gpui_kit::assets::IconName {
    if expanded {
        gpui_kit::assets::IconName::ChevronDown
    } else {
        gpui_kit::assets::IconName::ChevronRight
    }
}

fn source_item_factor(animated_count: f32, position: usize) -> f32 {
    (animated_count - position as f32).clamp(0., 1.)
}

impl PhotosApp {
    fn selected_source_progress(&self) -> Option<SourceProgress> {
        if self.insights.open {
            return None;
        }
        if self.active_section != ai_browser::Section::Images {
            return None;
        }
        if let Some(index) = self.current_vault {
            let slot = self.vaults.get(index)?;
            let batch = slot.session.as_ref()?.import.as_ref()?;
            if batch.total == 0 {
                return None;
            }
            return Some(SourceProgress {
                done: batch.processed,
                total: batch.total,
                operation: "Vault import",
                source_name: slot.name.clone(),
            });
        }
        if !self.processing || !self.progress_visible || self.scanning {
            return None;
        }
        let folder = self.folders.get(self.current_folder?)?;
        if self.process_total == 0 {
            return None;
        }
        let source_name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .map_or_else(|| folder.to_string_lossy().into_owned(), str::to_string);
        Some(SourceProgress {
            done: self.process_done,
            total: self.process_total,
            operation: "Folder processing",
            source_name,
        })
    }

    pub(super) fn source_section_items(&self, title: &str) -> Vec<TreeItem> {
        match title {
            "LIBRARY" => vec![
                TreeItem::new(filter_tree_id(SourceFilter::All), "All Items"),
                TreeItem::new(insights::TREE_ID, "Insights"),
                TreeItem::new(filter_tree_id(SourceFilter::Favorites), "Favorites"),
                TreeItem::new(filter_tree_id(SourceFilter::Hidden), "Hidden"),
            ],
            "SOURCES" => {
                let vault_mode = self.active_section == ai_browser::Section::AiBrowser;
                let mut children = Vec::new();
                if !vault_mode {
                    for (index, folder) in self.folders.iter().enumerate() {
                        let name = folder
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or(folder.to_string_lossy().as_ref())
                            .to_string();
                        children.push(TreeItem::new(folder_tree_id(index, folder), name));
                    }
                }
                for (index, vault) in self.vaults.iter().enumerate() {
                    children.push(TreeItem::new(
                        vault_tree_id(index, &vault.path),
                        vault.name.clone(),
                    ));
                }
                let mut pending: Vec<_> = self.pending_source_removals.iter().collect();
                pending.sort_by_key(|pending| (pending.is_vault, pending.index));
                for pending in pending {
                    let folder_count = if vault_mode { 0 } else { self.folders.len() };
                    let position = if pending.is_vault {
                        folder_count + pending.index
                    } else {
                        pending.index
                    };
                    children.insert(position.min(children.len()), pending.item.clone());
                }
                children
            }
            "PEOPLE" => {
                let mut items: Vec<_> = self
                    .people
                    .summaries
                    .iter()
                    .map(|summary| {
                        let label = summary
                            .name
                            .clone()
                            .unwrap_or_else(|| "Unnamed person".into());
                        TreeItem::new(person_tree_id(summary.key), label)
                    })
                    .collect();
                if items.is_empty() && self.people_source_loaded() {
                    items.push(TreeItem::new("people:empty", "No People").disabled(true));
                }
                items
            }
            "DATES" => dates::DATE_CATEGORIES
                .into_iter()
                .map(|category| TreeItem::new(category.tree_id(), category.label()))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn next_source_animation_generation(&mut self) -> u64 {
        self.source_animation_generation = self.source_animation_generation.wrapping_add(1);
        self.source_animation_generation
    }

    pub(super) fn source_section_target(&self, title: &str) -> bool {
        self.source_section_targets
            .get(title)
            .map(|(target, _)| *target)
            .unwrap_or_else(|| {
                !self
                    .inspector_preferences
                    .collapsed_sections
                    .contains(title)
            })
    }

    fn source_section_factor(
        &self,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> f32 {
        let target = self.source_section_target(title);
        gpui_kit::base::transition(
            ("source-section-reveal", title.to_string()),
            if target { 1. } else { 0. },
            gpui_kit::base::Transition::new(Duration::from_millis(SOURCE_TREE_ANIMATION_MS))
                .ease(ease_in_out_cubic),
            window,
            cx,
        )
    }

    /// Toggle a section without allowing Tree's immediate expansion change.
    /// Collapsing keeps children mounted until the height transition finishes.
    pub(super) fn animate_source_section(
        &mut self,
        title: &str,
        requested: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let current = self.source_section_target(title);
        let target = requested.unwrap_or(!current);
        if target == current {
            return;
        }
        let generation = self.next_source_animation_generation();
        self.source_section_targets
            .insert(title.to_string(), (target, generation));
        self.source_selection = title.to_string();
        if target {
            self.inspector_preferences.collapsed_sections.remove(title);
            self.inspector_preferences.save();
            self.rebuild_source_tree(cx);
        } else {
            let title = title.to_string();
            let duration = if cx.reduce_motion() {
                Duration::ZERO
            } else {
                Duration::from_millis(SOURCE_TREE_ANIMATION_MS)
            };
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .spawn(async move {
                        std::thread::sleep(duration);
                    })
                    .await;
                this.update(cx, |app, cx| {
                    if app.source_section_targets.get(&title) == Some(&(false, generation)) {
                        app.inspector_preferences
                            .collapsed_sections
                            .insert(title.clone());
                        app.inspector_preferences.save();
                        app.source_section_targets.remove(&title);
                        app.rebuild_source_tree(cx);
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn stage_source_removal(
        &mut self,
        item: TreeItem,
        index: usize,
        is_vault: bool,
        cx: &mut Context<Self>,
    ) {
        let id = item.id.to_string();
        let generation = self.next_source_animation_generation();
        self.source_removal_generations
            .insert(id.clone(), generation);
        self.pending_source_removals
            .retain(|pending| pending.item.id != item.id);
        self.pending_source_removals.push(PendingSourceRemoval {
            item,
            index,
            is_vault,
        });
        let duration = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            Duration::from_millis(SOURCE_TREE_ANIMATION_MS)
        };
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move {
                    std::thread::sleep(duration);
                })
                .await;
            this.update(cx, |app, cx| {
                if app.source_removal_generations.get(&id) == Some(&generation) {
                    app.pending_source_removals
                        .retain(|pending| pending.item.id != id);
                    app.source_removal_generations.remove(&id);
                    app.rebuild_source_tree(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn stage_folder_removal(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(folder) = self.folders.get(index) else {
            return;
        };
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(folder.to_string_lossy().as_ref())
            .to_string();
        let item = TreeItem::new(folder_tree_id(index, folder), name).disabled(true);
        self.stage_source_removal(item, index, false, cx);
    }

    pub(super) fn stage_vault_removal(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(slot) = self.vaults.get(index) else {
            return;
        };
        let item =
            TreeItem::new(vault_tree_id(index, &slot.path), slot.name.clone()).disabled(true);
        self.stage_source_removal(item, index, true, cx);
    }

    pub(super) fn cancel_source_removal(&mut self, id: &str) {
        self.source_removal_generations.remove(id);
        self.pending_source_removals
            .retain(|pending| pending.item.id != id);
    }

    fn source_child_position(&self, id: &str) -> Option<usize> {
        if let Some((index, _)) = parse_indexed_id(id, "folder:") {
            return Some(index);
        }
        let (index, _) = parse_indexed_id(id, "vault:")?;
        let folder_count = if self.active_section == ai_browser::Section::AiBrowser {
            0
        } else {
            self.folders.len()
        };
        Some(folder_count + index)
    }

    /// Reveal Sources after an explicit folder/vault open or add action.
    pub(super) fn reveal_sources_for_opened_item(&mut self, cx: &mut Context<Self>) {
        self.insights.open = false;
        if self.gallery_open() {
            self.close_viewer(cx);
        }
        if self.active_section != ai_browser::Section::Images {
            self.stop_video();
            self.active_section = ai_browser::Section::Images;
        }
        panels::reveal_sources_preferences(
            &mut self.display.panels,
            &mut self.inspector_auto_opened,
        );
        self.inspector_preferences
            .collapsed_sections
            .remove("SOURCES");
        self.inspector_preferences.save();
        self.display.save();
        self.rebuild_source_tree(cx);
        cx.notify();
    }

    /// Rebuild every section after the current click dispatch, preserving selection by ID.
    pub(super) fn rebuild_source_tree(&mut self, cx: &mut Context<Self>) {
        let selected = gpui_kit::SharedString::from(self.source_selection.clone());
        let updates: Vec<_> = self
            .source_trees
            .iter()
            .map(|(title, tree)| {
                let items = self.source_section_items(title);
                let selected = (self.source_selection != *title).then(|| selected.clone());
                (tree.clone(), items, selected)
            })
            .collect();
        cx.defer(move |cx| {
            for (tree, items, selected) in updates {
                tree.update(cx, |state, cx| {
                    state.set_items(items, cx);
                    let selected = selected.as_ref().and_then(|id| state.index_of(id));
                    state.set_selected_index(selected, cx);
                });
            }
        });
    }

    fn animated_source_count(&self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        let vault_mode = self.active_section == ai_browser::Section::AiBrowser;
        let target_count =
            (if vault_mode { 0 } else { self.folders.len() } + self.vaults.len()) as f32;
        self.source_count_transition
            .sample(
                target_count,
                gpui_kit::base::Transition::new(Duration::from_millis(SOURCE_TREE_ANIMATION_MS))
                    .ease(ease_in_out_cubic),
                window,
                cx,
            )
            .value
    }

    pub(super) fn render_selected_source_progress(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(progress) = self.selected_source_progress() else {
            return div().into_any_element();
        };
        let percent = progress.percent();
        ProgressCircle::new("selected-source-progress")
            .value(percent as f32)
            // Custom circle sizes are scaled by 0.75: 26 -> 19.5 px, matching
            // the 20 px + button instead of increasing the footer height.
            .with_size(px(26.))
            .color(cx.theme().blue)
            .accessibility_id("selected-source-progress")
            .accessibility_label(progress.accessibility_label())
            .child(
                div()
                    .text_size(px(6.5))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().secondary_foreground)
                    .child(format!("{percent}%")),
            )
            .into_any_element()
    }

    pub(super) fn render_source_section(
        &mut self,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let expanded = self.source_section_target(title);
        if title == "PEOPLE" && expanded {
            self.ensure_people_loaded(cx);
        }
        let selected = self.source_selection == title;
        let focus_handle = self
            .source_section_focus
            .get(title)
            .cloned()
            .unwrap_or_else(|| self.focus_handle.clone());
        let header = Button::new(format!("source-section-{title}"))
            .ghost()
            .xsmall()
            .w_full()
            .group("source-tree-row")
            .pl(px(8.))
            .pr(px(8.))
            .track_focus(&focus_handle)
            .accessibility_label(title)
            .aria_expanded(expanded)
            .aria_selected(selected)
            .bg(if selected {
                cx.theme().secondary
            } else {
                cx.theme().transparent
            })
            .on_click(cx.listener(move |app, _, window, cx| {
                focus_handle.focus(window, cx);
                cx.stop_propagation();
                app.animate_source_section(title, None, cx);
            }))
            .on_key_down(
                cx.listener(move |app, event: &gpui_kit::KeyDownEvent, _, cx| {
                    let target = match event.keystroke.key.as_str() {
                        "left" => Some(false),
                        "right" => Some(true),
                        "enter" | " " => None,
                        _ => return,
                    };
                    cx.stop_propagation();
                    app.animate_source_section(title, target, cx);
                }),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new(title)
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .opacity(0.0)
                            .group_hover("source-tree-row", |style| style.opacity(1.0))
                            .child(Icon::new(disclosure_icon(expanded)).with_size(px(12.))),
                    ),
            );

        let factor = self.source_section_factor(title, window, cx);
        let child_count = if title == "SOURCES" {
            self.animated_source_count(window, cx)
        } else {
            self.source_section_items(title).len() as f32
        };
        let height = child_count * 28. * factor;
        let mut body = div()
            .id(format!("source-section-body-{title}"))
            .w_full()
            .h(px(height))
            .opacity(factor)
            .overflow_hidden();
        if height <= 0.001 {
            body = body.invisible();
        }
        if let Some(tree) = self.source_trees.get(title) {
            let tree = tree.clone();
            let tree_app = cx.entity().downgrade();
            body =
                body.child(tree::tree(
                    &tree,
                    move |ix, entry, selected, window, cx| match tree_app.update(cx, |app, cx| {
                        app.render_source_tree_row(title, ix, entry, selected, window, cx)
                    }) {
                        Ok(row) => row,
                        Err(_) => ListItem::new(ix),
                    },
                ));
        }
        v_flex()
            .w_full()
            .child(header)
            .child(body)
            .into_any_element()
    }

    pub(super) fn render_source_tree_row(
        &self,
        title: &'static str,
        ix: usize,
        entry: &TreeEntry,
        _selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ListItem {
        let depth = entry.depth() + 1;
        let id = entry.item().id.clone();
        let section_factor = self.source_section_factor(title, window, cx);
        let animated_count = self.animated_source_count(window, cx);
        let item_factor = self
            .source_child_position(&id)
            .map(|position| source_item_factor(animated_count, position))
            .unwrap_or(1.);
        let factor = section_factor * item_factor;
        let weak = cx.entity().downgrade();
        let icon = if id == insights::TREE_ID {
            gpui_kit::assets::IconName::ChartColumnBig
        } else if id.starts_with("filter:All") {
            gpui_kit::assets::IconName::Images
        } else if id.starts_with("filter:Favorites") {
            gpui_kit::assets::IconName::Heart
        } else if id.starts_with("filter:Hidden") {
            gpui_kit::assets::IconName::EyeOff
        } else if let Some(category) = dates::DateCategory::from_tree_id(&id) {
            category.icon()
        } else if id.starts_with("person:") || id == "people:empty" {
            gpui_kit::assets::IconName::User
        } else if id.starts_with("folder:") {
            gpui_kit::assets::IconName::FolderOpen
        } else if id.starts_with("vault:") {
            let unlocked = parse_indexed_id(&id, "vault:")
                .and_then(|(index, _)| self.vaults.get(index))
                .is_some_and(|slot| slot.session.is_some());
            if unlocked {
                gpui_kit::assets::IconName::LockKeyholeOpen
            } else {
                gpui_kit::assets::IconName::LockKeyhole
            }
        } else {
            gpui_kit::assets::IconName::Folder
        };
        let mut row = ListItem::new(ix)
            .group("source-tree-row")
            .pl(px(tree_indent(depth)))
            .pr(px(8.))
            .h(px(28. * factor))
            .opacity(factor)
            .overflow_hidden()
            .text_sm()
            .accessibility_label(entry.item().label.clone())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(icon).with_size(px(14.)))
                    .child(
                        Label::new(entry.item().label.clone())
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis(),
                    ),
            );

        if id == "people:empty" {
            row = row.disabled(true);
        }

        if id == insights::TREE_ID {
            row = row.on_click(cx.listener(|app, _, window, cx| app.select_insights(window, cx)));
        } else if id.starts_with("filter:") {
            let filter = match id.as_str() {
                "filter:Favorites" => SourceFilter::Favorites,
                "filter:Hidden" => SourceFilter::Hidden,
                _ => dates::DateCategory::from_tree_id(&id)
                    .map(SourceFilter::Date)
                    .unwrap_or(SourceFilter::All),
            };
            row =
                row.on_click(cx.listener(move |app, _, window, cx| {
                    app.select_source_filter(filter, window, cx)
                }));
        } else if let Some(key) = parse_person_id(&id) {
            let label = self
                .people
                .summaries
                .iter()
                .find(|summary| summary.key == key)
                .and_then(|summary| summary.name.clone())
                .unwrap_or_else(|| "Unnamed person".into());
            row = row.on_click(cx.listener(move |app, _, _, cx| {
                app.open_person_filter(key, label.clone(), cx);
            }));
        } else if let Some((index, _)) = parse_indexed_id(&id, "folder:") {
            row = row.on_click(cx.listener(move |app, _, _, cx| app.select_folder(index, cx)));
            let weak_remove = weak.clone();
            row = row.suffix(move |_, _cx| {
                let weak_remove = weak_remove.clone();
                Button::new(("source-folder-close", index))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Close).with_size(px(12.)))
                    .tooltip("Remove folder")
                    .opacity(0.0)
                    .group_hover("source-tree-row", |style| style.opacity(1.0))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        weak_remove
                            .update(cx, |app, cx| app.remove_folder(index, cx))
                            .ok();
                    })
                    .into_any_element()
            });
        } else if let Some((index, _)) = parse_indexed_id(&id, "vault:") {
            row = row.on_click(cx.listener(move |app, _, _, cx| app.select_vault(index, cx)));
            let weak_close = weak.clone();
            row = row.suffix(move |_window, _cx| {
                let weak_close = weak_close.clone();
                Button::new(("source-vault-close", index))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Close).with_size(px(12.)))
                    .tooltip("Close vault")
                    .opacity(0.0)
                    .group_hover("source-tree-row", |style| style.opacity(1.0))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        weak_close
                            .update(cx, |app, cx| app.close_vault(index, window, cx))
                            .ok();
                    })
                    .into_any_element()
            });
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_progress_clamps_and_labels_real_counts() {
        let progress = SourceProgress {
            done: 1,
            total: 3,
            operation: "Folder processing",
            source_name: "Pictures".into(),
        };
        assert_eq!(progress.percent(), 33);
        assert_eq!(
            progress.accessibility_label(),
            "Pictures — Folder processing · 1/3 · 33%"
        );
        let complete = SourceProgress {
            done: 8,
            total: 4,
            operation: "Vault import",
            source_name: "Private".into(),
        };
        assert_eq!(complete.percent(), 100);
        let empty = SourceProgress {
            done: 0,
            total: 0,
            operation: "Vault import",
            source_name: "Private".into(),
        };
        assert_eq!(empty.percent(), 0);
    }

    #[test]
    fn source_creation_menu_has_requested_order_and_separators() {
        let labels: Vec<_> = SOURCE_CREATION_MENU
            .iter()
            .map(|entry| entry.action.label())
            .collect();
        assert_eq!(
            labels,
            [
                "New Chapter…",
                "New Person…",
                "New Group…",
                "New Location…",
                "New Source…",
            ]
        );
        let separators: Vec<_> = SOURCE_CREATION_MENU
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.separator_before.then_some(index))
            .collect();
        assert_eq!(separators, [1, 3, 4]);
    }

    #[test]
    fn only_new_source_is_enabled_until_creation_workflows_exist() {
        for entry in SOURCE_CREATION_MENU {
            assert_eq!(
                entry.action.enabled(),
                entry.action == SourceCreationAction::Source,
                "{}",
                entry.action.label()
            );
        }
    }

    #[test]
    fn indentation_is_consistent_and_depth_based() {
        assert_eq!(tree_indent(0), 8.);
        assert_eq!(tree_indent(1), 24.);
        assert_eq!(tree_indent(2), 40.);
    }

    #[test]
    fn item_factor_grows_additions_and_shrinks_removals() {
        assert_eq!(source_item_factor(1., 1), 0.);
        assert_eq!(source_item_factor(1.5, 1), 0.5);
        assert_eq!(source_item_factor(2., 1), 1.);
        assert_eq!(source_item_factor(1., 0), 1.);
        assert_eq!(source_item_factor(0.5, 0), 0.5);
        assert_eq!(source_item_factor(0., 0), 0.);
    }

    #[test]
    fn disclosure_icons_follow_expansion_state() {
        assert_eq!(
            disclosure_icon(true),
            gpui_kit::assets::IconName::ChevronDown
        );
        assert_eq!(
            disclosure_icon(false),
            gpui_kit::assets::IconName::ChevronRight
        );
    }

    #[test]
    fn stable_ids_preserve_index_and_paths_with_colons() {
        assert_eq!(filter_tree_id(SourceFilter::All), "filter:All");
        assert_eq!(filter_tree_id(SourceFilter::Favorites), "filter:Favorites");
        assert_eq!(filter_tree_id(SourceFilter::Hidden), "filter:Hidden");
        for category in dates::DATE_CATEGORIES {
            assert_eq!(
                filter_tree_id(SourceFilter::Date(category)),
                category.tree_id()
            );
        }
        let folder_person = person_tree_id(people::PersonKey::Folder(42));
        assert_eq!(folder_person, "person:folder:42");
        assert_eq!(
            parse_person_id(&folder_person),
            Some(people::PersonKey::Folder(42))
        );
        let vault_person = person_tree_id(people::PersonKey::Vault(99));
        assert_eq!(vault_person, "person:vault:99");
        assert_eq!(
            parse_person_id(&vault_person),
            Some(people::PersonKey::Vault(99))
        );
        assert_eq!(parse_person_id("people:empty"), None);
        let id = vault_tree_id(12, Path::new("C:\\photos\\demo.pvlib"));
        assert_eq!(
            parse_indexed_id(&id, "vault:"),
            Some((12, "C:\\photos\\demo.pvlib"))
        );
        let id = folder_tree_id(3, Path::new("/tmp/photo.jpg"));
        assert!(
            parse_indexed_id(&id, "folder:")
                .is_some_and(|(index, path)| { index == 3 && path.ends_with("/tmp/photo.jpg") })
        );
    }
}
