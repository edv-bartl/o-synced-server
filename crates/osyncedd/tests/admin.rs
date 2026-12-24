//! Security behaviour of the web interface's API (real server, raw HTTP).

use osynced_server::store::Store;
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use tempfile::TempDir;

const PW: &str = "correct horse battery";

struct S {
    _dir: TempDir,
    url: String,
    host: String,
    http: Client,
}

async fn start() -> S {
    start_with(osynced_server::store::SearchMode::Index).await
}

async fn start_with(mode: osynced_server::store::SearchMode) -> S {
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path(), true).unwrap().with_search(mode).unwrap();
    assert!(store.ensure_admin(Some(PW)).unwrap().is_none());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { osynced_server::serve(listener, store, 1 << 20).await.unwrap() });
    S { _dir: dir, url: format!("http://{host}"), host, http: Client::new() }
}

impl S {
    fn origin(&self) -> String {
        format!("http://{}", self.host)
    }

    async fn login(&self, pw: &str) -> reqwest::Response {
        self.http
            .post(format!("{}/admin/api/login", self.url))
            .header(header::ORIGIN, self.origin())
            .json(&json!({"password": pw}))
            .send()
            .await
            .unwrap()
    }

    /// Returns (cookie header value, csrf token).
    async fn session(&self) -> (String, String) {
        let r = self.login(PW).await;
        assert_eq!(r.status(), StatusCode::OK);
        let set = r.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
        for attr in ["__Host-osynced=", "HttpOnly", "Secure", "SameSite=Strict", "Path=/"] {
            assert!(set.contains(attr), "cookie misses {attr}: {set}");
        }
        assert!(!set.contains("Domain"), "{set}");
        let cookie = set.split(';').next().unwrap().to_string();
        let csrf = r.json::<Value>().await.unwrap()["csrf"].as_str().unwrap().to_string();
        (cookie, csrf)
    }

    fn post(&self, path: &str, cookie: &str) -> reqwest::RequestBuilder {
        self.http.post(format!("{}{path}", self.url)).header(header::COOKIE, cookie)
    }
}

