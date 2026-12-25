//! Keep session teardown in one place. Closing is not deletion of the vault file.
use super::*;

fn after_removal(index: usize, removed: usize) -> Option<usize> {
    match index.cmp(&removed) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Less => Some(index),
        std::cmp::Ordering::Greater => Some(index - 1),
    }
}

impl PhotosApp {
    pub(super) fn close_vault(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_date_scan();
        let Some(slot) = self.vaults.get(index) else {
            return;
        };
        self.insights.open = false;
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
        }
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
