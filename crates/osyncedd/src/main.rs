use anyhow::Result;
use clap::{Parser, Subcommand};
use futures_util::StreamExt;
use notify::{RecursiveMode, Watcher};
use osyncedd::{Engine, Pushed};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};

/// Wait this long after the last file event before syncing.
const DEBOUNCE: Duration = Duration::from_millis(1000);
/// ...but never longer than this while events keep coming.
const MAX_DELAY: Duration = Duration::from_secs(5);
/// Pull this often even without a WebSocket notification.
const POLL: Duration = Duration::from_secs(30);
/// Full rescan of the folder (safety net for missed file events).
const RESCAN: Duration = Duration::from_secs(600);

#[derive(Parser)]
#[command(
    name = "osyncedd",
    version,
    about = "o-synced daemon: keeps a folder in sync with an o-synced server",
    after_help = "First connect a folder once:  osyncedd connect ~/Notes --server https://sync.example.com\n\
                  Then keep it in sync:         osyncedd run ~/Notes   (e.g. as a systemd --user service)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Connect a folder to a server, once: shows a link to approve this device in the web interface.
    Connect {
        /// Folder to sync (created if missing).
        dir: PathBuf,
        /// Server URL, e.g. https://sync.example.com
        #[arg(long, env = "OSYNCED_SERVER")]
        server: String,
        /// Vault name on the server.
        #[arg(long, env = "OSYNCED_VAULT", default_value = "main")]
        vault: String,
        /// Device name shown on the server (default: "osyncedd <hostname>").
        #[arg(long)]
        name: Option<String>,
    },
    /// Keep a connected folder in sync (run this as a service).
    Run {
        /// Folder to sync.
        dir: PathBuf,
        /// Server URL (default: the one saved by `connect`).
        #[arg(long, env = "OSYNCED_SERVER")]
        server: Option<String>,
        /// Vault name (default: the one saved by `connect`, else "main").
        #[arg(long, env = "OSYNCED_VAULT")]
        vault: Option<String>,
        /// Device token (default: the one saved by `connect`). Without one, osyncedd pairs right
        /// away and prints the link to approve (also visible in the journal).
        #[arg(long, env = "OSYNCED_TOKEN", hide_env_values = true)]
        token: Option<String>,
        /// Device name shown on the server when pairing.
        #[arg(long)]
        name: Option<String>,
        /// Sync once and exit.
        #[arg(long)]
        once: bool,
    },
}

enum Ev {
    Local(PathBuf),
    Pull,
    Rescan,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    match Cli::parse().cmd {
        Cmd::Connect { dir, server, vault, name } => connect(dir, server, vault, name).await,
        Cmd::Run { dir, server, vault, token, name, once } => run(dir, server, vault, token, name, once).await,
    }
}

/// Pair this folder with the server (prints the approval link) and save token + settings.
async fn pair_folder(dir: &std::path::Path, server: &str, vault: &str, name: Option<String>) -> Result<String> {
    let name = name.unwrap_or_else(|| format!("osyncedd {}", hostname()));
    let token = osyncedd::pair(server, &name, |url, code| {
        // stderr: visible in the terminal for `connect`, and in the journal when run as a service.
        eprintln!();
        eprintln!("  This device is not connected to the server yet.");
        eprintln!("  Open this link and allow the device:");
        eprintln!();
        eprintln!("    {url}");
        eprintln!();
        eprintln!("  Code to compare: {code}   (valid for 10 minutes)");
        eprintln!();
    })
    .await?;
    osyncedd::save_token(dir, &token)?;
    osyncedd::save_config(dir, server, vault)?;
    Ok(token)
}

async fn connect(dir: PathBuf, server: String, vault: String, name: Option<String>) -> Result<()> {
    std::fs::create_dir_all(&dir)?;
    osyncedd::migrate_state_dir(&dir)?;
    if osyncedd::load_token(&dir).is_some()
        && osyncedd::load_config(&dir).is_some_and(|(s, v)| s == server.trim_end_matches('/') && v == vault)
    {
        eprintln!("{} is already connected to {server} (vault {vault}).", dir.display());
        return Ok(());
    }
    pair_folder(&dir, &server, &vault, name).await?;
    eprintln!("  Connected. Token saved in {}", osyncedd::token_file(&dir).display());
    eprintln!();
    eprintln!("  Start syncing:   osyncedd run {}", dir.display());
    eprintln!("  or as a service: systemctl --user enable --now osyncedd");
    Ok(())
}

