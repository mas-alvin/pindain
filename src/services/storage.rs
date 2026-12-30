//! Persistent local storage via bundled SQLite (`rusqlite`) and JSON settings.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};

use crate::models::document::ROOT_FOLDER_ID;
use crate::models::{
    AppError, AppResult, AppSettings, Document, DocumentPage, DownloadItem, DownloadStatus,
    FilterPreset, Folder, FolderId, QuadPoints, SortOrder,
};

/// Persistence contract for workspace documents, folders, pages, export jobs, and preferences.
pub trait StorageRepository: Send + Sync {
    /// Initializes schema and default root folder.
    fn initialize(&self) -> AppResult<()>;

    /// Loads persisted JSON application settings.
    fn load_settings(&self) -> AppResult<AppSettings>;

    /// Persists JSON application settings.
    fn save_settings(&self, settings: &AppSettings) -> AppResult<()>;

    /// Lists all folders ordered by name.
    fn list_folders(&self) -> AppResult<Vec<Folder>>;

    /// Creates or updates a folder.
    fn create_folder(&self, folder: &Folder) -> AppResult<()>;

    /// Renames a non-root folder.
    fn rename_folder(&self, folder_id: &str, new_name: &str) -> AppResult<()>;

    /// Deletes a non-root folder, moving any child documents safely back to `root`.
    fn delete_folder(&self, folder_id: &str) -> AppResult<()>;

    /// Lists documents inside a folder (or all documents when `folder_id` is `None`), sorted cleanly.
    fn list_documents(
        &self,
        folder_id: Option<&str>,
        sort: SortOrder,
    ) -> AppResult<Vec<Document>>;

    /// Inserts or updates a document record.
    fn upsert_document(&self, doc: &Document) -> AppResult<()>;

    /// Moves a document to another folder.
    fn move_document(&self, document_id: &str, target_folder_id: &str) -> AppResult<()>;

    /// Copies a document record and its pages into `target_folder_id`.
    fn copy_document(&self, document_id: &str, target_folder_id: &str) -> AppResult<Document>;

    /// Lists ordered pages for a document.
    fn list_pages(&self, document_id: &str) -> AppResult<Vec<DocumentPage>>;

    /// Inserts or updates a page record.
    fn upsert_page(&self, page: &DocumentPage) -> AppResult<()>;

    /// Updates recognized/edited OCR text for a page and bumps document `updated_at`.
    fn update_page_ocr_text(&self, page_id: &str, document_id: &str, ocr_text: &str)
        -> AppResult<()>;

    /// Deletes a document and its child pages.
    fn delete_document(&self, document_id: &str) -> AppResult<()>;

    /// Records or updates an export/download job in SQLite.
    fn record_export_job(&self, item: &DownloadItem) -> AppResult<()>;

    /// Lists historical export jobs newest first.
    fn list_export_jobs(&self) -> AppResult<Vec<DownloadItem>>;
}

/// Thread-safe SQLite + JSON settings repository.
pub struct SqliteStorage {
    conn: Mutex<Connection>,
    settings_path: PathBuf,
}

impl SqliteStorage {
    /// Opens or creates the SQLite database and settings file under `data_dir`.
    pub fn open(data_dir: &Path) -> AppResult<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("pindain.db");
        let settings_path = data_dir.join("settings.json");
        let conn = Connection::open(db_path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let storage = Self {
            conn: Mutex::new(conn),
            settings_path,
        };
        storage.initialize()?;
        Ok(storage)
    }

    /// Creates an in-memory SQLite store (useful for automated tests).
    pub fn open_in_memory(settings_path: PathBuf) -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let storage = Self {
            conn: Mutex::new(conn),
            settings_path,
        };
        storage.initialize()?;
        Ok(storage)
    }

    /// Returns whether `settings.json` already exists on disk.
    pub fn has_saved_settings(&self) -> bool {
        self.settings_path.exists()
    }

    fn lock_conn(&self) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::Validation("Database mutex poisoned".into()))
    }

    fn parse_datetime(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now())
    }

    fn status_to_str(status: DownloadStatus) -> &'static str {
        match status {
            DownloadStatus::Ready => "ready",
            DownloadStatus::Downloading => "download",
            DownloadStatus::Done => "done",
            DownloadStatus::Failed => "failed",
        }
    }

    fn status_from_str(raw: &str) -> DownloadStatus {
        match raw {
            "download" => DownloadStatus::Downloading,
            "done" => DownloadStatus::Done,
            "failed" | "falied" => DownloadStatus::Failed,
            _ => DownloadStatus::Ready,
        }
    }
}

