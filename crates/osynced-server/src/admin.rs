//! Web interface: a static single-page app (rendering happens in the browser) plus a small
//! JSON API behind a session cookie. Login with the admin password.

use crate::{
    App, blocking,
    store::{Error, sha256_hex},
};
use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const INDEX: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const COOKIE: &str = "__Host-osynced";
/// Session ends after this much inactivity...
const IDLE: Duration = Duration::from_secs(8 * 3600);
/// ...and at the latest after this long.
const ABSOLUTE: Duration = Duration::from_secs(7 * 24 * 3600);
const LOGIN_WINDOW: Duration = Duration::from_secs(600);
const LOGIN_MAX_FAILS: usize = 10;

struct Session {
    csrf: String,
    created: Instant,
    last: Instant,
}

/// Sessions live in memory only (a restart logs everyone out). Keys are SHA-256 of the cookie value.
#[derive(Default)]
pub struct Sessions {
    sessions: Mutex<HashMap<String, Session>>,
    fails: Mutex<VecDeque<Instant>>,
}

impl Sessions {
    fn create(&self) -> (String, String) {
        let sid = hex::encode(rand::random::<[u8; 32]>());
        let csrf = hex::encode(rand::random::<[u8; 32]>());
        let now = Instant::now();
        self.sessions
            .lock()
            .unwrap()
            .insert(sha256_hex(sid.as_bytes()), Session { csrf: csrf.clone(), created: now, last: now });
        (sid, csrf)
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/", get(index_page))
        .route("/app.js", get(app_js))
        .route("/admin/api/login", post(login))
        .route("/admin/api/logout", post(logout))
        .route("/admin/api/me", get(me))
        .route("/admin/api/password", post(change_password))
        .route("/admin/api/settings", get(get_settings).post(set_settings))
        .route("/admin/api/starter-vault", get(crate::starter::starter_vault))
        .route("/admin/api/overview", get(overview))
        .route("/admin/api/vaults", post(create_vault))
        .route("/admin/api/search", get(search_all))
        .route("/admin/api/vaults/{vault}/files", get(files))
        .route("/admin/api/vaults/{vault}/template", get(template_info).delete(delete_template))
        .route("/admin/api/vaults/{vault}/history", get(history))
        .route("/admin/api/vaults/{vault}/search", get(search))
        .route("/admin/api/vaults/{vault}/restore", post(restore))
        .route("/admin/api/blob/{hash}", get(blob))
        .route("/admin/api/devices", get(devices))
        .route("/admin/api/devices/{name}", delete(remove_device))
}

pub async fn security_headers(mut r: Response) -> Response {
    let h = r.headers_mut();
    let set = |h: &mut HeaderMap, k: header::HeaderName, v: &'static str| {
        if !h.contains_key(&k) {
            h.insert(k, HeaderValue::from_static(v));
        }
    };
    set(
        h,
        header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; img-src 'self'; connect-src 'self'; \
         form-action 'none'; frame-ancestors 'none'; base-uri 'none'",
    );
    set(h, header::STRICT_TRANSPORT_SECURITY, "max-age=31536000; includeSubDomains");
    set(h, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(h, header::X_FRAME_OPTIONS, "DENY");
    set(h, header::REFERRER_POLICY, "no-referrer");
    set(h, header::CACHE_CONTROL, "no-store");
    set(h, header::HeaderName::from_static("cross-origin-opener-policy"), "same-origin");
    set(h, header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin");
    set(
        h,
        header::HeaderName::from_static("permissions-policy"),
        "camera=(), microphone=(), geolocation=(), interest-cohort=()",
    );
    r
}

pub async fn index_page() -> Response {
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], INDEX).into_response()
}

async fn app_js() -> Response {
    ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], APP_JS).into_response()
}

// ---- session / CSRF --------------------------------------------------------------------------

/// Logged-in admin. For anything but GET also: JSON body, same-origin `Origin` header and a
/// matching `X-CSRF-Token` (on top of the SameSite=Strict cookie).
pub struct Admin {
    sid_hash: String,
}

