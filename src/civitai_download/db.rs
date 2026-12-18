//! SQLite download-tracking store.

use crate::civitai_download::log;
use anyhow::{Context, Result};
use chrono::Local;
use rusqlite::{params, Connection};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

pub struct TrackingDb {
    conn: Mutex<Connection>,
}

fn image_key(image_id: &str, quality: &str, context: Option<&str>) -> String {
    match context {
        Some(ctx) => format!("{ctx}_{image_id}_{quality}"),
        None => format!("{image_id}_{quality}"),
    }
}

impl TrackingDb {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open tracking database {}", path.display()))?;
        conn.busy_timeout(Duration::from_secs(10))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tracked_images (
                image_key TEXT PRIMARY KEY,
                image_id TEXT NOT NULL,
                quality TEXT NOT NULL,
                path TEXT NOT NULL,
                download_date TEXT NOT NULL,
                url TEXT,
                checkpoint_name TEXT,
                target_type TEXT,
                target_value TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_tracked_images_key ON tracked_images (image_key);
            CREATE TABLE IF NOT EXISTS image_tags (
                image_key TEXT NOT NULL,
                tag TEXT NOT NULL,
                PRIMARY KEY (image_key, tag),
                FOREIGN KEY(image_key) REFERENCES tracked_images(image_key) ON DELETE CASCADE
            ) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS idx_image_tags_tag ON image_tags (tag);
            CREATE INDEX IF NOT EXISTS idx_image_tags_key ON image_tags (image_key);",
        )?;

        // Older databases may predate per-target tracking columns.
        let has_target_type = {
            let mut stmt = conn.prepare("PRAGMA table_info(tracked_images)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            let mut found = false;
            for col in rows {
                if col? == "target_type" {
                    found = true;
                    break;
                }
            }
            found
        };
        if !has_target_type {
            log::info("Migrating database: adding target tracking columns...");
            conn.execute_batch(
                "ALTER TABLE tracked_images ADD COLUMN target_type TEXT;
                 ALTER TABLE tracked_images ADD COLUMN target_value TEXT;
                 CREATE INDEX IF NOT EXISTS idx_tracked_images_target
                     ON tracked_images (target_type, target_value);",
            )?;
        } else {
            let _ = conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_tracked_images_target
                     ON tracked_images (target_type, target_value);",
            );
        }

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn is_downloaded(&self, image_id: &str, quality: &str, context: Option<&str>) -> bool {
        let key = image_key(image_id, quality, context);
        let conn = match self.conn.lock() {
            Ok(conn) => conn,
            Err(_) => return false,
        };
        match conn.query_row(
            "SELECT 1 FROM tracked_images WHERE image_key = ? LIMIT 1",
            params![key],
            |_| Ok(()),
        ) {
            Ok(()) => true,
            Err(rusqlite::Error::QueryReturnedNoRows) => false,
            Err(e) => {
                log::error(format!(
                    "DB error checking if image {key} downloaded: {e}"
                ));
                false
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn mark_downloaded(
        &self,
        image_id: &str,
        path: &str,
        quality: &str,
        tags: &[String],
        url: Option<&str>,
        checkpoint_name: Option<&str>,
        context: Option<&str>,
    ) {
        let key = image_key(image_id, quality, context);
        let download_date = Local::now().format("%Y-%m-%d - %H:%M").to_string();
        let unique_tags: Vec<String> = tags
            .iter()
            .filter(|t| !t.is_empty())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let (target_type, target_value) = match context.and_then(|c| c.split_once(':')) {
            Some((t, v)) => (Some(t), Some(v)),
            None => (None, None),
        };

        let mut conn = match self.conn.lock() {
            Ok(conn) => conn,
            Err(_) => return,
        };
        let result: Result<(), rusqlite::Error> = (|| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO tracked_images
                 (image_key, image_id, quality, path, download_date, url, checkpoint_name, target_type, target_value)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    key,
                    image_id,
                    quality,
                    path,
                    download_date,
                    url,
                    checkpoint_name,
                    target_type,
                    target_value
                ],
            )?;
            tx.execute(
                "DELETE FROM image_tags WHERE image_key = ?",
                params![key],
            )?;
            for tag in &unique_tags {
                tx.execute(
                    "INSERT INTO image_tags (image_key, tag) VALUES (?, ?)",
                    params![key, tag],
                )?;
            }
            tx.commit()
        })();
        if let Err(e) = result {
            log::error(format!(
                "Database error marking image {key} as downloaded: {e}"
            ));
        } else {
            log::debug(format!(
                "Marked downloaded (in DB): {image_id} ({quality}) -> {path} (Tags: {})",
                unique_tags.len()
            ));
        }
    }

    pub fn clear_target_history(&self, target_type: &str, target_value: &str) -> usize {
        let conn = match self.conn.lock() {
            Ok(conn) => conn,
            Err(_) => return 0,
        };
        match conn.execute(
            "DELETE FROM tracked_images WHERE target_type = ? AND target_value = ?",
            params![target_type, target_value],
        ) {
            Ok(count) => {
                log::info(format!(
                    "Cleared {count} tracked images for {target_type}={target_value}"
                ));
                count
            }
            Err(e) => {
                log::error(format!(
                    "Error clearing target history for {target_type}={target_value}: {e}"
                ));
                0
            }
        }
    }

    /// Rows `(path, url, checkpoint_name, other_tag)` for images carrying `tag`.
    pub fn tag_summary_rows(
        &self,
        tag: &str,
    ) -> Vec<(String, Option<String>, Option<String>, Option<String>)> {
        let conn = match self.conn.lock() {
            Ok(conn) => conn,
            Err(_) => return Vec::new(),
        };
        let mut rows = Vec::new();
        let mut stmt = match conn.prepare(
            "SELECT T1.path, T1.url, T1.checkpoint_name, T2_All.tag
             FROM tracked_images T1
             JOIN image_tags T_Current
               ON T1.image_key = T_Current.image_key AND T_Current.tag = ?1
             LEFT JOIN image_tags T2_All
               ON T1.image_key = T2_All.image_key AND T2_All.tag != ?1",
        ) {
            Ok(stmt) => stmt,
            Err(e) => {
                log::error(format!("DB query error for tag '{tag}': {e}"));
                return Vec::new();
            }
        };
        let iter = match stmt.query_map(params![tag], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        }) {
            Ok(iter) => iter,
            Err(e) => {
                log::error(format!("DB query error for tag '{tag}': {e}"));
                return Vec::new();
            }
        };
        for row in iter {
            match row {
                Ok(r) => rows.push(r),
                Err(e) => log::error(format!("DB query error for tag '{tag}': {e}")),
            }
        }
        rows
    }
}
