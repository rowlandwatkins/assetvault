//! Image Browser context menu, live command palette, and folder manager.
use super::*;
use gpui_kit::WeakEntity;
use gpui_kit::component::menu::PopupMenu;

pub(super) const HIDDEN_CONCEPT: &str = "assetvault:hidden";

pub(crate) struct CommandPaletteState {
    pub(super) open: bool,
    pub(super) manage_folders_open: bool,
    pub(super) input: Entity<InputState>,
    pub(super) selected: usize,
    pub(super) focus_pending: bool,
    pub(super) error: Option<String>,
}

impl CommandPaletteState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<PhotosApp>) -> Self {
        Self {
            open: false,
            manage_folders_open: false,
            input: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Type a command…")
            }),
            selected: 0,
            focus_pending: false,
            error: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommandAction {
    AddFolder,
    ManageFolders,
    NewVault,
    OpenVault,
    LockVaults,
    Fullscreen,
}

impl CommandAction {
    const ALL: [Self; 6] = [
        Self::AddFolder,
        Self::ManageFolders,
        Self::NewVault,
        Self::OpenVault,
        Self::LockVaults,
        Self::Fullscreen,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::AddFolder => "Add Folder…",
            Self::ManageFolders => "Manage folders",
            Self::NewVault => "New Vault…",
            Self::OpenVault => "Open Vault…",
            Self::LockVaults => "Lock All Vaults",
            Self::Fullscreen => "Fullscreen",
        }
    }

    fn keywords(self) -> &'static str {
        match self {
            Self::AddFolder => "add existing directory source library open folder",
            Self::ManageFolders => "manage folders sources remove open directory library",
            Self::NewVault => "new create encrypted vault library pvlib",
            Self::OpenVault => "open unlock existing encrypted vault library pvlib",
            Self::LockVaults => "lock close secure private encrypted vault",
            Self::Fullscreen => "fullscreen full screen toggle zoom window",
        }
    }

    fn rank(self, query: &str) -> Option<usize> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Some(0);
        }
        let label = self.label().to_lowercase();
        if label.starts_with(&query) {
            return Some(0);
        }
        if label.contains(&query) {
            return Some(1);
        }
        let keywords = self.keywords().to_lowercase();
        if keywords.contains(&query) {
            return Some(2);
        }
        if fuzzy_match(&label, &query) {
            return Some(3);
        }
        None
    }
}

fn fuzzy_match(text: &str, query: &str) -> bool {
    let mut candidates = text.chars();
    query
        .chars()
        .all(|wanted| candidates.any(|candidate| candidate == wanted))
}

fn filtered_commands(query: &str) -> Vec<CommandAction> {
    let mut matches: Vec<(usize, usize, CommandAction)> = CommandAction::ALL
        .iter()
        .enumerate()
        .filter_map(|(index, action)| action.rank(query).map(|rank| (rank, index, *action)))
        .collect();
    matches.sort_by_key(|(rank, index, _)| (*rank, *index));
    matches.into_iter().map(|(_, _, action)| action).collect()
}

#[derive(Clone)]
pub(super) enum ImageCardTarget {
    Folder {
        index: usize,
        path: PathBuf,
        hidden: bool,
    },
    Vault {
        vault_index: usize,
        item_index: usize,
        id: vault::ItemId,
        name: String,
        hidden: bool,
    },
}

