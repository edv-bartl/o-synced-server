use clap::{Parser, Subcommand};
use osynced_server::{router, store::Store};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "osynced-server", version, about = "o-synced server")]
struct Cli {
    /// Data directory (SQLite database + blobs).
    #[arg(long, env = "OSYNCED_DATA", default_value = "./data")]
    data: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the server (plain HTTP; put TLS in front via reverse proxy or Tailscale).
    Serve {
        #[arg(long, env = "OSYNCED_LISTEN", default_value = "127.0.0.1:8787")]
        listen: String,
        /// Never auto-merge: any edit on both sides becomes a conflict callout.
        #[arg(long, env = "OSYNCED_NO_AUTO_MERGE")]
        no_auto_merge: bool,
        /// Content search in the web interface: off (file names only), text (exact search over a
        /// stored copy of each note) or index (text + full-text word index). If unset, it is
        /// configurable in the web interface (default text).
        #[arg(long, env = "OSYNCED_SEARCH")]
        search: Option<osynced_server::store::SearchMode>,
        /// Keep old versions this many days (the current version always stays). Devices whose base
        /// is older get the server's version instead of a merge. If unset, it is configurable in
        /// the web interface (default 40).
        #[arg(long, env = "OSYNCED_KEEP_DAYS")]
        keep_days: Option<u32>,
        /// Maximum upload size in MB.
        #[arg(long, env = "OSYNCED_MAX_MB", default_value_t = 100)]
        max_mb: usize,
    },
    /// Set a new random admin password for the web interface and print it.
    ResetAdminPassword,
    /// Create a device and print its token (shown only once).
    AddDevice { name: String },
    /// Remove a device (its token stops working).
    RemoveDevice { name: String },
    /// List devices.
    Devices,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.cmd {
        Cmd::Serve { listen, no_auto_merge, max_mb, search, keep_days } => {
            let store = Store::open(&cli.data, !no_auto_merge)
                .map(|s| s.with_keep_days_fixed(keep_days))
                .and_then(|s| match search {
                    Some(m) => s.with_search(m),
                    None => s.with_search_from_settings(),
                })
                .map_err(|e| e.to_string())?;
            let env_pw = std::env::var("OSYNCED_ADMIN_PASSWORD").ok();
            if let Some(pw) = store.ensure_admin(env_pw.as_deref()).map_err(|e| e.to_string())? {
                tracing::warn!("====================================================================");
                tracing::warn!("Initial admin password for the web interface: {pw}");
                tracing::warn!("Shown only this once. Set a new one with: osynced-server reset-admin-password");
                tracing::warn!("====================================================================");
            }
            // Hourly: consistent DB copy for file-level backups. Daily: drop versions older than keep_days.
            let maint = Store::open(&cli.data, true).map_err(|e| e.to_string())?.with_keep_days_fixed(keep_days);
            let dir = cli.data.clone();
            tokio::task::spawn_blocking(move || {
                let mut hours = 0u64;
                loop {
                    if hours.is_multiple_of(24) {
                        match maint.prune_now() {
                            Ok((0, 0)) => {}
                            Ok((r, b)) => tracing::info!("pruned {r} old versions, {b} blobs"),
                            Err(e) => tracing::error!("prune failed: {e}"),
                        }
                    }
                    if let Err(e) = maint.snapshot(&dir) {
                        tracing::error!("backup snapshot failed: {e}");
                    }
                    hours += 1;
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                }
            });
            let listener = tokio::net::TcpListener::bind(&listen).await?;
            let (kd, fixed) = store.keep_days().map_err(|e| e.to_string())?;
            tracing::info!(
                "listening on {listen}, data in {}, search {}, keep versions {kd} days{}",
                cli.data.display(),
                store.search_mode().as_str(),
                if fixed { " (OSYNCED_KEEP_DAYS)" } else { " (web settings)" }
            );
            axum::serve(listener, router(store, max_mb * 1024 * 1024)).await?;
        }
        Cmd::ResetAdminPassword => {
            let store = Store::open(&cli.data, true).map_err(|e| e.to_string())?;
            let pw = osynced_server::store::random_password();
            store.set_admin_password(&pw).map_err(|e| e.to_string())?;
            println!("{pw}");
            eprintln!("(Sessions already logged in stay valid until the server restarts.)");
        }
        Cmd::AddDevice { name } => {
            let store = Store::open(&cli.data, true).map_err(|e| e.to_string())?;
            let token = store.add_device(&name).map_err(|e| e.to_string())?;
            println!("{token}");
        }
        Cmd::RemoveDevice { name } => {
            let store = Store::open(&cli.data, true).map_err(|e| e.to_string())?;
            if !store.remove_device(&name).map_err(|e| e.to_string())? {
                return Err(format!("no device named {name}").into());
            }
        }
        Cmd::Devices => {
            let store = Store::open(&cli.data, true).map_err(|e| e.to_string())?;
            for d in store.list_devices().map_err(|e| e.to_string())? {
                println!("{}", d.name);
            }
        }
    }
    Ok(())
}