impl FromRequestParts<Arc<App>> for Admin {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, Error> {
        let sid = cookie(&parts.headers).ok_or(Error::Unauthorized)?;
        let sid_hash = sha256_hex(sid.as_bytes());
        let mut s = app.ui.sessions.lock().unwrap();
        let now = Instant::now();
        s.retain(|_, v| now.duration_since(v.last) < IDLE && now.duration_since(v.created) < ABSOLUTE);
        let sess = s.get_mut(&sid_hash).ok_or(Error::Unauthorized)?;
        if parts.method != axum::http::Method::GET {
            check_json_same_origin(&parts.headers)?;
            let sent = parts.headers.get("x-csrf-token").and_then(|v| v.to_str().ok()).unwrap_or("");
            if !ct_eq(sent.as_bytes(), sess.csrf.as_bytes()) {
                return Err(Error::Forbidden);
            }
        }
        sess.last = now;
        Ok(Admin { sid_hash })
    }
}

/// Mutating requests must be JSON (no cross-site HTML form can send that) and come from our own origin.
fn check_json_same_origin(h: &HeaderMap) -> Result<(), Error> {
    let ct = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !ct.starts_with("application/json") {
        return Err(Error::Forbidden);
    }
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).ok_or(Error::Forbidden)?;
    let origin = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()).ok_or(Error::Forbidden)?;
    let origin_host = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://")).unwrap_or("");
    if origin_host != host {
        return Err(Error::Forbidden);
    }
    Ok(())
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn cookie(h: &HeaderMap) -> Option<String> {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| kv.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
}

fn set_cookie(value: &str, max_age: u64) -> (header::HeaderName, String) {
    (header::SET_COOKIE, format!("{COOKIE}={value}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age={max_age}"))
}

#[derive(Deserialize)]
struct LoginReq {
    password: String,
}

async fn login(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<LoginReq>) -> Result<Response, Error> {
    check_json_same_origin(&headers)?;
    {
        let mut f = app.ui.fails.lock().unwrap();
        while f.front().is_some_and(|t| t.elapsed() > LOGIN_WINDOW) {
            f.pop_front();
        }
        if f.len() >= LOGIN_MAX_FAILS {
            return Err(Error::TooManyRequests);
        }
    }
    let a = app.clone();
    let ok = blocking(move || a.store.verify_admin(&req.password)).await?;
    if !ok {
        app.ui.fails.lock().unwrap().push_back(Instant::now());
        tracing::warn!("admin login failed");
        return Err(Error::Unauthorized);
    }
    // Fresh session on every login (no session fixation).
    if let Some(old) = cookie(&headers) {
        app.ui.sessions.lock().unwrap().remove(&sha256_hex(old.as_bytes()));
    }
    let (sid, csrf) = app.ui.create();
    tracing::info!("admin logged in");
    Ok(([set_cookie(&sid, ABSOLUTE.as_secs())], Json(json!({"csrf": csrf}))).into_response())
}

async fn logout(State(app): State<Arc<App>>, admin: Admin) -> Response {
    app.ui.sessions.lock().unwrap().remove(&admin.sid_hash);
    ([set_cookie("", 0)], Json(json!({"ok": true}))).into_response()
}

async fn me(State(app): State<Arc<App>>, admin: Admin) -> Result<Json<serde_json::Value>, Error> {
    let s = app.ui.sessions.lock().unwrap();
    let csrf = s.get(&admin.sid_hash).map(|v| v.csrf.clone()).ok_or(Error::Unauthorized)?;
    Ok(Json(json!({"csrf": csrf})))
}

#[derive(Deserialize)]
struct PasswordReq {
    old: String,
    new: String,
}

async fn change_password(
    State(app): State<Arc<App>>,
    admin: Admin,
    Json(req): Json<PasswordReq>,
) -> Result<Json<serde_json::Value>, Error> {
    if req.new.chars().count() < 12 {
        return Err(Error::BadRequest("The new password must be at least 12 characters long".into()));
    }
    let a = app.clone();
    blocking(move || {
        if !a.store.verify_admin(&req.old)? {
            return Err(Error::BadRequest("The current password is wrong".into()));
        }
        a.store.set_admin_password(&req.new)
    })
    .await?;
    // End every other session.
    app.ui.sessions.lock().unwrap().retain(|k, _| *k == admin.sid_hash);
    tracing::info!("admin password changed");
    Ok(Json(json!({"ok": true})))
}

