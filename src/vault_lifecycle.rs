//! Keep session teardown in one place. Locking keeps the vault in Sources;
//! closing also removes it from the list. Neither deletes the vault file.
use super::*;

fn after_removal(index: usize, removed: usize) -> Option<usize> {
    match index.cmp(&removed) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Less => Some(index),
        std::cmp::Ordering::Greater => Some(index - 1),
    }
}

impl PhotosApp {
    /// Drop the unlocked session and everything decrypted from it. Background
    /// work finds its session gone and discards its results.
    fn end_vault_session(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_date_scan();
        let Some(slot) = self.vaults.get(index) else {
            return;
        };
        // The aggregated figures may include this vault.
        self.insights = insights::State {
            generation: self.insights.generation.wrapping_add(1),
            ..Default::default()
        };
        let active = self.current_vault == Some(index);
        let loaded = self.people.loaded_vault.as_ref() == Some(&slot.path);
        self.property_face_generation = self.property_face_generation.wrapping_add(1);
        self.property_face_crops
            .retain(|key, _| !matches!(key, people::PropertyFaceKey::Vault(..)));
        if let Some(session) = &slot.session {
            if self.people.scan_owner == Some(session.search.entity_id()) {
                self.people.scan_generation = self.people.scan_generation.wrapping_add(1);
                self.people.scan_owner = None;
                self.people.scanning = false;
                self.people.scan_done = 0;
                self.people.scan_total = 0;
                self.people.scan_faces = 0;
                self.people.scan_notes = None;
                self.people.scan_error = None;
            }
            if self
                .people
                .vault_overlay_cache
                .as_ref()
                .is_some_and(|(id, _)| session.library.find(id).is_some())
            {
                self.people.vault_overlay_cache = None;
            }
        }
        if active || loaded {
            self.people.loaded_vault = None;
            self.people.summaries.clear();
            self.people.covers.clear();
            self.people.error = None;
            self.people.rename_target = None;
            self.people.inline_rename = None;
            self.people
                .rename_input
                .update(cx, |editor, cx| editor.set_value("", window, cx));
        }
        if active {
            self.clear_tags();
            self.people.filter = None;
            self.people.vault_overlay_cache = None;
            self.face_edit = None;
            self.close_viewer(cx);
            self.vault_focus_pending = true;
            self.selected_vault_item = None;
            self.hovered_name = None;
            self.hovered_pin = None;
            self.map_cache = None;
            self.meta_cache = None;
            self.meta_created = None;
            self.meta_dimensions = None;
            self.drop_hover = false;
            if self.image_text_edit.is_some() {
                self.close_image_text_editor(window, cx);
            }
        }
        self.vaults[index].session = None;
    }

    /// Lock one vault but keep it in Sources, ready for its password.
    pub(super) fn lock_vault(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .vaults
            .get(index)
            .is_none_or(|slot| slot.session.is_none())
        {
            return;
        }
        let insights_open = self.insights.open;
        self.end_vault_session(index, window, cx);
        if self.current_vault == Some(index) {
            self.source_filter = SourceFilter::All;
            self.source_selection = source_tree::vault_tree_id(index, &self.vaults[index].path);
        } else if insights_open {
            self.source_filter = SourceFilter::All;
            self.source_selection = source_tree::filter_tree_id(SourceFilter::All);
        }
        self.refresh_date_scan(cx);
        self.rebuild_source_tree(cx);
        cx.notify();
    }

    /// Lock every unlocked vault, and stop any unlock still in progress.
    pub(super) fn lock_all_vaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .vault_prompt
            .as_ref()
            .is_some_and(|p| p.request.is_some() && p.mode == VaultPromptMode::Unlock)
        {
            self.cancel_vault_prompt(window, cx);
        }
        for index in 0..self.vaults.len() {
            self.lock_vault(index, window, cx);
        }
    }

    pub(super) fn close_vault(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.vaults.len() {
            return;
        }
        self.end_vault_session(index, window, cx);
        self.current_vault = self.current_vault.and_then(|i| after_removal(i, index));
        self.vault_viewer = self
            .vault_viewer
            .and_then(|(i, item)| after_removal(i, index).map(|i| (i, item)));
        self.stage_vault_removal(index, cx);
        self.vaults.remove(index);
        save_vault_paths(&self.vaults);
        self.source_filter = SourceFilter::All;
        self.source_selection = source_tree::filter_tree_id(SourceFilter::All);
        self.refresh_date_scan(cx);
        self.rebuild_source_tree(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_a_slot_never_selects_its_replacement() {
        assert_eq!(after_removal(0, 0), None);
        assert_eq!(after_removal(1, 1), None);
        assert_eq!(after_removal(2, 1), Some(1));
        assert_eq!(after_removal(0, 1), Some(0));
    }
}
