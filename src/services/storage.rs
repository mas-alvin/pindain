//! Persistent local storage via bundled SQLite (`rusqlite`) and JSON settings.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};

use crate::models::document::ROOT_FOLDER_ID;
use crate::models::{
    AppError, AppResult, AppSettings, Document, DocumentPage, FilterPreset, Folder, FolderId,
    SortOrder,
};

/// Persistence contract for workspace documents, folders, pages, and preferences.
pub trait StorageRepository: Send + Sync {
    /// Initializes schema and default root folder.
    fn initialize(&self) -> AppResult<()>;

    /// Loads persisted JSON application settings.
    fn load_settings(&self) -> AppResult<AppSettings>;

    /// Persists JSON application settings.
    fn save_settings(&self, settings: &AppSettings) -> AppResult<()>;

    /// Lists all folders ordered by name.
    fn list_folders(&self) -> AppResult<Vec<Folder>>;

    /// Creates a new folder.
    fn create_folder(&self, folder: &Folder) -> AppResult<()>;

    /// Lists documents inside a folder (or all documents when `folder_id` is `None`), sorted cleanly.
    fn list_documents(
        &self,
        folder_id: Option<&str>,
        sort: SortOrder,
    ) -> AppResult<Vec<Document>>;

    /// Inserts or updates a document record.
    fn upsert_document(&self, doc: &Document) -> AppResult<()>;

    /// Lists ordered pages for a document.
    fn list_pages(&self, document_id: &str) -> AppResult<Vec<DocumentPage>>;

    /// Inserts or updates a page record.
    fn upsert_page(&self, page: &DocumentPage) -> AppResult<()>;

    /// Deletes a document and its child pages.
    fn delete_document(&self, document_id: &str) -> AppResult<()>;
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

    /// Creates an in-memory SQLite store (useful for automated tests and mock verification).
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
            "SELECT id, parent_id, name, created_at, updated_at FROM folders ORDER BY name ASC",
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
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO folders (id, parent_id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                folder.id,
                folder.parent_id,
                folder.name,
                folder.created_at.to_rfc3339(),
                folder.updated_at.to_rfc3339()
            ],
        )?;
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
            "INSERT OR REPLACE INTO documents (id, folder_id, title, tags_json, page_count, thumbnail_path, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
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

    fn delete_document(&self, document_id: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let changed = conn.execute("DELETE FROM documents WHERE id = ?1", params![document_id])?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("Document {document_id}")));
        }
        Ok(())
    }
}

/// Generates a stable folder identifier for newly created folders.
pub fn new_folder_id() -> FolderId {
    uuid::Uuid::new_v4().to_string()
}