fn append_global_actions(menu: PopupMenu, app: WeakEntity<PhotosApp>) -> PopupMenu {
    let command = app.clone();
    let menu = menu
        .item(
            PopupMenuItem::new("Command…").on_click(move |_, window, cx| {
                command
                    .update(cx, |app, cx| app.show_command_palette(window, cx))
                    .ok();
            }),
        )
        .separator();
    let add = app.clone();
    let menu = menu.item(
        PopupMenuItem::new("Add Folder…").on_click(move |_, _, cx| {
            add.update(cx, |app, cx| app.add_folder(cx)).ok();
        }),
    );
    let manage = app.clone();
    let menu = menu.item(
        PopupMenuItem::new("Manage folders").on_click(move |_, window, cx| {
            manage
                .update(cx, |app, cx| app.show_folder_manager(window, cx))
                .ok();
        }),
    );
    let new_vault = app.clone();
    let menu = menu.item(
        PopupMenuItem::new("New Vault…").on_click(move |_, _, cx| {
            new_vault
                .update(cx, |app, cx| app.begin_new_vault(cx))
                .ok();
        }),
    );
    let open_vault = app.clone();
    let menu = menu
        .item(
            PopupMenuItem::new("Open Vault…").on_click(move |_, _, cx| {
                open_vault
                    .update(cx, |app, cx| app.open_vault_picker(cx))
                    .ok();
            }),
        )
        .separator();
    menu.item(
        PopupMenuItem::new("Fullscreen").on_click(|_, window, _| window.toggle_fullscreen()),
    )
}

/// Build a menu only for an Image Browser folder/vault image card.
pub(super) fn image_card_menu(
    menu: PopupMenu,
    app: WeakEntity<PhotosApp>,
    target: ImageCardTarget,
) -> PopupMenu {
    let open_app = app.clone();
    let open_target = target.clone();
    let menu = menu.item(PopupMenuItem::new("Open").on_click(move |_, window, cx| {
        open_app
            .update(cx, |app, cx| {
                match &open_target {
                    ImageCardTarget::Folder { index, .. } => app.selected = Some(*index),
                    ImageCardTarget::Vault { item_index, .. } => {
                        app.selected_vault_item = Some(*item_index)
                    }
                }
                app.open_selected(window, cx);
            })
            .ok();
    }));
    let hide_app = app.clone();
    let hide_target = target.clone();
    let hide_label = match &target {
        ImageCardTarget::Folder { hidden, .. } | ImageCardTarget::Vault { hidden, .. } => {
            if *hidden { "Unhide" } else { "Hide" }
        }
    };
    let menu = menu.item(PopupMenuItem::new(hide_label).on_click(move |_, _, cx| {
        hide_app
            .update(cx, |app, cx| app.toggle_card_hidden(hide_target.clone(), cx))
            .ok();
    }));
    let menu = match &target {
        ImageCardTarget::Folder { path, .. } => {
            let reveal_path = path.clone();
            let menu = menu.item(PopupMenuItem::new("Reveal").on_click(move |_, _, cx| {
                cx.reveal_path(&reveal_path);
            }));
            let copy_text = path.display().to_string();
            menu.item(PopupMenuItem::new("Copy Path").on_click(move |_, _, cx| {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(copy_text.clone()));
            }))
        }
        ImageCardTarget::Vault { name, .. } => {
            let copy_text = name.clone();
            menu.item(PopupMenuItem::new("Copy Item Name").on_click(move |_, _, cx| {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(copy_text.clone()));
            }))
        }
    };
    append_global_actions(menu.separator(), app)
}

impl PhotosApp {
    pub(super) fn folder_image_hidden(&self, path: &Path) -> bool {
        inspector_preferences::path_set_contains(&self.inspector_preferences.hidden_paths, path)
    }

