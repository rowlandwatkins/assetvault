//! Manual edits can span many photos. Keep the live index unchanged until
//! the vault publishes one commit for every affected encrypted bundle.
use super::*;

pub(super) fn bundle(id: ItemId, records: &[VaultFaceRecord]) -> Result<EmbeddingWrite, String> {
    Ok(EmbeddingWrite {
        id,
        model_id: VAULT_FACE_MODEL_ID,
        revision: VAULT_FACE_REVISION,
        dim: sface::EMBEDDING_DIM as u16,
        dtype: VAULT_FACE_DTYPE,
        schema: VAULT_FACE_SCHEMA,
        vector: encode_bundle(records)?,
    })
}

pub(super) fn persist(
    library: &mut Library,
    reader: &LibraryReader,
    writes: Vec<EmbeddingWrite>,
) -> Result<(), String> {
    let stored = library
        .set_embeddings(writes)
        .map_err(|e| format!("Could not save encrypted face data: {e}"))?;
    reader.remember_embeddings(&stored);
    Ok(())
}

impl VaultFaceIndex {
    pub(crate) fn commit_edit(
        &mut self,
        library: &mut Library,
        reader: &LibraryReader,
        edit: impl FnOnce(&mut Self) -> Result<Vec<ItemId>, String>,
    ) -> Result<(), String> {
        // Share the large per-photo vectors until a record actually changes.
        // Manual edits never change scan eligibility, even on last-face removal.
        let mut draft = Self {
            faces: self.faces.clone(),
            people: self.people.clone(),
            scanned: HashSet::new(),
            details: self.details.clone(),
        };
        let affected = edit(&mut draft)?;
        if affected.is_empty() {
            return Ok(());
        }
        let writes = affected
            .into_iter()
            .map(|id| bundle(id, draft.records_for_item(&id)))
            .collect::<Result<Vec<_>, _>>()?;
        persist(library, reader, writes)?;
        self.faces = draft.faces;
        self.people = draft.people;
        self.details = draft.details;
        Ok(())
    }
}