async fn get_settings(State(app): State<Arc<App>>, _a: Admin) -> Result<Json<serde_json::Value>, Error> {
    let (search, search_fixed) = app.store.search_settings();
    let (days, fixed) = blocking(move || app.store.keep_days()).await?;
    Ok(Json(json!({
        "keep_days": days, "keep_days_fixed": fixed,
        "search": search.as_str(), "search_fixed": search_fixed,
        "version": env!("CARGO_PKG_VERSION"),
        "commit": option_env!("OSYNCED_GIT_SHA").map(|c| c.chars().take(7).collect::<String>()),
    })))
}

#[derive(Deserialize)]
struct SettingsReq {
    keep_days: Option<u32>,
    search: Option<String>,
}

async fn set_settings(
    State(app): State<Arc<App>>,
    _a: Admin,
    Json(req): Json<SettingsReq>,
) -> Result<Json<serde_json::Value>, Error> {
    let search = match req.search.as_deref() {
        Some(m) => Some(m.parse::<crate::store::SearchMode>().map_err(Error::BadRequest)?),
        None => None,
    };
    let revs = blocking(move || {
        let mut revs = 0;
        if let Some(d) = req.keep_days {
            app.store.set_keep_days(d)?;
            revs = app.store.prune_now()?.0;
            tracing::info!("retention set to {d} days, pruned {revs} versions");
        }
        if let Some(m) = search {
            app.store.set_search_mode(m)?;
            tracing::info!("search mode set to {}", m.as_str());
        }
        Ok(revs)
    })
    .await?;
    Ok(Json(json!({"ok": true, "pruned_versions": revs})))
}

// ---- data ------------------------------------------------------------------------------------

#[derive(Serialize)]
struct VaultOut {
    name: String,
    files: u64,
    size: u64,
    changed_at: Option<i64>,
}

#[derive(Serialize)]
struct ChangeOut {
    vault: String,
    path: String,
    rev: u64,
    deleted: bool,
    device: String,
    merged: bool,
    at: i64,
}

async fn overview(State(app): State<Arc<App>>, _a: Admin) -> Result<Json<serde_json::Value>, Error> {
    let search = app.store.search_mode().as_str();
    let (vaults, recent) = blocking(move || Ok((app.store.vaults()?, app.store.recent(30)?))).await?;
    let vaults: Vec<VaultOut> = vaults
        .into_iter()
        .map(|v| VaultOut { name: v.name, files: v.files, size: v.size, changed_at: v.changed_at })
        .collect();
    let recent: Vec<ChangeOut> = recent
        .into_iter()
        .map(|(vault, r)| ChangeOut {
            vault,
            path: r.path,
            rev: r.rev,
            deleted: r.hash.is_none(),
            device: r.device,
            merged: r.merged,
            at: r.created_at,
        })
        .collect();
    Ok(Json(json!({"vaults": vaults, "recent": recent, "search": search})))
}

#[derive(Serialize)]
struct FileOut {
    path: String,
    rev: u64,
    hash: Option<String>,
    size: u64,
    device: String,
    at: i64,
    merged: bool,
}