async fn run(
    dir: PathBuf,
    server: Option<String>,
    vault: Option<String>,
    token: Option<String>,
    name: Option<String>,
    once: bool,
) -> Result<()> {
    std::fs::metadata(&dir).map_err(|_| anyhow::anyhow!("folder {} does not exist", dir.display()))?;
    osyncedd::migrate_state_dir(&dir)?;
    let saved = osyncedd::load_config(&dir);
    let server = server.or_else(|| saved.as_ref().map(|(s, _)| s.clone())).ok_or_else(|| {
        anyhow::anyhow!(
            "{} is not connected yet: run `osyncedd connect {} --server <url>` first",
            dir.display(),
            dir.display()
        )
    })?;
    let vault = vault.or_else(|| saved.as_ref().map(|(_, v)| v.clone())).unwrap_or_else(|| "main".into());
    let token = match token.or_else(|| osyncedd::load_token(&dir)) {
        Some(t) => t,
        None => {
            tracing::warn!("not paired yet: waiting for approval (link below)");
            pair_folder(&dir, &server, &vault, name).await?
        }
    };
    let mut engine = Engine::open(&dir, &server, &vault, &token)?;
    tracing::info!("syncing {} with {} (vault {})", engine.root().display(), server, vault);

    if let Err(e) = engine.sync_all().await {
        if once {
            return Err(e);
        }
        tracing::warn!("initial sync failed, will retry: {e:#}");
    }
    if once {
        return Ok(());
    }

    let (tx, mut rx) = mpsc::unbounded_channel::<Ev>();

    let wtx = tx.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            for p in ev.paths {
                let _ = wtx.send(Ev::Local(p));
            }
        }
    })?;
    watcher.watch(engine.root(), RecursiveMode::Recursive)?;

    tokio::spawn(websocket(engine.ws_url(), engine.token().to_string(), tx.clone()));
    let ttx = tx.clone();
    tokio::spawn(async move {
        let mut poll = tokio::time::interval(POLL);
        let mut rescan = tokio::time::interval(RESCAN);
        poll.tick().await;
        rescan.tick().await;
        loop {
            tokio::select! {
                _ = poll.tick() => { let _ = ttx.send(Ev::Pull); }
                _ = rescan.tick() => { let _ = ttx.send(Ev::Rescan); }
            }
        }
    });

    // Paths that failed (server down, throttled, ...) are retried on the next poll.
    let mut failed: BTreeSet<String> = BTreeSet::new();
    while let Some(first) = rx.recv().await {
        let mut local: BTreeSet<String> = BTreeSet::new();
        let (mut pull, mut rescan) = (false, false);
        let mut take = |ev: Ev, local: &mut BTreeSet<String>| match ev {
            Ev::Local(p) => local.extend(engine.expand(&p).unwrap_or_default()),
            Ev::Pull => pull = true,
            Ev::Rescan => rescan = true,
        };
        take(first, &mut local);
        let start = Instant::now();
        while start.elapsed() < MAX_DELAY {
            // Only local edits need the quiet period; remote notifications are handled right away.
            let wait = if local.is_empty() { Duration::from_millis(50) } else { DEBOUNCE };
            match timeout(wait, rx.recv()).await {
                Ok(Some(ev)) => take(ev, &mut local),
                _ => break,
            }
        }

        if rescan {
            match engine.sync_all().await {
                Ok(()) => failed.clear(),
                Err(e) => tracing::warn!("rescan failed: {e:#}"),
            }
            continue;
        }
        if pull {
            local.append(&mut failed);
        }
        for p in local {
            match engine.push_retrying(&p).await {
                Ok(Pushed::Ok) => {}
                Ok(_) => {
                    failed.insert(p);
                }
                Err(e) => {
                    tracing::warn!("{p}: {e:#}");
                    failed.insert(p);
                }
            }
        }
        if pull {
            match engine.pull().await {
                Ok(dirty) => {
                    for p in dirty {
                        if let Err(e) = engine.push_retrying(&p).await {
                            tracing::warn!("{p}: {e:#}");
                            failed.insert(p);
                        }
                    }
                }
                Err(e) => tracing::warn!("pull failed: {e:#}"),
            }
        }
    }
    Ok(())
}

/// Listen for "something changed" notifications; reconnect with backoff.
async fn websocket(url: String, token: String, tx: mpsc::UnboundedSender<Ev>) {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut backoff = Duration::from_secs(1);
    loop {
        // Token in the Authorization header, never in the URL.
        let req = url.as_str().into_client_request().map(|mut r| {
            if let Ok(v) = format!("Bearer {token}").parse() {
                r.headers_mut().insert("authorization", v);
            }
            r
        });
        let conn = match req {
            Ok(r) => tokio_tungstenite::connect_async(r).await,
            Err(e) => Err(e),
        };
        match conn {
            Ok((mut ws, _)) => {
                tracing::info!("live updates connected");
                backoff = Duration::from_secs(1);
                while let Some(msg) = ws.next().await {
                    match msg {
                        Ok(m) if m.is_text() => {
                            let _ = tx.send(Ev::Pull);
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
                tracing::warn!("live updates disconnected");
                let _ = tx.send(Ev::Pull);
            }
            Err(e) => tracing::debug!("websocket: {e}"),
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(60));
    }
}

fn hostname() -> String {
    std::process::Command::new("hostname")
        .arg("-s")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "computer".into())
}