#[tokio::test]
async fn login_rejects_wrong_password_and_rate_limits() {
    let s = start().await;
    assert_eq!(s.login("nope").await.status(), StatusCode::UNAUTHORIZED);
    for _ in 0..9 {
        s.login("nope").await;
    }
    // Locked now, even with the right password.
    assert_eq!(s.login(PW).await.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn login_needs_same_origin() {
    let s = start().await;
    let r = s
        .http
        .post(format!("{}/admin/api/login", s.url))
        .header(header::ORIGIN, "https://evil.example")
        .json(&json!({"password": PW}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn api_requires_session() {
    let s = start().await;
    for p in ["/admin/api/overview", "/admin/api/devices", "/admin/api/me"] {
        let r = s.http.get(format!("{}{p}", s.url)).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{p}");
    }
    let r = s
        .http
        .get(format!("{}/admin/api/overview", s.url))
        .header(header::COOKIE, "__Host-osynced=forged")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn csrf_and_origin_enforced_on_writes() {
    let s = start().await;
    let (cookie, csrf) = s.session().await;
    let d = device_auth(&s, "laptop").await;
    let path = format!("/admin/api/pair/{}/approve", d["user_code"].as_str().unwrap());
    let body = json!({"name": "laptop"});

    // No CSRF token
    let r = s.post(&path, &cookie).header(header::ORIGIN, s.origin()).json(&body).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Wrong CSRF token
    let r = s
        .post(&path, &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", "x".repeat(64))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Foreign origin
    let r = s
        .post(&path, &cookie)
        .header(header::ORIGIN, "https://evil.example")
        .header("x-csrf-token", &csrf)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Missing origin
    let r = s.post(&path, &cookie).header("x-csrf-token", &csrf).json(&body).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Form-encoded (what a cross-site HTML form could send)
    let r = s
        .post(&path, &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf)
        .form(&[("name", "x")])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Correct
    let r = s
        .post(&path, &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let (_, v) = poll(&s, d["device_code"].as_str().unwrap()).await;
    let token = v["access_token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);

    // The device token works on the sync API, the admin cookie does not.
    let r = s.http.get(format!("{}/v1/main/changes", s.url)).bearer_auth(&token).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let r = s.http.get(format!("{}/v1/main/changes", s.url)).header(header::COOKIE, &cookie).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    // Token in the URL is not accepted.
    let r = s.http.get(format!("{}/v1/main/changes?token={token}", s.url)).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

/// Pair a device through the RFC 8628 flow and return its token.
async fn paired_token(s: &S, cookie: &str, csrf: &str, name: &str) -> String {
    let d = device_auth(s, name).await;
    let r = s
        .post(&format!("/admin/api/pair/{}/approve", d["user_code"].as_str().unwrap()), cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", csrf)
        .json(&json!({"name": name}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let (_, v) = poll(s, d["device_code"].as_str().unwrap()).await;
    v["access_token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn logout_and_password_change_end_sessions() {
    let s = start().await;
    let (c1, csrf1) = s.session().await;
    let (c2, _) = s.session().await;
    // Password change from session 1 kills session 2.
    let r = s
        .post("/admin/api/password", &c1)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf1)
        .json(&json!({"old": PW, "new": "another long password"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let me = |c: String| s.http.get(format!("{}/admin/api/me", s.url)).header(header::COOKIE, c).send();
    assert_eq!(me(c2).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(me(c1.clone()).await.unwrap().status(), StatusCode::OK);
    // Logout kills session 1 server-side.
    let r = s
        .post("/admin/api/logout", &c1)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf1)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(me(c1).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    // Old password no longer works.
    assert_eq!(s.login(PW).await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn security_headers_and_safe_blob_types() {
    let s = start().await;
    let r = s.http.get(format!("{}/", s.url)).send().await.unwrap();
    let h = r.headers();
    let csp = h.get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap();
    assert!(
        csp.contains("script-src 'self'") && csp.contains("frame-ancestors 'none'") && !csp.contains("unsafe-eval")
    );
    assert!(!csp.contains("script-src 'self' 'unsafe-inline'"));
    assert_eq!(h.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert_eq!(h.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    assert!(h.contains_key(header::STRICT_TRANSPORT_SECURITY));

    // Upload an SVG via the sync API, fetch it via admin: must be a download, not rendered.
    let (cookie, csrf) = s.session().await;
    let token = paired_token(&s, &cookie, &csrf, "d").await;
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>";
    let put: Value = s
        .http
        .put(format!("{}/v1/main/file?path=x.svg&base_rev=0", s.url))
        .bearer_auth(&token)
        .body(svg)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let hash = put["hash"].as_str().unwrap();
    let r = s
        .http
        .get(format!("{}/admin/api/blob/{hash}?name=x.svg", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "application/octet-stream");
    assert_eq!(r.headers().get(header::CONTENT_DISPOSITION).unwrap(), "attachment");
    let r = s.http.get(format!("{}/admin/api/blob/{hash}?name=x.png", s.url)).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

// ---- RFC 8628 device pairing --------------------------------------------------------------------

const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

async fn device_auth(s: &S, name: &str) -> Value {
    let r = s
        .http
        .post(format!("{}/oauth/device_authorization", s.url))
        .form(&[("client_id", "test"), ("device_name", name)])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    r.json().await.unwrap()
}

async fn poll(s: &S, device_code: &str) -> (StatusCode, Value) {
    let r = s
        .http
        .post(format!("{}/oauth/token", s.url))
        .form(&[("grant_type", GRANT), ("device_code", device_code), ("client_id", "test")])
        .send()
        .await
        .unwrap();
    (r.status(), r.json().await.unwrap())
}

#[tokio::test]
async fn device_flow_full_cycle() {
    let s = start().await;
    let d = device_auth(&s, "iphone").await;
    let code = d["user_code"].as_str().unwrap();
    let dc = d["device_code"].as_str().unwrap();
    assert_eq!(code.len(), 9);
    assert_eq!(d["verification_uri_complete"], format!("http://{}/pair?user_code={code}", s.host));
    assert_eq!(d["interval"], 2);

    let (st, v) = poll(&s, dc).await;
    assert_eq!((st, v["error"].as_str().unwrap()), (StatusCode::BAD_REQUEST, "authorization_pending"));
    let (_, v) = poll(&s, dc).await; // immediately again
    assert_eq!(v["error"], "slow_down");

    // The user code alone (from the URL) is useless at the token endpoint.
    let (_, v) = poll(&s, code).await;
    assert_eq!(v["error"], "invalid_grant");

    // Approving needs an admin session + CSRF.
    let r = s
        .http
        .post(format!("{}/admin/api/pair/{code}/approve", s.url))
        .header(header::ORIGIN, s.origin())
        .json(&json!({"name":"x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let (cookie, csrf) = s.session().await;
    let info: Value = s
        .http
        .get(format!("{}/admin/api/pair/{code}", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["name"], "iphone");
    let r = s
        .post(&format!("/admin/api/pair/{code}/approve"), &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf)
        .json(&json!({"name": "iphone"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);

    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let (st, v) = poll(&s, dc).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["token_type"], "Bearer");
    let token = v["access_token"].as_str().unwrap();
    let r = s.http.get(format!("{}/v1/main/changes", s.url)).bearer_auth(token).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);

    // Exactly once.
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let (_, v) = poll(&s, dc).await;
    assert_eq!(v["error"], "invalid_grant");

    // Same name again gets a suffix instead of failing.
    let d2 = device_auth(&s, "iphone").await;
    let c2 = d2["user_code"].as_str().unwrap();
    let r: Value = s
        .post(&format!("/admin/api/pair/{c2}/approve"), &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf)
        .json(&json!({"name": "iphone"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["name"], "iphone-2");
}

#[tokio::test]
async fn device_flow_denied_and_bad_requests() {
    let s = start().await;
    let d = device_auth(&s, "fremd").await;
    let (cookie, csrf) = s.session().await;
    let code = d["user_code"].as_str().unwrap();
    let r = s
        .post(&format!("/admin/api/pair/{code}/deny"), &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf)
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let (_, v) = poll(&s, d["device_code"].as_str().unwrap()).await;
    assert_eq!(v["error"], "access_denied");

    let r: Value = s
        .http
        .post(format!("{}/oauth/token", s.url))
        .form(&[("grant_type", "password"), ("device_code", "x")])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["error"], "unsupported_grant_type");
    let r =
        s.http.post(format!("{}/oauth/device_authorization", s.url)).form(&[("client_id", "")]).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

// ---- search ---------------------------------------------------------------------------------------

#[tokio::test]
async fn search_names_and_content_both_modes() {
    let s = start().await;
    let (cookie, csrf) = s.session().await;
    let token = paired_token(&s, &cookie, &csrf, "t").await;
    let put = |path: &'static str, body: &'static str| {
        s.http.put(format!("{}/v1/main/file?path={path}&base_rev=0", s.url)).bearer_auth(&token).body(body).send()
    };
    put("Projekte/Mailserver.md", "Konfiguration für den Mailserver 10.0.0.5\n").await.unwrap();
    put("Einkauf.md", "Milch, Brot und ein Plan für das Projekt\n").await.unwrap();
    put("Café.md", "Café-Notizen\n").await.unwrap();
    let search = |q: &str, mode: &str| {
        s.http
            .get(format!("{}/admin/api/vaults/main/search", s.url))
            .query(&[("q", q), ("mode", mode)])
            .header(header::COOKIE, &cookie)
            .send()
    };
    let paths = |v: &Value, k: &str| -> Vec<String> {
        v[k].as_array().unwrap().iter().map(|x| x["path"].as_str().unwrap().to_string()).collect()
    };

    // Exact: substring inside words and special characters.
    let r: Value = search("server", "exact").await.unwrap().json().await.unwrap();
    assert_eq!(paths(&r, "names"), ["Projekte/Mailserver.md"]);
    assert_eq!(paths(&r, "content"), ["Projekte/Mailserver.md"]);
    assert!(r["content"][0]["snippet"].as_str().unwrap().contains("Mail\u{1}server\u{2}"));
    let r: Value = search("10.0.", "exact").await.unwrap().json().await.unwrap();
    assert_eq!(paths(&r, "content"), ["Projekte/Mailserver.md"]);
    let r: Value = search("MILCH", "exact").await.unwrap().json().await.unwrap();
    assert_eq!(paths(&r, "content"), ["Einkauf.md"]);

    // Words: prefixes in any order, accents ignored; no substring-in-word matches.
    let r: Value = search("proj plan", "words").await.unwrap().json().await.unwrap();
    assert_eq!(paths(&r, "content"), ["Einkauf.md"]);
    let r: Value = search("cafe", "words").await.unwrap().json().await.unwrap();
    assert_eq!(paths(&r, "content"), ["Café.md"]);
    let r: Value = search("server", "words").await.unwrap().json().await.unwrap();
    assert!(paths(&r, "content").is_empty());
    // Garbage FTS syntax must not error.
    assert_eq!(search("\"(*: AND", "words").await.unwrap().status(), StatusCode::OK);

    // Edits and deletes update the index immediately.
    s.http
        .put(format!("{}/v1/main/file?path=Einkauf.md&base_rev=1", s.url))
        .bearer_auth(&token)
        .body("nur noch Käse\n")
        .send()
        .await
        .unwrap();
    let r: Value = search("milch", "exact").await.unwrap().json().await.unwrap();
    assert!(paths(&r, "content").is_empty());
    s.http.delete(format!("{}/v1/main/file?path=Café.md&base_rev=1", s.url)).bearer_auth(&token).send().await.unwrap();
    let r: Value = search("café", "exact").await.unwrap().json().await.unwrap();
    assert!(paths(&r, "names").is_empty() && paths(&r, "content").is_empty());

    // Requires login.
    let r = s.http.get(format!("{}/admin/api/vaults/main/search?q=x", s.url)).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn search_modes_text_and_off() {
    for (mode, content_hits) in
        [(osynced_server::store::SearchMode::Text, 1), (osynced_server::store::SearchMode::Off, 0)]
    {
        let s = start_with(mode).await;
        let (cookie, csrf) = s.session().await;
        let token = paired_token(&s, &cookie, &csrf, "t").await;
        s.http
            .put(format!("{}/v1/main/file?path=Notiz.md&base_rev=0", s.url))
            .bearer_auth(&token)
            .body("Mailserver läuft\n")
            .send()
            .await
            .unwrap();
        // "words" is not available without the index: falls back to exact (or nothing when off).
        for m in ["exact", "words"] {
            let r: Value = s
                .http
                .get(format!("{}/admin/api/vaults/main/search", s.url))
                .query(&[("q", "server"), ("mode", m)])
                .header(header::COOKIE, &cookie)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(r["content"].as_array().unwrap().len(), content_hits, "{mode:?} {m}");
            assert_eq!(r["search"], mode.as_str());
        }
        let r: Value = s
            .http
            .get(format!("{}/admin/api/vaults/main/search?q=notiz", s.url))
            .header(header::COOKIE, &cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(r["names"].as_array().unwrap().len(), 1, "file names are always searchable");
    }
}

#[test]
fn switching_search_mode_builds_and_drops_data() {
    use osynced_server::store::SearchMode;
    let dir = TempDir::new().unwrap();
    {
        let st = Store::open(dir.path(), true).unwrap().with_search(SearchMode::Off).unwrap();
        st.put_file("main", "a.md", 0, b"hallo welt\n", "x").unwrap();
    }
    // Off -> Index: text and index are built from existing files.
    let st = Store::open(dir.path(), true).unwrap().with_search(SearchMode::Index).unwrap();
    assert_eq!(st.search("main", "welt", false).unwrap().1.len(), 1);
    assert_eq!(st.search("main", "elt", true).unwrap().1.len(), 1);
    drop(st);
    // Index -> Off -> Index again: rebuilt, still correct.
    drop(Store::open(dir.path(), true).unwrap().with_search(SearchMode::Off).unwrap());
    let st = Store::open(dir.path(), true).unwrap().with_search(SearchMode::Index).unwrap();
    assert_eq!(st.search("main", "welt", false).unwrap().1.len(), 1);
    // Admin commands (no with_search) don't touch the search data.
    drop(st);
    let plain = Store::open(dir.path(), true).unwrap();
    plain.set_admin_password("irrelevant password").unwrap();
    drop(plain);
    let st = Store::open(dir.path(), true).unwrap().with_search(SearchMode::Index).unwrap();
    assert_eq!(st.search("main", "welt", false).unwrap().1.len(), 1);
}

#[tokio::test]
async fn retention_setting_in_web_ui() {
    let s = start().await;
    let (cookie, csrf) = s.session().await;
    let get = || s.http.get(format!("{}/admin/api/settings", s.url)).header(header::COOKIE, &cookie).send();
    let v: Value = get().await.unwrap().json().await.unwrap();
    assert_eq!((v["keep_days"].as_u64(), v["keep_days_fixed"].as_bool()), (Some(40), Some(false)));
    let set = |d: u32| {
        s.post("/admin/api/settings", &cookie)
            .header(header::ORIGIN, s.origin())
            .header("x-csrf-token", &csrf)
            .json(&json!({"keep_days": d}))
            .send()
    };
    assert_eq!(set(14).await.unwrap().status(), StatusCode::OK);
    let v: Value = get().await.unwrap().json().await.unwrap();
    assert_eq!(v["keep_days"], 14);
    assert_eq!(set(0).await.unwrap().status(), StatusCode::BAD_REQUEST);
    // Without CSRF: refused.
    let r = s
        .post("/admin/api/settings", &cookie)
        .header(header::ORIGIN, s.origin())
        .json(&json!({"keep_days": 5}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[test]
fn retention_fixed_by_env_wins() {
    let dir = TempDir::new().unwrap();
    let st = Store::open(dir.path(), true).unwrap();
    st.set_keep_days(10).unwrap();
    drop(st);
    let st = Store::open(dir.path(), true).unwrap().with_keep_days_fixed(Some(90));
    assert_eq!(st.keep_days().unwrap(), (90, true));
    assert!(st.set_keep_days(5).is_err());
}

#[tokio::test]
async fn starter_vault_zip() {
    let s = start().await;
    let r = s.http.get(format!("{}/admin/api/starter-vault?name=Handy", s.url)).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let (cookie, _) = s.session().await;
    let r = s
        .http
        .get(format!("{}/admin/api/starter-vault?name=Mein%20Handy%20%C3%BC", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "application/zip");
    let zip = r.bytes().await.unwrap();
    assert_eq!(&zip[..4], b"PK\x03\x04");
    let text = String::from_utf8_lossy(&zip);
    assert!(text.contains("Mein Handy ue/.obsidian/plugins/osynced/main.js"));
    assert!(text.contains("Mein Handy ue/.obsidian/community-plugins.json"));
    assert!(text.contains(&format!("\"server\": \"http://{}\"", s.host)));
    assert!(text.contains("\"token\": \"\""), "no token in the download");
}

#[test]
fn search_mode_switchable_unless_fixed() {
    use osynced_server::store::SearchMode;
    let dir = TempDir::new().unwrap();
    let st = Store::open(dir.path(), true).unwrap().with_search_from_settings().unwrap();
    assert_eq!(st.search_settings(), (SearchMode::Text, false), "default is text, not fixed");
    st.put_file("main", "a.md", 0, b"Mailserver und Projekt\n", "x").unwrap();
    assert_eq!(st.search("main", "projekt", false).unwrap().1.len(), 1, "words falls back to exact in text mode");
    assert_eq!(st.search("main", "proj", false).unwrap().1.len(), 1);
    // Switch to index at runtime: word search (prefix, ranked) works immediately.
    st.set_search_mode(SearchMode::Index).unwrap();
    assert_eq!(
        st.search("main", "server", false).unwrap().1.len(),
        0,
        "index: 'server' is not a word start in 'Mailserver'"
    );
    assert_eq!(st.search("main", "mail", false).unwrap().1.len(), 1);
    // New writes are indexed.
    st.put_file("main", "b.md", 0, b"Zertifikat erneuern\n", "x").unwrap();
    assert_eq!(st.search("main", "zert", false).unwrap().1.len(), 1);
    // Off: content search gone, names still work.
    st.set_search_mode(SearchMode::Off).unwrap();
    let (names, content) = st.search("main", "a.md", true).unwrap();
    assert_eq!((names.len(), content.len()), (1, 0));
    drop(st);
    // The choice survives a restart.
    let st = Store::open(dir.path(), true).unwrap().with_search_from_settings().unwrap();
    assert_eq!(st.search_mode(), SearchMode::Off);
    drop(st);
    // Fixed by configuration: can't be changed from the web UI.
    let st = Store::open(dir.path(), true).unwrap().with_search(SearchMode::Index).unwrap();
    assert_eq!(st.search_settings(), (SearchMode::Index, true));
    assert!(st.set_search_mode(SearchMode::Text).is_err());
    assert_eq!(st.search("main", "zert", false).unwrap().1.len(), 1, "index rebuilt on start");
}

#[tokio::test]
async fn vaults_create_list_search_all_and_starter() {
    let s = start().await;
    let (cookie, csrf) = s.session().await;
    let create = |name: &'static str, with_csrf: bool| {
        let mut r =
            s.post("/admin/api/vaults", &cookie).header(header::ORIGIN, s.origin()).json(&json!({ "name": name }));
        if with_csrf {
            r = r.header("x-csrf-token", &csrf);
        }
        r.send()
    };
    assert_eq!(create("arbeit", false).await.unwrap().status(), StatusCode::FORBIDDEN);
    assert_eq!(create("arbeit", true).await.unwrap().status(), StatusCode::CREATED);
    assert_eq!(create("arbeit", true).await.unwrap().status(), StatusCode::BAD_REQUEST, "duplicate");
    assert_eq!(create("böse name", true).await.unwrap().status(), StatusCode::BAD_REQUEST, "invalid name");

    // Files in two vaults: "main" by upload, "arbeit" (created empty first).
    let token = paired_token(&s, &cookie, &csrf, "t").await;
    for (vault, path, body) in
        [("main", "privat.md", "Mailserver privat\n"), ("arbeit", "kunde.md", "Mailserver beim Kunden\n")]
    {
        let r = s
            .http
            .put(format!("{}/v1/{vault}/file?path={path}&base_rev=0", s.url))
            .bearer_auth(&token)
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
    }
    assert_eq!(create("leer", true).await.unwrap().status(), StatusCode::CREATED);

    let o: Value = s
        .http
        .get(format!("{}/admin/api/overview", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let vaults: Vec<(String, u64, bool)> = o["vaults"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["name"].as_str().unwrap().to_string(), v["files"].as_u64().unwrap(), v["changed_at"].is_null()))
        .collect();
    assert_eq!(vaults, [("arbeit".into(), 1, false), ("leer".into(), 0, true), ("main".into(), 1, false)]);

    let r: Value = s
        .http
        .get(format!("{}/admin/api/search", s.url))
        .query(&[("q", "mailserver")])
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut hits: Vec<String> = r["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| format!("{}/{}", c["vault"].as_str().unwrap(), c["path"].as_str().unwrap()))
        .collect();
    hits.sort();
    assert_eq!(hits, ["arbeit/kunde.md", "main/privat.md"]);
    let r = s.http.get(format!("{}/admin/api/search?q=x", s.url)).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // Starter vault for the chosen vault: folder name and vault in the plugin config.
    let zip = s
        .http
        .get(format!("{}/admin/api/starter-vault?vault=arbeit&name=arbeit", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&zip);
    assert!(text.contains("arbeit/.obsidian/plugins/osynced/data.json"), "folder and plugin id");
    assert!(text.contains("\"vault\": \"arbeit\""), "vault preset");
}

#[tokio::test]
async fn settings_template_into_starter_vault() {
    use base64::Engine as _;
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let s = start().await;
    let (cookie, csrf) = s.session().await;
    let token = paired_token(&s, &cookie, &csrf, "mac").await;
    let put = |files: Value| {
        s.http.put(format!("{}/v1/main/template", s.url)).bearer_auth(&token).json(&json!({ "files": files })).send()
    };

    // Forbidden paths are rejected.
    for bad in ["workspace.json", "plugins/osynced/data.json", "../evil", "/abs", "plugins/x/.hidden"] {
        let r = put(json!([{ "path": bad, "data": b64("x") }])).await.unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    // Without a device token: refused.
    let r = s.http.put(format!("{}/v1/main/template", s.url)).json(&json!({"files": []})).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    let r = put(json!([
        { "path": "app.json", "data": b64("{\"vimMode\":true}") },
        { "path": "community-plugins.json", "data": b64("[\"dataview\",\"o-sync\"]") },
        { "path": "plugins/dataview/main.js", "data": b64("// dv") },
    ]))
    .await
    .unwrap();
    assert_eq!(r.status(), StatusCode::OK);

    let info: Value = s
        .http
        .get(format!("{}/admin/api/vaults/main/template", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!((info["files"].as_u64(), info["device"].as_str()), (Some(3), Some("mac")));

    let starter = |extra: &str| {
        s.http
            .get(format!("{}/admin/api/starter-vault?vault=main&name=n{extra}", s.url))
            .header(header::COOKIE, &cookie)
            .send()
    };
    let zip = starter("").await.unwrap().bytes().await.unwrap();
    let text = String::from_utf8_lossy(&zip);
    assert!(text.contains("n/.obsidian/app.json") && text.contains("{\"vimMode\":true}"));
    assert!(text.contains("n/.obsidian/plugins/dataview/main.js"));
    assert!(
        text.contains("\"dataview\",\n  \"osynced\""),
        "plugin list merged, old id dropped: {}",
        &text[text.find("[\n").unwrap_or(0)..][..60]
    );
    assert!(text.contains("n/.obsidian/plugins/osynced/data.json"));

    let zip = starter("&template=false").await.unwrap().bytes().await.unwrap();
    assert!(!String::from_utf8_lossy(&zip).contains("vimMode"), "template can be left out");

    // Prune must not remove the template blob.
    let store = Store::open(s._dir.path(), true).unwrap();
    store.prune(0, i64::MAX / 2).unwrap();
    assert_eq!(store.template_files("main").unwrap().unwrap().len(), 3);

    let r = s
        .http
        .delete(format!("{}/admin/api/vaults/main/template", s.url))
        .header(header::COOKIE, &cookie)
        .header(header::ORIGIN, s.origin())
        .header("x-csrf-token", &csrf)
        .header(header::CONTENT_TYPE, "application/json")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    let info: Value = s
        .http
        .get(format!("{}/admin/api/vaults/main/template", s.url))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(info.is_null());
}