    fn toggle_card_hidden(&mut self, target: ImageCardTarget, cx: &mut Context<Self>) {
        match target {
            ImageCardTarget::Folder { path, .. } => {
                let hide = !inspector_preferences::path_set_contains(
                    &self.inspector_preferences.hidden_paths,
                    &path,
                );
                if hide {
                    self
                        .inspector_preferences
                        .hidden_paths
                        .insert(inspector_preferences::path_key(&path));
                } else {
                    inspector_preferences::path_set_remove(
                        &mut self.inspector_preferences.hidden_paths,
                        &path,
                    );
                }
                self.inspector_preferences.save();
                self.selected = None;
                self.meta_cache = None;
                self.meta_created = None;
                self.hovered_name = None;
                self.apply_filter();
                cx.notify();
            }
            ImageCardTarget::Vault { vault_index, id, .. } => {
                let result = {
                    let Some(session) = self
                        .vaults
                        .get_mut(vault_index)
                        .and_then(|slot| slot.session.as_mut())
                    else {
                        return;
                    };
                    let current = session
                        .library
                        .find(&id)
                        .map(|entry| {
                            entry.concepts.iter().any(|concept| concept == HIDDEN_CONCEPT)
                        })
                        .unwrap_or(false);
                    let hidden = !current;
                    session
                        .library
                        .set_concept(&id, HIDDEN_CONCEPT, hidden)
                        .map(|_| hidden)
                };
                match result {
                    Ok(hidden) => self.change_vault_view(VaultChange::Hidden(id, hidden), cx),
                    Err(error) => {
                        self.command_palette.open = true;
                        self.command_palette.manage_folders_open = false;
                        self.command_palette.error =
                            Some(format!("Could not update hidden state: {error}"));
                        self.command_palette.focus_pending = true;
                        cx.notify();
                    }
                }
            }
        }
    }

    pub(super) fn toggle_show_hidden(&mut self, cx: &mut Context<Self>) {
        self.display.show_hidden = !self.display.show_hidden;
        self.display.save();
        self.selected = None;
        self.meta_cache = None;
        self.meta_created = None;
        self.hovered_name = None;
        if self.current_vault.is_some() {
            let show = self.display.show_hidden;
            self.change_vault_view(VaultChange::ShowHidden(show), cx);
        } else {
            self.apply_filter();
        }
        cx.notify();
    }

    pub(super) fn select_source_filter(
        &mut self,
        filter: SourceFilter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insights.open = false;
        self.source_filter = filter;
        self.source_selection = source_tree::filter_tree_id(filter);
        self.search_query.clear();
        self.search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.people.filter = None;
        self.selected = None;
        self.selected_vault_item = None;
        self.meta_cache = None;
        self.meta_created = None;
        self.hovered_name = None;
        if let Some(index) = self.current_vault {
            if let Some(session) = self
                .vaults
                .get_mut(index)
                .and_then(|slot| slot.session.as_mut())
            {
                session.items.reset_person();
                session
                    .search
                    .update(cx, |state, cx| state.set_value("", window, cx));
            }
            self.change_vault_view(VaultChange::SourceFilter(filter), cx);
        } else {
            self.apply_filter();
        }
        if matches!(filter, SourceFilter::Date(_)) {
            self.refresh_date_scan(cx);
        }
        self.scroll_handle
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        self.rebuild_source_tree(cx);
        cx.notify();
    }

