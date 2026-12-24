pub mod admin;
pub mod merge;
pub mod pair;
pub mod starter;
pub mod store;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        DefaultBodyLimit, FromRequestParts, Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
    routing::get,
};
use osynced_proto::Notify;
use serde::Deserialize;
use std::sync::Arc;
use store::{Error, Store};
use tokio::sync::broadcast;

pub struct App {
    pub store: Store,
    /// (vault, seq) whenever something changed.
    pub notify: broadcast::Sender<(String, u64)>,
    pub ui: admin::Sessions,
    pub pair: pair::Pairing,
}

pub fn router(store: Store, max_body: usize) -> Router {
    let (notify, _) = broadcast::channel(256);
    let app = Arc::new(App { store, notify, ui: admin::Sessions::default(), pair: pair::Pairing::default() });
    Router::new()
        .route("/v1/blob/{hash}", get(get_blob))
        .route("/v1/{vault}/changes", get(changes))
        .route("/v1/{vault}/history", get(history))
        .route("/v1/{vault}/file", axum::routing::put(put_file).delete(delete_file))
        .route("/v1/{vault}/ws", get(ws))
        .route("/v1/{vault}/template", axum::routing::put(starter::put_template))
        .route("/health", get(|| async { "ok" }))
        .merge(admin::routes().merge(pair::routes()).layer(axum::middleware::map_response(admin::security_headers)))
        .layer(DefaultBodyLimit::max(max_body))
        .with_state(app)
}

pub async fn serve(listener: tokio::net::TcpListener, store: Store, max_body: usize) -> std::io::Result<()> {
    axum::serve(listener, router(store, max_body)).await
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let code = match &self {
            Error::BadRequest(_) => StatusCode::BAD_REQUEST,
            Error::Unauthorized => StatusCode::UNAUTHORIZED,
            Error::Forbidden => StatusCode::FORBIDDEN,
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
            Error::Internal(m) => {
                tracing::error!("{m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let msg = match self {
            Error::BadRequest(m) => m,
            e => e.to_string(),
        };
        (code, msg).into_response()
    }
}

/// Authenticated device name. Token from `Authorization: Bearer …` (or WebSocket subprotocol).
pub struct Device(pub String);

impl FromRequestParts<Arc<App>> for Device {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, Error> {
        let header = parts
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::to_string);
        // Browsers can't set headers on WebSockets; the plugin sends the token as a subprotocol
        // ("osynced, <token>"; older plugins send "osync") so it never ends up in URLs or proxy logs.
        let ws_proto =
            parts.headers.get("sec-websocket-protocol").and_then(|v| v.to_str().ok()).and_then(|v| {
                v.split(',').map(str::trim).find(|p| *p != "osynced" && *p != "osync").map(str::to_string)
            });
        let token = header.or(ws_proto).ok_or(Error::Unauthorized)?;
        let app = app.clone();
        let name = blocking(move || app.store.device_for_token(&token)).await?;
        Ok(Device(name))
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> store::Result<T> + Send + 'static,
) -> store::Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| Error::Internal(e.to_string()))?
}

#[derive(Deserialize)]
struct Since {
    #[serde(default)]
    since: u64,
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
    #[serde(default)]
    base_rev: u64,
}

async fn changes(
    State(app): State<Arc<App>>,
    _d: Device,
    Path(vault): Path<String>,
    Query(q): Query<Since>,
) -> Result<impl IntoResponse, Error> {
    Ok(Json(blocking(move || app.store.changes(&vault, q.since)).await?))
}

async fn history(
    State(app): State<Arc<App>>,
    _d: Device,
    Path(vault): Path<String>,
    Query(q): Query<FileQuery>,
) -> Result<impl IntoResponse, Error> {
    Ok(Json(blocking(move || app.store.history(&vault, &q.path)).await?))
}

async fn get_blob(State(app): State<Arc<App>>, _d: Device, Path(hash): Path<String>) -> Result<Vec<u8>, Error> {
    blocking(move || app.store.get_blob(&hash)).await
}

async fn put_file(
    State(app): State<Arc<App>>,
    Device(device): Device,
    Path(vault): Path<String>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> Result<impl IntoResponse, Error> {
    let a = app.clone();
    let v = vault.clone();
    let r = blocking(move || a.store.put_file(&v, &q.path, q.base_rev, &body, &device)).await?;
    let _ = app.notify.send((vault, r.seq));
    Ok(Json(r))
}

async fn delete_file(
    State(app): State<Arc<App>>,
    Device(device): Device,
    Path(vault): Path<String>,
    Query(q): Query<FileQuery>,
) -> Result<impl IntoResponse, Error> {
    let a = app.clone();
    let v = vault.clone();
    let r = blocking(move || a.store.delete_file(&v, &q.path, q.base_rev, &device)).await?;
    if r.deleted {
        let latest = blocking({
            let a = app.clone();
            let v = vault.clone();
            move || a.store.changes(&v, u64::MAX).map(|c| c.latest)
        })
        .await?;
        let _ = app.notify.send((vault, latest));
    }
    Ok(Json(r))
}

async fn ws(
    State(app): State<Arc<App>>,
    _d: Device,
    Path(vault): Path<String>,
    upgrade: WebSocketUpgrade,
) -> Result<Response, Error> {
    store::check_vault(&vault)?;
    Ok(upgrade.protocols(["osynced", "osync"]).on_upgrade(move |socket| ws_loop(app, vault, socket)))
}

async fn ws_loop(app: Arc<App>, vault: String, mut socket: WebSocket) {
    let mut rx = app.notify.subscribe();
    let send = |seq: u64| Message::Text(serde_json::to_string(&Notify { seq }).unwrap().into());
    let a = app.clone();
    let v = vault.clone();
    let latest = blocking(move || a.store.changes(&v, u64::MAX).map(|c| c.latest)).await.unwrap_or(0);
    if socket.send(send(latest)).await.is_err() {
        return;
    }
    let mut ping = tokio::time::interval(std::time::Duration::from_secs(30));
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok((v, seq)) if v == vault => if socket.send(send(seq)).await.is_err() { return },
                Ok(_) => {}
                // Missed notifications: tell the client to pull anyway.
                Err(broadcast::error::RecvError::Lagged(_)) => if socket.send(send(u64::MAX)).await.is_err() { return },
                Err(_) => return,
            },
            _ = ping.tick() => if socket.send(Message::Ping(Vec::new().into())).await.is_err() { return },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            },
        }
    }
}
