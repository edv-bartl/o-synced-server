//! Device pairing via the OAuth 2.0 Device Authorization Grant (RFC 8628).
//!
//! 1. Device: `POST /oauth/device_authorization` (form: `client_id`, extension `device_name`) →
//!    `{device_code, user_code, verification_uri, verification_uri_complete, expires_in, interval}`.
//! 2. User opens `verification_uri_complete` (web UI, admin login required), compares the code, approves.
//! 3. Device polls `POST /oauth/token` (form: `grant_type=urn:ietf:params:oauth:grant-type:device_code`,
//!    `device_code`, `client_id`) → 400 `authorization_pending` / `slow_down` / `access_denied` /
//!    `expired_token`, or 200 `{access_token, token_type: "Bearer"}` exactly once.
//!
//! Knowing the user code (it is in the URL) does not give you the token; only the device holds the device code.
//! The access token is a long-lived o-synced device token (revocable in the web UI); no refresh tokens.

use crate::{
    App,
    admin::Admin,
    blocking,
    store::{Error, sha256_hex},
};
use axum::{
    Form, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TTL: Duration = Duration::from_secs(600);
/// Minimum seconds between token polls (RFC 8628 `interval`).
const INTERVAL: u64 = 2;
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const MAX_PENDING: usize = 20;
const START_WINDOW: Duration = Duration::from_secs(600);
const START_MAX: usize = 30;
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

struct Pending {
    poll_hash: String,
    client_id: String,
    last_poll: Option<Instant>,
    name: String,
    ip: String,
    user_agent: String,
    created: Instant,
    created_unix: i64,
    state: State_,
}

enum State_ {
    Waiting,
    Approved { token: String, name: String },
    Denied,
}

#[derive(Default)]
pub struct Pairing {
    by_code: Mutex<HashMap<String, Pending>>,
    starts: Mutex<VecDeque<Instant>>,
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/oauth/device_authorization", post(start))
        .route("/oauth/token", post(token))
        .route("/pair", get(crate::admin::index_page))
        .route("/admin/api/pair/{code}", get(info))
        .route("/admin/api/pair/{code}/approve", post(approve))
        .route("/admin/api/pair/{code}/deny", post(deny))
}

fn new_code() -> String {
    let raw: String =
        rand::random::<[u8; 8]>().iter().map(|b| CODE_ALPHABET[*b as usize % CODE_ALPHABET.len()] as char).collect();
    format!("{}-{}", &raw[..4], &raw[4..])
}

fn clean_name(n: &str) -> String {
    let n: String = n.chars().filter(|c| c.is_alphanumeric() || "-_. ".contains(*c)).take(64).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "device".into() } else { n }
}

fn header(h: &HeaderMap, k: &str) -> String {
    h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(200).collect()
}

#[derive(Deserialize)]
struct StartReq {
    client_id: String,
    /// Extension parameter: name shown on the approval page.
    device_name: Option<String>,
}

/// RFC 6749 §5.2 style error.
fn oauth_err(code: &str, desc: &str) -> Response {
    (StatusCode::BAD_REQUEST, [("cache-control", "no-store")], Json(json!({"error": code, "error_description": desc})))
        .into_response()
}

/// Public base URL as the client reached us (behind Cloudflare/Traefik: X-Forwarded-Proto). `OSYNCED_PUBLIC_URL` overrides.
pub(crate) fn base_url(h: &HeaderMap) -> String {
    if let Ok(u) = std::env::var("OSYNCED_PUBLIC_URL") {
        return u.trim_end_matches('/').to_string();
    }
    let host = header(h, "host");
    let proto = match header(h, "x-forwarded-proto").as_str() {
        "http" => "http",
        "https" => "https",
        _ if host.starts_with("localhost") || host.starts_with("127.0.0.1") => "http",
        _ => "https",
    };
    format!("{proto}://{host}")
}

