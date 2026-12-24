//! Storage and sync rules. Synchronous; the HTTP layer calls it via `spawn_blocking`.
//! All writes go through one mutex, so uploads are processed strictly one after another.

use crate::merge::{Labels, merge3};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use osynced_proto::{Change, ChangesResponse, DeleteResponse, PutResponse, Revision, is_ignored, is_text_path};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PAGE: u64 = 500;
const RATE_WINDOW: Duration = Duration::from_secs(60);
const RATE_MAX: usize = 60;

#[derive(Debug)]
pub enum Error {
    BadRequest(String),
    Unauthorized,
    Forbidden,
    NotFound,
    TooManyRequests,
    Internal(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadRequest(m) => write!(f, "bad request: {m}"),
            Error::Unauthorized => write!(f, "unauthorized"),
            Error::Forbidden => write!(f, "forbidden"),
            Error::NotFound => write!(f, "not found"),
            Error::TooManyRequests => write!(f, "too many writes to this file, slow down"),
            Error::Internal(m) => write!(f, "internal error: {m}"),
        }
    }
}

impl<E: std::error::Error> From<E> for Error {
    fn from(e: E) -> Self {
        Error::Internal(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SearchMode {
    /// Only file names are searchable.
    Off = 0,
    /// A plain copy of each note's text; exact substring search.
    Text = 1,
    /// Text plus an FTS5 word index (ranked word-prefix search).
    Index = 2,
}

impl std::str::FromStr for SearchMode {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, String> {
        match s {
            "off" => Ok(SearchMode::Off),
            "text" => Ok(SearchMode::Text),
            "index" => Ok(SearchMode::Index),
            _ => Err(format!("search mode must be off, text or index (got {s})")),
        }
    }
}

impl SearchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SearchMode::Off => "off",
            SearchMode::Text => "text",
            SearchMode::Index => "index",
        }
    }
}

pub const DEFAULT_KEEP_DAYS: u32 = 40;

