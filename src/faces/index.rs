//! Local SQLite index for faces and people (plaintext folders).
//!
//! Vault face records will use the encrypted `.pvlib` container instead; this
//! index stores only folder paths, boxes, 128-d embeddings and user labels.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params, params_from_iter};

use super::{Face, FaceAssignment};
use crate::vault::format::PersonDetails;
use super::sface::{EMBEDDING_DIM, cosine, l2_normalize};

/// Cosine similarity needed to attach a new face to an existing cluster.
/// SFace's verification threshold is 0.363; clustering is slightly stricter to
/// keep different people apart (false splits can be merged by hand, while
/// false merges are harder to notice).
pub const CLUSTER_COSINE_THRESHOLD: f32 = 0.42;

/// Model revision recorded with each scanned image; bump when the model or
/// preprocessing changes so old scans are refreshed.
pub const FACE_MODEL_REVISION: &str = "yunet-2026may+sface-int8-2021dec";

#[derive(Debug, Clone)]
pub struct PersonSummary {
    pub id: i64,
    pub name: Option<String>,
    pub details: PersonDetails,
    /// Faces of this person in the queried folder.
    pub face_count: usize,
    /// Distinct photos containing this person in the queried folder.
    pub photo_count: usize,
    /// A representative face crop `(path, [x, y, w, h])`.
    pub cover: Option<(PathBuf, [f32; 4])>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceInsight {
    /// The recorded model and file signature still match the current photo.
    pub current: bool,
    pub faces: usize,
}

#[derive(Debug, Clone)]
pub struct StoredFace {
    pub id: i64,
    pub path: PathBuf,
    pub bbox: [f32; 4],
    pub score: f32,
    pub person_id: Option<i64>,
    pub embedding: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct NamedFace {
    /// SQLite row id (folder index only; vault records use `index`).
    pub id: Option<i64>,
    /// Position in the face list for the image.
    pub index: usize,
    /// Cluster/person id (folder SQLite id or vault random u64).
    pub person_id: Option<u64>,
    pub bbox: [f32; 4],
    pub score: f32,
    pub name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StoredPerson {
    pub id: i64,
    pub name: Option<String>,
    pub centroid: Vec<f32>,
    pub face_count: usize,
}

pub struct FaceIndex {
    conn: Connection,
}

pub fn default_index_path() -> PathBuf {
    dirs::data_local_dir()
        .or_else(dirs::cache_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("assetvault")
        .join("faces.sqlite")
}

/// Collision-free canonical string key for a photo path. Valid UTF-8 paths
/// retain their historical keys; other paths use reversible OS-level bytes.
pub fn path_key(path: &Path) -> String {
    crate::fsutil::path_key(path)
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn embedding_to_bytes(embedding: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(embedding.len() * 4);
    for value in embedding {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn embedding_from_bytes(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

fn ensure_person_details_columns(conn: &Connection) -> Result<(), String> {
    // UI and scan workers can open an older index together. Serialize the
    // column check and ALTERs so one opener cannot duplicate another's work.
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(map_err("begin person details migration"))?;
    let result = (|| {
        let columns: HashSet<String> = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(people)")
                .map_err(map_err("inspect people columns"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(map_err("read people columns"))?;
            rows.filter_map(Result::ok).collect()
        };
        for (name, kind) in [
            ("birth_date", "TEXT"),
            ("death_date", "TEXT"),
            ("profile_image", "BLOB"),
        ] {
            if !columns.contains(name) {
                conn.execute(
                    &format!("ALTER TABLE people ADD COLUMN {name} {kind}"),
                    [],
                )
                .map_err(map_err("add person details column"))?;
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(error);
    }
    conn.execute_batch("COMMIT")
        .map_err(map_err("commit person details migration"))
}

fn read_person_details(conn: &Connection, person_id: i64) -> Result<PersonDetails, String> {
    let details = conn
        .query_row(
            "SELECT birth_date, death_date, profile_image FROM people WHERE id = ?1",
            params![person_id],
            |row| {
                Ok(PersonDetails {
                    birth_date: row.get(0)?,
                    death_date: row.get(1)?,
                    profile_image: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(map_err("read person details"))?;
    Ok(details.unwrap_or_default())
}

fn write_person_details(
    conn: &Connection,
    person_id: i64,
    details: &PersonDetails,
) -> Result<usize, String> {
    details.validate().map_err(|error| error.to_string())?;
    conn.execute(
        "UPDATE people SET birth_date = ?1, death_date = ?2, profile_image = ?3 WHERE id = ?4",
        params![
            details.birth_date.as_deref(),
            details.death_date.as_deref(),
            details.profile_image.as_deref(),
            person_id
        ],
    )
    .map_err(map_err("write person details"))
}

fn map_err(context: &str) -> impl FnOnce(rusqlite::Error) -> String + '_ {
    move |e| format!("{context}: {e}")
}

impl FaceIndex {
    pub fn open_default() -> Result<Self, String> {
        Self::open(&default_index_path())
    }

    /// Open an existing index without creating a database or writing WAL files.
    pub fn open_default_read_only() -> Result<Option<Self>, String> {
        let path = default_index_path();
        if !path.is_file() {
            return Ok(None);
        }
        Self::open_read_only(&path).map(Some)
    }

    pub fn open_read_only(path: &Path) -> Result<Self, String> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(map_err("open face index read-only"))?;
        Ok(Self { conn })
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create face index dir: {e}"))?;
        }
        let conn = Connection::open(path).map_err(map_err("open face index"))?;
        conn.busy_timeout(Duration::from_secs(10))
            .map_err(map_err("set face index busy timeout"))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS face_images (
                 path TEXT PRIMARY KEY,
                 mtime INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 model TEXT NOT NULL,
                 scanned_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS people (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT,
                 centroid BLOB NOT NULL,
                 face_count INTEGER NOT NULL DEFAULT 0,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS faces (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path TEXT NOT NULL,
                 face_index INTEGER NOT NULL,
                 x REAL NOT NULL,
                 y REAL NOT NULL,
                 w REAL NOT NULL,
                 h REAL NOT NULL,
                 score REAL NOT NULL,
                 embedding BLOB NOT NULL,
                 person_id INTEGER,
                 UNIQUE(path, face_index)
             );
             CREATE INDEX IF NOT EXISTS idx_faces_path ON faces(path);
             CREATE INDEX IF NOT EXISTS idx_faces_person ON faces(person_id);",
        )
        .map_err(map_err("initialise face index"))?;
        ensure_person_details_columns(&conn)?;
        Ok(Self { conn })
    }

    /// Returns true when `path` is already scanned with this model and the
    /// recorded mtime/size still match.
    pub fn is_file_current(&self, path_key: &str, mtime: i64, size: i64) -> Result<bool, String> {
        let row: Option<(i64, i64, String)> = self
            .conn
            .query_row(
                "SELECT mtime, size, model FROM face_images WHERE path = ?1",
                params![path_key],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(map_err("read face image entry"))?;
        Ok(
            matches!(row, Some((m, s, model)) if m == mtime && s == size && model == FACE_MODEL_REVISION),
        )
    }

    /// Lightweight face counts and scan freshness for library Insights.
    /// Paths absent from the result have never been scanned. No embeddings,
    /// cover crops, or person names are loaded.
    pub fn insights_for_paths(
        &self,
        signatures: &HashMap<String, (i64, i64)>,
    ) -> Result<HashMap<String, FaceInsight>, String> {
        let keys: Vec<&String> = signatures.keys().collect();
        let mut out = HashMap::new();
        for chunk in keys.chunks(400) {
            let placeholders = std::iter::repeat_n("?", chunk.len())
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "SELECT face_images.path, face_images.mtime, face_images.size, \
                 face_images.model, COUNT(faces.id) \
                 FROM face_images LEFT JOIN faces ON faces.path = face_images.path \
                 WHERE face_images.path IN ({placeholders}) \
                 GROUP BY face_images.path, face_images.mtime, face_images.size, face_images.model"
            );
            let mut stmt = self
                .conn
                .prepare(&sql)
                .map_err(map_err("prepare Insights face counts"))?;
            let rows = stmt
                .query_map(params_from_iter(chunk.iter().map(|key| key.as_str())), |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })
                .map_err(map_err("query Insights face counts"))?;
            for row in rows {
                let (path, mtime, size, model, faces) =
                    row.map_err(map_err("read Insights face count"))?;
                let current = model == FACE_MODEL_REVISION
                    && signatures.get(&path) == Some(&(mtime, size));
                out.insert(
                    path,
                    FaceInsight {
                        current,
                        faces: faces.max(0) as usize,
                    },
                );
            }
        }
        Ok(out)
    }

    /// Stores (or replaces) the faces of one image and updates clusters.
    /// Returns the number of faces stored.
    pub fn store_file_faces(
        &mut self,
        path_key: &str,
        mtime: i64,
        size: i64,
        faces: &[Face],
    ) -> Result<usize, String> {
        Ok(self.store_file_faces_report(path_key, mtime, size, faces)?.faces)
    }

    /// Stores faces and reports which joined identities that already existed.
    pub fn store_file_faces_report(
        &mut self,
        path_key: &str,
        mtime: i64,
        size: i64,
        faces: &[Face],
    ) -> Result<FaceAssignment, String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin face index transaction"))?;

        // Remove previous faces for this image and refresh any affected people.
        let old_people: Vec<i64> = {
            let mut stmt = tx
                .prepare("SELECT DISTINCT person_id FROM faces WHERE path = ?1 AND person_id IS NOT NULL")
                .map_err(map_err("prepare old face query"))?;
            let rows = stmt
                .query_map(params![path_key], |row| row.get::<_, i64>(0))
                .map_err(map_err("query old face people"))?;
            rows.filter_map(Result::ok).collect()
        };
        tx.execute("DELETE FROM faces WHERE path = ?1", params![path_key])
            .map_err(map_err("delete old faces"))?;
        for person_id in old_people {
            recompute_person(&tx, person_id)?;
        }

        let mut people: Vec<(i64, Vec<f32>, i64)> = {
            let mut stmt = tx
                .prepare("SELECT id, centroid, face_count FROM people")
                .map_err(map_err("prepare people query"))?;
            let rows = stmt
                .query_map([], |row| {
                    let id: i64 = row.get(0)?;
                    let centroid: Vec<u8> = row.get(1)?;
                    let count: i64 = row.get(2)?;
                    Ok((id, embedding_from_bytes(&centroid), count))
                })
                .map_err(map_err("query people"))?;
            rows.filter_map(Result::ok).collect()
        };

        let existing_people: HashSet<i64> = people.iter().map(|(id, _, _)| *id).collect();
        let mut assignment = FaceAssignment {
            faces: faces.len(),
            ..FaceAssignment::default()
        };

        for (face_index, face) in faces.iter().enumerate() {
            let mut embedding = face.embedding.clone();
            if embedding.len() != EMBEDDING_DIM {
                return Err(format!(
                    "face embedding has {} values, expected {EMBEDDING_DIM}",
                    embedding.len()
                ));
            }
            l2_normalize(&mut embedding);

            let mut best: Option<(usize, f32)> = None;
            for (idx, (_, centroid, _)) in people.iter().enumerate() {
                if centroid.len() != embedding.len() {
                    continue;
                }
                let score = cosine(centroid, &embedding);
                if score >= CLUSTER_COSINE_THRESHOLD
                    && best.is_none_or(|(_, best_score)| score > best_score)
                {
                    best = Some((idx, score));
                }
            }

            let person_id = match best {
                Some((idx, _)) => {
                    let (id, old_centroid, old_count) = &mut people[idx];
                    let count = (*old_count).max(0) as f32;
                    let mut sum = vec![0.0f32; embedding.len()];
                    for (s, (c, e)) in sum.iter_mut().zip(old_centroid.iter().zip(&embedding)) {
                        *s = c * count + e;
                    }
                    l2_normalize(&mut sum);
                    *old_centroid = sum;
                    *old_count += 1;
                    tx.execute(
                        "UPDATE people SET centroid = ?1, face_count = ?2 WHERE id = ?3",
                        params![embedding_to_bytes(old_centroid), *old_count, *id],
                    )
                    .map_err(map_err("update person centroid"))?;
                    *id
                }
                None => {
                    tx.execute(
                        "INSERT INTO people (name, centroid, face_count, created_at) VALUES (NULL, ?1, 1, ?2)",
                        params![embedding_to_bytes(&embedding), unix_now()],
                    )
                    .map_err(map_err("insert person"))?;
                    let id = tx.last_insert_rowid();
                    people.push((id, embedding.clone(), 1));
                    id
                }
            };

            if existing_people.contains(&person_id) {
                assignment.known_faces += 1;
            } else {
                assignment.new_faces += 1;
            }

            let bbox = face.bbox;
            tx.execute(
                "INSERT INTO faces (path, face_index, x, y, w, h, score, embedding, person_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    path_key,
                    face_index as i64,
                    bbox[0],
                    bbox[1],
                    bbox[2],
                    bbox[3],
                    face.score,
                    embedding_to_bytes(&embedding),
                    person_id
                ],
            )
            .map_err(map_err("insert face"))?;
        }

        tx.execute(
            "INSERT INTO face_images (path, mtime, size, model, scanned_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path) DO UPDATE SET
                 mtime = excluded.mtime,
                 size = excluded.size,
                 model = excluded.model,
                 scanned_at = excluded.scanned_at",
            params![path_key, mtime, size, FACE_MODEL_REVISION, unix_now()],
        )
        .map_err(map_err("record scanned image"))?;
        tx.commit().map_err(map_err("commit face index"))?;
        Ok(assignment)
    }

    pub fn rename_person(&self, id: i64, name: Option<&str>) -> Result<(), String> {
        let name = name.map(|n| n.trim()).filter(|n| !n.is_empty());
        self.conn
            .execute(
                "UPDATE people SET name = ?1 WHERE id = ?2",
                params![name, id],
            )
            .map_err(map_err("rename person"))?;
        Ok(())
    }

    pub fn person_details(&self, person_id: i64) -> Result<PersonDetails, String> {
        read_person_details(&self.conn, person_id)
    }

    pub fn set_person_details(
        &mut self,
        person_id: i64,
        details: PersonDetails,
    ) -> Result<(), String> {
        if write_person_details(&self.conn, person_id, &details)? == 0 {
            return Err("That person is no longer in the index.".into());
        }
        Ok(())
    }

    pub fn remove_person_details(&mut self, person_id: i64) -> Result<(), String> {
        if write_person_details(&self.conn, person_id, &PersonDetails::default())? == 0 {
            return Err("That person is no longer in the index.".into());
        }
        Ok(())
    }

    pub fn face_person(&self, face_id: i64) -> Result<Option<i64>, String> {
        self.conn
            .query_row(
                "SELECT person_id FROM faces WHERE id = ?1",
                params![face_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err("read face person"))?
            .ok_or_else(|| "That face is no longer in the index.".to_string())
    }

    /// Merge `from` into `to`, moving all faces and removing `from`.
    pub fn merge_people(&mut self, from: i64, to: i64) -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin merge transaction"))?;
        let merged_details = read_person_details(&tx, to)?.merged(&read_person_details(&tx, from)?);
        tx.execute(
            "UPDATE faces SET person_id = ?1 WHERE person_id = ?2",
            params![to, from],
        )
        .map_err(map_err("move merged faces"))?;
        tx.execute("DELETE FROM people WHERE id = ?1", params![from])
            .map_err(map_err("delete merged person"))?;
        recompute_person(&tx, to)?;
        write_person_details(&tx, to, &merged_details)?;
        tx.commit().map_err(map_err("commit merge"))?;
        Ok(())
    }

    pub fn people(&self) -> Result<Vec<StoredPerson>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, centroid, face_count FROM people ORDER BY id")
            .map_err(map_err("prepare people list"))?;
        let rows = stmt
            .query_map([], |row| {
                let centroid: Vec<u8> = row.get(2)?;
                Ok(StoredPerson {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    centroid: embedding_from_bytes(&centroid),
                    face_count: row.get::<_, i64>(3)?.max(0) as usize,
                })
            })
            .map_err(map_err("list people"))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Summaries of people present in the supplied folder paths (pass `None`
    /// for all indexed faces).
    pub fn summaries(
        &self,
        folder_paths: Option<&HashSet<String>>,
    ) -> Result<Vec<PersonSummary>, String> {
        let mut names: HashMap<i64, (Option<String>, PersonDetails)> = HashMap::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT id, name, birth_date, death_date, profile_image FROM people")
                .map_err(map_err("prepare person names"))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<Vec<u8>>>(4)?,
                    ))
                })
                .map_err(map_err("query person names"))?;
            for (id, name, birth_date, death_date, profile_image) in rows.filter_map(Result::ok) {
                names.insert(
                    id,
                    (
                        name,
                        PersonDetails {
                            birth_date,
                            death_date,
                            profile_image,
                        },
                    ),
                );
            }
        }

        let mut stmt = self
            .conn
            .prepare(
                "SELECT person_id, path, x, y, w, h, score, embedding
                 FROM faces
                 WHERE person_id IS NOT NULL
                 ORDER BY score DESC",
            )
            .map_err(map_err("prepare face summaries"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    [
                        row.get::<_, f32>(2)?,
                        row.get::<_, f32>(3)?,
                        row.get::<_, f32>(4)?,
                        row.get::<_, f32>(5)?,
                    ],
                    row.get::<_, f32>(6)?,
                    row.get::<_, Vec<u8>>(7)?,
                ))
            })
            .map_err(map_err("query face summaries"))?;

        struct Acc {
            face_count: usize,
            photos: HashSet<String>,
            cover: Option<(PathBuf, [f32; 4])>,
        }
        let mut acc: HashMap<i64, Acc> = HashMap::new();
        for row in rows.filter_map(Result::ok) {
            let (person_id, path, bbox, _score, _embedding) = row;
            if let Some(folder) = folder_paths
                && !folder.contains(&path)
            {
                continue;
            }
            let entry = acc.entry(person_id).or_insert_with(|| Acc {
                face_count: 0,
                photos: HashSet::new(),
                cover: None,
            });
            entry.face_count += 1;
            entry.photos.insert(path.clone());
            if entry.cover.is_none() {
                entry.cover = Some((PathBuf::from(&path), bbox));
            }
        }

        let mut out: Vec<PersonSummary> = acc
            .into_iter()
            .filter_map(|(id, acc)| {
                names.get(&id).map(|(name, details)| PersonSummary {
                    id,
                    name: name.clone(),
                    details: details.clone(),
                    face_count: acc.face_count,
                    photo_count: acc.photos.len(),
                    cover: acc.cover,
                })
            })
            .collect();
        out.sort_by(|a, b| {
            let an = a.name.as_deref().unwrap_or("");
            let bn = b.name.as_deref().unwrap_or("");
            let empty_a = an.is_empty();
            let empty_b = bn.is_empty();
            empty_a
                .cmp(&empty_b)
                .then_with(|| {
                    if empty_a {
                        b.photo_count.cmp(&a.photo_count)
                    } else {
                        an.to_lowercase().cmp(&bn.to_lowercase())
                    }
                })
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    pub fn photo_paths_for_person(&self, person_id: i64) -> Result<HashSet<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT path FROM faces WHERE person_id = ?1")
            .map_err(map_err("prepare person photos"))?;
        let rows = stmt
            .query_map(params![person_id], |row| row.get::<_, String>(0))
            .map_err(map_err("query person photos"))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Whether either face table contains records for this exact path key.
    /// Used to detect ambiguous legacy keys without modifying a read-only index.
    pub fn has_path(&self, path_key: &str) -> Result<bool, String> {
        let faces = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM faces WHERE path = ?1)",
                params![path_key],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| error.to_string())?;
        let images = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM face_images WHERE path = ?1)",
                params![path_key],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| error.to_string())?;
        Ok(faces || images)
    }

    pub fn faces_for_path(&self, path_key: &str) -> Result<Vec<StoredFace>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, path, x, y, w, h, score, person_id, embedding
                 FROM faces WHERE path = ?1 ORDER BY face_index",
            )
            .map_err(map_err("prepare faces for path"))?;
        let rows = stmt
            .query_map(params![path_key], |row| {
                let embedding: Vec<u8> = row.get(8)?;
                Ok(StoredFace {
                    id: row.get(0)?,
                    path: PathBuf::from(row.get::<_, String>(1)?),
                    bbox: [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
                    score: row.get(6)?,
                    person_id: row.get(7)?,
                    embedding: embedding_from_bytes(&embedding),
                })
            })
            .map_err(map_err("query faces for path"))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Faces for a photo with their current person names (for viewer boxes).
    pub fn named_faces_for_path(&self, path_key: &str) -> Result<Vec<NamedFace>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT f.id, f.person_id, f.x, f.y, f.w, f.h, f.score, p.name
                 FROM faces f
                 LEFT JOIN people p ON p.id = f.person_id
                 WHERE f.path = ?1
                 ORDER BY f.face_index",
            )
            .map_err(map_err("prepare named faces"))?;
        let rows = stmt
            .query_map(params![path_key], |row| {
                Ok(NamedFace {
                    id: Some(row.get(0)?),
                    index: 0,
                    person_id: row
                        .get::<_, Option<i64>>(1)?
                        .map(|value| value.max(0) as u64),
                    bbox: [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
                    score: row.get(6)?,
                    name: row.get(7)?,
                })
            })
            .map_err(map_err("query named faces"))?;
        Ok(rows
            .filter_map(Result::ok)
            .enumerate()
            .map(|(index, mut face)| {
                face.index = index;
                face
            })
            .collect())
    }

    /// Moves one face to an existing person, or creates a new unnamed person
    /// when `target_person` is None. Recomputes both clusters.
    pub fn move_face_to_person(
        &mut self,
        path_key: &str,
        face_id: i64,
        target_person: Option<i64>,
    ) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin move face transaction"))?;
        let old: Option<(Option<i64>, Vec<u8>)> = tx
            .query_row(
                "SELECT person_id, embedding FROM faces WHERE id = ?1 AND path = ?2",
                params![face_id, path_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(map_err("read moved face"))?;
        let Some((old_person, embedding_bytes)) = old else {
            return Err("That face is no longer in the index.".into());
        };
        let target_id = match target_person {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO people (name, centroid, face_count, created_at) VALUES (NULL, ?1, 0, ?2)",
                    params![embedding_bytes, unix_now()],
                )
                .map_err(map_err("insert new reassigned person"))?;
                tx.last_insert_rowid()
            }
        };
        if old_person == Some(target_id) {
            tx.commit().map_err(map_err("commit no-op move"))?;
            return Ok(());
        }
        tx.execute(
            "UPDATE faces SET person_id = ?1 WHERE id = ?2",
            params![target_id, face_id],
        )
        .map_err(map_err("move face to person"))?;
        if let Some(old_id) = old_person {
            recompute_person(&tx, old_id)?;
        }
        recompute_person(&tx, target_id)?;
        tx.commit().map_err(map_err("commit move face"))?;
        Ok(())
    }

    /// Replaces one existing face record (by SQLite row id) with a corrected
    /// detection, re-clustering it while carrying over the old name if the old
    /// person had only this face.
    pub fn replace_face(
        &mut self,
        path_key: &str,
        face_id: i64,
        face: &Face,
    ) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin replace face transaction"))?;
        let old: Option<(Option<i64>, i64)> = tx
            .query_row(
                "SELECT person_id, face_index FROM faces WHERE id = ?1 AND path = ?2",
                params![face_id, path_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(map_err("read old face"))?;
        let Some((old_person, face_index)) = old else {
            return Err("That face is no longer in the index.".into());
        };
        let old_name: Option<String> = match old_person {
            Some(id) => tx
                .query_row(
                    "SELECT name FROM people WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_err("read old face person name"))?
                .flatten(),
            None => None,
        };
        tx.execute("DELETE FROM faces WHERE id = ?1", params![face_id])
            .map_err(map_err("delete old face"))?;
        if let Some(id) = old_person {
            recompute_person(&tx, id)?;
        }
        Self::insert_clustered_face(&tx, path_key, face_index, face, old_name)?;
        tx.commit().map_err(map_err("commit corrected face"))?;
        Ok(())
    }

    /// Adds a manually corrected face without replacing any existing capture.
    pub fn add_face(&mut self, path_key: &str, face: &Face) -> Result<i64, String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin add face transaction"))?;
        let face_index = tx
            .query_row(
                "SELECT COALESCE(MAX(face_index) + 1, 0) FROM faces WHERE path = ?1",
                params![path_key],
                |row| row.get::<_, i64>(0),
            )
            .map_err(map_err("allocate face index"))?;
        let id = Self::insert_clustered_face(&tx, path_key, face_index, face, None)?;
        tx.commit().map_err(map_err("commit added face"))?;
        Ok(id)
    }

    fn insert_clustered_face(
    tx: &Transaction,
    path_key: &str,
    face_index: i64,
    face: &Face,
    old_name: Option<String>,
) -> Result<i64, String> {
    let mut embedding = face.embedding.clone();
    if embedding.len() != EMBEDDING_DIM {
        return Err(format!(
            "face embedding has {} values, expected {EMBEDDING_DIM}",
            embedding.len()
        ));
    }
    l2_normalize(&mut embedding);
    let mut people: Vec<(i64, Vec<f32>, i64)> = {
        let mut stmt = tx
            .prepare("SELECT id, centroid, face_count FROM people")
            .map_err(map_err("prepare replace people"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    embedding_from_bytes(&row.get::<_, Vec<u8>>(1)?),
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(map_err("query replace people"))?;
        rows.filter_map(Result::ok).collect()
    };
    let mut best: Option<(usize, f32)> = None;
    for (idx, (_, centroid, _)) in people.iter().enumerate() {
        if centroid.len() != embedding.len() {
            continue;
        }
        let score = cosine(centroid, &embedding);
        if score >= CLUSTER_COSINE_THRESHOLD
            && best.is_none_or(|(_, best_score)| score > best_score)
        {
            best = Some((idx, score));
        }
    }
    let person_id = match best {
        Some((idx, _)) => {
            let (id, old_centroid, old_count) = &mut people[idx];
            let count = (*old_count).max(0) as f32;
            let mut sum = vec![0.0f32; embedding.len()];
            for (s, (c, e)) in sum.iter_mut().zip(old_centroid.iter().zip(&embedding)) {
                *s = c * count + e;
            }
            l2_normalize(&mut sum);
            *old_centroid = sum;
            *old_count += 1;
            tx.execute(
                "UPDATE people SET centroid = ?1, face_count = ?2 WHERE id = ?3",
                params![embedding_to_bytes(old_centroid), *old_count, *id],
            )
            .map_err(map_err("update corrected person centroid"))?;
            *id
        }
        None => {
            tx.execute(
                "INSERT INTO people (name, centroid, face_count, created_at) VALUES (?1, ?2, 1, ?3)",
                params![old_name, embedding_to_bytes(&embedding), unix_now()],
            )
            .map_err(map_err("insert corrected person"))?;
            tx.last_insert_rowid()
        }
    };
    let bbox = face.bbox;
    tx.execute(
        "INSERT INTO faces (path, face_index, x, y, w, h, score, embedding, person_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            path_key,
            face_index,
            bbox[0],
            bbox[1],
            bbox[2],
            bbox[3],
            face.score,
            embedding_to_bytes(&embedding),
            person_id
        ],
    )
    .map_err(map_err("insert corrected face"))?;
    Ok(tx.last_insert_rowid())
}

    pub fn remove_path(&mut self, path_key: &str) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin remove path"))?;
        let old_people: Vec<i64> = {
            let mut stmt = tx
                .prepare("SELECT DISTINCT person_id FROM faces WHERE path = ?1 AND person_id IS NOT NULL")
                .map_err(map_err("prepare old people"))?;
            let rows = stmt
                .query_map(params![path_key], |row| row.get::<_, i64>(0))
                .map_err(map_err("query old people"))?;
            rows.filter_map(Result::ok).collect()
        };
        tx.execute("DELETE FROM faces WHERE path = ?1", params![path_key])
            .map_err(map_err("delete faces"))?;
        tx.execute("DELETE FROM face_images WHERE path = ?1", params![path_key])
            .map_err(map_err("delete face image"))?;
        for id in old_people {
            recompute_person(&tx, id)?;
        }
        tx.commit().map_err(map_err("commit remove path"))?;
        Ok(())
    }

    /// Removes one selected face capture from one image. The scan marker is
    /// retained so an unchanged false positive is not immediately recreated.
    /// Returns the person's remaining face count, or zero for an unassigned face.
    pub fn remove_face(&mut self, path_key: &str, face_id: i64) -> Result<usize, String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin remove selected face"))?;
        let old_person: Option<i64> = tx
            .query_row(
                "SELECT person_id FROM faces WHERE id = ?1 AND path = ?2",
                params![face_id, path_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err("read selected face"))?
            .ok_or_else(|| "That face is no longer in the index.".to_string())?;
        tx.execute("DELETE FROM faces WHERE id = ?1", params![face_id])
            .map_err(map_err("delete selected face"))?;
        if let Some(person_id) = old_person {
            recompute_person(&tx, person_id)?;
            let remaining = tx
                .query_row(
                    "SELECT face_count FROM people WHERE id = ?1",
                    params![person_id],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
                .map_err(map_err("read remaining selected-face count"))?
                .unwrap_or(0);
            tx.commit().map_err(map_err("commit remove selected face"))?;
            Ok(remaining.max(0) as usize)
        } else {
            tx.commit().map_err(map_err("commit remove selected face"))?;
            Ok(0)
        }
    }

    /// Removes the representative/cover face shown for a person (highest
    /// scoring face, matching the summary cover query). The person is deleted
    /// if no faces remain. Returns the person's remaining face count.
    pub fn remove_cover_face(&mut self, person_id: i64) -> Result<usize, String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin remove face transaction"))?;
        let face_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM faces WHERE person_id = ?1 ORDER BY score DESC, id ASC LIMIT 1",
                params![person_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err("read cover face"))?;
        if let Some(face_id) = face_id {
            tx.execute("DELETE FROM faces WHERE id = ?1", params![face_id])
                .map_err(map_err("delete face capture"))?;
            recompute_person(&tx, person_id)?;
        }
        let remaining: i64 = tx
            .query_row(
                "SELECT face_count FROM people WHERE id = ?1",
                params![person_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err("read remaining people count"))?
            .unwrap_or(0);
        tx.commit().map_err(map_err("commit remove face"))?;
        Ok(remaining.max(0) as usize)
    }

    /// Removes every face belonging to a person and deletes the person.
    /// Returns the number of face captures removed.
    pub fn remove_person(&mut self, person_id: i64) -> Result<usize, String> {
        let tx = self
            .conn
            .transaction()
            .map_err(map_err("begin remove person transaction"))?;
        let count = tx
            .execute("DELETE FROM faces WHERE person_id = ?1", params![person_id])
            .map_err(map_err("delete person faces"))?;
        tx.execute("DELETE FROM people WHERE id = ?1", params![person_id])
            .map_err(map_err("delete person"))?;
        tx.commit().map_err(map_err("commit remove person"))?;
        Ok(count)
    }

    /// Removes every face/person record, keeping the tables.
    pub fn clear(&mut self) -> Result<(), String> {
        self.conn
            .execute_batch("DELETE FROM faces; DELETE FROM people; DELETE FROM face_images;")
            .map_err(map_err("clear face index"))?;
        Ok(())
    }
}

fn recompute_person(conn: &Connection, person_id: i64) -> Result<(), String> {
    let mut stmt = conn
        .prepare("SELECT embedding FROM faces WHERE person_id = ?1")
        .map_err(map_err("prepare recompute person"))?;
    let rows = stmt
        .query_map(params![person_id], |row| row.get::<_, Vec<u8>>(0))
        .map_err(map_err("query person embeddings"))?;
    let mut sum: Option<Vec<f32>> = None;
    let mut count = 0usize;
    for bytes in rows.filter_map(Result::ok) {
        let embedding = embedding_from_bytes(&bytes);
        if embedding.is_empty() {
            continue;
        }
        match &mut sum {
            Some(acc) => {
                if acc.len() != embedding.len() {
                    continue;
                }
                for (a, b) in acc.iter_mut().zip(&embedding) {
                    *a += *b;
                }
            }
            None => sum = Some(embedding),
        }
        count += 1;
    }
    match sum {
        Some(mut centroid) if count > 0 => {
            l2_normalize(&mut centroid);
            conn.execute(
                "UPDATE people SET centroid = ?1, face_count = ?2 WHERE id = ?3",
                params![embedding_to_bytes(&centroid), count as i64, person_id],
            )
            .map_err(map_err("update recomputed person"))?;
        }
        _ => {
            conn.execute("DELETE FROM people WHERE id = ?1", params![person_id])
                .map_err(map_err("delete empty person"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(embedding: [f32; 4], x: f32) -> Face {
        let mut embedding = embedding.to_vec();
        embedding.resize(EMBEDDING_DIM, 0.0);
        l2_normalize(&mut embedding);
        Face {
            bbox: [x, 10.0, 50.0, 60.0],
            landmarks: [[0.0; 2]; 5],
            score: 0.9,
            embedding,
        }
    }

    fn test_index() -> (FaceIndex, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let index = FaceIndex::open(&dir.path().join("faces.sqlite")).unwrap();
        (index, dir)
    }

    #[test]
    fn insights_counts_current_stale_and_zero_face_scans_read_only() {
        let (mut index, dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[
                    face([1.0, 0.0, 0.0, 0.0], 0.0),
                    face([0.0, 1.0, 0.0, 0.0], 10.0),
                ],
            )
            .unwrap();
        index.store_file_faces("/photos/b.jpg", 2, 20, &[]).unwrap();
        index
            .store_file_faces(
                "/photos/stale.jpg",
                3,
                30,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0)],
            )
            .unwrap();
        let signatures = HashMap::from([
            ("/photos/a.jpg".into(), (1, 10)),
            ("/photos/b.jpg".into(), (2, 20)),
            ("/photos/stale.jpg".into(), (999, 30)),
            ("/photos/new.jpg".into(), (4, 40)),
        ]);
        let insights = index.insights_for_paths(&signatures).unwrap();
        assert_eq!(
            insights.get("/photos/a.jpg"),
            Some(&FaceInsight {
                current: true,
                faces: 2,
            })
        );
        assert_eq!(
            insights.get("/photos/b.jpg"),
            Some(&FaceInsight {
                current: true,
                faces: 0,
            })
        );
        assert_eq!(
            insights.get("/photos/stale.jpg"),
            Some(&FaceInsight {
                current: false,
                faces: 1,
            })
        );
        assert!(!insights.contains_key("/photos/new.jpg"));

        drop(index);
        let path = dir.path().join("faces.sqlite");
        let mut read_only = FaceIndex::open_read_only(&path).unwrap();
        assert_eq!(
            read_only.insights_for_paths(&signatures).unwrap()["/photos/a.jpg"].faces,
            2
        );
        assert!(
            read_only
                .store_file_faces("/photos/write.jpg", 1, 1, &[])
                .is_err()
        );
    }

    #[test]
    fn clusters_similar_faces_and_keeps_others_separate() {
        let (mut index, _dir) = test_index();
        let a = face([1.0, 0.0, 0.0, 0.0], 0.0);
        let a2 = face([0.98, 0.2, 0.0, 0.0], 10.0);
        let b = face([0.0, 1.0, 0.0, 0.0], 20.0);
        index
            .store_file_faces("/photos/a.jpg", 1, 10, &[a, b])
            .unwrap();
        index
            .store_file_faces("/photos/b.jpg", 1, 10, &[a2])
            .unwrap();
        let people = index.people().unwrap();
        assert_eq!(people.len(), 2);
        let mut counts: Vec<usize> = people.iter().map(|p| p.face_count).collect();
        counts.sort();
        assert_eq!(counts, vec![1, 2]);

        let ids = {
            let mut ids: Vec<i64> = people.iter().map(|p| p.id).collect();
            ids.sort();
            ids
        };
        let b_id = ids[1];
        index.rename_person(b_id, Some("Ada")).unwrap();
        let summaries = index.summaries(None).unwrap();
        assert_eq!(summaries.len(), 2);
        assert!(summaries.iter().any(|s| s.name.as_deref() == Some("Ada")));

        let summaries = index
            .summaries(Some(&HashSet::from(["/photos/b.jpg".to_string()])))
            .unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].photo_count, 1);

        index.merge_people(ids[0], b_id).unwrap();
        let people = index.people().unwrap();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].face_count, 3);
        assert_eq!(people[0].name.as_deref(), Some("Ada"));
    }

    #[test]
    fn adding_a_missing_face_persists_and_uses_the_existing_cluster() {
        let (mut index, dir) = test_index();
        index
            .store_file_faces("/photos/a.jpg", 1, 10, &[face([1.0, 0.0, 0.0, 0.0], 0.0)])
            .unwrap();
        let added = index
            .add_face("/photos/a.jpg", &face([0.98, 0.2, 0.0, 0.0], 10.0))
            .unwrap();
        assert!(added > 0);
        let faces = index.faces_for_path("/photos/a.jpg").unwrap();
        assert_eq!(faces.len(), 2);
        assert_eq!(faces[1].id, added);
        assert_eq!(faces[0].person_id, faces[1].person_id);
        let people = index.people().unwrap();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].face_count, 2);
        drop(index);
        let reopened = FaceIndex::open(&dir.path().join("faces.sqlite")).unwrap();
        assert_eq!(reopened.faces_for_path("/photos/a.jpg").unwrap().len(), 2);
    }