impl StorageRepository for SqliteStorage {
    fn initialize(&self) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS folders (
                id TEXT PRIMARY KEY,
                parent_id TEXT,
                name TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS documents (
                id TEXT PRIMARY KEY,
                folder_id TEXT NOT NULL,
                title TEXT NOT NULL,
                tags_json TEXT NOT NULL DEFAULT '[]',
                page_count INTEGER NOT NULL DEFAULT 0,
                thumbnail_path TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                FOREIGN KEY(folder_id) REFERENCES folders(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS pages (
                id TEXT PRIMARY KEY,
                document_id TEXT NOT NULL,
                order_index INTEGER NOT NULL,
                source_path TEXT NOT NULL,
                processed_path TEXT,
                filter_mode TEXT NOT NULL DEFAULT 'original',
                rotation_deg INTEGER NOT NULL DEFAULT 0,
                crop_quad_json TEXT NOT NULL,
                ocr_text TEXT NOT NULL DEFAULT '',
                FOREIGN KEY(document_id) REFERENCES documents(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS export_jobs (
                id INTEGER PRIMARY KEY,
                file_name TEXT NOT NULL,
                target_path TEXT,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                written_bytes INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            ",
        )?;

        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR IGNORE INTO folders (id, parent_id, name, created_at, updated_at) VALUES (?1, NULL, ?2, ?3, ?4)",
            params![ROOT_FOLDER_ID, "All Documents", now, now],
        )?;
        Ok(())
    }

    fn load_settings(&self) -> AppResult<AppSettings> {
        if !self.settings_path.exists() {
            return Ok(AppSettings::default());
        }
        let raw = std::fs::read_to_string(&self.settings_path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        if let Some(parent) = self.settings_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(settings)?;
        std::fs::write(&self.settings_path, json)?;
        Ok(())
    }

    fn list_folders(&self) -> AppResult<Vec<Folder>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, parent_id, name, created_at, updated_at FROM folders ORDER BY CASE WHEN id = 'root' THEN 0 ELSE 1 END, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let created_raw: String = row.get(3)?;
            let updated_raw: String = row.get(4)?;
            Ok(Folder {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                name: row.get(2)?,
                created_at: Self::parse_datetime(&created_raw),
                updated_at: Self::parse_datetime(&updated_raw),
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    fn create_folder(&self, folder: &Folder) -> AppResult<()> {
        if folder.name.trim().is_empty() {
            return Err(AppError::Validation("Folder name cannot be empty".into()));
        }
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO folders (id, parent_id, name, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT(id) DO UPDATE SET \
             parent_id = excluded.parent_id, \
             name = excluded.name, \
             updated_at = excluded.updated_at",
            params![
                folder.id,
                folder.parent_id,
                folder.name.trim(),
                folder.created_at.to_rfc3339(),
                folder.updated_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    fn rename_folder(&self, folder_id: &str, new_name: &str) -> AppResult<()> {
        if folder_id == ROOT_FOLDER_ID {
            return Err(AppError::Validation("Cannot rename root folder".into()));
        }
        if new_name.trim().is_empty() {
            return Err(AppError::Validation("Folder name cannot be empty".into()));
        }
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE folders SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_name.trim(), Utc::now().to_rfc3339(), folder_id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("Folder {folder_id}")));
        }
        Ok(())
    }

    fn delete_folder(&self, folder_id: &str) -> AppResult<()> {
        if folder_id == ROOT_FOLDER_ID {
            return Err(AppError::Validation("Cannot delete root folder".into()));
        }
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE documents SET folder_id = ?1, updated_at = ?2 WHERE folder_id = ?3",
            params![ROOT_FOLDER_ID, Utc::now().to_rfc3339(), folder_id],
        )?;
        let changed = conn.execute("DELETE FROM folders WHERE id = ?1", params![folder_id])?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("Folder {folder_id}")));
        }
        Ok(())
    }

    fn list_documents(
        &self,
        folder_id: Option<&str>,
        sort: SortOrder,
    ) -> AppResult<Vec<Document>> {
        let order_clause = match sort {
            SortOrder::CreateDesc => "created_at DESC",
            SortOrder::CreateAsc => "created_at ASC",
            SortOrder::NameDesc => "title DESC",
            SortOrder::NameAsc => "title ASC",
            SortOrder::UpdateDesc => "updated_at DESC",
            SortOrder::UpdateAsc => "updated_at ASC",
        };
        let conn = self.lock_conn()?;
        let sql = if folder_id.is_some() {
            format!(
                "SELECT id, folder_id, title, tags_json, page_count, thumbnail_path, created_at, updated_at \
                 FROM documents WHERE folder_id = ?1 ORDER BY {order_clause}"
            )
        } else {
            format!(
                "SELECT id, folder_id, title, tags_json, page_count, thumbnail_path, created_at, updated_at \
                 FROM documents ORDER BY {order_clause}"
            )
        };
        let mut stmt = conn.prepare(&sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Document> {
            let tags_raw: String = row.get(3)?;
            let created_raw: String = row.get(6)?;
            let updated_raw: String = row.get(7)?;
            let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
            Ok(Document {
                id: row.get(0)?,
                folder_id: row.get(1)?,
                title: row.get(2)?,
                tags,
                page_count: row.get(4)?,
                thumbnail_path: row.get(5)?,
                created_at: Self::parse_datetime(&created_raw),
                updated_at: Self::parse_datetime(&updated_raw),
            })
        };

        let mut out = Vec::new();
        if let Some(fid) = folder_id {
            let rows = stmt.query_map(params![fid], map_row)?;
            for item in rows {
                out.push(item?);
            }
        } else {
            let rows = stmt.query_map([], map_row)?;
            for item in rows {
                out.push(item?);
            }
        }
        Ok(out)
    }

    fn upsert_document(&self, doc: &Document) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let tags_json = serde_json::to_string(&doc.tags)?;
        conn.execute(
            "INSERT INTO documents (id, folder_id, title, tags_json, page_count, thumbnail_path, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
             ON CONFLICT(id) DO UPDATE SET \
             folder_id = excluded.folder_id, \
             title = excluded.title, \
             tags_json = excluded.tags_json, \
             page_count = excluded.page_count, \
             thumbnail_path = excluded.thumbnail_path, \
             updated_at = excluded.updated_at",
            params![
                doc.id,
                doc.folder_id,
                doc.title,
                tags_json,
                doc.page_count,
                doc.thumbnail_path,
                doc.created_at.to_rfc3339(),
                doc.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn move_document(&self, document_id: &str, target_folder_id: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE documents SET folder_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![target_folder_id, Utc::now().to_rfc3339(), document_id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("Document {document_id}")));
        }
        Ok(())
    }

    fn copy_document(&self, document_id: &str, target_folder_id: &str) -> AppResult<Document> {
        let pages = self.list_pages(document_id)?;
        let docs = self.list_documents(None, SortOrder::CreateDesc)?;
        let orig = docs
            .into_iter()
            .find(|d| d.id == document_id)
            .ok_or_else(|| AppError::NotFound(format!("Document {document_id}")))?;

        let now = Utc::now();
        let copy_doc = Document {
            id: uuid::Uuid::new_v4().to_string(),
            folder_id: target_folder_id.to_string(),
            title: format!("{} (Copy)", orig.title),
            tags: orig.tags,
            page_count: orig.page_count,
            thumbnail_path: orig.thumbnail_path,
            created_at: now,
            updated_at: now,
        };
        self.upsert_document(&copy_doc)?;

        for p in pages {
            let copy_page = DocumentPage {
                id: uuid::Uuid::new_v4().to_string(),
                document_id: copy_doc.id.clone(),
                order_index: p.order_index,
                source_path: p.source_path,
                processed_path: p.processed_path,
                filter_mode: p.filter_mode,
                rotation_deg: p.rotation_deg,
                crop_quad: QuadPoints { ..p.crop_quad },
                ocr_text: p.ocr_text,
            };
            self.upsert_page(&copy_page)?;
        }
        Ok(copy_doc)
    }

    fn list_pages(&self, document_id: &str) -> AppResult<Vec<DocumentPage>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, document_id, order_index, source_path, processed_path, filter_mode, rotation_deg, crop_quad_json, ocr_text \
             FROM pages WHERE document_id = ?1 ORDER BY order_index ASC",
        )?;
        let rows = stmt.query_map(params![document_id], |row| {
            let filter_raw: String = row.get(5)?;
            let quad_raw: String = row.get(7)?;
            let crop_quad = serde_json::from_str(&quad_raw).unwrap_or_default();
            Ok(DocumentPage {
                id: row.get(0)?,
                document_id: row.get(1)?,
                order_index: row.get(2)?,
                source_path: row.get(3)?,
                processed_path: row.get(4)?,
                filter_mode: FilterPreset::from_str_lossy(&filter_raw),
                rotation_deg: row.get(6)?,
                crop_quad,
                ocr_text: row.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    fn upsert_page(&self, page: &DocumentPage) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let quad_json = serde_json::to_string(&page.crop_quad)?;
        conn.execute(
            "INSERT OR REPLACE INTO pages (id, document_id, order_index, source_path, processed_path, filter_mode, rotation_deg, crop_quad_json, ocr_text) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                page.id,
                page.document_id,
                page.order_index,
                page.source_path,
                page.processed_path,
                page.filter_mode.as_str(),
                page.rotation_deg,
                quad_json,
                page.ocr_text,
            ],
        )?;
        Ok(())
    }

    fn update_page_ocr_text(
        &self,
        page_id: &str,
        document_id: &str,
        ocr_text: &str,
    ) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE pages SET ocr_text = ?1 WHERE id = ?2",
            params![ocr_text, page_id],
        )?;
        conn.execute(
            "UPDATE documents SET updated_at = ?1 WHERE id = ?2",
            params![Utc::now().to_rfc3339(), document_id],
        )?;
        Ok(())
    }

    fn delete_document(&self, document_id: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let changed = conn.execute("DELETE FROM documents WHERE id = ?1", params![document_id])?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("Document {document_id}")));
        }
        Ok(())
    }

    fn record_export_job(&self, item: &DownloadItem) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let id = i64::try_from(item.down_id).unwrap_or(i64::MAX);
        let total = i64::try_from(item.total_bytes).unwrap_or(i64::MAX);
        let written = i64::try_from(item.offset_bytes).unwrap_or(i64::MAX);
        conn.execute(
            "INSERT OR REPLACE INTO export_jobs (id, file_name, target_path, total_bytes, written_bytes, status, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                item.file_name,
                item.target_path,
                total,
                written,
                Self::status_to_str(item.status),
                Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn list_export_jobs(&self) -> AppResult<Vec<DownloadItem>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, file_name, target_path, total_bytes, written_bytes, status FROM export_jobs ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let total: i64 = row.get(3)?;
            let written: i64 = row.get(4)?;
            let status_raw: String = row.get(5)?;
            Ok(DownloadItem {
                down_id: u64::try_from(id).unwrap_or(0),
                file_name: row.get(1)?,
                total_bytes: u64::try_from(total).unwrap_or(0),
                offset_bytes: u64::try_from(written).unwrap_or(0),
                speed_bytes_per_sec: 0,
                target_path: row.get(2)?,
                status: Self::status_from_str(&status_raw),
                error_message: None,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }
}

/// Generates a stable folder identifier for newly created folders.
pub fn new_folder_id() -> FolderId {
    uuid::Uuid::new_v4().to_string()
}

/// Generates a deterministic device ID matching `PC_<uuid_no_dash>_<store_tag>`.
pub fn generate_device_id(store_tag: &str) -> String {
    let raw = uuid::Uuid::new_v4().to_string().replace('-', "");
    format!("PC_{raw}_{store_tag}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LocaleId;

    #[test]
    fn sqlite_crud_roundtrip_for_folders_docs_pages_and_settings() -> AppResult<()> {
        let temp_dir = std::env::temp_dir().join(format!("pindain_db_{}", uuid::Uuid::new_v4()));
        let storage = SqliteStorage::open(&temp_dir)?;

        let settings = AppSettings {
            locale: LocaleId::IdId,
            device_id: generate_device_id("Linuxstore"),
            ..Default::default()
        };
        storage.save_settings(&settings)?;
        let loaded_settings = storage.load_settings()?;
        assert_eq!(loaded_settings.locale, LocaleId::IdId);
        assert!(loaded_settings.device_id.starts_with("PC_"));

        let now = Utc::now();
        let fld = Folder {
            id: "fld-1".to_string(),
            parent_id: Some(ROOT_FOLDER_ID.to_string()),
            name: "Receipts".to_string(),
            created_at: now,
            updated_at: now,
        };
        storage.create_folder(&fld)?;
        storage.rename_folder("fld-1", "Tax Receipts")?;
        let folders = storage.list_folders()?;
        assert!(folders.iter().any(|f| f.name == "Tax Receipts"));

        let doc = Document {
            id: "doc-1".to_string(),
            folder_id: "fld-1".to_string(),
            title: "Receipt_Jan.pdf".to_string(),
            tags: vec!["Tax".to_string()],
            page_count: 1,
            thumbnail_path: None,
            created_at: now,
            updated_at: now,
        };
        storage.upsert_document(&doc)?;

        let page = DocumentPage {
            id: "page-1".to_string(),
            document_id: "doc-1".to_string(),
            order_index: 0,
            source_path: "/tmp/a.png".to_string(),
            processed_path: None,
            filter_mode: FilterPreset::Original,
            rotation_deg: 0,
            crop_quad: QuadPoints::default(),
            ocr_text: "Initial".to_string(),
        };
        storage.upsert_page(&page)?;
        storage.update_page_ocr_text("page-1", "doc-1", "Updated OCR")?;
        let pages = storage.list_pages("doc-1")?;
        assert_eq!(pages[0].ocr_text, "Updated OCR");

        let copied = storage.copy_document("doc-1", ROOT_FOLDER_ID)?;
        assert_eq!(storage.list_pages(&copied.id)?.len(), 1);

        storage.delete_folder("fld-1")?;
        let all_docs = storage.list_documents(None, SortOrder::CreateDesc)?;
        assert_eq!(all_docs.len(), 2);
        assert!(all_docs.iter().all(|d| d.folder_id == ROOT_FOLDER_ID));

        let _ = std::fs::remove_dir_all(temp_dir);
        Ok(())
    }
}