pub struct Store {
    /// Current SearchMode as u8 (changeable at runtime from the web UI).
    search: std::sync::atomic::AtomicU8,
    /// Set by OSYNCED_SEARCH / --search: the web UI can't change it.
    search_fixed: bool,
    /// From OSYNCED_KEEP_DAYS / --keep-days; when set, the web UI can't change it.
    keep_days_fixed: Option<u32>,
    db: Mutex<Connection>,
    blobs: PathBuf,
    auto_merge: bool,
    rate: Mutex<HashMap<(String, String, String), VecDeque<Instant>>>,
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

impl Store {
    pub fn open(dir: &Path, auto_merge: bool) -> Result<Self> {
        std::fs::create_dir_all(dir.join("blobs"))?;
        let db = Connection::open(dir.join("osync.db"))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS devices (
               id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE,
               token_hash TEXT NOT NULL UNIQUE, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS files (
               vault TEXT NOT NULL, path TEXT NOT NULL, rev INTEGER NOT NULL,
               hash TEXT, size INTEGER NOT NULL, seq INTEGER NOT NULL,
               PRIMARY KEY (vault, path));
             CREATE INDEX IF NOT EXISTS files_seq ON files (vault, seq);
             CREATE TABLE IF NOT EXISTS revisions (
               seq INTEGER PRIMARY KEY AUTOINCREMENT, vault TEXT NOT NULL, path TEXT NOT NULL,
               rev INTEGER NOT NULL, hash TEXT, base_rev INTEGER NOT NULL, device TEXT NOT NULL,
               merged INTEGER NOT NULL, created_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS revisions_path ON revisions (vault, path, rev);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS vaults (name TEXT PRIMARY KEY, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS templates (
               vault TEXT PRIMARY KEY, hash TEXT NOT NULL, files INTEGER NOT NULL, size INTEGER NOT NULL,
               device TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS texts (
               vault TEXT NOT NULL, path TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY (vault, path));
             CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(
               vault UNINDEXED, path, body, tokenize = 'unicode61 remove_diacritics 2');",
        )?;
        // Migration: last_seen for devices (added after v0.1).
        let has_last_seen: bool =
            db.query_row("SELECT COUNT(*) FROM pragma_table_info('devices') WHERE name = 'last_seen'", [], |r| {
                r.get(0)
            })?;
        if !has_last_seen {
            db.execute_batch("ALTER TABLE devices ADD COLUMN last_seen INTEGER")?;
        }
        let has_note: bool =
            db.query_row("SELECT COUNT(*) FROM pragma_table_info('revisions') WHERE name = 'note'", [], |r| r.get(0))?;
        if !has_note {
            db.execute_batch("ALTER TABLE revisions ADD COLUMN note TEXT")?;
        }
        Ok(Store {
            db: Mutex::new(db),
            blobs: dir.join("blobs"),
            auto_merge,
            rate: Mutex::new(HashMap::new()),
            search: std::sync::atomic::AtomicU8::new(SearchMode::Off as u8),
            search_fixed: false,
            keep_days_fixed: None,
        })
    }

    /// Content search fixed by configuration (OSYNCED_SEARCH). Builds or drops the stored text /
    /// index so it matches `mode` (only `serve` calls this; admin commands leave it alone).
    pub fn with_search(mut self, mode: SearchMode) -> Result<Self> {
        self.search_fixed = true;
        self.apply_search(mode)?;
        Ok(self)
    }

    /// Content search as chosen in the web UI (default: text).
    pub fn with_search_from_settings(self) -> Result<Self> {
        let saved: Option<String> = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = 'search_mode'", [], |r| r.get(0))
            .optional()?;
        let mode = saved.and_then(|v| v.parse().ok()).unwrap_or(SearchMode::Text);
        self.apply_search(mode)?;
        Ok(self)
    }

    /// (current mode, fixed by configuration?)
    pub fn search_settings(&self) -> (SearchMode, bool) {
        (self.search_mode(), self.search_fixed)
    }

    /// Change the search mode from the web UI; builds or drops text / index right away.
    pub fn set_search_mode(&self, mode: SearchMode) -> Result<()> {
        if self.search_fixed {
            return Err(Error::BadRequest("Set by OSYNCED_SEARCH on the server and can't be changed here".into()));
        }
        self.db.lock().unwrap().execute(
            "INSERT INTO settings (key, value) VALUES ('search_mode', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            [mode.as_str()],
        )?;
        self.apply_search(mode)
    }

    pub fn with_keep_days_fixed(mut self, days: Option<u32>) -> Self {
        self.keep_days_fixed = days;
        self
    }

    /// Effective retention: the fixed value from the environment, else the one set in the web UI.
    pub fn keep_days(&self) -> Result<(u32, bool)> {
        if let Some(d) = self.keep_days_fixed {
            return Ok((d, true));
        }
        let v: Option<String> = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = 'keep_days'", [], |r| r.get(0))
            .optional()?;
        Ok((v.and_then(|v| v.parse().ok()).unwrap_or(DEFAULT_KEEP_DAYS), false))
    }

    pub fn set_keep_days(&self, days: u32) -> Result<()> {
        if self.keep_days_fixed.is_some() {
            return Err(Error::BadRequest("Set by OSYNCED_KEEP_DAYS on the server and can't be changed here".into()));
        }
        if !(1..=3650).contains(&days) {
            return Err(Error::BadRequest("Please use 1 to 3650 days".into()));
        }
        self.db.lock().unwrap().execute(
            "INSERT INTO settings (key, value) VALUES ('keep_days', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            [days.to_string()],
        )?;
        Ok(())
    }

    /// Prune with the effective retention.
    pub fn prune_now(&self) -> Result<(usize, usize)> {
        let (days, _) = self.keep_days()?;
        self.prune(days, now())
    }

    pub fn search_mode(&self) -> SearchMode {
        match self.search.load(std::sync::atomic::Ordering::SeqCst) {
            2 => SearchMode::Index,
            1 => SearchMode::Text,
            _ => SearchMode::Off,
        }
    }

    /// Write a consistent copy of the database to `<dir>/backup/osync.db` (for file-level backups
    /// like restic/k8up, which may otherwise catch the live WAL database mid-write).
    pub fn snapshot(&self, dir: &Path) -> Result<()> {
        let bdir = dir.join("backup");
        std::fs::create_dir_all(&bdir)?;
        let tmp = bdir.join("osync.db.tmp");
        let _ = std::fs::remove_file(&tmp);
        self.db.lock().unwrap().execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
        std::fs::rename(&tmp, bdir.join("osync.db"))?;
        Ok(())
    }

    /// Delete revisions older than `keep_days` (the current revision of every file always stays),
    /// then blobs nothing points to any more. Returns (revisions, blobs) removed.
    pub fn prune(&self, keep_days: u32, now_ts: i64) -> Result<(usize, usize)> {
        let cutoff = now_ts - i64::from(keep_days) * 86400;
        let (revs, keep): (usize, std::collections::HashSet<String>) = {
            let db = self.db.lock().unwrap();
            let revs = db.execute(
                "DELETE FROM revisions WHERE created_at < ?1 AND seq NOT IN (SELECT seq FROM files)",
                [cutoff],
            )?;
            let mut st =
                db.prepare("SELECT hash FROM revisions WHERE hash IS NOT NULL UNION SELECT hash FROM templates")?;
            let keep = st.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<_, _>>()?;
            (revs, keep)
        };
        // Blobs are written before their revision row exists; leave young ones alone.
        let young = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let mut blobs = 0;
        for dir in std::fs::read_dir(&self.blobs)? {
            let dir = dir?.path();
            if !dir.is_dir() {
                continue;
            }
            for f in std::fs::read_dir(&dir)? {
                let f = f?;
                let name = f.file_name().to_string_lossy().to_string();
                if keep.contains(&name) {
                    continue;
                }
                let old = f.metadata().and_then(|m| m.modified()).map(|t| t < young).unwrap_or(false);
                if old && std::fs::remove_file(f.path()).is_ok() {
                    blobs += 1;
                }
            }
        }
        Ok((revs, blobs))
    }

    /// Switch to `mode` and build/drop stored text and index accordingly. Holds the database lock
    /// throughout, so no upload can slip in between switching and (re)building.
    fn apply_search(&self, mode: SearchMode) -> Result<()> {
        let mut db = self.db.lock().unwrap();
        self.search.store(mode as u8, std::sync::atomic::Ordering::SeqCst);
        let flag = |db: &Connection, key: &str| -> Result<bool> {
            Ok(db.query_row("SELECT COUNT(*) FROM settings WHERE key = ?1", [key], |r| r.get(0))?)
        };
        let want_text = mode != SearchMode::Off;
        let want_index = mode == SearchMode::Index;
        if !want_index && flag(&db, "search_v1")? {
            db.execute("DELETE FROM search", [])?;
            db.execute("DELETE FROM settings WHERE key = 'search_v1'", [])?;
            tracing::info!("search index dropped (search mode {})", mode.as_str());
        }
        if !want_text && flag(&db, "texts_v1")? {
            db.execute("DELETE FROM texts", [])?;
            db.execute("DELETE FROM settings WHERE key = 'texts_v1'", [])?;
            tracing::info!("stored texts dropped (search off)");
        }
        if want_text && !flag(&db, "texts_v1")? {
            let tx = db.transaction()?;
            let rows: Vec<(String, String, String)> = {
                let mut st = tx.prepare("SELECT vault, path, hash FROM files WHERE hash IS NOT NULL")?;
                st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?
            };
            tx.execute("DELETE FROM texts", [])?;
            let mut n = 0;
            for (vault, path, hash) in rows {
                if !is_text_path(&path) {
                    continue;
                }
                if let Ok(text) = String::from_utf8(self.get_blob(&hash).unwrap_or_default()) {
                    tx.execute(
                        "INSERT INTO texts (vault, path, body) VALUES (?1, ?2, ?3)",
                        params![vault, path, text],
                    )?;
                    n += 1;
                }
            }
            tx.execute("INSERT INTO settings (key, value) VALUES ('texts_v1', '1')", [])?;
            tx.commit()?;
            tracing::info!("stored text of {n} files for search");
        }
        if want_index && !flag(&db, "search_v1")? {
            db.execute("DELETE FROM search", [])?;
            let n = db.execute("INSERT INTO search (vault, path, body) SELECT vault, path, body FROM texts", [])?;
            db.execute("INSERT INTO settings (key, value) VALUES ('search_v1', '1')", [])?;
            tracing::info!("search index built for {n} files");
        }
        Ok(())
    }

    // ---- devices -------------------------------------------------------------------------

    /// Creates a device and returns its token (shown once, only the hash is stored).
    pub fn add_device(&self, name: &str) -> Result<String> {
        let token = hex::encode(rand::random::<[u8; 32]>());
        self.db.lock().unwrap().execute(
            "INSERT INTO devices (name, token_hash, created_at) VALUES (?1, ?2, ?3)",
            params![name, sha256_hex(token.as_bytes()), now()],
        )?;
        Ok(token)
    }

    pub fn remove_device(&self, name: &str) -> Result<bool> {
        Ok(self.db.lock().unwrap().execute("DELETE FROM devices WHERE name = ?1", [name])? > 0)
    }

    pub fn list_devices(&self) -> Result<Vec<DeviceInfo>> {
        let db = self.db.lock().unwrap();
        let mut st = db.prepare(
            "SELECT d.name, d.created_at, d.last_seen,
                    (SELECT COUNT(*) FROM revisions r WHERE r.device = d.name)
             FROM devices d ORDER BY d.name",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(DeviceInfo { name: r.get(0)?, created_at: r.get(1)?, last_seen: r.get(2)?, changes: r.get(3)? })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn device_for_token(&self, token: &str) -> Result<String> {
        let db = self.db.lock().unwrap();
        let (name, last_seen): (String, Option<i64>) = db
            .query_row(
                "SELECT name, last_seen FROM devices WHERE token_hash = ?1",
                [sha256_hex(token.as_bytes())],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(Error::Unauthorized)?;
        if last_seen.is_none_or(|t| now() - t > 60) {
            db.execute("UPDATE devices SET last_seen = ?1 WHERE name = ?2", params![now(), name])?;
        }
        Ok(name)
    }

    // ---- admin password ------------------------------------------------------------------

    /// Make sure an admin password exists. `env` (if set) always wins.
    /// Returns a newly generated password if one had to be created (show it once!).
    pub fn ensure_admin(&self, env: Option<&str>) -> Result<Option<String>> {
        if let Some(pw) = env.filter(|p| !p.is_empty()) {
            self.set_admin_password(pw)?;
            return Ok(None);
        }
        let exists: bool =
            self.db
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM settings WHERE key = 'admin_hash'", [], |r| r.get(0))?;
        if exists {
            return Ok(None);
        }
        let pw = random_password();
        self.set_admin_password(&pw)?;
        Ok(Some(pw))
    }

    pub fn set_admin_password(&self, pw: &str) -> Result<()> {
        use argon2::password_hash::PasswordHasher;
        let hash = argon2::Argon2::default()
            .hash_password(pw.as_bytes())
            .map_err(|e| Error::Internal(e.to_string()))?
            .to_string();
        self.db.lock().unwrap().execute(
            "INSERT INTO settings (key, value) VALUES ('admin_hash', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            [hash],
        )?;
        Ok(())
    }

    pub fn verify_admin(&self, pw: &str) -> Result<bool> {
        use argon2::password_hash::{PasswordVerifier, phc::PasswordHash};
        let hash: Option<String> = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = 'admin_hash'", [], |r| r.get(0))
            .optional()?;
        let Some(hash) = hash else { return Ok(false) };
        let parsed = PasswordHash::new(&hash).map_err(|e| Error::Internal(e.to_string()))?;
        Ok(argon2::Argon2::default().verify_password(pw.as_bytes(), &parsed).is_ok())
    }

    // ---- web UI queries ------------------------------------------------------------------

    /// All vaults: created in the web UI or by a first upload.
    pub fn vaults(&self) -> Result<Vec<VaultInfo>> {
        let db = self.db.lock().unwrap();
        let mut st = db.prepare(
            "SELECT v.name,
                    COALESCE(SUM(f.hash IS NOT NULL), 0),
                    COALESCE(SUM(CASE WHEN f.hash IS NOT NULL THEN f.size END), 0),
                    MAX(r.created_at)
             FROM (SELECT name FROM vaults UNION SELECT DISTINCT vault FROM files) v
             LEFT JOIN files f ON f.vault = v.name
             LEFT JOIN revisions r ON r.seq = f.seq
             GROUP BY v.name ORDER BY v.name",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(VaultInfo { name: r.get(0)?, files: r.get(1)?, size: r.get(2)?, changed_at: r.get(3)? })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    /// Create an empty vault (devices can then connect to it by name).
    pub fn create_vault(&self, name: &str) -> Result<()> {
        check_vault(name)?;
        let db = self.db.lock().unwrap();
        let exists: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM vaults WHERE name = ?1) OR EXISTS (SELECT 1 FROM files WHERE vault = ?1)",
            [name],
            |r| r.get(0),
        )?;
        if exists {
            return Err(Error::BadRequest(format!("A vault named {name} already exists")));
        }
        db.execute("INSERT INTO vaults (name, created_at) VALUES (?1, ?2)", params![name, now()])?;
        Ok(())
    }

    // ---- settings templates (copied into starter vaults for new devices) -----------------------

    /// Store a settings template for a vault (replaces the previous one). `files` are paths relative
    /// to Obsidian's config folder.
    pub fn set_template(&self, vault: &str, device: &str, files: &[(String, Vec<u8>)]) -> Result<TemplateInfo> {
        check_vault(vault)?;
        if files.len() > 5000 {
            return Err(Error::BadRequest("too many files in template".into()));
        }
        for (p, _) in files {
            check_template_path(p)?;
        }
        let size: u64 = files.iter().map(|(_, d)| d.len() as u64).sum();
        let json = serde_json::to_vec(&files.iter().map(|(p, d)| (p, B64.encode(d))).collect::<Vec<_>>())?;
        let hash = self.put_blob(&json)?;
        let t = now();
        self.db.lock().unwrap().execute(
            "INSERT INTO templates (vault, hash, files, size, device, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (vault) DO UPDATE SET hash = ?2, files = ?3, size = ?4, device = ?5, created_at = ?6",
            params![vault, hash, files.len() as u64, size, device, t],
        )?;
        Ok(TemplateInfo { files: files.len() as u64, size, device: device.to_string(), created_at: t })
    }

    pub fn template_info(&self, vault: &str) -> Result<Option<TemplateInfo>> {
        Ok(self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT files, size, device, created_at FROM templates WHERE vault = ?1", [vault], |r| {
                Ok(TemplateInfo { files: r.get(0)?, size: r.get(1)?, device: r.get(2)?, created_at: r.get(3)? })
            })
            .optional()?)
    }

    /// The template's files (path relative to the config folder, content).
    pub fn template_files(&self, vault: &str) -> Result<Option<ConfigFiles>> {
        let hash: Option<String> = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT hash FROM templates WHERE vault = ?1", [vault], |r| r.get(0))
            .optional()?;
        let Some(hash) = hash else { return Ok(None) };
        let entries: Vec<(String, String)> = serde_json::from_slice(&self.get_blob(&hash)?)?;
        let files = entries
            .into_iter()
            .map(|(p, d)| B64.decode(d).map(|d| (p, d)).map_err(|e| Error::Internal(e.to_string())))
            .collect::<Result<_>>()?;
        Ok(Some(files))
    }

    pub fn delete_template(&self, vault: &str) -> Result<bool> {
        Ok(self.db.lock().unwrap().execute("DELETE FROM templates WHERE vault = ?1", [vault])? > 0)
    }

    /// Search every vault; hits carry their vault name. At most 50 of each kind in total.
    pub fn search_all(&self, q: &str, exact: bool) -> Result<SearchAllResult> {
        let (mut names, mut content) = (Vec::new(), Vec::new());
        for v in self.vaults()? {
            let (n, c) = self.search(&v.name, q, exact)?;
            names.extend(n.into_iter().map(|f| (v.name.clone(), f)));
            content.extend(c.into_iter().map(|(p, snip)| (v.name.clone(), p, snip)));
        }
        names.truncate(50);
        content.truncate(50);
        Ok((names, content))
    }

    /// Live (not deleted) files of a vault with who/when changed them last.
    pub fn list_files(&self, vault: &str) -> Result<Vec<FileInfo>> {
        let db = self.db.lock().unwrap();
        let mut st = db.prepare(
            "SELECT f.path, f.rev, f.hash, f.size, r.device, r.created_at, r.merged
             FROM files f JOIN revisions r ON r.seq = f.seq
             WHERE f.vault = ?1 AND f.hash IS NOT NULL ORDER BY f.path",
        )?;
        let rows = st.query_map([vault], file_info)?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn file(&self, vault: &str, path: &str) -> Result<FileInfo> {
        self.db
            .lock()
            .unwrap()
            .query_row(
                "SELECT f.path, f.rev, f.hash, f.size, r.device, r.created_at, r.merged
                 FROM files f JOIN revisions r ON r.seq = f.seq WHERE f.vault = ?1 AND f.path = ?2",
                params![vault, path],
                file_info,
            )
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// Latest changes across all vaults: (vault, path, rev, hash, device, merged, created_at)
    pub fn recent(&self, limit: u32) -> Result<Vec<(String, Revision2)>> {
        let db = self.db.lock().unwrap();
        let mut st = db.prepare(
            "SELECT vault, path, rev, hash, device, merged, created_at FROM revisions ORDER BY seq DESC LIMIT ?1",
        )?;
        let rows = st
            .query_map([limit], |r| {
                Ok((
                    r.get(0)?,
                    Revision2 {
                        path: r.get(1)?,
                        rev: r.get(2)?,
                        hash: r.get(3)?,
                        device: r.get(4)?,
                        merged: r.get(5)?,
                        created_at: r.get(6)?,
                    },
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn revision_hash(&self, vault: &str, path: &str, rev: u64) -> Result<Option<String>> {
        self.db
            .lock()
            .unwrap()
            .query_row(
                "SELECT hash FROM revisions WHERE vault = ?1 AND path = ?2 AND rev = ?3",
                params![vault, path, rev],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::NotFound)
    }

    /// Search a vault: files whose path contains all words, then full-text hits in note contents.
    /// Snippets mark hits with \u{1} … \u{2} (the browser turns them into <mark> after escaping).
    /// `exact`: plain case-insensitive substring search over the text (like LIKE, but Unicode-aware).
    /// Otherwise: word-prefix full-text search via the FTS5 index, ranked by relevance.
    pub fn search(&self, vault: &str, q: &str, exact: bool) -> Result<SearchResult> {
        let words: Vec<String> = q
            .split_whitespace()
            .map(|w| w.replace('"', "").to_lowercase())
            .filter(|w| !w.is_empty())
            .take(10)
            .collect();
        if words.is_empty() {
            return Ok((vec![], vec![]));
        }
        let mut names: Vec<FileInfo> = self
            .list_files(vault)?
            .into_iter()
            .filter(|f| {
                let p = f.path.to_lowercase();
                words.iter().all(|w| p.contains(w.as_str()))
            })
            .collect();
        // Hits in the file name before hits only in the folder path.
        names.sort_by_key(|f| {
            let base = f.path.rsplit('/').next().unwrap_or("").to_lowercase();
            !words.iter().all(|w| base.contains(w.as_str()))
        });
        names.truncate(50);

        let mode = self.search_mode();
        if mode == SearchMode::Off {
            return Ok((names, vec![]));
        }
        if exact || mode != SearchMode::Index {
            let needle = q.trim().to_lowercase();
            let db = self.db.lock().unwrap();
            let mut st = db.prepare("SELECT path, body FROM texts WHERE vault = ?1 ORDER BY path")?;
            let mut hits = Vec::new();
            for row in st.query_map([vault], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (path, body) = row?;
                if let Some(snip) = exact_snippet(&body, &needle) {
                    hits.push((path, snip));
                    if hits.len() >= 50 {
                        break;
                    }
                }
            }
            return Ok((names, hits));
        }
        // Each word as a prefix term, all must occur in the body.
        let fts = words.iter().map(|w| format!("body : \"{w}\"*")).collect::<Vec<_>>().join(" AND ");
        let db = self.db.lock().unwrap();
        let content = db
            .prepare(
                "SELECT path, snippet(search, 2, char(1), char(2), '…', 16) FROM search
                 WHERE search MATCH ?1 AND vault = ?2 ORDER BY rank LIMIT 50",
            )
            .and_then(|mut st| {
                st.query_map(params![fts, vault], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<std::result::Result<Vec<_>, _>>()
            })
            .unwrap_or_default(); // a malformed query just finds nothing
        Ok((names, content))
    }

    /// Make an old revision current again (as a new revision by device "web").
    pub fn restore(&self, vault: &str, path: &str, rev: u64) -> Result<PutResponse> {
        let hash = self.revision_hash(vault, path, rev)?.ok_or(Error::BadRequest("revision is a deletion".into()))?;
        let data = self.get_blob(&hash)?;
        let cur: u64 = self
            .db
            .lock()
            .unwrap()
            .query_row("SELECT rev FROM files WHERE vault = ?1 AND path = ?2", params![vault, path], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        self.put_file(vault, path, cur, &data, "web")
    }

    // ---- blobs ---------------------------------------------------------------------------

    fn blob_path(&self, hash: &str) -> PathBuf {
        self.blobs.join(&hash[..2]).join(hash)
    }

    fn put_blob(&self, data: &[u8]) -> Result<String> {
        let hash = sha256_hex(data);
        let path = self.blob_path(&hash);
        if !path.exists() {
            std::fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, data)?;
            std::fs::rename(&tmp, &path)?;
        }
        Ok(hash)
    }

    pub fn get_blob(&self, hash: &str) -> Result<Vec<u8>> {
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err(Error::BadRequest("invalid hash".into()));
        }
        std::fs::read(self.blob_path(hash)).map_err(|_| Error::NotFound)
    }

    // ---- sync ----------------------------------------------------------------------------

    pub fn changes(&self, vault: &str, since: u64) -> Result<ChangesResponse> {
        check_vault(vault)?;
        let db = self.db.lock().unwrap();
        let mut st = db.prepare(
            "SELECT seq, path, rev, hash, size FROM files WHERE vault = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3",
        )?;
        let changes: Vec<Change> = st
            .query_map(params![vault, since, PAGE], |r| {
                Ok(Change { seq: r.get(0)?, path: r.get(1)?, rev: r.get(2)?, hash: r.get(3)?, size: r.get(4)? })
            })?
            .collect::<std::result::Result<_, _>>()?;
        let latest: u64 =
            db.query_row("SELECT COALESCE(MAX(seq), 0) FROM files WHERE vault = ?1", [vault], |r| r.get(0))?;
        Ok(ChangesResponse { more: changes.len() as u64 == PAGE, changes, latest })
    }

    pub fn history(&self, vault: &str, path: &str) -> Result<Vec<Revision>> {
        check_vault(vault)?;
        let db = self.db.lock().unwrap();
        let mut st = db.prepare(
            "SELECT seq, rev, hash, base_rev, device, merged, created_at, note FROM revisions
             WHERE vault = ?1 AND path = ?2 ORDER BY rev DESC",
        )?;
        let rows = st
            .query_map(params![vault, path], |r| {
                Ok(Revision {
                    seq: r.get(0)?,
                    rev: r.get(1)?,
                    hash: r.get(2)?,
                    base_rev: r.get(3)?,
                    device: r.get(4)?,
                    merged: r.get(5)?,
                    created_at: r.get(6)?,
                    note: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn put_file(&self, vault: &str, path: &str, base_rev: u64, body: &[u8], device: &str) -> Result<PutResponse> {
        check_vault(vault)?;
        check_path(path)?;
        self.rate_limit(device, vault, path)?;
        let up_hash = self.put_blob(body)?;

        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let cur: Option<(u64, Option<String>)> = tx
            .query_row("SELECT rev, hash FROM files WHERE vault = ?1 AND path = ?2", params![vault, path], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;

        let (rev, cur_hash) = match cur {
            // New file, or re-created after delete (an edit always beats a delete).
            None => (0, None),
            Some((rev, None)) => (rev, None),
            Some((rev, Some(h))) => (rev, Some(h)),
        };

        let (new_hash, merged, conflicts) = match &cur_hash {
            Some(h) if *h == up_hash => {
                // Same content already there: nothing to do (also stops echo loops).
                let seq =
                    tx.query_row("SELECT seq FROM files WHERE vault = ?1 AND path = ?2", params![vault, path], |r| {
                        r.get(0)
                    })?;
                return Ok(PutResponse { rev, seq, hash: up_hash, merged: false, conflicts: 0, stale: false });
            }
            None => (up_hash.clone(), false, 0),
            Some(_) if base_rev == rev => (up_hash.clone(), false, 0),
            Some(h) if base_rev > 0 && !revision_exists(&tx, vault, path, base_rev)? => {
                // The uploader's base is gone (older than the retention period, or from before a
                // server restore): no merge. The server's version stays current; the upload is kept
                // in the history so nothing disappears silently.
                let t = now();
                tx.execute(
                    "INSERT INTO revisions (vault, path, rev, hash, base_rev, device, merged, created_at, note)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, 'stale_upload')",
                    params![vault, path, rev + 1, up_hash, base_rev, device, t],
                )?;
                tx.execute(
                    "INSERT INTO revisions (vault, path, rev, hash, base_rev, device, merged, created_at, note)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'server', 0, ?6, 'server_kept')",
                    params![vault, path, rev + 2, h, rev, t],
                )?;
                let seq = tx.last_insert_rowid() as u64;
                tx.execute(
                    "UPDATE files SET rev = ?3, seq = ?4 WHERE vault = ?1 AND path = ?2",
                    params![vault, path, rev + 2, seq],
                )?;
                tx.commit()?;
                tracing::info!(
                    "{vault}/{path}: stale upload from {device} (base rev {base_rev} expired), kept server version"
                );
                return Ok(PutResponse {
                    rev: rev + 2,
                    seq,
                    hash: h.clone(),
                    merged: false,
                    conflicts: 0,
                    stale: true,
                });
            }
            Some(h) => match self.merge_text(&tx, vault, path, base_rev, rev, h, body, device)? {
                Some((text, conflicts)) => (self.put_blob(text.as_bytes())?, true, conflicts),
                None => (up_hash.clone(), false, 0), // binary / not UTF-8: newest wins
            },
        };

        let stored = if new_hash == up_hash { None } else { Some(self.get_blob(&new_hash)?) };
        let size = stored.as_ref().map_or(body.len(), |b| b.len()) as u64;
        let text = if is_text_path(path) { std::str::from_utf8(stored.as_deref().unwrap_or(body)).ok() } else { None };
        index_search(&tx, self.search_mode(), vault, path, text)?;
        let new_rev = rev + 1;
        tx.execute(
            "INSERT INTO revisions (vault, path, rev, hash, base_rev, device, merged, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![vault, path, new_rev, new_hash, base_rev, device, merged, now()],
        )?;
        let seq = tx.last_insert_rowid() as u64;
        tx.execute(
            "INSERT INTO files (vault, path, rev, hash, size, seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (vault, path) DO UPDATE SET rev = ?3, hash = ?4, size = ?5, seq = ?6",
            params![vault, path, new_rev, new_hash, size, seq],
        )?;
        tx.commit()?;
        Ok(PutResponse { rev: new_rev, seq, hash: new_hash, merged, conflicts, stale: false })
    }

    #[allow(clippy::too_many_arguments)]
    fn merge_text(
        &self,
        tx: &rusqlite::Transaction,
        vault: &str,
        path: &str,
        base_rev: u64,
        cur_rev: u64,
        cur_hash: &str,
        body: &[u8],
        device: &str,
    ) -> Result<Option<(String, u32)>> {
        if !is_text_path(path) {
            return Ok(None);
        }
        let (Ok(mine), Ok(cur)) = (std::str::from_utf8(body), String::from_utf8(self.get_blob(cur_hash)?)) else {
            return Ok(None);
        };
        // Unknown / deleted / future base → treated as empty: "both started empty" → concatenate.
        let base_hash: Option<String> = if base_rev == 0 || base_rev > cur_rev {
            None
        } else {
            tx.query_row(
                "SELECT hash FROM revisions WHERE vault = ?1 AND path = ?2 AND rev = ?3",
                params![vault, path, base_rev],
                |r| r.get(0),
            )
            .optional()?
            .flatten()
        };
        let base = match base_hash {
            Some(h) => String::from_utf8(self.get_blob(&h)?).unwrap_or_default(),
            None => String::new(),
        };
        let (cur_dev, cur_at): (String, i64) = tx
            .query_row(
                "SELECT device, created_at FROM revisions WHERE vault = ?1 AND path = ?2 AND rev = ?3",
                params![vault, path, cur_rev],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_else(|_| ("?".into(), now()));
        let labels = Labels { cur: label(&cur_dev, cur_at), mine: label(device, now()) };
        let m = merge3(&base, &cur, mine, self.auto_merge, &labels);
        Ok(Some((m.text, m.conflicts)))
    }

    pub fn delete_file(&self, vault: &str, path: &str, base_rev: u64, device: &str) -> Result<DeleteResponse> {
        check_vault(vault)?;
        check_path(path)?;
        self.rate_limit(device, vault, path)?;
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let cur: Option<(u64, Option<String>)> = tx
            .query_row("SELECT rev, hash FROM files WHERE vault = ?1 AND path = ?2", params![vault, path], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        match cur {
            None => Ok(DeleteResponse { deleted: true, rev: 0, hash: None }),
            Some((rev, None)) => Ok(DeleteResponse { deleted: true, rev, hash: None }),
            // Edited elsewhere since the client last saw it: the edit wins.
            Some((rev, Some(h))) if rev != base_rev => Ok(DeleteResponse { deleted: false, rev, hash: Some(h) }),
            Some((rev, Some(_))) => {
                let new_rev = rev + 1;
                tx.execute(
                    "INSERT INTO revisions (vault, path, rev, hash, base_rev, device, merged, created_at)
                     VALUES (?1, ?2, ?3, NULL, ?4, ?5, 0, ?6)",
                    params![vault, path, new_rev, base_rev, device, now()],
                )?;
                let seq = tx.last_insert_rowid() as u64;
                tx.execute(
                    "UPDATE files SET rev = ?3, hash = NULL, size = 0, seq = ?4 WHERE vault = ?1 AND path = ?2",
                    params![vault, path, new_rev, seq],
                )?;
                index_search(&tx, self.search_mode(), vault, path, None)?;
                tx.commit()?;
                Ok(DeleteResponse { deleted: true, rev: new_rev, hash: None })
            }
        }
    }

    fn rate_limit(&self, device: &str, vault: &str, path: &str) -> Result<()> {
        let mut rate = self.rate.lock().unwrap();
        let now = Instant::now();
        rate.retain(|_, q| q.back().is_some_and(|t| now.duration_since(*t) < RATE_WINDOW));
        let q = rate.entry((device.into(), vault.into(), path.into())).or_default();
        while q.front().is_some_and(|t| now.duration_since(*t) >= RATE_WINDOW) {
            q.pop_front();
        }
        if q.len() >= RATE_MAX {
            return Err(Error::TooManyRequests);
        }
        q.push_back(now);
        Ok(())
    }
}

/// Snippet around the first case-insensitive occurrence of `needle` (already lowercased).
fn exact_snippet(body: &str, needle: &str) -> Option<String> {
    // Lowercasing can change byte lengths (e.g. 'İ'), so work on chars.
    let chars: Vec<char> = body.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let n: Vec<char> = needle.chars().collect();
    if n.is_empty() || n.len() > lower.len() {
        return None;
    }
    let pos = (0..=lower.len() - n.len()).find(|&i| lower[i..i + n.len()] == n[..])?;
    let start = pos.saturating_sub(60);
    let end = (pos + n.len() + 80).min(chars.len());
    let s: String = chars[start..pos].iter().collect();
    let m: String = chars[pos..pos + n.len()].iter().collect();
    let e: String = chars[pos + n.len()..end].iter().collect();
    Some(format!("{}{s}\u{1}{m}\u{2}{e}{}", if start > 0 { "…" } else { "" }, if end < chars.len() { "…" } else { "" }))
}

fn revision_exists(tx: &rusqlite::Transaction, vault: &str, path: &str, rev: u64) -> Result<bool> {
    Ok(tx.query_row(
        "SELECT COUNT(*) FROM revisions WHERE vault = ?1 AND path = ?2 AND rev = ?3",
        params![vault, path, rev],
        |r| r.get::<_, bool>(0),
    )?)
}

fn index_search(
    tx: &rusqlite::Transaction,
    mode: SearchMode,
    vault: &str,
    path: &str,
    text: Option<&str>,
) -> Result<()> {
    if mode == SearchMode::Off {
        return Ok(());
    }
    tx.execute("DELETE FROM texts WHERE vault = ?1 AND path = ?2", params![vault, path])?;
    if let Some(t) = text {
        tx.execute("INSERT INTO texts (vault, path, body) VALUES (?1, ?2, ?3)", params![vault, path, t])?;
    }
    if mode == SearchMode::Index {
        tx.execute("DELETE FROM search WHERE vault = ?1 AND path = ?2", params![vault, path])?;
        if let Some(t) = text {
            tx.execute("INSERT INTO search (vault, path, body) VALUES (?1, ?2, ?3)", params![vault, path, t])?;
        }
    }
    Ok(())
}

/// Like SearchResult, with the vault of every hit.
pub type SearchAllResult = (Vec<(String, FileInfo)>, Vec<(String, String, String)>);

/// Files of a settings template: (path relative to the config folder, content).
pub type ConfigFiles = Vec<(String, Vec<u8>)>;

pub struct TemplateInfo {
    pub files: u64,
    pub size: u64,
    pub device: String,
    pub created_at: i64,
}

/// Template paths are relative to Obsidian's config folder. Never per-device window state, never
/// osynced's own data (device token).
pub fn check_template_path(p: &str) -> Result<()> {
    let ok = !p.is_empty()
        && p.len() <= 300
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains('\0')
        && !p.split('/').any(|c| c.is_empty() || c == "." || c == ".." || c.starts_with('.'))
        && !p.starts_with("workspace")
        && !p.starts_with("plugins/osynced/")
        && !p.starts_with("plugins/o-sync/");
    if ok { Ok(()) } else { Err(Error::BadRequest(format!("path not allowed in a template: {p}"))) }
}

pub struct VaultInfo {
    pub name: String,
    pub files: u64,
    pub size: u64,
    /// Last change; `None` for a vault without files yet.
    pub changed_at: Option<i64>,
}

/// (file-name hits, content hits as (path, snippet))
pub type SearchResult = (Vec<FileInfo>, Vec<(String, String)>);

pub struct DeviceInfo {
    pub name: String,
    pub created_at: i64,
    pub last_seen: Option<i64>,
    pub changes: u64,
}

pub struct FileInfo {
    pub path: String,
    pub rev: u64,
    pub hash: Option<String>,
    pub size: u64,
    pub device: String,
    pub changed_at: i64,
    pub merged: bool,
}

pub struct Revision2 {
    pub path: String,
    pub rev: u64,
    pub hash: Option<String>,
    pub device: String,
    pub merged: bool,
    pub created_at: i64,
}

fn file_info(r: &rusqlite::Row) -> rusqlite::Result<FileInfo> {
    Ok(FileInfo {
        path: r.get(0)?,
        rev: r.get(1)?,
        hash: r.get(2)?,
        size: r.get(3)?,
        device: r.get(4)?,
        changed_at: r.get(5)?,
        merged: r.get(6)?,
    })
}

/// 20 chars from an unambiguous alphabet (~100 bits).
pub fn random_password() -> String {
    const A: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    rand::random::<[u8; 20]>().iter().map(|b| A[*b as usize % A.len()] as char).collect()
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn label(device: &str, ts: i64) -> String {
    let t = chrono::DateTime::from_timestamp(ts, 0).unwrap_or_default().with_timezone(&chrono::Local);
    format!("{device} · {}", t.format("%Y-%m-%d %H:%M"))
}

pub fn check_vault(vault: &str) -> Result<()> {
    let ok = !vault.is_empty()
        && vault.len() <= 64
        && vault.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok { Ok(()) } else { Err(Error::BadRequest("vault name: 1-64 chars of [A-Za-z0-9_-]".into())) }
}

pub fn check_path(path: &str) -> Result<()> {
    let ok = !path.is_empty()
        && path.len() <= 1024
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.split('/').any(|c| c == ".." || c == ".")
        && !is_ignored(path);
    if ok { Ok(()) } else { Err(Error::BadRequest(format!("invalid path: {path}"))) }
}