    #[test]
    fn scan_assignment_distinguishes_new_and_known_faces() {
        let (mut index, _dir) = test_index();
        let first = index
            .store_file_faces_report(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0)],
            )
            .unwrap();
        assert_eq!(
            first,
            FaceAssignment {
                faces: 1,
                new_faces: 1,
                known_faces: 0,
            }
        );
        let second = index
            .store_file_faces_report(
                "/photos/b.jpg",
                1,
                10,
                &[face([0.98, 0.2, 0.0, 0.0], 10.0)],
            )
            .unwrap();
        assert_eq!(
            second,
            FaceAssignment {
                faces: 1,
                new_faces: 0,
                known_faces: 1,
            }
        );
    }

    #[test]
    fn rescanning_a_file_replaces_its_faces_and_prunes_empty_people() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces("/photos/a.jpg", 1, 10, &[face([1.0, 0.0, 0.0, 0.0], 0.0)])
            .unwrap();
        assert_eq!(index.people().unwrap().len(), 1);
        index.store_file_faces("/photos/a.jpg", 2, 10, &[]).unwrap();
        assert!(index.people().unwrap().is_empty());
        assert!(index.faces_for_path("/photos/a.jpg").unwrap().is_empty());
        assert!(index.is_file_current("/photos/a.jpg", 2, 10).unwrap());
        assert!(!index.is_file_current("/photos/a.jpg", 1, 10).unwrap());
    }

    #[test]
    fn person_details_migrate_an_older_people_table() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("faces.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE people (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT,
                centroid BLOB NOT NULL,
                face_count INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL
            );
            INSERT INTO people(id, name, centroid, face_count, created_at)
            VALUES (1, 'Ada', zeroblob(512), 1, 0);",
        )
        .unwrap();
        drop(conn);

        let mut index = FaceIndex::open(&path).unwrap();
        assert_eq!(index.person_details(1).unwrap(), PersonDetails::default());
        let details = PersonDetails {
            birth_date: Some("1990-01-02".into()),
            death_date: None,
            profile_image: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
        };
        index.set_person_details(1, details.clone()).unwrap();
        assert_eq!(index.person_details(1).unwrap(), details);
        index.remove_person_details(1).unwrap();
        assert_eq!(index.person_details(1).unwrap(), PersonDetails::default());
    }

    #[test]
    fn person_details_migration_allows_concurrent_opens() {
        use std::sync::{Arc, Barrier};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("faces.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE face_images (
                 path TEXT PRIMARY KEY,
                 mtime INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 model TEXT NOT NULL,
                 scanned_at INTEGER NOT NULL
             );
             CREATE TABLE people (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT,
                 centroid BLOB NOT NULL,
                 face_count INTEGER NOT NULL DEFAULT 0,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE faces (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path TEXT NOT NULL,
                 face_index INTEGER NOT NULL,
                 x REAL NOT NULL,
                 y REAL NOT NULL,
                 w REAL NOT NULL,
                 h REAL NOT NULL,
                 score REAL NOT NULL,
                 embedding BLOB NOT NULL,
                 person_id INTEGER,
                 UNIQUE(path, face_index)
             );
             CREATE INDEX idx_faces_path ON faces(path);
             CREATE INDEX idx_faces_person ON faces(person_id);",
        )
        .unwrap();
        drop(conn);

        let barrier = Arc::new(Barrier::new(8));
        let workers: Vec<_> = (0..8)
            .map(|_| {
                let path = path.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    FaceIndex::open(&path).and_then(|index| index.person_details(1))
                })
            })
            .collect();
        for worker in workers {
            assert_eq!(
                worker.join().unwrap().unwrap(),
                PersonDetails::default()
            );
        }
    }

    #[test]
    fn person_details_merge_uses_target_then_source_fallbacks() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0)],
            )
            .unwrap();
        index
            .store_file_faces(
                "/photos/b.jpg",
                1,
                10,
                &[face([0.0, 1.0, 0.0, 0.0], 20.0)],
            )
            .unwrap();
        let people = index.people().unwrap();
        let from = people[0].id;
        let to = people[1].id;
        index
            .set_person_details(
                from,
                PersonDetails {
                    birth_date: Some("1990-01-02".into()),
                    death_date: None,
                    profile_image: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
                },
            )
            .unwrap();
        index
            .set_person_details(
                to,
                PersonDetails {
                    birth_date: None,
                    death_date: Some("2020-03-04".into()),
                    profile_image: None,
                },
            )
            .unwrap();

        index.merge_people(from, to).unwrap();
        let merged = index.person_details(to).unwrap();
        assert_eq!(merged.birth_date.as_deref(), Some("1990-01-02"));
        assert_eq!(merged.death_date.as_deref(), Some("2020-03-04"));
        assert_eq!(merged.profile_image, Some(vec![0xff, 0xd8, 0xff, 0xd9]));
        assert_eq!(index.person_details(from).unwrap(), PersonDetails::default());

        assert!(
            index
                .set_person_details(
                    to,
                    PersonDetails {
                        birth_date: Some("2000-01-01".into()),
                        death_date: Some("1999-01-01".into()),
                        profile_image: None,
                    },
                )
                .is_err()
        );
        index.remove_person_details(to).unwrap();
        assert_eq!(index.person_details(to).unwrap(), PersonDetails::default());
    }

    #[test]
    fn removing_selected_face_only_deletes_that_capture() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0), face([0.99, 0.1, 0.0, 0.0], 5.0)],
            )
            .unwrap();
        index
            .store_file_faces(
                "/photos/b.jpg",
                1,
                10,
                &[face([0.0, 1.0, 0.0, 0.0], 20.0)],
            )
            .unwrap();
        let faces = index.faces_for_path("/photos/a.jpg").unwrap();
        let first_id = faces[0].id;
        let second_id = faces[1].id;
        let person = index.people().unwrap()[0].id;

        assert_eq!(index.remove_face("/photos/a.jpg", first_id).unwrap(), 1);
        let remaining = index.faces_for_path("/photos/a.jpg").unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, second_id);
        assert_eq!(index.faces_for_path("/photos/b.jpg").unwrap().len(), 1);
        assert!(index.is_file_current("/photos/a.jpg", 1, 10).unwrap());

        assert_eq!(index.remove_face("/photos/a.jpg", second_id).unwrap(), 0);
        assert!(index.faces_for_path("/photos/a.jpg").unwrap().is_empty());
        assert!(
            index
                .people()
                .unwrap()
                .iter()
                .all(|candidate| candidate.id != person)
        );
        assert!(index.is_file_current("/photos/a.jpg", 1, 10).unwrap());
    }

    #[test]
    fn selected_face_removal_preserves_details_until_the_persons_last_capture() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0)],
            )
            .unwrap();
        index
            .store_file_faces(
                "/photos/b.jpg",
                1,
                10,
                &[face([0.99, 0.1, 0.0, 0.0], 20.0)],
            )
            .unwrap();
        assert_eq!(index.people().unwrap().len(), 1);
        let person = index.people().unwrap()[0].id;
        let details = PersonDetails {
            birth_date: Some("1990-01-02".into()),
            death_date: None,
            profile_image: None,
        };
        index.set_person_details(person, details.clone()).unwrap();

        let first = index.faces_for_path("/photos/a.jpg").unwrap()[0].id;
        assert_eq!(index.remove_face("/photos/a.jpg", first).unwrap(), 1);
        assert!(index.faces_for_path("/photos/a.jpg").unwrap().is_empty());
        assert_eq!(index.person_details(person).unwrap(), details);

        let last = index.faces_for_path("/photos/b.jpg").unwrap()[0].id;
        assert_eq!(index.remove_face("/photos/b.jpg", last).unwrap(), 0);
        assert!(index.people().unwrap().is_empty());
        assert_eq!(
            index.person_details(person).unwrap(),
            PersonDetails::default()
        );
    }

    #[test]
    fn removing_a_capture_keeps_the_person_until_the_last_face_is_gone() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0), face([0.99, 0.1, 0.0, 0.0], 5.0)],
            )
            .unwrap();
        let person = index.people().unwrap()[0].id;
        assert_eq!(index.remove_cover_face(person).unwrap(), 1);
        assert_eq!(index.people().unwrap()[0].face_count, 1);
        assert_eq!(index.remove_cover_face(person).unwrap(), 0);
        assert!(index.people().unwrap().is_empty());
    }

    #[test]
    fn removing_a_person_removes_all_of_its_captures() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0)],
            )
            .unwrap();
        index
            .store_file_faces(
                "/photos/b.jpg",
                1,
                10,
                &[face([0.99, 0.1, 0.0, 0.0], 0.0)],
            )
            .unwrap();
        let person = index.people().unwrap()[0].id;
        assert_eq!(index.remove_person(person).unwrap(), 2);
        assert!(index.people().unwrap().is_empty());
        assert!(index.faces_for_path("/photos/a.jpg").unwrap().is_empty());
        assert!(index.faces_for_path("/photos/b.jpg").unwrap().is_empty());
    }

    #[test]
    fn moving_a_face_between_people_and_to_a_new_person() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0), face([0.0, 1.0, 0.0, 0.0], 20.0)],
            )
            .unwrap();
        let people = index.people().unwrap();
        assert_eq!(people.len(), 2);
        let faces = index.named_faces_for_path("/photos/a.jpg").unwrap();
        let first_face = faces[0].id.unwrap();
        let target = faces[1].person_id.unwrap() as i64;
        index
            .move_face_to_person("/photos/a.jpg", first_face, Some(target))
            .unwrap();
        assert_eq!(index.people().unwrap().len(), 1);
        assert_eq!(index.people().unwrap()[0].face_count, 2);
        index
            .move_face_to_person("/photos/a.jpg", first_face, None)
            .unwrap();
        assert_eq!(index.people().unwrap().len(), 2);
        assert_eq!(index.people().unwrap().iter().filter(|p| p.name.is_none()).count(), 2);
    }

    #[test]
    fn replacing_a_face_updates_its_box_and_keeps_clusters() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces(
                "/photos/a.jpg",
                1,
                10,
                &[face([1.0, 0.0, 0.0, 0.0], 0.0), face([0.0, 1.0, 0.0, 0.0], 20.0)],
            )
            .unwrap();
        let key = "/photos/a.jpg";
        let faces = index.named_faces_for_path(key).unwrap();
        assert_eq!(faces.len(), 2);
        let first_id = faces[0].id.unwrap();
        let updated = Face {
            bbox: [5.0, 6.0, 50.0, 60.0],
            landmarks: [[0.0; 2]; 5],
            score: 0.95,
            embedding: vec![1.0, 0.0, 0.0, 0.0]
                .into_iter()
                .chain(std::iter::repeat_n(0.0, EMBEDDING_DIM - 4))
                .collect(),
        };
        index.replace_face(key, first_id, &updated).unwrap();
        let faces = index.named_faces_for_path(key).unwrap();
        assert_eq!(faces.len(), 2);
        assert_eq!(faces[0].bbox, updated.bbox);
        assert_eq!(index.people().unwrap().len(), 2);
    }

    #[test]
    fn remove_path_clears_faces_and_people() {
        let (mut index, _dir) = test_index();
        index
            .store_file_faces("/photos/a.jpg", 1, 10, &[face([1.0, 0.0, 0.0, 0.0], 0.0)])
            .unwrap();
        index.remove_path("/photos/a.jpg").unwrap();
        assert!(index.people().unwrap().is_empty());
        assert!(index.faces_for_path("/photos/a.jpg").unwrap().is_empty());
    }
}