async fn files(State(app): State<Arc<App>>, _a: Admin, Path(vault): Path<String>) -> Result<Json<Vec<FileOut>>, Error> {
    let rows = blocking(move || app.store.list_files(&vault)).await?;
    Ok(Json(
        rows.into_iter()
            .map(|f| FileOut {
                path: f.path,
                rev: f.rev,
                hash: f.hash,
                size: f.size,
                device: f.device,
                at: f.changed_at,
                merged: f.merged,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct PathQ {
    path: String,
}

async fn history(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(vault): Path<String>,
    Query(q): Query<PathQ>,
) -> Result<impl IntoResponse, Error> {
    Ok(Json(blocking(move || app.store.history(&vault, &q.path)).await?))
}

#[derive(Deserialize)]
struct SearchQ {
    q: String,
    /// "exact" (substring, default) or "words" (full-text index).
    #[serde(default)]
    mode: Option<String>,
}

async fn search(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(vault): Path<String>,
    Query(q): Query<SearchQ>,
) -> Result<Json<serde_json::Value>, Error> {
    let exact = q.mode.as_deref() != Some("words");
    let search_mode = app.store.search_mode().as_str();
    let (names, content) = blocking(move || app.store.search(&vault, &q.q, exact)).await?;
    let names: Vec<FileOut> = names
        .into_iter()
        .map(|f| FileOut {
            path: f.path,
            rev: f.rev,
            hash: f.hash,
            size: f.size,
            device: f.device,
            at: f.changed_at,
            merged: f.merged,
        })
        .collect();
    let content: Vec<serde_json::Value> =
        content.into_iter().map(|(path, snippet)| json!({"path": path, "snippet": snippet})).collect();
    Ok(Json(json!({"names": names, "content": content, "search": search_mode})))
}

async fn template_info(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(vault): Path<String>,
) -> Result<Json<serde_json::Value>, Error> {
    let t = blocking(move || app.store.template_info(&vault)).await?;
    Ok(Json(match t {
        Some(t) => json!({"files": t.files, "size": t.size, "device": t.device, "created_at": t.created_at}),
        None => serde_json::Value::Null,
    }))
}

async fn delete_template(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(vault): Path<String>,
) -> Result<StatusCode, Error> {
    blocking(move || app.store.delete_template(&vault)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct CreateVaultReq {
    name: String,
}

async fn create_vault(
    State(app): State<Arc<App>>,
    _a: Admin,
    Json(req): Json<CreateVaultReq>,
) -> Result<Response, Error> {
    let name = req.name.trim().to_string();
    let n = name.clone();
    blocking(move || app.store.create_vault(&n)).await?;
    tracing::info!("vault {name} created");
    Ok((StatusCode::CREATED, Json(json!({"name": name}))).into_response())
}

#[derive(Deserialize)]
struct SearchAllQ {
    q: String,
    #[serde(default)]
    mode: Option<String>,
}

async fn search_all(
    State(app): State<Arc<App>>,
    _a: Admin,
    Query(q): Query<SearchAllQ>,
) -> Result<Json<serde_json::Value>, Error> {
    let exact = q.mode.as_deref() != Some("words");
    let search_mode = app.store.search_mode().as_str();
    let (names, content) = blocking(move || app.store.search_all(&q.q, exact)).await?;
    let names: Vec<serde_json::Value> = names
        .into_iter()
        .map(|(vault, f)| json!({"vault": vault, "path": f.path, "device": f.device, "at": f.changed_at, "size": f.size}))
        .collect();
    let content: Vec<serde_json::Value> = content
        .into_iter()
        .map(|(vault, path, snippet)| json!({"vault": vault, "path": path, "snippet": snippet}))
        .collect();
    Ok(Json(json!({"names": names, "content": content, "search": search_mode})))
}

#[derive(Deserialize)]
struct RestoreReq {
    path: String,
    rev: u64,
}

async fn restore(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(vault): Path<String>,
    Json(req): Json<RestoreReq>,
) -> Result<impl IntoResponse, Error> {
    let a = app.clone();
    let v = vault.clone();
    let r = blocking(move || a.store.restore(&v, &req.path, req.rev)).await?;
    let _ = app.notify.send((vault, r.seq));
    Ok(Json(r))
}

#[derive(Deserialize)]
struct BlobQ {
    /// File name, only used to pick a safe content type for images.
    name: Option<String>,
}

async fn blob(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(hash): Path<String>,
    Query(q): Query<BlobQ>,
) -> Result<Response, Error> {
    let data = blocking(move || app.store.get_blob(&hash)).await?;
    let ext = q.name.as_deref().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    // Only inert image types inline (no SVG: it can carry script). Everything else is a download.
    let ct = match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    };
    let mut r = ([(header::CONTENT_TYPE, ct)], data).into_response();
    if ct == "application/octet-stream" {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment"));
    }
    Ok(r)
}

#[derive(Serialize)]
struct DeviceOut {
    name: String,
    created_at: i64,
    last_seen: Option<i64>,
    changes: u64,
}

async fn devices(State(app): State<Arc<App>>, _a: Admin) -> Result<Json<Vec<DeviceOut>>, Error> {
    let rows = blocking(move || app.store.list_devices()).await?;
    Ok(Json(
        rows.into_iter()
            .map(|d| DeviceOut { name: d.name, created_at: d.created_at, last_seen: d.last_seen, changes: d.changes })
            .collect(),
    ))
}

async fn remove_device(State(app): State<Arc<App>>, _a: Admin, Path(name): Path<String>) -> Result<StatusCode, Error> {
    if blocking(move || app.store.remove_device(&name)).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::NotFound)
    }
}