async fn start(State(app): State<Arc<App>>, headers: HeaderMap, Form(req): Form<StartReq>) -> Response {
    let client_id: String =
        req.client_id.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).take(64).collect();
    if client_id.is_empty() {
        return oauth_err("invalid_client", "client_id required");
    }
    {
        let mut s = app.pair.starts.lock().unwrap();
        while s.front().is_some_and(|t| t.elapsed() > START_WINDOW) {
            s.pop_front();
        }
        if s.len() >= START_MAX {
            return Error::TooManyRequests.into_response();
        }
        s.push_back(Instant::now());
    }
    let device_code = hex::encode(rand::random::<[u8; 32]>());
    let user_code = new_code();
    let ip = [header(&headers, "cf-connecting-ip"), header(&headers, "x-forwarded-for"), header(&headers, "x-real-ip")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into());
    {
        let mut m = app.pair.by_code.lock().unwrap();
        m.retain(|_, p| p.created.elapsed() < TTL);
        if m.len() >= MAX_PENDING {
            return Error::TooManyRequests.into_response();
        }
        m.insert(
            user_code.clone(),
            Pending {
                poll_hash: sha256_hex(device_code.as_bytes()),
                client_id: client_id.clone(),
                last_poll: None,
                name: clean_name(req.device_name.as_deref().unwrap_or(&client_id)),
                ip,
                user_agent: header(&headers, "user-agent"),
                created: Instant::now(),
                created_unix: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
                state: State_::Waiting,
            },
        );
    }
    let base = base_url(&headers);
    (
        [("cache-control", "no-store")],
        Json(json!({
            "device_code": device_code,
            "user_code": user_code,
            "verification_uri": format!("{base}/pair"),
            "verification_uri_complete": format!("{base}/pair?user_code={user_code}"),
            "expires_in": TTL.as_secs(),
            "interval": INTERVAL,
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct TokenReq {
    grant_type: String,
    device_code: Option<String>,
    client_id: Option<String>,
}

async fn token(State(app): State<Arc<App>>, Form(req): Form<TokenReq>) -> Response {
    if req.grant_type != GRANT_TYPE {
        return oauth_err("unsupported_grant_type", "only the device_code grant is supported");
    }
    let Some(device_code) = req.device_code else { return oauth_err("invalid_request", "device_code required") };
    let h = sha256_hex(device_code.as_bytes());
    let mut m = app.pair.by_code.lock().unwrap();
    let Some(code) = m.iter().find(|(_, p)| p.poll_hash == h).map(|(c, _)| c.clone()) else {
        return oauth_err("invalid_grant", "unknown device_code");
    };
    let p = m.get_mut(&code).unwrap();
    if p.created.elapsed() >= TTL {
        m.remove(&code);
        return oauth_err("expired_token", "the device code has expired");
    }
    if req.client_id.as_deref().is_some_and(|c| c != p.client_id) {
        return oauth_err("invalid_client", "client_id does not match");
    }
    let now = Instant::now();
    let too_fast = p.last_poll.is_some_and(|t| now.duration_since(t) < Duration::from_millis(INTERVAL * 1000 - 300));
    p.last_poll = Some(now);
    match &p.state {
        State_::Waiting if too_fast => oauth_err("slow_down", "polling too fast"),
        State_::Waiting => oauth_err("authorization_pending", "waiting for approval"),
        State_::Denied => {
            m.remove(&code);
            oauth_err("access_denied", "the request was denied")
        }
        State_::Approved { .. } => {
            // Hand out the token exactly once.
            let Some(Pending { state: State_::Approved { token, name }, .. }) = m.remove(&code) else { unreachable!() };
            (
                [("cache-control", "no-store")],
                Json(json!({"access_token": token, "token_type": "Bearer", "device_name": name})),
            )
                .into_response()
        }
    }
}

async fn info(State(app): State<Arc<App>>, _a: Admin, Path(code): Path<String>) -> Result<Response, Error> {
    let mut m = app.pair.by_code.lock().unwrap();
    m.retain(|_, p| p.created.elapsed() < TTL);
    let p = m.get(&code.to_ascii_uppercase()).ok_or(Error::NotFound)?;
    let status = match p.state {
        State_::Waiting => "pending",
        State_::Approved { .. } => "approved",
        State_::Denied => "denied",
    };
    Ok(Json(json!({
        "code": code.to_ascii_uppercase(),
        "name": p.name,
        "ip": p.ip,
        "user_agent": p.user_agent,
        "created_at": p.created_unix,
        "expires_in": TTL.saturating_sub(p.created.elapsed()).as_secs(),
        "status": status,
    }))
    .into_response())
}

#[derive(Deserialize)]
struct ApproveReq {
    name: String,
}

async fn approve(
    State(app): State<Arc<App>>,
    _a: Admin,
    Path(code): Path<String>,
    Json(req): Json<ApproveReq>,
) -> Result<Response, Error> {
    let code = code.to_ascii_uppercase();
    {
        let m = app.pair.by_code.lock().unwrap();
        let p = m.get(&code).filter(|p| p.created.elapsed() < TTL).ok_or(Error::NotFound)?;
        if !matches!(p.state, State_::Waiting) {
            return Err(Error::BadRequest("This request has already been answered".into()));
        }
    }
    let base = clean_name(&req.name);
    let a = app.clone();
    // Pick a free name: "iphone", "iphone-2", ...
    let (name, token) = blocking(move || {
        let taken: Vec<String> = a.store.list_devices()?.into_iter().map(|d| d.name).collect();
        let name = std::iter::once(base.clone())
            .chain((2..).map(|i| format!("{base}-{i}")))
            .find(|n| !taken.contains(n))
            .unwrap();
        let token = a.store.add_device(&name)?;
        Ok((name, token))
    })
    .await?;
    let stored = {
        let mut m = app.pair.by_code.lock().unwrap();
        match m.get_mut(&code) {
            Some(p) => {
                p.state = State_::Approved { token, name: name.clone() };
                true
            }
            None => false,
        }
    };
    if !stored {
        // Expired between the checks: don't leave an unused device behind.
        let a = app.clone();
        let n = name.clone();
        let _ = blocking(move || a.store.remove_device(&n)).await;
        return Err(Error::NotFound);
    }
    tracing::info!("device {name} paired");
    Ok(Json(json!({"name": name})).into_response())
}

async fn deny(State(app): State<Arc<App>>, _a: Admin, Path(code): Path<String>) -> Result<Response, Error> {
    let mut m = app.pair.by_code.lock().unwrap();
    let p = m.get_mut(&code.to_ascii_uppercase()).ok_or(Error::NotFound)?;
    p.state = State_::Denied;
    Ok(Json(json!({"ok": true})).into_response())
}
