use crate::vault::format::{EntryRecord, HASH_LEN, ItemId, PersonDetails, REVISION_LEN};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) id: ItemId,
    pub(crate) blob_offset: u64,
    pub(crate) blob_len: u64,
    pub(crate) content_hash: [u8; HASH_LEN],
    pub(crate) added_at: u64,
    pub(crate) original_mtime: u64,
    pub(crate) name: String,
    pub(crate) starred: bool,
    pub(crate) thumb: Option<(u64, u64)>,
    pub(crate) embed: Option<Embedding>,
    pub(crate) concepts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Embedding {
    pub(crate) offset: u64,
    pub(crate) len: u64,
    pub(crate) model_id: u16,
    pub(crate) revision: [u8; REVISION_LEN],
    pub(crate) dim: u16,
    pub(crate) dtype: u8,
    pub(crate) schema: u8,
}

#[derive(Debug, Default)]
pub(crate) struct Catalogue {
    entries: Vec<Entry>,
    person_details: HashMap<u64, PersonDetails>,
}

impl Catalogue {
    pub(crate) fn insert(&mut self, record: EntryRecord) {
        let carried = self.find(&record.id).map(|existing| {
            (
                existing.starred,
                existing.thumb,
                existing.embed,
                existing.concepts.clone(),
            )
        });
        let (starred, thumb, embed, concepts) = carried.unwrap_or((false, None, None, Vec::new()));

        self.entries.retain(|entry| entry.id != record.id);
        self.entries.push(Entry {
            id: record.id,
            blob_offset: record.blob_offset,
            blob_len: record.blob_len,
            content_hash: record.content_hash,
            added_at: record.added_at,
            original_mtime: record.original_mtime,
            name: record.name,
            starred,
            thumb,
            embed,
            concepts,
        });
    }

    pub(crate) fn set_thumbnail(&mut self, id: &ItemId, offset: u64, len: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| &entry.id == id) {
            entry.thumb = Some((offset, len));
        }
    }

    /// Allow a grouped write to resolve all affected catalogue slots in one pass.
    pub(super) fn embedding_slots(
        &mut self,
    ) -> impl Iterator<Item = (ItemId, &mut Option<Embedding>)> {
        self.entries.iter_mut().map(|e| (e.id, &mut e.embed))
    }

    pub(crate) fn set_embedding(&mut self, id: &ItemId, embedding: Embedding) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| &entry.id == id) {
            entry.embed = Some(embedding);
        }
    }

    pub(crate) fn set_concept(&mut self, id: &ItemId, name: &str, member: bool) {
        let Some(entry) = self.entries.iter_mut().find(|entry| &entry.id == id) else {
            return;
        };

        entry.concepts.retain(|concept| concept != name);

        if member {
            entry.concepts.push(name.to_string());
            entry.concepts.sort();
        }
    }

    pub(crate) fn set_star(&mut self, id: &ItemId, starred: bool) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| &entry.id == id) {
            entry.starred = starred;
        }
    }

    pub(crate) fn remove(&mut self, id: &ItemId) {
        self.entries.retain(|entry| &entry.id != id);
    }

    pub(crate) fn replace_all(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn set_person_details(&mut self, person_id: u64, details: Option<PersonDetails>) {
        if let Some(details) = details {
            self.person_details.insert(person_id, details);
        } else {
            self.person_details.remove(&person_id);
        }
    }

    pub(crate) fn person_details(&self) -> &HashMap<u64, PersonDetails> {
        &self.person_details
    }

    pub(crate) fn find(&self, id: &ItemId) -> Option<&Entry> {
        self.entries.iter().find(|entry| &entry.id == id)
    }

    pub(crate) fn find_by_content(&self, hash: &[u8; HASH_LEN]) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| &entry.content_hash == hash)
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn starred_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.starred).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::format::ITEM_ID_LEN;

    fn record(id: u8, name: &str) -> EntryRecord {
        EntryRecord {
            id: [id; ITEM_ID_LEN],
            blob_offset: 256,
            blob_len: 10,
            content_hash: [id; HASH_LEN],
            added_at: 0,
            original_mtime: 0,
            name: String::from(name),
        }
    }

    #[test]
    fn a_thumbnail_location_is_remembered_against_its_entry() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));

        catalogue.set_thumbnail(&[1; ITEM_ID_LEN], 4096, 15_000);

        assert_eq!(
            catalogue.find(&[1; ITEM_ID_LEN]).unwrap().thumb,
            Some((4096, 15_000))
        );
    }

    #[test]
    fn a_thumbnail_for_an_item_that_is_gone_changes_nothing() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));

        catalogue.set_thumbnail(&[9; ITEM_ID_LEN], 4096, 15_000);

        assert!(catalogue.find(&[1; ITEM_ID_LEN]).unwrap().thumb.is_none());
    }

    #[test]
    fn re_adding_an_entry_keeps_the_thumbnail_it_had() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));
        catalogue.set_thumbnail(&[1; ITEM_ID_LEN], 4096, 15_000);

        catalogue.insert(record(1, "a-renamed.png"));

        assert_eq!(
            catalogue.find(&[1; ITEM_ID_LEN]).unwrap().thumb,
            Some((4096, 15_000))
        );
    }

    #[test]
    fn entries_keep_the_order_they_were_added_in() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));
        catalogue.insert(record(2, "b.png"));
        catalogue.insert(record(3, "c.png"));

        let names: Vec<&str> = catalogue
            .entries()
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();

        assert_eq!(names, ["a.png", "b.png", "c.png"]);
    }

    #[test]
    fn starring_twice_leaves_one_entry_starred() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));

        catalogue.set_star(&[1; ITEM_ID_LEN], true);
        catalogue.set_star(&[1; ITEM_ID_LEN], true);

        assert_eq!(catalogue.starred_count(), 1);
        assert_eq!(catalogue.len(), 1);
    }

    #[test]
    fn the_last_star_written_wins() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));

        catalogue.set_star(&[1; ITEM_ID_LEN], true);
        catalogue.set_star(&[1; ITEM_ID_LEN], false);

        assert_eq!(catalogue.starred_count(), 0);
    }

    #[test]
    fn starring_an_item_that_is_not_there_changes_nothing() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));

        catalogue.set_star(&[9; ITEM_ID_LEN], true);

        assert_eq!(catalogue.starred_count(), 0);
    }

    #[test]
    fn a_removed_entry_is_gone() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));
        catalogue.insert(record(2, "b.png"));

        catalogue.remove(&[1; ITEM_ID_LEN]);

        assert_eq!(catalogue.len(), 1);
        assert!(catalogue.find(&[1; ITEM_ID_LEN]).is_none());
    }

    #[test]
    fn re_adding_an_entry_keeps_the_star_it_had() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));
        catalogue.set_star(&[1; ITEM_ID_LEN], true);

        catalogue.insert(record(1, "a-renamed.png"));

        assert_eq!(catalogue.len(), 1);
        assert!(catalogue.find(&[1; ITEM_ID_LEN]).unwrap().starred);
    }

    #[test]
    fn an_entry_can_be_found_by_its_content_hash() {
        let mut catalogue = Catalogue::default();
        catalogue.insert(record(1, "a.png"));

        assert!(catalogue.find_by_content(&[1; HASH_LEN]).is_some());
        assert!(catalogue.find_by_content(&[8; HASH_LEN]).is_none());
    }
}
