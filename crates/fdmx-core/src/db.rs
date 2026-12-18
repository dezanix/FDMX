use crate::error::Result;
use crate::models::*;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::Path;

const DOWNLOAD_COLUMNS: &str = "id, url, final_url, filename, directory, file_path, temp_path, category, kind, status, total_bytes, downloaded_bytes, resumable, connections, active_connections, priority, speed_limit, max_connections, mime_type, etag, last_modified, checksum_algorithm, checksum_expected, checksum_actual, error, retry_count, created_at, started_at, completed_at, updated_at, peak_speed, meta_json";

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            crate::util::ensure_dir(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                final_url TEXT,
                filename TEXT NOT NULL,
                directory TEXT NOT NULL,
                file_path TEXT,
                temp_path TEXT,
                category TEXT NOT NULL DEFAULT 'Other',
                kind TEXT NOT NULL DEFAULT 'http',
                status TEXT NOT NULL,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                resumable INTEGER NOT NULL DEFAULT 0,
                connections INTEGER NOT NULL DEFAULT 1,
                active_connections INTEGER NOT NULL DEFAULT 0,
                priority INTEGER NOT NULL DEFAULT 0,
                speed_limit INTEGER,
                max_connections INTEGER,
                mime_type TEXT,
                etag TEXT,
                last_modified TEXT,
                checksum_algorithm TEXT,
                checksum_expected TEXT,
                checksum_actual TEXT,
                error TEXT,
                retry_count INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                started_at TEXT,
                completed_at TEXT,
                updated_at TEXT NOT NULL,
                peak_speed INTEGER NOT NULL DEFAULT 0,
                meta_json TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status);
            CREATE INDEX IF NOT EXISTS idx_downloads_url ON downloads(url);
            CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at);

            CREATE TABLE IF NOT EXISTS download_segments (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                download_id TEXT NOT NULL,
                idx INTEGER NOT NULL,
                start_byte INTEGER NOT NULL,
                end_byte INTEGER NOT NULL,
                downloaded INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'pending',
                UNIQUE(download_id, idx)
            );
            CREATE INDEX IF NOT EXISTS idx_segments_download ON download_segments(download_id);

            CREATE TABLE IF NOT EXISTS download_categories (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                extensions TEXT NOT NULL DEFAULT '[]',
                directory TEXT,
                builtin INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS download_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                download_id TEXT,
                event TEXT NOT NULL,
                detail TEXT,
                at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_history_at ON download_history(at);

            CREATE TABLE IF NOT EXISTS download_queue (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                download_id TEXT NOT NULL UNIQUE,
                position INTEGER NOT NULL,
                added_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS scheduler_tasks (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                at TEXT,
                start_time TEXT,
                end_time TEXT,
                speed_limit INTEGER,
                next_run TEXT,
                last_run TEXT,
                payload TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS application_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS browser_integrations (
                id TEXT PRIMARY KEY,
                browser TEXT NOT NULL UNIQUE,
                extension_id TEXT,
                native_host_registered INTEGER NOT NULL DEFAULT 0,
                enabled INTEGER NOT NULL DEFAULT 1,
                last_seen TEXT
            );

            CREATE TABLE IF NOT EXISTS download_metadata (
                download_id TEXT NOT NULL,
                key TEXT NOT NULL,
                value TEXT,
                PRIMARY KEY(download_id, key)
            );
            "#,
        )?;
        drop(conn);
        self.seed_categories()?;
        Ok(())
    }

    fn seed_categories(&self) -> Result<()> {
        let builtins: &[(&str, &str, &[&str])] = &[
            (
                "Videos",
                "Videos",
                &[
                    "mp4", "mkv", "webm", "mov", "avi", "m4v", "flv", "ts", "mpg", "mpeg", "wmv",
                ],
            ),
            (
                "Music",
                "Music",
                &["mp3", "aac", "wav", "flac", "ogg", "m4a", "opus", "wma"],
            ),
            (
                "Images",
                "Images",
                &[
                    "jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "avif", "ico", "tiff",
                ],
            ),
            (
                "Documents",
                "Documents",
                &[
                    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "epub",
                    "rtf", "odt",
                ],
            ),
            (
                "Software",
                "Software",
                &[
                    "exe", "msi", "msix", "appx", "apk", "dmg", "deb", "rpm", "jar",
                ],
            ),
            (
                "Archives",
                "Archives",
                &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst", "iso"],
            ),
            ("Other", "Other", &[]),
        ];
        let conn = self.conn.lock();
        for (name, _, exts) in builtins {
            let exists: Option<String> = conn
                .query_row(
                    "SELECT id FROM download_categories WHERE name = ?1",
                    params![name],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                let exts_json = serde_json::to_string(exts).unwrap_or_else(|_| "[]".into());
                conn.execute(
                    "INSERT INTO download_categories (id, name, extensions, directory, builtin) VALUES (?1, ?2, ?3, NULL, 1)",
                    params![uuid::Uuid::new_v4().to_string(), name, exts_json],
                )?;
            }
        }
        Ok(())
    }

    pub fn save_download(&self, d: &Download) -> Result<()> {
        let meta = d
            .meta
            .as_ref()
            .map(|m| serde_json::to_string(m).unwrap_or_default());
        let conn = self.conn.lock();
        conn.execute(
            r#"INSERT INTO downloads (id, url, final_url, filename, directory, file_path, temp_path, category, kind, status, total_bytes, downloaded_bytes, resumable, connections, active_connections, priority, speed_limit, max_connections, mime_type, etag, last_modified, checksum_algorithm, checksum_expected, checksum_actual, error, retry_count, created_at, started_at, completed_at, updated_at, peak_speed, meta_json)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32)
            ON CONFLICT(id) DO UPDATE SET
                url=excluded.url, final_url=excluded.final_url, filename=excluded.filename,
                directory=excluded.directory, file_path=excluded.file_path, temp_path=excluded.temp_path,
                category=excluded.category, kind=excluded.kind, status=excluded.status,
                total_bytes=excluded.total_bytes, downloaded_bytes=excluded.downloaded_bytes,
                resumable=excluded.resumable, connections=excluded.connections,
                active_connections=excluded.active_connections, priority=excluded.priority,
                speed_limit=excluded.speed_limit, max_connections=excluded.max_connections,
                mime_type=excluded.mime_type, etag=excluded.etag, last_modified=excluded.last_modified,
                checksum_algorithm=excluded.checksum_algorithm, checksum_expected=excluded.checksum_expected,
                checksum_actual=excluded.checksum_actual, error=excluded.error, retry_count=excluded.retry_count,
                started_at=excluded.started_at, completed_at=excluded.completed_at,
                updated_at=excluded.updated_at, peak_speed=excluded.peak_speed, meta_json=excluded.meta_json"#,
            params![
                d.id,
                d.url,
                d.final_url,
                d.filename,
                d.directory,
                d.file_path,
                d.temp_path,
                d.category,
                d.kind.as_str(),
                d.status.as_str(),
                d.total_bytes as i64,
                d.downloaded_bytes as i64,
                d.resumable as i64,
                d.connections as i64,
                d.active_connections as i64,
                d.priority,
                d.speed_limit.map(|v| v as i64),
                d.max_connections.map(|v| v as i64),
                d.mime_type,
                d.etag,
                d.last_modified,
                d.checksum_algorithm,
                d.checksum_expected,
                d.checksum_actual,
                d.error,
                d.retry_count as i64,
                d.created_at,
                d.started_at,
                d.completed_at,
                d.updated_at,
                d.peak_speed as i64,
                meta,
            ],
        )?;
        Ok(())
    }

    fn row_to_download(row: &Row<'_>) -> rusqlite::Result<Download> {
        let meta_json: Option<String> = row.get(31)?;
        Ok(Download {
            id: row.get(0)?,
            url: row.get(1)?,
            final_url: row.get(2)?,
            filename: row.get(3)?,
            directory: row.get(4)?,
            file_path: row.get(5)?,
            temp_path: row.get(6)?,
            category: row.get(7)?,
            kind: DownloadKind::parse(&row.get::<_, String>(8)?),
            status: DownloadStatus::parse(&row.get::<_, String>(9)?),
            total_bytes: row.get::<_, i64>(10)?.max(0) as u64,
            downloaded_bytes: row.get::<_, i64>(11)?.max(0) as u64,
            resumable: row.get::<_, i64>(12)? != 0,
            connections: row.get::<_, i64>(13)?.max(1) as u16,
            active_connections: row.get::<_, i64>(14)?.max(0) as u16,
            priority: row.get(15)?,
            speed_limit: row.get::<_, Option<i64>>(16)?.map(|v| v.max(0) as u64),
            max_connections: row.get::<_, Option<i64>>(17)?.map(|v| v.max(1) as u16),
            mime_type: row.get(18)?,
            etag: row.get(19)?,
            last_modified: row.get(20)?,
            checksum_algorithm: row.get(21)?,
            checksum_expected: row.get(22)?,
            checksum_actual: row.get(23)?,
            error: row.get(24)?,
            retry_count: row.get::<_, i64>(25)?.max(0) as u32,
            created_at: row.get(26)?,
            started_at: row.get(27)?,
            completed_at: row.get(28)?,
            updated_at: row.get(29)?,
            peak_speed: row.get::<_, i64>(30)?.max(0) as u64,
            meta: meta_json.and_then(|m| serde_json::from_str(&m).ok()),
        })
    }

    pub fn get_download(&self, id: &str) -> Result<Option<Download>> {
        let conn = self.conn.lock();
        let sql = format!("SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE id = ?1");
        let dl = conn
            .query_row(&sql, params![id], Self::row_to_download)
            .optional()?;
        Ok(dl)
    }

    pub fn find_active_by_url(&self, url: &str) -> Result<Option<Download>> {
        let conn = self.conn.lock();
        let sql = format!(
            "SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE url = ?1 AND status IN ('queued','downloading','seeding','paused') ORDER BY created_at DESC LIMIT 1"
        );
        let dl = conn
            .query_row(&sql, params![url], Self::row_to_download)
            .optional()?;
        Ok(dl)
    }

    pub fn list_downloads(
        &self,
        status: Option<&str>,
        category: Option<&str>,
    ) -> Result<Vec<Download>> {
        let conn = self.conn.lock();
        let mut sql = format!("SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE 1=1");
        let mut args: Vec<String> = Vec::new();
        if let Some(s) = status {
            if s == "active" {
                sql.push_str(" AND status IN ('queued','downloading','seeding','paused')");
            } else {
                sql.push_str(" AND status = ?");
                args.push(s.to_string());
            }
        }
        if let Some(c) = category {
            sql.push_str(" AND category = ?");
            args.push(c.to_string());
        }
        sql.push_str(" ORDER BY CASE status WHEN 'downloading' THEN 0 WHEN 'seeding' THEN 1 WHEN 'queued' THEN 2 WHEN 'paused' THEN 3 WHEN 'failed' THEN 4 ELSE 5 END, priority DESC, created_at DESC");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(
                rusqlite::params_from_iter(args.iter()),
                Self::row_to_download,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn delete_download(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM download_segments WHERE download_id = ?1",
            params![id],
        )?;
        conn.execute(
            "DELETE FROM download_queue WHERE download_id = ?1",
            params![id],
        )?;
        conn.execute(
            "DELETE FROM download_metadata WHERE download_id = ?1",
            params![id],
        )?;
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn enqueue(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        let pos: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), 0) + 1 FROM download_queue",
                [],
                |r| r.get(0),
            )
            .unwrap_or(1);
        conn.execute(
            "INSERT INTO download_queue (download_id, position, added_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(download_id) DO NOTHING",
            params![id, pos, crate::util::now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn dequeue(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM download_queue WHERE download_id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn next_queued(&self, limit: usize) -> Result<Vec<Download>> {
        let conn = self.conn.lock();
        let sql = format!(
            "SELECT {} FROM downloads d JOIN download_queue q ON q.download_id = d.id
             WHERE d.status = 'queued' ORDER BY d.priority DESC, q.position ASC LIMIT ?1",
            DOWNLOAD_COLUMNS
                .split(", ")
                .map(|c| format!("d.{c}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![limit as i64], Self::row_to_download)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn mark_interrupted(&self, resume: bool) -> Result<Vec<Download>> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE downloads SET status = ?1, active_connections = 0, updated_at = ?2 WHERE status IN ('downloading','seeding')",
            params![
                if resume { "queued" } else { "paused" },
                crate::util::now_rfc3339()
            ],
        )?;
        drop(conn);
        let active = self.list_downloads(Some("active"), None)?;
        for dl in &active {
            if dl.status == DownloadStatus::Queued {
                self.enqueue(&dl.id)?;
            }
        }
        Ok(active)
    }

    pub fn save_segment(&self, seg: &Segment) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO download_segments (download_id, idx, start_byte, end_byte, downloaded, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(download_id, idx) DO UPDATE SET downloaded=excluded.downloaded, status=excluded.status, end_byte=excluded.end_byte",
            params![
                seg.download_id,
                seg.idx as i64,
                seg.start as i64,
                seg.end as i64,
                seg.downloaded as i64,
                seg.status
            ],
        )?;
        Ok(())
    }

    pub fn segments(&self, download_id: &str) -> Result<Vec<Segment>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, download_id, idx, start_byte, end_byte, downloaded, status FROM download_segments WHERE download_id = ?1 ORDER BY idx ASC",
        )?;
        let rows = stmt
            .query_map(params![download_id], |row| {
                Ok(Segment {
                    id: row.get(0)?,
                    download_id: row.get(1)?,
                    idx: row.get::<_, i64>(2)?.max(0) as u32,
                    start: row.get::<_, i64>(3)?.max(0) as u64,
                    end: row.get::<_, i64>(4)?.max(0) as u64,
                    downloaded: row.get::<_, i64>(5)?.max(0) as u64,
                    status: row.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn delete_segments(&self, download_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM download_segments WHERE download_id = ?1",
            params![download_id],
        )?;
        Ok(())
    }

    pub fn update_segment_progress(
        &self,
        download_id: &str,
        idx: u32,
        downloaded: u64,
    ) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE download_segments SET downloaded = ?1, status = 'progress' WHERE download_id = ?2 AND idx = ?3",
            params![downloaded as i64, download_id, idx as i64],
        )?;
        Ok(())
    }

    pub fn log_event(
        &self,
        download_id: Option<&str>,
        event: &str,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO download_history (download_id, event, detail, at) VALUES (?1, ?2, ?3, ?4)",
            params![download_id, event, detail, crate::util::now_rfc3339()],
        )?;
        conn.execute(
            "DELETE FROM download_history WHERE id NOT IN (SELECT id FROM download_history ORDER BY id DESC LIMIT 2000)",
            [],
        )?;
        Ok(())
    }

    pub fn history(&self, limit: usize) -> Result<Vec<HistoryEvent>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, download_id, event, detail, at FROM download_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(HistoryEvent {
                    id: row.get(0)?,
                    download_id: row.get(1)?,
                    event: row.get(2)?,
                    detail: row.get(3)?,
                    at: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM download_history", [])?;
        Ok(())
    }

    pub fn counts(&self) -> Result<(u64, u64, u64, u64, u64)> {
        let conn = self.conn.lock();
        let completed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM downloads WHERE status = 'completed'",
            [],
            |r| r.get(0),
        )?;
        let active: i64 = conn.query_row(
            "SELECT COUNT(*) FROM downloads WHERE status IN ('queued','downloading','seeding','paused')",
            [],
            |r| r.get(0),
        )?;
        let failed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM downloads WHERE status = 'failed'",
            [],
            |r| r.get(0),
        )?;
        let total_files: i64 =
            conn.query_row("SELECT COUNT(*) FROM downloads", [], |r| r.get(0))?;
        let total_bytes: i64 = conn.query_row(
            "SELECT COALESCE(SUM(total_bytes),0) FROM downloads WHERE status = 'completed'",
            [],
            |r| r.get(0),
        )?;
        Ok((
            completed.max(0) as u64,
            active.max(0) as u64,
            failed.max(0) as u64,
            total_files.max(0) as u64,
            total_bytes.max(0) as u64,
        ))
    }

    pub fn update_progress(
        &self,
        id: &str,
        downloaded: u64,
        total: u64,
        active_connections: u16,
        peak_speed: u64,
    ) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE downloads SET downloaded_bytes = ?1, total_bytes = MAX(total_bytes, ?2), active_connections = ?3, peak_speed = MAX(peak_speed, ?4) WHERE id = ?5",
            params![
                downloaded as i64,
                total as i64,
                active_connections as i64,
                peak_speed as i64,
                id
            ],
        )?;
        Ok(())
    }

    pub fn set_speed_limit(&self, id: &str, limit: Option<u64>) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE downloads SET speed_limit = ?1 WHERE id = ?2",
            params![limit.map(|v| v as i64), id],
        )?;
        Ok(())
    }

    pub fn set_priority(&self, id: &str, priority: i32) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE downloads SET priority = ?1 WHERE id = ?2",
            params![priority, id],
        )?;
        Ok(())
    }

    pub fn list_running(&self) -> Result<Vec<Download>> {
        let conn = self.conn.lock();
        let sql = format!("SELECT {DOWNLOAD_COLUMNS} FROM downloads WHERE status = 'downloading'");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], Self::row_to_download)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_settings(&self) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let value = conn
            .query_row(
                "SELECT value FROM application_settings WHERE key = 'app'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(value)
    }

    pub fn set_settings(&self, json: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO application_settings (key, value) VALUES ('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn get_app_flag(&self, key: &str) -> Result<bool> {
        let conn = self.conn.lock();
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM application_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(value.as_deref() == Some("1"))
    }

    pub fn set_app_flag(&self, key: &str, enabled: bool) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO application_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, if enabled { "1" } else { "0" }],
        )?;
        Ok(())
    }

    pub fn set_meta(&self, download_id: &str, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO download_metadata (download_id, key, value) VALUES (?1,?2,?3)
             ON CONFLICT(download_id, key) DO UPDATE SET value = excluded.value",
            params![download_id, key, value],
        )?;
        Ok(())
    }

    pub fn get_meta(&self, download_id: &str, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let value = conn
            .query_row(
                "SELECT value FROM download_metadata WHERE download_id = ?1 AND key = ?2",
                params![download_id, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(value)
    }

    pub fn list_categories(&self) -> Result<Vec<Category>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, extensions, directory, builtin FROM download_categories ORDER BY builtin DESC, name ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                let exts: String = row.get(2)?;
                Ok(Category {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    extensions: serde_json::from_str(&exts).unwrap_or_default(),
                    directory: row.get(3)?,
                    builtin: row.get::<_, i64>(4)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn upsert_category(&self, cat: &Category) -> Result<()> {
        let conn = self.conn.lock();
        let exts = serde_json::to_string(&cat.extensions).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "INSERT INTO download_categories (id, name, extensions, directory, builtin) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, extensions=excluded.extensions, directory=excluded.directory",
            params![cat.id, cat.name, exts, cat.directory, cat.builtin as i64],
        )?;
        Ok(())
    }

    pub fn delete_category(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM download_categories WHERE id = ?1 AND builtin = 0",
            params![id],
        )?;
        Ok(())
    }

    pub fn list_scheduler(&self) -> Result<Vec<SchedulerTask>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, kind, enabled, at, start_time, end_time, speed_limit, next_run, last_run, payload, created_at FROM scheduler_tasks ORDER BY created_at ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                let payload: String = row.get(10)?;
                Ok(SchedulerTask {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    kind: SchedulerKind::parse(&row.get::<_, String>(2)?),
                    enabled: row.get::<_, i64>(3)? != 0,
                    at: row.get(4)?,
                    start_time: row.get(5)?,
                    end_time: row.get(6)?,
                    speed_limit: row.get::<_, Option<i64>>(7)?.map(|v| v.max(0) as u64),
                    next_run: row.get(8)?,
                    last_run: row.get(9)?,
                    payload: serde_json::from_str(&payload).unwrap_or_default(),
                    created_at: row.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn upsert_scheduler(&self, task: &SchedulerTask) -> Result<()> {
        let conn = self.conn.lock();
        let payload = serde_json::to_string(&task.payload).unwrap_or_else(|_| "{}".into());
        conn.execute(
            "INSERT INTO scheduler_tasks (id, name, kind, enabled, at, start_time, end_time, speed_limit, next_run, last_run, payload, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind, enabled=excluded.enabled,
               at=excluded.at, start_time=excluded.start_time, end_time=excluded.end_time,
               speed_limit=excluded.speed_limit, next_run=excluded.next_run, last_run=excluded.last_run,
               payload=excluded.payload",
            params![
                task.id,
                task.name,
                task.kind.as_str(),
                task.enabled as i64,
                task.at,
                task.start_time,
                task.end_time,
                task.speed_limit.map(|v| v as i64),
                task.next_run,
                task.last_run,
                payload,
                task.created_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_scheduler(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM scheduler_tasks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_browsers(&self) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, browser, extension_id, native_host_registered, enabled, last_seen FROM browser_integrations ORDER BY browser ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "browser": row.get::<_, String>(1)?,
                    "extensionId": row.get::<_, Option<String>>(2)?,
                    "nativeHostRegistered": row.get::<_, i64>(3)? != 0,
                    "enabled": row.get::<_, i64>(4)? != 0,
                    "lastSeen": row.get::<_, Option<String>>(5)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn upsert_browser(
        &self,
        browser: &str,
        extension_id: Option<&str>,
        registered: bool,
    ) -> Result<()> {
        let conn = self.conn.lock();
        let id: Option<String> = conn
            .query_row(
                "SELECT id FROM browser_integrations WHERE browser = ?1",
                params![browser],
                |r| r.get(0),
            )
            .optional()?;
        match id {
            Some(id) => {
                conn.execute(
                    "UPDATE browser_integrations SET native_host_registered = ?1, extension_id = COALESCE(?2, extension_id), last_seen = ?3 WHERE id = ?4",
                    params![registered as i64, extension_id, crate::util::now_rfc3339(), id],
                )?;
            }
            None => {
                conn.execute(
                    "INSERT INTO browser_integrations (id, browser, extension_id, native_host_registered, enabled, last_seen) VALUES (?1,?2,?3,?4,1,?5)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        browser,
                        extension_id,
                        registered as i64,
                        crate::util::now_rfc3339()
                    ],
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str, status: DownloadStatus) -> Download {
        Download {
            id: id.into(),
            url: format!("https://example.com/{id}.zip"),
            final_url: None,
            filename: format!("{id}.zip"),
            directory: "C:\\Downloads".into(),
            file_path: Some(format!("C:\\Downloads\\{id}.zip")),
            temp_path: Some(format!("C:\\Downloads\\{id}.zip.fdmxpart")),
            category: "Archives".into(),
            kind: DownloadKind::Http,
            status,
            total_bytes: 1000,
            downloaded_bytes: 100,
            resumable: true,
            connections: 4,
            active_connections: 0,
            priority: 1,
            speed_limit: None,
            max_connections: Some(8),
            mime_type: Some("application/zip".into()),
            etag: None,
            last_modified: None,
            checksum_algorithm: None,
            checksum_expected: None,
            checksum_actual: None,
            error: None,
            retry_count: 0,
            created_at: crate::util::now_rfc3339(),
            started_at: None,
            completed_at: None,
            updated_at: crate::util::now_rfc3339(),
            peak_speed: 0,
            meta: None,
        }
    }

    #[test]
    fn saves_and_loads_downloads() {
        let db = Db::open_in_memory().unwrap();
        let dl = sample("a", DownloadStatus::Queued);
        db.save_download(&dl).unwrap();
        let loaded = db.get_download("a").unwrap().unwrap();
        assert_eq!(loaded.filename, "a.zip");
        assert_eq!(loaded.status, DownloadStatus::Queued);
        assert_eq!(loaded.total_bytes, 1000);
        assert!(loaded.resumable);
        assert_eq!(loaded.connections, 4);
    }

    #[test]
    fn recovery_marks_downloading_as_queued() {
        let db = Db::open_in_memory().unwrap();
        db.save_download(&sample("a", DownloadStatus::Downloading))
            .unwrap();
        db.save_download(&sample("b", DownloadStatus::Completed))
            .unwrap();
        db.save_download(&sample("c", DownloadStatus::Downloading))
            .unwrap();
        db.save_download(&sample("d", DownloadStatus::Seeding))
            .unwrap();
        let interrupted = db.mark_interrupted(true).unwrap();
        assert_eq!(interrupted.len(), 3);
        let a = db.get_download("a").unwrap().unwrap();
        assert_eq!(a.status, DownloadStatus::Queued);
        let b = db.get_download("b").unwrap().unwrap();
        assert_eq!(b.status, DownloadStatus::Completed);
        let d = db.get_download("d").unwrap().unwrap();
        assert_eq!(d.status, DownloadStatus::Queued);
    }

    #[test]
    fn queue_is_ordered_by_priority() {
        let db = Db::open_in_memory().unwrap();
        for (id, priority) in [("low", 0), ("high", 10), ("mid", 5)] {
            let mut dl = sample(id, DownloadStatus::Queued);
            dl.priority = priority;
            db.save_download(&dl).unwrap();
            db.enqueue(id).unwrap();
        }
        let next = db.next_queued(3).unwrap();
        assert_eq!(next[0].id, "high");
        assert_eq!(next[1].id, "mid");
        assert_eq!(next[2].id, "low");
    }

    #[test]
    fn duplicate_detection_checks_active_status() {
        let db = Db::open_in_memory().unwrap();
        let dl = sample("a", DownloadStatus::Downloading);
        db.save_download(&dl).unwrap();
        assert!(db.find_active_by_url(&dl.url).unwrap().is_some());
        let mut done = dl.clone();
        done.id = "b".into();
        done.status = DownloadStatus::Completed;
        db.save_download(&done).unwrap();
        assert!(db.find_active_by_url(&done.url).unwrap().is_some());
    }

    #[test]
    fn segments_persist_progress() {
        let db = Db::open_in_memory().unwrap();
        let seg = Segment {
            id: 0,
            download_id: "a".into(),
            idx: 0,
            start: 0,
            end: 999,
            downloaded: 0,
            status: "pending".into(),
        };
        db.save_segment(&seg).unwrap();
        db.update_segment_progress("a", 0, 500).unwrap();
        let segs = db.segments("a").unwrap();
        assert_eq!(segs[0].downloaded, 500);
        assert_eq!(segs[0].len(), 1000);
    }

    #[test]
    fn categories_are_seeded() {
        let db = Db::open_in_memory().unwrap();
        let cats = db.list_categories().unwrap();
        assert!(cats.iter().any(|c| c.name == "Videos" && c.builtin));
        assert!(cats.iter().any(|c| c.name == "Music"));
    }

    #[test]
    fn scheduler_crud_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let task = SchedulerTask {
            id: "t1".into(),
            name: "Night start".into(),
            kind: SchedulerKind::DailyWindow,
            enabled: true,
            at: None,
            start_time: Some("01:00".into()),
            end_time: Some("06:00".into()),
            speed_limit: Some(1_000_000),
            next_run: None,
            last_run: None,
            payload: Default::default(),
            created_at: crate::util::now_rfc3339(),
        };
        db.upsert_scheduler(&task).unwrap();
        let list = db.list_scheduler().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].speed_limit, Some(1_000_000));
        db.delete_scheduler("t1").unwrap();
        assert!(db.list_scheduler().unwrap().is_empty());
    }
}
