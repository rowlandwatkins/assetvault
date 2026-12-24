//! GPUI-kit Tree model and rendering for the Library/Sources navigation panel.
use super::*;
use gpui_kit::component::{
    list::ListItem,
    tree::{TreeEntry, TreeItem},
};

pub(super) fn filter_tree_id(filter: SourceFilter) -> String {
    let label = match filter {
        SourceFilter::All => "All",
        SourceFilter::Favorites => "Favorites",
        SourceFilter::Hidden => "Hidden",
    };
    format!("filter:{label}")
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

fn fixed_section(id: &'static str, label: &'static str, children: Vec<TreeItem>) -> TreeItem {
    TreeItem::new(id, label)
        .expanded(true)
        .disabled(true)
        .children(children)
}

impl PhotosApp {
    fn source_tree_items(&self) -> Vec<TreeItem> {
        let library = fixed_section(
            "LIBRARY",
            "LIBRARY",
            vec![
                TreeItem::new(filter_tree_id(SourceFilter::All), "All Items"),
                TreeItem::new(filter_tree_id(SourceFilter::Favorites), "Favorites"),
                TreeItem::new(filter_tree_id(SourceFilter::Hidden), "Hidden"),
            ],
        );

        let vault_mode = self.active_section == ai_browser::Section::AiBrowser;
        let mut source_children = Vec::new();
        if !vault_mode {
            for (index, folder) in self.folders.iter().enumerate() {
                let name = folder
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(folder.to_string_lossy().as_ref())
                    .to_string();
                source_children.push(TreeItem::new(folder_tree_id(index, folder), name));
            }
        }
        for (index, vault) in self.vaults.iter().enumerate() {
            source_children.push(TreeItem::new(
                vault_tree_id(index, &vault.path),
                vault.name.clone(),
            ));
        }
        if source_children.is_empty() {
            source_children.push(
                TreeItem::new(
                    "sources-empty",
                    if vault_mode {
                        "No vaults yet."
                    } else {
                        "No folders or vaults yet."
                    },
                )
                .disabled(true),
            );
            source_children.push(TreeItem::new("sources-open", "Open…"));
        }
        let sources = fixed_section("SOURCES", "SOURCES", source_children);

        vec![
            library,
            sources,
            TreeItem::new("DATES", "DATES").disabled(true),
            TreeItem::new("PEOPLE", "PEOPLE").disabled(true),
            TreeItem::new("PLACES", "PLACES").disabled(true),
        ]
    }

    /// Reveal Sources after an explicit folder/vault open or add action.
    pub(super) fn reveal_sources_for_opened_item(&mut self, cx: &mut Context<Self>) {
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
        self.display.save();
        self.rebuild_source_tree(cx);
        cx.notify();
    }

    /// Rebuild after the current click dispatch, preserving selection by stable ID.
    pub(super) fn rebuild_source_tree(&mut self, cx: &mut Context<Self>) {
        let items = self.source_tree_items();
        let selected = gpui_kit::SharedString::from(self.source_selection.clone());
        let tree = self.source_tree.clone();
        cx.defer(move |cx| {
            tree.update(cx, |state, cx| {
                state.set_items(items, cx);
                let selected = state.index_of(&selected);
                state.set_selected_index(selected, cx);
            });
        });
    }

    pub(super) fn render_source_tree_row(
        &self,
        ix: usize,
        entry: &TreeEntry,
        _selected: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ListItem {
        let depth = entry.depth();
        let id = entry.item().id.clone();
        let weak = cx.entity().downgrade();
        let mut row = ListItem::new(ix)
            .group("source-tree-row")
            .pl(px(tree_indent(depth)))
            .pr(px(8.))
            .h(px(if depth == 0 { 26. } else { 28. }))
            .accessibility_label(entry.item().label.clone());

        let leading = if depth == 0 {
            row = row
                .text_xs()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground);
            div().into_any_element()
        } else {
            row = row.text_sm();
            let icon = if id.starts_with("filter:All") {
                gpui_kit::assets::IconName::Images
            } else if id.starts_with("filter:Favorites") {
                gpui_kit::assets::IconName::Heart
            } else if id.starts_with("filter:Hidden") {
                gpui_kit::assets::IconName::EyeOff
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
            Icon::new(icon).with_size(px(14.)).into_any_element()
        };
        if depth == 0 {
            row = row.child(
                Label::new(entry.item().label.clone())
                    .flex_1()
                    .min_w_0()
                    .text_ellipsis(),
            );
        } else {
            row = row.child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(leading)
                    .child(
                        Label::new(entry.item().label.clone())
                            .flex_1()
                            .min_w_0()
                            .text_ellipsis(),
                    ),
            );
        }

        if id.starts_with("filter:") {
            let filter = match id.as_str() {
                "filter:Favorites" => SourceFilter::Favorites,
                "filter:Hidden" => SourceFilter::Hidden,
                _ => SourceFilter::All,
            };
            row = row.on_click(cx.listener(move |app, _, window, cx| {
                app.select_source_filter(filter, window, cx)
            }));
        } else if let Some((index, _)) = parse_indexed_id(&id, "folder:") {
            row = row.on_click(cx.listener(move |app, _, _, cx| {
                app.select_folder(index, cx)
            }));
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
            row = row.on_click(cx.listener(move |app, _, _, cx| {
                app.select_vault(index, cx)
            }));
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
        } else if id == "sources-open" {
            row = row.on_click(cx.listener(|app, _, _, cx| app.open(cx)));
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indentation_is_consistent_and_depth_based() {
        assert_eq!(tree_indent(0), 8.);
        assert_eq!(tree_indent(1), 24.);
        assert_eq!(tree_indent(2), 40.);
    }

    #[test]
    fn fixed_sections_are_expanded_without_a_toggle() {
        let section = fixed_section(
            "LIBRARY",
            "LIBRARY",
            vec![TreeItem::new("child", "Child")],
        );
        assert!(section.is_expanded());
        assert!(section.is_disabled());
        assert!(section.is_folder());
    }

    #[test]
    fn stable_ids_preserve_index_and_paths_with_colons() {
        assert_eq!(filter_tree_id(SourceFilter::All), "filter:All");
        assert_eq!(filter_tree_id(SourceFilter::Favorites), "filter:Favorites");
        assert_eq!(filter_tree_id(SourceFilter::Hidden), "filter:Hidden");
        let id = vault_tree_id(12, Path::new("C:\\photos\\demo.pvlib"));
        assert_eq!(parse_indexed_id(&id, "vault:"), Some((12, "C:\\photos\\demo.pvlib")));
        let id = folder_tree_id(3, Path::new("/tmp/photo.jpg"));
        assert!(parse_indexed_id(&id, "folder:").is_some_and(|(index, path)| {
            index == 3 && path.ends_with("/tmp/photo.jpg")
        }));
    }
}