    pub(super) fn prepare_workspace_navigation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.vault_prompt.is_some() {
            return false;
        }
        self.settings_open = false;
        self.guide_open = false;
        self.about_open = false;
        self.close_command_overlays(window, cx);
        true
    }

    pub(super) fn show_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_prompt.is_some() {
            return;
        }
        self.settings_open = false;
        self.command_palette.open = true;
        self.command_palette.manage_folders_open = false;
        self.command_palette.error = None;
        self.command_palette.selected = 0;
        self.command_palette.focus_pending = true;
        self.command_palette
            .input
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn show_folder_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_prompt.is_some() {
            return;
        }
        self.settings_open = false;
        self.command_palette.open = false;
        self.command_palette.manage_folders_open = true;
        self.command_palette.error = None;
        self.command_palette.focus_pending = true;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_command_overlays(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.command_palette.open = false;
        self.command_palette.manage_folders_open = false;
        self.command_palette.error = None;
        self.command_palette.selected = 0;
        self.command_palette.focus_pending = true;
        self.command_palette
            .input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn run_command(
        &mut self,
        action: CommandAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_command_overlays(window, cx);
        match action {
            CommandAction::AddFolder => self.add_folder(cx),
            CommandAction::ManageFolders => self.show_folder_manager(window, cx),
            CommandAction::NewVault => self.begin_new_vault(cx),
            CommandAction::OpenVault => self.open_vault_picker(cx),
            CommandAction::LockVaults => self.lock_all_vaults(window, cx),
            CommandAction::Fullscreen => window.toggle_fullscreen(),
        }
    }

    pub(super) fn run_selected_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.command_palette.input.read(cx).value();
        let commands = filtered_commands(&query);
        let Some(action) = commands.get(self.command_palette.selected).copied() else {
            return;
        };
        self.run_command(action, window, cx);
    }

    pub(super) fn move_command_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let query = self.command_palette.input.read(cx).value();
        let count = filtered_commands(&query).len();
        if count == 0 {
            self.command_palette.selected = 0;
            return;
        }
        self.command_palette.selected = (self.command_palette.selected + count)
            .wrapping_add_signed(delta)
            % count;
        cx.notify();
    }

    /// Add an existing directory to Sources and select it.
    pub(super) fn add_folder_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let index = match self.folders.iter().position(|folder| folder == &path) {
            Some(index) => index,
            None => {
                self.folders.push(path.clone());
                self.folders.len() - 1
            }
        };
        self.cancel_source_removal(&source_tree::folder_tree_id(index, &path));
        self.current_folder = Some(index);
        self.current_vault = None;
        self.source_filter = SourceFilter::All;
        self.source_selection = source_tree::folder_tree_id(index, &self.folders[index]);
        self.selected_vault_item = None;
        self.selected = None;
        self.meta_cache = None;
        self.meta_created = None;
        self.load_current_folder(cx);
        self.reveal_sources_for_opened_item(cx);
    }

    pub(super) fn add_folder(&mut self, cx: &mut Context<Self>) {
        if self.gallery_open() {
            self.close_viewer(cx);
        }
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add a folder to Sources".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update(cx, |app, cx| {
                    if let Some(path) = paths.into_iter().find(|path| path.is_dir()) {
                        app.add_folder_path(path, cx);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn open_vault_picker(&mut self, cx: &mut Context<Self>) {
        if self.gallery_open() {
            self.close_viewer(cx);
        }
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open a PrismVault .pvlib vault".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update(cx, |app, cx| {
                    if let Some(path) = paths.into_iter().next() {
                        if super::vault::is_vault_file(&path) {
                            app.open_vault(path, cx);
                        } else {
                            app.command_palette.open = true;
                            app.command_palette.manage_folders_open = false;
                            app.command_palette.error =
                                Some("Choose a PrismVault .pvlib vault.".into());
                            app.command_palette.focus_pending = true;
                        }
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn render_command_palette(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.command_palette.open {
            return None;
        }
        let input = self.command_palette.input.clone();
        let query = input.read(cx).value();
        let commands = filtered_commands(&query);
        let selected = self
            .command_palette
            .selected
            .min(commands.len().saturating_sub(1));
        let error = self.command_palette.error.clone();
        Some(
            div()
                .id("command-palette-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_start()
                .justify_center()
                .px_4()
                .pt(px(80.))
                .bg(gpui_kit::rgba(0x00000080))
                .on_click(cx.listener(|app, _, window, cx| {
                    app.close_command_overlays(window, cx)
                }))
                .child(
                    v_flex()
                        .id("command-palette")
                        .w_full()
                        .max_w(px(560.))
                        .max_h(px(620.))
                        .gap_2()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .p_4()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(Input::new(&input).w_full())
                        .children(error.map(|message| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(message)
                                .into_any_element()
                        }))
                        .child(
                            v_flex()
                                .id("command-options")
                                .w_full()
                                .gap_1()
                                .overflow_y_scroll()
                                .children(commands.iter().enumerate().map(|(index, action)| {
                                    let action = *action;
                                    Button::new(("command-option", index))
                                        .ghost()
                                        .w_full()
                                        .label(action.label())
                                        .bg(if index == selected {
                                            cx.theme().secondary
                                        } else {
                                            cx.theme().transparent
                                        })
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.run_command(action, window, cx)
                                        }))
                                }))
                                .children(commands.is_empty().then(|| {
                                    div()
                                        .w_full()
                                        .p_3()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("No matching commands")
                                        .into_any_element()
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("↑↓ navigate · Enter run · Esc close"),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_folder_manager(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.command_palette.manage_folders_open {
            return None;
        }
        let folders = self.folders.clone();
        Some(
            div()
                .id("folder-manager-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .bg(gpui_kit::rgba(0x00000080))
                .on_click(cx.listener(|app, _, window, cx| {
                    app.close_command_overlays(window, cx)
                }))
                .child(
                    v_flex()
                        .id("folder-manager")
                        .w_full()
                        .max_w(px(560.))
                        .max_h(px(620.))
                        .gap_3()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .p_4()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child("Manage folders"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Open a source or remove it from Sources. Files are not deleted."),
                        )
                        .child(
                            Button::new("manager-add-folder")
                                .outline()
                                .small()
                                .label("Add Folder…")
                                .on_click(cx.listener(|app, _, _, cx| app.add_folder(cx))),
                        )
                        .child(
                            v_flex()
                                .id("manager-folders")
                                .w_full()
                                .gap_2()
                                .overflow_y_scroll()
                                .children(folders.iter().enumerate().map(|(index, folder)| {
                                    h_flex()
                                        .id(("manager-folder", index))
                                        .w_full()
                                        .items_center()
                                        .gap_2()
                                        .p_2()
                                        .rounded(px(6.))
                                        .bg(cx.theme().secondary)
                                        .child(
                                            Label::new(folder.display().to_string())
                                                .flex_1()
                                                .min_w_0()
                                                .text_xs()
                                                .text_ellipsis(),
                                        )
                                        .child(
                                            Button::new(("manager-open", index))
                                                .outline()
                                                .xsmall()
                                                .label("Open")
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    app.select_folder(index, cx);
                                                    app.close_command_overlays(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new(("manager-remove", index))
                                                .ghost()
                                                .xsmall()
                                                .label("Remove")
                                                .on_click(cx.listener(move |app, _, _, cx| {
                                                    app.remove_folder(index, cx)
                                                })),
                                        )
                                        .into_any_element()
                                }))
                                .children(folders.is_empty().then(|| {
                                    div()
                                        .p_3()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("No folders in Sources.")
                                        .into_any_element()
                                })),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .justify_end()
                                .child(
                                    Button::new("manager-done")
                                        .primary()
                                        .small()
                                        .label("Done")
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.close_command_overlays(window, cx)
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(query: &str) -> Vec<&'static str> {
        filtered_commands(query)
            .into_iter()
            .map(CommandAction::label)
            .collect()
    }

    #[test]
    fn empty_query_preserves_menu_order() {
        assert_eq!(
            labels(""),
            ["Add Folder…", "Manage folders", "New Vault…", "Open Vault…", "Lock All Vaults", "Fullscreen"]
        );
    }

    #[test]
    fn filtering_is_live_case_insensitive_and_fuzzy() {
        assert_eq!(labels("VAULT"), ["New Vault…", "Open Vault…", "Lock All Vaults"]);
        assert_eq!(labels("lock"), ["Lock All Vaults", "Open Vault…"]);
        assert_eq!(labels("fold"), ["Add Folder…", "Manage folders"]);
        assert_eq!(labels("fscr"), ["Fullscreen"]);
        assert!(labels("no-such-command").is_empty());
    }

    #[test]
    fn substring_matches_rank_before_fuzzy_matches() {
        assert_eq!(labels("open"), ["Open Vault…", "Add Folder…", "Manage folders"]);
    }
}
