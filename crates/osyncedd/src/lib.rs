//! osynced client engine: syncs a plain folder with an osynced server.
//!
//! Thin by design: the server does all merging. The engine only uploads local changes
//! ("my version, based on rev N"), writes back what the server returns, and applies remote changes.

use anyhow::{Context, Result, bail};
use osynced_proto::{ChangesResponse, DeleteResponse, PutResponse, is_ignored};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// What the engine transferred since it started (for stats and the event brake).
#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub uploads: u64,
    pub downloads: u64,
    pub deletes: u64,
}

impl Stats {
    pub fn transfers(&self) -> u64 {
        self.uploads + self.downloads + self.deletes
    }
}

pub struct Engine {
    pub stats: Stats,
    root: PathBuf,
    server: String,
    vault: String,
    token: String,
    http: reqwest::Client,
    db: Connection,
}

/// Result of pushing one path.
#[derive(Debug, PartialEq)]
pub enum Pushed {
    /// Nothing to do, or done.
    Ok,
    /// The local file changed while we talked to the server; push again.
    Retry,
    /// Server rate limit hit for this file.
    Throttled,
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

impl Engine {
    pub fn open(root: &Path, server: &str, vault: &str, token: &str) -> Result<Self> {
        let root = root.canonicalize().with_context(|| format!("folder {} not found", root.display()))?;
        std::fs::create_dir_all(root.join(".osynced"))?;
        let db = Connection::open(root.join(".osynced/state.db"))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS files (path TEXT PRIMARY KEY, rev INTEGER NOT NULL, hash TEXT);
             CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        let saved: Option<String> =
            db.query_row("SELECT value FROM meta WHERE key = 'binding'", [], |r| r.get(0)).optional()?;
        let binding = format!("{}|{vault}", server.trim_end_matches('/'));
        match saved {
            Some(b) if b != binding => bail!(
                "this folder is already synced with {b}; refusing to sync it with {binding} (remove .osynced/ to reset)"
            ),
            Some(_) => {}
            None => {
                db.execute("INSERT INTO meta (key, value) VALUES ('binding', ?1)", [&binding])?;
            }
        }
        Ok(Engine {
            stats: Stats::default(),
            root,
            server: server.trim_end_matches('/').to_string(),
            vault: vault.to_string(),
            token: token.to_string(),
            http: reqwest::Client::builder()
                .user_agent(concat!("osyncedd/", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(120))
                .build()?,
            db,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn ws_url(&self) -> String {
        let base = self.server.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
        format!("{base}/v1/{}/ws", self.vault)
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    // ---- local state -----------------------------------------------------------------------

    fn state(&self, path: &str) -> Result<Option<(u64, Option<String>)>> {
        Ok(self
            .db
            .query_row("SELECT rev, hash FROM files WHERE path = ?1", [path], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    fn set_state(&self, path: &str, rev: u64, hash: Option<&str>) -> Result<()> {
        self.db.execute(
            "INSERT INTO files (path, rev, hash) VALUES (?1, ?2, ?3)
             ON CONFLICT (path) DO UPDATE SET rev = ?2, hash = ?3",
            params![path, rev, hash],
        )?;
        Ok(())
    }

    fn last_seq(&self) -> Result<u64> {
        let v: Option<String> =
            self.db.query_row("SELECT value FROM meta WHERE key = 'last_seq'", [], |r| r.get(0)).optional()?;
        Ok(v.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    fn set_last_seq(&self, seq: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO meta (key, value) VALUES ('last_seq', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            [seq.to_string()],
        )?;
        Ok(())
    }

    // ---- paths -----------------------------------------------------------------------------

    /// Vault-relative path for an absolute one, or `None` if outside / not synced.
    pub fn rel(&self, abs: &Path) -> Option<String> {
        let rel = abs.strip_prefix(&self.root).ok()?;
        let s = rel.components().map(|c| c.as_os_str().to_str()).collect::<Option<Vec<_>>>()?.join("/");
        (!s.is_empty() && !is_ignored(&s)).then_some(s)
    }

    fn abs(&self, rel: &str) -> Result<PathBuf> {
        // Never trust paths from the server blindly.
        if rel.starts_with('/') || rel.contains('\\') || rel.split('/').any(|c| c == ".." || c.is_empty()) {
            bail!("refusing unsafe path {rel:?}");
        }
        Ok(self.root.join(rel))
    }

    /// Every path worth checking: all local files plus all known files (to notice deletions).
    pub fn scan(&self) -> Result<Vec<String>> {
        let mut out = BTreeSet::new();
        walk(&self.root, &mut |p| {
            if let Some(r) = self.rel(p) {
                out.insert(r);
            }
        })?;
        let mut st = self.db.prepare("SELECT path FROM files WHERE hash IS NOT NULL")?;
        for p in st.query_map([], |r| r.get::<_, String>(0))? {
            out.insert(p?);
        }
        Ok(out.into_iter().collect())
    }

    /// Paths affected by a filesystem event on `abs` (a file, a whole folder, or a removed folder).
    pub fn expand(&self, abs: &Path) -> Result<Vec<String>> {
        let Some(rel) = self.rel(abs) else { return Ok(vec![]) };
        let mut out = BTreeSet::from([rel.clone()]);
        if abs.is_dir() {
            walk(abs, &mut |p| {
                if let Some(r) = self.rel(p) {
                    out.insert(r);
                }
            })?;
        }
        let mut st = self.db.prepare("SELECT path FROM files WHERE hash IS NOT NULL AND substr(path, 1, ?2) = ?1")?;
        let prefix = format!("{rel}/");
        for p in st.query_map(params![prefix, prefix.len()], |r| r.get::<_, String>(0))? {
            out.insert(p?);
        }
        Ok(out.into_iter().collect())
    }

    // ---- server ----------------------------------------------------------------------------

    fn req(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http.request(method, format!("{}{path}", self.server)).bearer_auth(&self.token)
    }

    async fn blob(&self, hash: &str) -> Result<Vec<u8>> {
        let r = self.req(reqwest::Method::GET, &format!("/v1/blob/{hash}")).send().await?.error_for_status()?;
        let data = r.bytes().await?.to_vec();
        if sha256_hex(&data) != hash {
            bail!("blob {hash} corrupted in transfer");
        }
        Ok(data)
    }

    // ---- sync ------------------------------------------------------------------------------

    /// Full round: pull, push everything that differs, pull again.
    pub async fn sync_all(&mut self) -> Result<()> {
        let dirty = self.pull().await?;
        let mut paths: BTreeSet<String> = self.scan()?.into_iter().collect();
        paths.extend(dirty);
        for p in paths {
            if let Err(e) = self.push_retrying(&p).await {
                tracing::warn!("{p}: {e:#}");
            }
        }
        self.pull().await?;
        Ok(())
    }

    pub async fn push_retrying(&mut self, rel: &str) -> Result<Pushed> {
        for _ in 0..5 {
            match self.push(rel).await? {
                Pushed::Retry => tokio::time::sleep(std::time::Duration::from_millis(300)).await,
                other => return Ok(other),
            }
        }
        Ok(Pushed::Retry)
    }

    /// Upload one local path if it differs from what we last synced.
    pub async fn push(&mut self, rel: &str) -> Result<Pushed> {
        let abs = self.abs(rel)?;
        let st = self.state(rel)?;
        match read_file(&abs)? {
            Some(bytes) => {
                let hash = sha256_hex(&bytes);
                if st.as_ref().is_some_and(|(_, h)| h.as_deref() == Some(&hash)) {
                    return Ok(Pushed::Ok); // unchanged (this is what stops echo loops)
                }
                let base = st.map(|(rev, _)| rev).unwrap_or(0);
                let r = self
                    .req(reqwest::Method::PUT, &format!("/v1/{}/file", self.vault))
                    .query(&[("path", rel), ("base_rev", &base.to_string())])
                    .body(bytes)
                    .send()
                    .await?;
                if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    tracing::warn!("{rel}: server rate limit, pausing this file");
                    return Ok(Pushed::Throttled);
                }
                let r: PutResponse = r.error_for_status()?.json().await?;
                if r.hash == hash {
                    self.set_state(rel, r.rev, Some(&hash))?;
                    self.stats.uploads += 1;
                    tracing::info!("↑ {rel} (rev {})", r.rev);
                } else {
                    // Server merged: write the result back, unless the file changed meanwhile.
                    let data = self.blob(&r.hash).await?;
                    if !write_atomic(&abs, &data, Some(&hash))? {
                        return Ok(Pushed::Retry); // keep old base; the next push merges again
                    }
                    self.set_state(rel, r.rev, Some(&r.hash))?;
                    if r.stale {
                        tracing::warn!(
                            "⤓ {rel}: local version was based on an expired version, server version kept (yours is in the server history)"
                        );
                    } else {
                        let note =
                            if r.conflicts > 0 { format!(", {} conflict(s)", r.conflicts) } else { String::new() };
                        self.stats.uploads += 1;
                        tracing::info!("↕ {rel} merged (rev {}{note})", r.rev);
                    }
                }
                Ok(Pushed::Ok)
            }
            None => {
                let Some((rev, Some(_))) = st else { return Ok(Pushed::Ok) };
                let r = self
                    .req(reqwest::Method::DELETE, &format!("/v1/{}/file", self.vault))
                    .query(&[("path", rel), ("base_rev", &rev.to_string())])
                    .send()
                    .await?;
                if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    return Ok(Pushed::Throttled);
                }
                let r: DeleteResponse = r.error_for_status()?.json().await?;
                if r.deleted {
                    self.set_state(rel, r.rev, None)?;
                    self.stats.deletes += 1;
                    tracing::info!("✕ {rel}");
                } else if let Some(h) = r.hash {
                    // Edited elsewhere in the meantime: the edit wins, restore the file.
                    let data = self.blob(&h).await?;
                    if !write_atomic(&abs, &data, None)? {
                        return Ok(Pushed::Retry);
                    }
                    self.set_state(rel, r.rev, Some(&h))?;
                    self.stats.downloads += 1;
                    tracing::info!("↓ {rel} restored (edited elsewhere, rev {})", r.rev);
                }
                Ok(Pushed::Ok)
            }
        }
    }

    /// Apply remote changes. Returns paths with unsynced local edits; push those (the server merges).
    pub async fn pull(&mut self) -> Result<Vec<String>> {
        let mut dirty = Vec::new();
        loop {
            let since = self.last_seq()?;
            let resp: ChangesResponse = self
                .req(reqwest::Method::GET, &format!("/v1/{}/changes", self.vault))
                .query(&[("since", since)])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            for c in &resp.changes {
                if let Err(e) = self.apply(c, &mut dirty).await {
                    tracing::warn!("{}: {e:#}", c.path);
                    dirty.push(c.path.clone());
                }
                self.set_last_seq(c.seq)?;
            }
            if !resp.more {
                break;
            }
        }
        Ok(dirty)
    }

    async fn apply(&mut self, c: &osynced_proto::Change, dirty: &mut Vec<String>) -> Result<()> {
        if is_ignored(&c.path) {
            return Ok(());
        }
        let abs = self.abs(&c.path)?;
        let st = self.state(&c.path)?;
        if st.as_ref().is_some_and(|(rev, _)| *rev >= c.rev) {
            return Ok(()); // already have it (e.g. our own upload)
        }
        let local = read_file(&abs)?.map(|b| sha256_hex(&b));
        if local.is_some() && local == c.hash {
            self.set_state(&c.path, c.rev, c.hash.as_deref())?; // already identical
            return Ok(());
        }
        // Local file unchanged since last sync (or missing) → safe to overwrite.
        let clean = local.is_none() || st.as_ref().is_some_and(|(_, h)| *h == local);
        if !clean {
            dirty.push(c.path.clone());
            return Ok(());
        }
        match &c.hash {
            None => {
                if local.is_some() {
                    std::fs::remove_file(&abs)?;
                    remove_empty_parents(&abs, &self.root);
                }
                self.set_state(&c.path, c.rev, None)?;
                self.stats.deletes += 1;
                tracing::info!("✕ {} (remote)", c.path);
            }
            Some(h) => {
                let data = self.blob(h).await?;
                if write_atomic(&abs, &data, local.as_deref())? {
                    self.set_state(&c.path, c.rev, Some(h))?;
                    self.stats.downloads += 1;
                    tracing::info!("↓ {} (rev {})", c.path, c.rev);
                } else {
                    dirty.push(c.path.clone());
                }
            }
        }
        Ok(())
    }
}

/// File contents, or `None` if missing. Directories and symlinks count as "not a file".
fn read_file(abs: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::symlink_metadata(abs) {
        Ok(m) if m.is_file() => match std::fs::read(abs) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        },
        Ok(_) => Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Write via temp file + rename, but only if the file still has hash `expected` (`None` = missing).
/// Returns `false` if the file changed under us; the caller must not overwrite then.
fn write_atomic(abs: &Path, data: &[u8], expected: Option<&str>) -> Result<bool> {
    let current = read_file(abs)?.map(|b| sha256_hex(&b));
    if current.as_deref() != expected && current.as_deref() != Some(&sha256_hex(data)) {
        return Ok(false);
    }
    let dir = abs.parent().context("no parent dir")?;
    std::fs::create_dir_all(dir)?;
    let name = abs.file_name().context("no file name")?.to_string_lossy();
    let tmp = dir.join(format!(".{name}.osynced-tmp"));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, abs)?;
    Ok(true)
}

fn remove_empty_parents(abs: &Path, root: &Path) {
    let mut dir = abs.parent();
    while let Some(d) = dir {
        if d == root || std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

fn walk(dir: &Path, f: &mut impl FnMut(&Path)) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let ty = entry.file_type()?;
        if ty.is_dir() {
            walk(&entry.path(), f)?;
        } else if ty.is_file() {
            f(&entry.path());
        }
    }
    Ok(())
}

// ---- pairing ---------------------------------------------------------------------------------

/// Whether a file-system event can mean changed content. Opening or reading a file is not a
/// change; on Linux inotify reports those too, and the daemon reads files itself to hash them, so
/// reacting to them would make it trigger itself forever.
pub fn is_content_event(kind: &notify::EventKind) -> bool {
    use notify::EventKind;
    use notify::event::{AccessKind, AccessMode, ModifyKind};
    match kind {
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true, // a write finished
        EventKind::Access(_) => false,                                   // open, read, close after read
        EventKind::Modify(ModifyKind::Metadata(_)) => false,             // permissions, timestamps
        _ => true,
    }
}

/// Folders connected before the rename to osynced kept their state in `.osync/`: move it over.
pub fn migrate_state_dir(root: &Path) -> Result<()> {
    let (old, new) = (root.join(".osync"), root.join(".osynced"));
    if old.is_dir() && !new.exists() {
        std::fs::rename(&old, &new)?;
        tracing::info!("moved {} to {}", old.display(), new.display());
    }
    Ok(())
}

/// Where a paired device keeps its token (inside the synced folder, never synced itself).
pub fn token_file(root: &Path) -> PathBuf {
    root.join(".osynced").join("token")
}

/// Server and vault saved by `osyncedd connect` (in `<root>/.osynced/config.json`).
pub fn load_config(root: &Path) -> Option<(String, String)> {
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".osynced").join("config.json")).ok()?).ok()?;
    Some((v["server"].as_str()?.to_string(), v["vault"].as_str()?.to_string()))
}

pub fn save_config(root: &Path, server: &str, vault: &str) -> Result<()> {
    std::fs::create_dir_all(root.join(".osynced"))?;
    let v = serde_json::json!({ "server": server.trim_end_matches('/'), "vault": vault });
    std::fs::write(root.join(".osynced").join("config.json"), serde_json::to_vec_pretty(&v)?)?;
    Ok(())
}

pub fn load_token(root: &Path) -> Option<String> {
    std::fs::read_to_string(token_file(root)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn save_token(root: &Path, token: &str) -> Result<()> {
    let f = token_file(root);
    std::fs::create_dir_all(f.parent().unwrap())?;
    let tmp = f.with_extension("tmp");
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&tmp)?.write_all(token.as_bytes())?;
    }
    std::fs::rename(&tmp, &f)?;
    Ok(())
}

/// OAuth 2.0 Device Authorization Grant (RFC 8628): show the verification link, poll until the admin
/// approves, return the access token.
pub async fn pair(server: &str, name: &str, show: impl Fn(&str, &str)) -> Result<String> {
    const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
    const CLIENT_ID: &str = "osyncedd";
    let server = server.trim_end_matches('/');
    let http = reqwest::Client::builder()
        .user_agent(concat!("osyncedd/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    let start: serde_json::Value = http
        .post(format!("{server}/oauth/device_authorization"))
        .form(&[("client_id", CLIENT_ID), ("device_name", name)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let field = |k: &str| start[k].as_str().map(str::to_string).with_context(|| format!("server sent no {k}"));
    let (device_code, user_code) = (field("device_code")?, field("user_code")?);
    let url = field("verification_uri_complete").or_else(|_| field("verification_uri"))?;
    let mut interval = start["interval"].as_u64().unwrap_or(5).max(1);
    show(&url, &user_code);
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        let r = http
            .post(format!("{server}/oauth/token"))
            .form(&[("grant_type", GRANT), ("device_code", &device_code), ("client_id", CLIENT_ID)])
            .send()
            .await?;
        let ok = r.status().is_success();
        let v: serde_json::Value = r.json().await.unwrap_or_default();
        if ok {
            return v["access_token"].as_str().map(str::to_string).context("server sent no access_token");
        }
        match v["error"].as_str().unwrap_or("") {
            "authorization_pending" => {}
            "slow_down" => interval += 5,
            "access_denied" => bail!("pairing was denied"),
            "expired_token" => bail!("pairing request expired (10 minutes), please start again"),
            e => bail!("pairing failed: {e} {}", v["error_description"].as_str().unwrap_or("")),
        }
    }
}
