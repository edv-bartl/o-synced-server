//! "Starter vault": an empty Obsidian vault with the osynced plugin pre-installed and the server URL
//! filled in, as a ZIP download from the web UI. No token inside: the device pairs via the normal
//! device flow when the user clicks "Verbinden".

use crate::{App, admin::Admin, store::check_vault};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

// Copy of the built osynced-plugin (refresh with scripts/update-plugin.sh).
const PLUGIN_MAIN: &str = include_str!("../plugin-dist/main.js");
const PLUGIN_MANIFEST: &str = include_str!("../plugin-dist/manifest.json");
const PLUGIN_STYLES: &str = include_str!("../plugin-dist/styles.css");

#[derive(Deserialize)]
pub struct StarterQ {
    #[serde(default = "default_vault")]
    vault: String,
    #[serde(default)]
    name: Option<String>,
    /// Include the vault's settings template (default: yes, if there is one).
    #[serde(default)]
    template: Option<bool>,
}

fn default_vault() -> String {
    "main".into()
}

#[derive(Deserialize)]
pub struct TemplateUpload {
    /// (path relative to the config folder, base64 content)
    files: Vec<TemplateFile>,
}

#[derive(Deserialize)]
pub struct TemplateFile {
    path: String,
    data: String,
}

/// `PUT /v1/{vault}/template` from a paired device: replace the vault's settings template.
pub async fn put_template(
    State(app): State<Arc<App>>,
    crate::Device(device): crate::Device,
    axum::extract::Path(vault): axum::extract::Path<String>,
    axum::Json(up): axum::Json<TemplateUpload>,
) -> Result<Response, crate::store::Error> {
    use base64::Engine as _;
    let files = up
        .files
        .into_iter()
        .map(|f| {
            base64::engine::general_purpose::STANDARD
                .decode(f.data)
                .map(|d| (f.path, d))
                .map_err(|_| crate::store::Error::BadRequest("invalid base64".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let info = crate::blocking(move || app.store.set_template(&vault, &device, &files)).await?;
    tracing::info!("settings template saved by {} ({} files)", info.device, info.files);
    Ok(axum::Json(json!({"files": info.files, "size": info.size})).into_response())
}

pub async fn starter_vault(
    State(app): State<Arc<App>>,
    _a: Admin,
    headers: HeaderMap,
    Query(q): Query<StarterQ>,
) -> Result<Response, crate::store::Error> {
    check_vault(&q.vault)?;
    // ASCII only: some unzip tools ignore the ZIP UTF-8 flag and mangle umlauts.
    let folder: String = q
        .name
        .as_deref()
        .unwrap_or("Notes")
        .chars()
        .flat_map(|c| match c {
            'ä' => "ae".chars().collect::<Vec<_>>(),
            'ö' => "oe".chars().collect(),
            'ü' => "ue".chars().collect(),
            'Ä' => "Ae".chars().collect(),
            'Ö' => "Oe".chars().collect(),
            'Ü' => "Ue".chars().collect(),
            'ß' => "ss".chars().collect(),
            c if c.is_ascii_alphanumeric() || " -_".contains(c) => vec![c],
            _ => vec![],
        })
        .take(64)
        .collect::<String>()
        .trim()
        .to_string();
    let folder = if folder.is_empty() { "Notes".to_string() } else { folder };
    let server = crate::pair::base_url(&headers);
    let data = json!({"settings": {"server": server, "vault": q.vault, "token": "", "deviceName": ""}});
    let p = format!("{folder}/.obsidian/plugins/osynced");
    // Settings template of this vault first (if any and wanted); osynced's own files win.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut enabled: Vec<String> = Vec::new();
    if q.template.unwrap_or(true) {
        let a = app.clone();
        let v = q.vault.clone();
        if let Some(tpl) = crate::blocking(move || a.store.template_files(&v)).await? {
            for (path, data) in tpl {
                if path == "community-plugins.json" {
                    enabled = serde_json::from_slice(&data).unwrap_or_default();
                } else if !path.starts_with("plugins/osynced/") {
                    files.push((format!("{folder}/.obsidian/{path}"), data));
                }
            }
        }
    }
    enabled.retain(|id| id != "osynced" && id != "o-sync");
    enabled.push("osynced".into());
    files.extend([
        (format!("{folder}/.obsidian/community-plugins.json"), serde_json::to_vec_pretty(&enabled).unwrap()),
        (format!("{p}/main.js"), PLUGIN_MAIN.as_bytes().to_vec()),
        (format!("{p}/manifest.json"), PLUGIN_MANIFEST.as_bytes().to_vec()),
        (format!("{p}/styles.css"), PLUGIN_STYLES.as_bytes().to_vec()),
        (format!("{p}/data.json"), serde_json::to_vec_pretty(&data).unwrap()),
    ]);
    let zip = zip_store(&files);
    let mut r = ([(header::CONTENT_TYPE, "application/zip")], zip).into_response();
    // ASCII fallback + RFC 5987 UTF-8 name.
    let ascii: String =
        folder.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let utf8: String = folder
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{ascii}.zip\"; filename*=UTF-8''{utf8}.zip"))
    {
        r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(r)
}

// ---- minimal ZIP writer (stored, no compression) ------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// ZIP archive with the given (path, content) entries, stored uncompressed, UTF-8 names.
pub fn zip_store(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    const UTF8_FLAG: u16 = 1 << 11;
    // 2026-01-01 00:00 in DOS format; the exact timestamp doesn't matter.
    let (dos_time, dos_date): (u16, u16) = (0, ((2026 - 1980) << 9) | (1 << 5) | 1);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let (n, len) = (name.as_bytes(), data.len() as u32);
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes()); // version made by
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // version needed
            h.extend_from_slice(&UTF8_FLAG.to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // method: stored
            h.extend_from_slice(&dos_time.to_le_bytes());
            h.extend_from_slice(&dos_date.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&len.to_le_bytes());
            h.extend_from_slice(&len.to_le_bytes());
            h.extend_from_slice(&(n.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra len
            if central {
                h.extend_from_slice(&0u16.to_le_bytes()); // comment len
                h.extend_from_slice(&0u16.to_le_bytes()); // disk
                h.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
                h.extend_from_slice(&0u32.to_le_bytes()); // external attrs
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(n);
            h
        };
        out.extend(header(0x0403_4b50, false));
        out.extend_from_slice(data);
        central.extend(header(0x0201_4b50, true));
    }
    let cd_offset = out.len() as u32;
    let cd_len = central.len() as u32;
    out.extend(central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
