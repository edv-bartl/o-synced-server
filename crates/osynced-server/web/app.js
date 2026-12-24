// osynced web interface. Everything is rendered here; the server only serves JSON.
// Security: all note content is HTML-escaped before any markup is added; no inline handlers (CSP).
"use strict";

const $app = document.getElementById("app");
let csrf = "";
const cache = { files: {}, search: "text" };
const store = {
  get(k, d) { try { return localStorage.getItem(k) ?? d; } catch { return d; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { /* private mode */ } },
};

// ---- i18n: English by default, German if the browser prefers it -----------------------------
// Values may contain trusted markup; anything inserted via {vars} must be escaped by the caller.
const TEXTS = {
  en: {
      "never": "never",
      "justNow": "just now",
      "minAgo": "{n} min ago",
      "hAgo": "{n} h ago",
      "dAgo": "{n} days ago",
      "nav.home": "Overview",
      "nav.devices": "Devices",
      "nav.settings": "Settings",
      "logout": "Sign out",
      "login.pw": "Admin password",
      "login.button": "Sign in",
      "login.tooMany": "Too many failed attempts, please try again later.",
      "login.wrong": "Wrong password.",
      "files": "{n} files",
      "file1": "1 file",
      "noData": "No data yet. Connect the plugin or the daemon, see <a href=\"#/devices\">Devices</a>.",
      "tag.deleted": "deleted",
      "tag.merged": "merged",
      "search.namesOnly": "Search file names…",
      "search.notes": "Search notes: name and content…",
      "search.button": "Search",
      "recent": "Recent changes",
      "th.file": "File",
      "th.vault": "Vault",
      "th.device": "Device",
      "th.when": "When",
      "noChanges": "No changes yet",
      "search.names": "File names",
      "search.content": "Content",
      "none": "none",
      "search.vaultNames": "Search {n} files (names)…",
      "search.vault": "Search {n} files: name and content…",
      "noFiles": "No files",
      "mode.exact": "Exact",
      "mode.exactTip": "Text anywhere, even inside words",
      "mode.words": "Words",
      "mode.wordsTip": "Word beginnings in any order, ranked by relevance",
      "err.fileNotFound": "File not found",
      "err.revNotFound": "Revision {rev} not found",
      "file.deletedInRev": "The file was deleted in this revision.",
      "download": "Download",
      "note.stale_upload": "stale, not applied",
      "note.server_kept": "server version kept",
      "tab.view": "View",
      "tab.source": "Source",
      "file.viewingOld": "You are viewing <b>rev {rev}</b> by {device} ({date}).",
      "file.restore": "Restore this version",
      "file.revision": "Revision",
      "sessionExpired": "Session expired",
      "conflict.header": "Conflict: both versions kept, please resolve",
      "dev.block": "Block",
      "dev.blockSure": "Really block?",
      "dev.title": "Devices",
      "dev.starterTitle": "Or: starter vault with everything pre-filled",
      "dev.starterText": "An empty Obsidian vault with osynced (the community plugin, updated by Obsidian) and server and vault already filled in. Unzip it, put the folder where Obsidian keeps its vaults, open it, trust the plugins, then tap “Connect” in the osynced settings.",
      "dev.starterName": "Name of the vault folder",
      "dev.starterDefault": "Notes",
      "dev.starterButton": "Download starter vault",
      "dev.connectHelp": "<b>Computer without Obsidian</b> (Linux/macOS, e.g. for an AI agent): install and connect the daemon with <pre class='cmd'>curl -fsSL https://raw.githubusercontent.com/edv-bartl/osynced-server/main/scripts/install-osyncedd.sh | sh -s -- --server {origin} --dir ~/Notes --vault {vault}</pre> The device shows a link and a code: open the link (or enter the code) and allow.",
      "dev.vaultFor": "Vault for the new device",
      "dev.catalogTitle": "Obsidian (desktop or phone)",
      "dev.catalogText": "Install <b>osynced</b> from Obsidian's community plugins. In its settings enter server <code>{origin}</code> and vault <code>{vault}</code>, then click “Connect” and allow the device here.",
      "dev.catalogOpen": "Open in Obsidian",
      "dev.catalogWeb": "Plugin page",
      "dev.enterCode": "Enter pairing code",
      "th.lastSeen": "Last seen",
      "th.since": "Connected since",
      "th.changes": "Changes",
      "noDevices": "No devices yet",
      "pair.title": "Connect device",
      "pair.codeLabel": "Code shown on the device",
      "pair.next": "Continue",
      "pair.gone": "This request doesn't exist (any more). Pairing requests expire after 10 minutes; start again on the device.",
      "pair.alreadyApproved": "This request has already been approved.",
      "pair.alreadyDenied": "This request has already been denied.",
      "pair.warning": "A device wants access to your notes. <b>Only allow it if exactly this code is showing on your device right now.</b> If someone sent you this link: deny.",
      "pair.requested": "Requested",
      "pair.ip": "IP address",
      "pair.program": "Program",
      "pair.unknown": "unknown",
      "pair.expiresIn": "Expires in",
      "pair.minutes": "{n} min",
      "pair.name": "Device name",
      "pair.allow": "Allow",
      "pair.deny": "Deny",
      "pair.toDevices": "Go to devices",
      "pair.done": "<b>“{name}” is connected.</b> The device will sync within a few seconds.",
      "pair.deniedDone": "Request denied.",
      "set.title": "Settings",
      "set.version": "Server version",
      "set.history": "History",
      "set.keepDays": "Keep old versions (days)",
      "set.save": "Save",
      "set.keepFixed": "Set by <code>OSYNCED_KEEP_DAYS</code> when the server starts.",
      "set.keepHelp": "Older versions are deleted; the current version of every file always stays. A device that was offline for longer gets the server version instead of a merge; its version goes into the history.",
      "set.search": "Search",
      "set.searchOff": "Off (file names only)",
      "set.searchText": "Exact search over the text",
      "set.searchIndex": "Exact and word search (with index)",
      "set.searchFixed": "Set by <code>OSYNCED_SEARCH</code> (off, text, index) when the server starts.",
      "set.searchHelp": "Text keeps a copy of every note for exact search. Index adds a word index (ranked, word beginnings in any order) and takes some extra space. Switching builds or removes them right away.",
      "set.pwTitle": "Change admin password",
      "set.pwOld": "Current password",
      "set.pwNew": "New password (at least 12 characters)",
      "set.pwNew2": "Repeat new password",
      "set.pwButton": "Change",
      "set.pwNote": "Changing it signs out all other sessions.",
      "set.confirmShrink": "Versions older than {n} days will be deleted right away. Click Save again to confirm.",
      "set.saved": "Saved.",
      "set.pruned": "{n} old versions deleted.",
      "set.pwMismatch": "The two new passwords don't match.",
      "set.pwChanged": "Password changed. All other sessions have been signed out.",
      "error": "Error:",
      "vaults": "Vaults",
      "vault.empty": "empty",
      "vault.new": "New vault",
      "vault.namePh": "name, e.g. work",
      "vault.nameRule": "Letters, digits, - and _ (this is the name devices connect with; it can't be changed later).",
      "vault.create": "Create",
      "search.allVaults": "All vaults",
      "dev.starterVault": "Vault"
  },
  de: {
      "never": "nie",
      "justNow": "gerade eben",
      "minAgo": "vor {n} Min",
      "hAgo": "vor {n} Std",
      "dAgo": "vor {n} Tagen",
      "nav.home": "Übersicht",
      "nav.devices": "Geräte",
      "nav.settings": "Einstellungen",
      "logout": "Abmelden",
      "login.pw": "Admin-Passwort",
      "login.button": "Anmelden",
      "login.tooMany": "Zu viele Fehlversuche, bitte später erneut versuchen.",
      "login.wrong": "Passwort falsch.",
      "files": "{n} Dateien",
      "file1": "1 Datei",
      "noData": "Noch keine Daten. Verbinde Plugin oder Daemon, siehe <a href=\"#/devices\">Geräte</a>.",
      "tag.deleted": "gelöscht",
      "tag.merged": "gemerged",
      "search.namesOnly": "Dateinamen durchsuchen…",
      "search.notes": "Notizen durchsuchen: Name und Inhalt…",
      "search.button": "Suchen",
      "recent": "Letzte Änderungen",
      "th.file": "Datei",
      "th.device": "Gerät",
      "th.when": "Wann",
      "noChanges": "Noch keine Änderungen",
      "search.names": "Dateinamen",
      "search.content": "Inhalte",
      "none": "keine",
      "search.vaultNames": "{n} Dateien durchsuchen (Namen)…",
      "search.vault": "{n} Dateien durchsuchen: Name und Inhalt…",
      "noFiles": "Keine Dateien",
      "mode.exact": "Exakt",
      "mode.exactTip": "Zeichenfolge irgendwo im Text, auch mitten im Wort",
      "mode.words": "Wörter",
      "mode.wordsTip": "Wortanfänge in beliebiger Reihenfolge, nach Relevanz sortiert",
      "err.fileNotFound": "Datei nicht gefunden",
      "err.revNotFound": "Revision {rev} nicht gefunden",
      "file.deletedInRev": "In dieser Revision wurde die Datei gelöscht.",
      "download": "Herunterladen",
      "note.stale_upload": "veraltet, nicht übernommen",
      "note.server_kept": "Server-Stand beibehalten",
      "tab.view": "Ansicht",
      "tab.source": "Quelltext",
      "file.viewingOld": "Du siehst <b>rev {rev}</b> von {device} ({date}).",
      "file.restore": "Diese Version wiederherstellen",
      "sessionExpired": "Sitzung abgelaufen",
      "conflict.header": "Konflikt: beide Versionen behalten, bitte auflösen",
      "dev.block": "Sperren",
      "dev.blockSure": "Wirklich sperren?",
      "dev.title": "Geräte",
      "dev.starterTitle": "Oder: Start-Vault mit allem vorausgefüllt",
      "dev.starterText": "Ein leerer Obsidian-Vault mit osynced (das Community-Plugin, Obsidian hält es aktuell), Server und Vault schon eingetragen. Entpacken, den Ordner dorthin legen, wo Obsidian seine Vaults hat, öffnen, Erweiterungen vertrauen, in den osynced-Einstellungen auf „Verbinden“ tippen.",
      "dev.starterName": "Name des Vault-Ordners",
      "dev.starterDefault": "Notizen",
      "dev.starterButton": "Start-Vault herunterladen",
      "dev.connectHelp": "<b>Rechner ohne Obsidian</b> (Linux/macOS, z. B. für einen KI-Agenten): Daemon installieren und verbinden mit <pre class='cmd'>curl -fsSL https://raw.githubusercontent.com/edv-bartl/osynced-server/main/scripts/install-osyncedd.sh | sh -s -- --server {origin} --dir ~/Notizen --vault {vault}</pre> Das Gerät zeigt einen Link und einen Code: Link öffnen (oder Code eingeben) und zulassen.",
      "dev.vaultFor": "Vault für das neue Gerät",
      "dev.catalogTitle": "Obsidian (Desktop oder Handy)",
      "dev.catalogText": "<b>osynced</b> aus den Community-Plugins von Obsidian installieren. In dessen Einstellungen Server <code>{origin}</code> und Vault <code>{vault}</code> eintragen, „Verbinden“ klicken und das Gerät hier zulassen.",
      "dev.catalogOpen": "In Obsidian öffnen",
      "dev.catalogWeb": "Plugin-Seite",
      "dev.enterCode": "Kopplungscode eingeben",
      "th.lastSeen": "Zuletzt gesehen",
      "th.since": "Verbunden seit",
      "th.changes": "Änderungen",
      "noDevices": "Noch keine Geräte",
      "pair.title": "Gerät verbinden",
      "pair.codeLabel": "Code, der auf dem Gerät angezeigt wird",
      "pair.next": "Weiter",
      "pair.gone": "Diese Anfrage gibt es nicht (mehr). Kopplungsanfragen verfallen nach 10 Minuten. Am Gerät neu starten.",
      "pair.alreadyApproved": "Diese Anfrage wurde schon zugelassen.",
      "pair.alreadyDenied": "Diese Anfrage wurde schon abgelehnt.",
      "pair.warning": "Ein Gerät möchte Zugriff auf deine Notizen. <b>Nur zulassen, wenn genau dieser Code gerade auf deinem Gerät angezeigt wird.</b> Wenn dir jemand diesen Link geschickt hat: ablehnen.",
      "pair.requested": "Angefragt",
      "pair.ip": "IP-Adresse",
      "pair.program": "Programm",
      "pair.unknown": "unbekannt",
      "pair.expiresIn": "Läuft ab in",
      "pair.minutes": "{n} Min",
      "pair.name": "Name des Geräts",
      "pair.allow": "Zulassen",
      "pair.deny": "Ablehnen",
      "pair.toDevices": "Zu den Geräten",
      "pair.done": "<b>„{name}“ ist verbunden.</b> Das Gerät synchronisiert in wenigen Sekunden.",
      "pair.deniedDone": "Anfrage abgelehnt.",
      "set.title": "Einstellungen",
      "set.version": "Server-Version",
      "set.history": "Verlauf",
      "set.keepDays": "Alte Versionen aufheben (Tage)",
      "set.save": "Speichern",
      "set.keepFixed": "Festgelegt über <code>OSYNCED_KEEP_DAYS</code> beim Start des Servers.",
      "set.keepHelp": "Ältere Versionen werden gelöscht, die aktuelle Version jeder Datei bleibt immer. Ein Gerät, das länger offline war, bekommt den Server-Stand statt eines Merges; seine Version landet im Verlauf.",
      "set.search": "Suche",
      "set.searchOff": "Aus (nur Dateinamen)",
      "set.searchText": "Exakt-Suche über den Text",
      "set.searchIndex": "Exakt- und Wörter-Suche (mit Index)",
      "set.searchFixed": "Festgelegt über <code>OSYNCED_SEARCH</code> (off, text, index) beim Start des Servers.",
      "set.searchHelp": "Text hält eine Kopie jeder Notiz für die Exakt-Suche. Index fügt einen Wortindex hinzu (nach Relevanz, Wortanfänge in beliebiger Reihenfolge) und braucht etwas mehr Platz. Beim Umschalten wird beides sofort aufgebaut bzw. entfernt.",
      "set.pwTitle": "Admin-Passwort ändern",
      "set.pwOld": "Aktuelles Passwort",
      "set.pwNew": "Neues Passwort (mind. 12 Zeichen)",
      "set.pwNew2": "Neues Passwort wiederholen",
      "set.pwButton": "Ändern",
      "set.pwNote": "Beim Ändern werden alle anderen Sitzungen beendet.",
      "set.confirmShrink": "Versionen älter als {n} Tage werden sofort gelöscht. Zum Bestätigen nochmal auf Speichern klicken.",
      "set.saved": "Gespeichert.",
      "set.pruned": "{n} alte Versionen gelöscht.",
      "set.pwMismatch": "Die beiden neuen Passwörter stimmen nicht überein.",
      "set.pwChanged": "Passwort geändert. Alle anderen Sitzungen wurden abgemeldet.",
      "error": "Fehler:",
      "vaults": "Vaults",
      "vault.empty": "leer",
      "vault.new": "Neuer Vault",
      "vault.namePh": "Name, z. B. arbeit",
      "vault.nameRule": "Buchstaben, Ziffern, - und _ (mit diesem Namen verbinden sich die Geräte; er lässt sich später nicht ändern).",
      "vault.create": "Anlegen",
      "search.allVaults": "Alle Vaults"
  },
};
const LANG = (navigator.languages || [navigator.language || "en"]).map((l) => l.slice(0, 2)).find((l) => TEXTS[l]) || "en";
document.documentElement.lang = LANG;
function tr(key, vars = {}) {
  const t = TEXTS[LANG][key] ?? TEXTS.en[key] ?? key;
  return t.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m));
}
const noteText = (n) => (TEXTS.en["note." + n] ? tr("note." + n) : n);

// ---- helpers ---------------------------------------------------------------------------------

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const enc = encodeURIComponent;

function when(ts) {
  if (!ts) return tr("never");
  const d = Math.round(Date.now() / 1000 - ts);
  if (d < 60) return tr("justNow");
  if (d < 3600) return tr("minAgo", { n: Math.round(d / 60) });
  if (d < 86400) return tr("hAgo", { n: Math.round(d / 3600) });
  if (d < 86400 * 30) return tr("dAgo", { n: Math.round(d / 86400) });
  return new Date(ts * 1000).toLocaleDateString();
}
const fullDate = (ts) => (ts ? new Date(ts * 1000).toLocaleString() : "");
const whenHtml = (ts) => `<span title="${esc(fullDate(ts))}">${esc(when(ts))}</span>`;

const filesText = (n) => (n === 1 ? tr("file1") : tr("files", { n }));

function size(n) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

class AuthError extends Error {}

async function api(method, url, body) {
  const opt = { method, credentials: "same-origin", headers: {} };
  if (method !== "GET") {
    opt.headers["Content-Type"] = "application/json";
    opt.headers["X-CSRF-Token"] = csrf;
    opt.body = JSON.stringify(body ?? {});
  }
  const r = await fetch(url, opt);
  if (r.status === 401) throw new AuthError();
  if (!r.ok) throw new Error((await r.text()) || `HTTP ${r.status}`);
  if (r.status === 204) return null;
  const ct = r.headers.get("content-type") || "";
  return ct.includes("json") ? r.json() : r.text();
}

async function blobText(hash) {
  const r = await fetch(`/admin/api/blob/${hash}`, { credentials: "same-origin" });
  if (r.status === 401) throw new AuthError();
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.text();
}

function view(html) {
  $app.innerHTML = html;
}

function shell(active, inner) {
  const nav = [["#/", tr("nav.home"), "home"], ["#/devices", tr("nav.devices"), "devices"], ["#/settings", tr("nav.settings"), "settings"]];
  return `<header><a class="brand" href="#/">osynced</a><nav>${nav
    .map(([h, t, k]) => `<a href="${h}" class="${k === active ? "active" : ""}">${t}</a>`)
    .join("")}</nav><button id="logout">${tr("logout")}</button></header><main>${inner}</main>`;
}

function bindShell() {
  document.getElementById("logout")?.addEventListener("click", async () => {
    try { await api("POST", "/admin/api/logout"); } catch { /* ignore */ }
    csrf = "";
    location.hash = "#/";
    route();
  });
}

const isMd = (p) => /\.(md|txt)$/i.test(p);
const isImg = (p) => /\.(png|jpe?g|gif|webp)$/i.test(p);
const fileUrl = (vault, path, rev) => `#/v/${enc(vault)}/f/${enc(path)}${rev ? `@${rev}` : ""}`;

// ---- login -----------------------------------------------------------------------------------

function showLogin(msg) {
  view(`<div class="login panel pad">
    <h1>osynced</h1>
    <form id="lf" autocomplete="on">
      <input type="password" id="pw" placeholder="${tr("login.pw")}" autocomplete="current-password" autofocus>
      <div class="row" style="margin-top:10px"><button class="primary" type="submit">${tr("login.button")}</button></div>
      <div class="err" id="err">${esc(msg || "")}</div>
    </form></div>`);
  document.getElementById("lf").addEventListener("submit", async (e) => {
    e.preventDefault();
    const err = document.getElementById("err");
    try {
      const r = await fetch("/admin/api/login", {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ password: document.getElementById("pw").value }),
      });
      if (r.status === 429) { err.textContent = tr("login.tooMany"); return; }
      if (!r.ok) { err.textContent = tr("login.wrong"); return; }
      csrf = (await r.json()).csrf;
      route();
    } catch (x) {
      err.textContent = String(x.message || x);
    }
  });
}

// ---- overview --------------------------------------------------------------------------------

async function showOverview() {
  const o = await api("GET", "/admin/api/overview");
  cache.search = o.search;
  cache.vaults = o.vaults.map((v) => v.name);
  const vaultRows = o.vaults.map((v) => `<a class="item" href="#/v/${enc(v.name)}"><span class="name">🗄 <b>${esc(v.name)}</b></span>
      <span class="meta">${filesText(v.files)} · ${esc(size(v.size))} · ${v.changed_at ? esc(when(v.changed_at)) : esc(tr("vault.empty"))}</span></a>`).join("");
  const recent = o.recent.map((c) => `<tr>
      <td>${c.deleted ? `<span class="muted">${esc(c.path)}</span>` : `<a href="${fileUrl(c.vault, c.path)}">${esc(c.path)}</a>`}
        ${c.deleted ? `<span class="tag red">${tr("tag.deleted")}</span>` : ""}${c.merged ? `<span class="tag">${tr("tag.merged")}</span>` : ""}</td>
      <td class="muted">${esc(c.vault)}</td><td>${esc(c.device)}</td><td class="muted">${whenHtml(c.at)}</td></tr>`).join("");
  const sel = `font:inherit;padding:8px;border-radius:6px;border:1px solid var(--line);background:var(--panel);color:var(--text)`;
  const search = o.vaults.length ? `<form id="os" class="row" style="margin-bottom:16px">
      <input type="search" id="oq" placeholder="${o.search === "off" ? tr("search.namesOnly") : tr("search.notes")}" autofocus>
      ${o.vaults.length > 1 ? `<select id="ov" style="${sel}"><option value="">${tr("search.allVaults")}</option>${o.vaults.map((v) => `<option value="${esc(v.name)}">${esc(v.name)}</option>`).join("")}</select>` : ""}
      <button class="primary" type="submit">${tr("search.button")}</button></form>` : "";
  view(shell("home", `<h1>${tr("nav.home")}</h1>${search}
    ${o.vaults.length ? `<div class="panel list" style="max-width:640px">${vaultRows}</div>` : `<div class="panel pad muted">${tr("noData")}</div>`}
    <h2>${tr("recent")}</h2>
    <div class="panel scroll"><table><thead><tr><th>${tr("th.file")}</th><th>${tr("th.vault")}</th><th>${tr("th.device")}</th><th>${tr("th.when")}</th></tr></thead>
    <tbody>${recent || `<tr><td colspan="4" class="muted">${tr("noChanges")}</td></tr>`}</tbody></table></div>`));
  bindShell();
  document.getElementById("os")?.addEventListener("submit", (e) => {
    e.preventDefault();
    const q = document.getElementById("oq").value.trim();
    const v = o.vaults.length > 1 ? document.getElementById("ov").value : o.vaults[0].name;
    if (q) location.hash = v ? `#/v/${enc(v)}/s/${enc(q)}` : `#/search/${enc(q)}`;
  });
}

/** Search across all vaults; every hit is labelled with its vault. */
async function showSearchAll(q) {
  const mode = cache.search === "index" ? store.get("osynced.searchMode", "exact") : "exact";
  const r = await api("GET", `/admin/api/search?q=${enc(q)}&mode=${mode}`);
  cache.search = r.search;
  const vtag = (v) => `<span class="tag">${esc(v)}</span>`;
  const head = (label, n) => `<div class="pad small muted" style="padding:8px 14px;border-bottom:1px solid var(--line)"><b>${label}</b> · ${n}</div>`;
  const none = `<div class="pad small muted" style="padding:8px 14px;border-bottom:1px solid var(--line)">${tr("none")}</div>`;
  const names = r.names.map((f) => `<a class="item" href="${fileUrl(f.vault, f.path)}"><span class="name">📄 ${esc(f.path)} ${vtag(f.vault)}</span>
      <span class="meta">${esc(f.device)} · ${esc(when(f.at))}</span></a>`).join("");
  const content = r.content.map((c) => `<a class="item" href="${fileUrl(c.vault, c.path)}" style="display:block">
      <div class="name">📄 ${esc(c.path)} ${vtag(c.vault)}</div>
      <div class="meta" style="white-space:normal;margin-top:2px">${snippet(c.snippet)}</div></a>`).join("");
  const rows = [head(tr("search.names"), r.names.length), names || none];
  if (r.search !== "off") rows.push(head(tr("search.content"), `${r.content.length}${r.content.length === 50 ? "+" : ""}`), content || none);
  view(shell("home", `<div class="crumbs"><a href="#/">${tr("nav.home")}</a> / ${tr("search.allVaults")}</div>
    <div class="row" style="margin-bottom:12px">${modeSwitch()}<input type="search" id="q" value="${esc(q)}" placeholder="${tr("search.notes")}"></div>
    <div class="panel list">${rows.join("")}</div>`));
  bindShell();
  document.querySelectorAll("[data-smode]").forEach((b) => b.addEventListener("click", () => {
    store.set("osynced.searchMode", b.dataset.smode);
    showSearchAll(q).catch(fail);
  }));
  const qi = document.getElementById("q");
  let t;
  qi.addEventListener("input", () => {
    clearTimeout(t);
    t = setTimeout(() => {
      const v = qi.value.trim();
      if (!v) return;
      history.replaceState(null, "", `#/search/${enc(v)}`);
      showSearchAll(v).then(() => {
        const n = document.getElementById("q");
        n.focus();
        n.setSelectionRange(n.value.length, n.value.length);
      }).catch(fail);
    }, 250);
  });
}

// ---- file browser ----------------------------------------------------------------------------

async function loadFiles(vault, fresh) {
  if (fresh || !cache.files[vault]) cache.files[vault] = await api("GET", `/admin/api/vaults/${enc(vault)}/files`);
  return cache.files[vault];
}

async function showVault(vault, dir, q) {
  const files = await loadFiles(vault, true);
  const prefix = dir ? dir + "/" : "";
  let rows;
  if (q) {
    const mode = cache.search === "index" ? store.get("osynced.searchMode", "exact") : "exact";
    const r = await api("GET", `/admin/api/vaults/${enc(vault)}/search?q=${enc(q)}&mode=${mode}`);
    const names = r.names.map((f) => fileRow(vault, f, f.path)).join("");
    cache.search = r.search;
    const content = r.content.map((c) => `<a class="item" href="${fileUrl(vault, c.path)}" style="display:block">
        <div class="name">📄 ${esc(c.path)}</div>
        <div class="meta" style="white-space:normal;margin-top:2px">${snippet(c.snippet)}</div></a>`).join("");
    rows = [`<div class="pad small muted" style="padding:8px 14px;border-bottom:1px solid var(--line)"><b>${tr("search.names")}</b> · ${r.names.length}</div>`,
      names || `<div class="pad small muted" style="padding:8px 14px;border-bottom:1px solid var(--line)">${tr("none")}</div>`];
    if (r.search !== "off") rows.push(
      `<div class="pad small muted" style="padding:8px 14px;border-bottom:1px solid var(--line)"><b>${tr("search.content")}</b> · ${r.content.length}${r.content.length === 50 ? "+" : ""}</div>`,
      content || `<div class="pad small muted" style="padding:8px 14px">${tr("none")}</div>`);
  } else {
    const folders = new Map();
    const here = [];
    for (const f of files) {
      if (!f.path.startsWith(prefix)) continue;
      const rest = f.path.slice(prefix.length);
      const i = rest.indexOf("/");
      if (i === -1) here.push(f);
      else {
        const name = rest.slice(0, i);
        const cur = folders.get(name) || { n: 0, at: 0 };
        folders.set(name, { n: cur.n + 1, at: Math.max(cur.at, f.at) });
      }
    }
    rows = [...folders.entries()].sort(([a], [b]) => a.localeCompare(b, "de")).map(([name, v]) =>
      `<a class="item" href="#/v/${enc(vault)}/d/${enc(prefix + name)}"><span class="name">📁 ${esc(name)}</span>
        <span class="meta">${filesText(v.n)} · ${esc(when(v.at))}</span></a>`)
      .concat(here.map((f) => fileRow(vault, f, f.path.slice(prefix.length))));
  }
  const crumbs = [`<a href="#/v/${enc(vault)}">${esc(vault)}</a>`];
  if (dir) {
    let acc = "";
    for (const part of dir.split("/")) {
      acc = acc ? `${acc}/${part}` : part;
      crumbs.push(`<a href="#/v/${enc(vault)}/d/${enc(acc)}">${esc(part)}</a>`);
    }
  }
  view(shell("", `<div class="crumbs"><a href="#/">${tr("nav.home")}</a> / ${crumbs.join(" / ")}</div>
    <div class="row" style="margin-bottom:12px">${modeSwitch()}<input type="search" id="q" placeholder="${tr(cache.search === "off" ? "search.vaultNames" : "search.vault", { n: files.length })}" value="${esc(q || "")}"></div>
    <div class="panel list">${rows.join("") || `<div class="pad muted">${tr("noFiles")}</div>`}</div>`));
  bindShell();
  document.querySelectorAll("[data-smode]").forEach((b) => b.addEventListener("click", () => {
    store.set("osynced.searchMode", b.dataset.smode);
    showVault(vault, dir, q).catch(fail);
  }));
  const qi = document.getElementById("q");
  let t;
  qi.addEventListener("input", () => {
    clearTimeout(t);
    t = setTimeout(() => {
      const v = qi.value.trim();
      history.replaceState(null, "", v ? `#/v/${enc(vault)}/s/${enc(v)}` : `#/v/${enc(vault)}${dir ? `/d/${enc(dir)}` : ""}`);
      showVault(vault, v ? "" : dir, v).then(() => {
        const n = document.getElementById("q");
        n.focus();
        n.setSelectionRange(n.value.length, n.value.length);
      }).catch(fail);
    }, 250);
  });
}

function modeSwitch() {
  if (cache.search !== "index") return ""; // only one mode available
  const m = store.get("osynced.searchMode", "exact");
  const b = (k, t, tip) => `<button type="button" data-smode="${k}" title="${tip}" class="${m === k ? "on" : ""}">${t}</button>`;
  return `<div class="tabs" style="margin:0">${b("exact", tr("mode.exact"), tr("mode.exactTip"))}${b("words", tr("mode.words"), tr("mode.wordsTip"))}</div>`;
}

/** Server snippet: hits are wrapped in \u0001…\u0002. Escape first, then add <mark>. */
function snippet(s) {
  return esc(s).replace(/\u0001/g, "<mark>").replace(/\u0002/g, "</mark>").replace(/\n+/g, " ");
}

function fileRow(vault, f, label) {
  const icon = isMd(f.path) ? "📄" : isImg(f.path) ? "🖼" : "📎";
  return `<a class="item" href="${fileUrl(vault, f.path)}"><span class="name">${icon} ${esc(label)}</span>
    <span class="meta">${esc(f.device)} · ${esc(when(f.at))}</span></a>`;
}

// ---- file view -------------------------------------------------------------------------------

async function showFile(vault, path, rev, mode) {
  const files = await loadFiles(vault, true);
  const hist = await api("GET", `/admin/api/vaults/${enc(vault)}/history?path=${enc(path)}`);
  if (!hist.length) throw new Error(tr("err.fileNotFound"));
  const current = hist[0];
  const shown = rev ? hist.find((h) => h.rev === rev) : current;
  if (!shown) throw new Error(tr("err.revNotFound", { rev }));
  const dir = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";

  let body;
  if (!shown.hash) {
    body = `<div class="pad muted">${tr("file.deletedInRev")}</div>`;
  } else if (isMd(path)) {
    const text = await blobText(shown.hash);
    body = mode === "raw" ? `<pre class="raw">${esc(text)}</pre>` : `<div class="md">${renderMarkdown(text, vault, files)}</div>`;
  } else if (isImg(path)) {
    body = `<div class="pad"><img style="max-width:100%" src="/admin/api/blob/${shown.hash}?name=${enc(path)}" alt=""></div>`;
  } else {
    body = `<div class="pad"><a class="btn" href="/admin/api/blob/${shown.hash}?name=${enc(path)}" download="${esc(path.split("/").pop())}">${tr("download")}</a></div>`;
  }

  const histRows = hist.map((h) => `<a class="item ${h.rev === shown.rev ? "cur" : ""}" href="${fileUrl(vault, path, h.rev === current.rev ? 0 : h.rev)}">
      <span class="name">rev ${h.rev}${h.hash ? "" : ` <span class="tag red">${tr("tag.deleted")}</span>`}${h.merged ? ` <span class="tag">${tr("tag.merged")}</span>` : ""}${h.note ? ` <span class="tag ${h.note === "stale_upload" ? "red" : ""}">${esc(noteText(h.note))}</span>` : ""}</span>
      <span class="meta">${esc(h.device)} · ${esc(when(h.created_at))}</span></a>`).join("");
  const old = shown.rev !== current.rev;
  const tabs = isMd(path) && shown.hash
    ? `<div class="tabs"><button data-mode="view" class="${mode !== "raw" ? "on" : ""}">${tr("tab.view")}</button><button data-mode="raw" class="${mode === "raw" ? "on" : ""}">${tr("tab.source")}</button></div>`
    : "";

  view(shell("", `<div class="crumbs"><a href="#/">${tr("nav.home")}</a> / <a href="#/v/${enc(vault)}">${esc(vault)}</a>
      ${dir ? ` / <a href="#/v/${enc(vault)}/d/${enc(dir)}">${esc(dir)}</a>` : ""}</div>
    <h1>${esc(path.split("/").pop())}</h1>
    <div class="split"><div>
      ${old ? `<div class="panel pad" style="margin-bottom:12px">${tr("file.viewingOld", { rev: shown.rev, device: esc(shown.device), date: esc(fullDate(shown.created_at)) })}
        ${shown.hash ? `<button class="primary" id="restore" style="margin-left:8px">${tr("file.restore")}</button>` : ""}
        <div class="err" id="rerr"></div></div>` : ""}
      ${tabs}<div class="panel">${body}</div></div>
      <div><div class="panel pad small" style="margin-bottom:12px">
        <div>${tr("file.revision")} <b>${current.rev}</b> · ${esc(current.device)}</div>
        <div class="muted">${esc(fullDate(current.created_at))}</div></div>
      <div class="panel list hist">${histRows}</div></div></div>`));
  bindShell();
  document.querySelectorAll(".tabs button").forEach((b) =>
    b.addEventListener("click", () => showFile(vault, path, rev, b.dataset.mode).catch(fail)));
  document.getElementById("restore")?.addEventListener("click", async (e) => {
    e.target.disabled = true;
    try {
      await api("POST", `/admin/api/vaults/${enc(vault)}/restore`, { path, rev: shown.rev });
      location.hash = fileUrl(vault, path);
    } catch (x) {
      if (x instanceof AuthError) return showLogin(tr("sessionExpired"));
      document.getElementById("rerr").textContent = x.message;
      e.target.disabled = false;
    }
  });
}

// ---- markdown (small, escape-first renderer) ------------------------------------------------

const CONFLICT = "> [!conflict]";
const CONFLICT_END = "> [!conflict] end";

function safeUrl(u) {
  const s = u.replace(/&amp;/g, "&").trim();
  return /^(https?:|mailto:)/i.test(s) ? s : null;
}

function resolver(vault, files) {
  const byPath = new Map(files.map((f) => [f.path, f]));
  const byName = new Map();
  for (const f of files) {
    const base = f.path.split("/").pop();
    for (const k of [base, base.replace(/\.md$/i, "")]) if (!byName.has(k.toLowerCase())) byName.set(k.toLowerCase(), f);
  }
  return (target) => {
    const t = target.split("#")[0].trim();
    return byPath.get(t) || byPath.get(t + ".md") || byName.get(t.toLowerCase()) || byName.get(t.split("/").pop().toLowerCase()) || null;
  };
}

/** Inline markup on one line of *raw* text. Escapes first, then adds markup. */
function inline(raw, ctx) {
  // Split out code spans so nothing inside them is touched.
  return raw.split(/(`[^`]*`)/).map((part) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) return `<code>${esc(part.slice(1, -1))}</code>`;
    let s = esc(part);
    s = s.replace(/!\[\[([^\]|]+)(?:\|([^\]]*))?\]\]/g, (_, t, alt) => {
      const f = ctx.resolve(t.replace(/&amp;/g, "&"));
      if (f && isImg(f.path)) return `<img src="/admin/api/blob/${f.hash}?name=${enc(f.path)}" alt="${alt || ""}">`;
      if (f) return `<a href="${fileUrl(ctx.vault, f.path)}">${esc(f.path)}</a>`;
      return `<span class="wl missing">${t}</span>`;
    });
    s = s.replace(/\[\[([^\]|]+)(?:\|([^\]]*))?\]\]/g, (_, t, label) => {
      const f = ctx.resolve(t.replace(/&amp;/g, "&"));
      const text = label || t;
      return f ? `<a class="wl" href="${fileUrl(ctx.vault, f.path)}">${text}</a>` : `<span class="wl missing">${text}</span>`;
    });
    s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (m, alt, u) => {
      const url = safeUrl(u);
      if (url) return `<a href="${esc(url)}" rel="noopener noreferrer" target="_blank">🖼 ${alt || esc(url)}</a>`;
      const f = ctx.resolve(decodeURIComponent(u.replace(/&amp;/g, "&")));
      return f && isImg(f.path) ? `<img src="/admin/api/blob/${f.hash}?name=${enc(f.path)}" alt="${alt}">` : `<span class="wl missing">${alt}</span>`;
    });
    s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (m, text, u) => {
      const url = safeUrl(u);
      if (url) return `<a href="${esc(url)}" rel="noopener noreferrer" target="_blank">${text}</a>`;
      const f = ctx.resolve(decodeURIComponent(u.replace(/&amp;/g, "&")));
      return f ? `<a href="${fileUrl(ctx.vault, f.path)}">${text}</a>` : text;
    });
    s = s.replace(/(^|[\s(])(https?:\/\/[^\s<]+)/g, (m, pre, u) => `${pre}<a href="${u}" rel="noopener noreferrer" target="_blank">${u}</a>`);
    s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>").replace(/__([^_]+)__/g, "<strong>$1</strong>");
    s = s.replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>").replace(/(^|\W)_([^_\s][^_]*)_(?=\W|$)/g, "$1<em>$2</em>");
    s = s.replace(/~~([^~]+)~~/g, "<del>$1</del>").replace(/==([^=]+)==/g, "<mark>$1</mark>");
    s = s.replace(/(^|\s)#([\p{L}\p{N}_\/-]+)/gu, '$1<span class="tagword">#$2</span>');
    return s;
  }).join("");
}

function renderMarkdown(text, vault, files) {
  const ctx = { vault, resolve: resolver(vault, files) };
  let lines = text.replace(/\r\n?/g, "\n").split("\n");
  let out = "";
  // Frontmatter
  if (lines[0] === "---") {
    const end = lines.indexOf("---", 1);
    if (end > 0) {
      out += `<div class="fm">${lines.slice(1, end).map((l) => esc(l)).join("<br>")}</div>`;
      lines = lines.slice(end + 1);
    }
  }
  return out + blocks(lines, ctx);
}

function blocks(lines, ctx) {
  let out = "";
  let i = 0;
  const para = [];
  const flush = () => {
    if (para.length) out += `<p>${para.map((l) => inline(l, ctx)).join("<br>")}</p>`;
    para.length = 0;
  };
  while (i < lines.length) {
    const l = lines[i];
    // osynced conflict region
    if (l.startsWith(CONFLICT) && !l.startsWith(CONFLICT_END)) {
      let end = i;
      while (end < lines.length && !lines[end].startsWith(CONFLICT_END)) end++;
      if (end < lines.length) {
        flush();
        const parts = [];
        for (let k = i; k < end; k++) {
          if (lines[k].startsWith(CONFLICT)) parts.push({ who: lines[k].slice(CONFLICT.length).trim(), body: [] });
          else parts[parts.length - 1].body.push(lines[k]);
        }
        out += `<div class="conflict"><div class="ch">${tr("conflict.header")}</div>${parts
          .map((p) => `<div class="blk"><div class="who">${esc(p.who)}</div>${blocks(p.body, ctx)}</div>`).join("")}</div>`;
        i = end + 1;
        continue;
      }
    }
    // fenced code
    const fence = l.match(/^(```|~~~)(.*)$/);
    if (fence) {
      flush();
      let j = i + 1;
      while (j < lines.length && !lines[j].startsWith(fence[1])) j++;
      out += `<pre><code>${esc(lines.slice(i + 1, j).join("\n"))}</code></pre>`;
      i = j + 1;
      continue;
    }
    if (/^\s*$/.test(l)) { flush(); i++; continue; }
    const h = l.match(/^(#{1,6})\s+(.*)$/);
    if (h) { flush(); out += `<h${h[1].length}>${inline(h[2], ctx)}</h${h[1].length}>`; i++; continue; }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(l)) { flush(); out += "<hr>"; i++; continue; }
    // blockquote / callout
    if (/^>/.test(l)) {
      flush();
      const q = [];
      while (i < lines.length && /^>/.test(lines[i])) { q.push(lines[i].replace(/^>\s?/, "")); i++; }
      const c = q[0].match(/^\[!(\w+)\][+-]?\s*(.*)$/);
      if (c) out += `<div class="callout"><div class="ct">${inline(c[2] || c[1], ctx)}</div>${blocks(q.slice(1), ctx)}</div>`;
      else out += `<blockquote>${blocks(q, ctx)}</blockquote>`;
      continue;
    }
    // table
    if (/^\s*\|/.test(l) && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}/.test(lines[i + 1])) {
      flush();
      const cells = (row) => row.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
      let t = `<div class="scroll"><table><thead><tr>${cells(l).map((c) => `<th>${inline(c, ctx)}</th>`).join("")}</tr></thead><tbody>`;
      i += 2;
      while (i < lines.length && /^\s*\|/.test(lines[i])) { t += `<tr>${cells(lines[i]).map((c) => `<td>${inline(c, ctx)}</td>`).join("")}</tr>`; i++; }
      out += t + "</tbody></table></div>";
      continue;
    }
    // lists
    if (/^\s*([-*+]|\d+[.)])\s+/.test(l)) {
      flush();
      const items = [];
      while (i < lines.length && (/^\s*([-*+]|\d+[.)])\s+/.test(lines[i]) || (/^\s+\S/.test(lines[i]) && items.length))) {
        items.push(lines[i]);
        i++;
      }
      out += list(items, ctx);
      continue;
    }
    para.push(l);
    i++;
  }
  flush();
  return out;
}

function list(items, ctx) {
  const indent = (s) => s.match(/^\s*/)[0].replace(/\t/g, "    ").length;
  const base = indent(items[0]);
  const ordered = /^\s*\d+[.)]/.test(items[0]);
  let out = ordered ? "<ol>" : "<ul>";
  let k = 0;
  while (k < items.length) {
    const m = items[k].match(/^\s*(?:[-*+]|\d+[.)])\s+(.*)$/);
    let text = m ? m[1] : items[k].trim();
    k++;
    const sub = [];
    while (k < items.length && indent(items[k]) > base) { sub.push(items[k]); k++; }
    const task = text.match(/^\[([ xX])\]\s+(.*)$/);
    if (task) {
      text = task[2];
      out += `<li class="task">${task[1] === " " ? "☐" : "☑"} ${inline(text, ctx)}${sub.length ? list(sub, ctx) : ""}</li>`;
    } else {
      out += `<li>${inline(text, ctx)}${sub.length ? list(sub, ctx) : ""}</li>`;
    }
  }
  return out + (ordered ? "</ol>" : "</ul>");
}

// ---- devices ---------------------------------------------------------------------------------

async function showDevices() {
  const devs = await api("GET", "/admin/api/devices");
  const origin = location.origin;
  cache.vaults = (await api("GET", "/admin/api/overview")).vaults.map((v) => v.name);
  const vaults = cache.vaults.length ? cache.vaults : ["main"];
  const sel = `font:inherit;padding:8px;border-radius:6px;border:1px solid var(--line);background:var(--panel);color:var(--text)`;
  const catalog = (v) => tr("dev.catalogText", { origin: esc(origin), vault: esc(v) });
  const help = (v) => tr("dev.connectHelp", { origin: esc(origin), vault: esc(v) });
  const rows = devs.map((d) => `<tr><td><b>${esc(d.name)}</b></td><td>${whenHtml(d.last_seen)}</td>
      <td class="muted">${esc(fullDate(d.created_at))}</td><td>${d.changes}</td>
      <td style="text-align:right"><button class="danger" data-del="${esc(d.name)}">${tr("dev.block")}</button></td></tr>`).join("");
  view(shell("devices", `<h1>${tr("dev.title")}</h1>
    <div class="row" style="margin-bottom:12px"><label class="small muted" for="dvault">${tr("dev.vaultFor")}</label>
      <select id="dvault" style="${sel}">${vaults.map((v) => `<option value="${esc(v)}">${esc(v)}</option>`).join("")}</select></div>
    <div class="grid" style="margin-bottom:16px">
      <div class="panel pad"><h2>${tr("dev.catalogTitle")}</h2>
        <p class="small" id="dcat">${catalog(vaults[0])}</p>
        <div class="row"><a class="btn primary" href="obsidian://show-plugin?id=osynced">${tr("dev.catalogOpen")}</a>
          <a class="btn" href="https://obsidian.md/plugins?id=osynced" target="_blank" rel="noopener noreferrer">${tr("dev.catalogWeb")}</a></div></div>
      <div class="panel pad"><h2>${tr("dev.starterTitle")}</h2>
        <p class="small muted">${tr("dev.starterText")}</p>
        <form id="sv" class="row"><input type="text" id="svn" value="${esc(vaults[0])}" maxlength="64" style="max-width:220px" aria-label="${tr("dev.starterName")}">
          <button class="primary" type="submit">${tr("dev.starterButton")}</button></form></div>
    </div>
    <div class="panel pad small" style="margin-bottom:16px"><div id="chelp">${help(vaults[0])}</div>
      <div class="row" style="margin-top:10px"><a class="btn" href="#/pair">${tr("dev.enterCode")}</a></div></div>
    <div class="panel scroll"><table><thead><tr><th>${tr("th.device")}</th><th>${tr("th.lastSeen")}</th><th>${tr("th.since")}</th><th>${tr("th.changes")}</th><th></th></tr></thead>
    <tbody>${rows || `<tr><td colspan="5" class="muted">${tr("noDevices")}</td></tr>`}</tbody></table></div>`));
  bindShell();
  // The chosen vault drives all three ways; the folder name follows it until the user types an own one.
  const dv = document.getElementById("dvault"), svn = document.getElementById("svn");
  let nameTouched = false;
  svn.addEventListener("input", () => { nameTouched = true; });
  dv.addEventListener("change", () => {
    if (!nameTouched) svn.value = dv.value;
    document.getElementById("dcat").innerHTML = catalog(dv.value);
    document.getElementById("chelp").innerHTML = help(dv.value);
  });
  document.getElementById("sv").addEventListener("submit", (e) => {
    e.preventDefault();
    location.href = `/admin/api/starter-vault?vault=${enc(dv.value)}&name=${enc(svn.value.trim() || dv.value)}`;
  });
  document.querySelectorAll("[data-del]").forEach((b) => b.addEventListener("click", async () => {
    const name = b.dataset.del;
    if (b.dataset.armed !== "1") { b.dataset.armed = "1"; b.textContent = tr("dev.blockSure"); return; }
    try {
      await api("DELETE", `/admin/api/devices/${enc(name)}`);
      showDevices().catch(fail);
    } catch (x) { fail(x); }
  }));
}

// ---- pairing ---------------------------------------------------------------------------------

function showPairEntry() {
  view(shell("devices", `<h1>${tr("pair.title")}</h1>
    <div class="panel pad" style="max-width:460px"><form id="cf">
      <label class="small muted" for="uc">${tr("pair.codeLabel")}</label>
      <input type="text" id="uc" placeholder="XXXX-XXXX" maxlength="9" autocomplete="off" autofocus
        style="font-family:var(--mono);font-size:20px;letter-spacing:.1em;text-transform:uppercase">
      <div class="row" style="margin-top:10px"><button class="primary" type="submit">${tr("pair.next")}</button></div></form></div>`));
  bindShell();
  document.getElementById("cf").addEventListener("submit", (e) => {
    e.preventDefault();
    const raw = document.getElementById("uc").value.toUpperCase().replace(/[^A-Z0-9]/g, "");
    const code = raw.length === 8 ? `${raw.slice(0, 4)}-${raw.slice(4)}` : raw;
    showPair(code).catch(fail);
  });
}

async function showPair(code) {
  let p;
  try {
    p = await api("GET", `/admin/api/pair/${enc(code)}`);
  } catch (x) {
    if (x instanceof AuthError) throw x;
    view(shell("devices", `<h1>${tr("pair.title")}</h1><div class="panel pad">${tr("pair.gone")}</div>`));
    return bindShell();
  }
  if (p.status !== "pending") {
    view(shell("devices", `<h1>${tr("pair.title")}</h1><div class="panel pad">${tr(p.status === "approved" ? "pair.alreadyApproved" : "pair.alreadyDenied")}</div>`));
    return bindShell();
  }
  view(shell("devices", `<h1>${tr("pair.title")}</h1>
    <div class="panel pad" style="max-width:560px">
      <p style="margin-top:0">${tr("pair.warning")}</p>
      <div class="token" style="font-size:28px;letter-spacing:.12em;text-align:center;margin:14px 0">${esc(p.code)}</div>
      <table class="small" style="margin-bottom:14px">
        <tr><td class="muted">${tr("pair.requested")}</td><td>${esc(fullDate(p.created_at))}</td></tr>
        <tr><td class="muted">${tr("pair.ip")}</td><td>${esc(p.ip)}</td></tr>
        <tr><td class="muted">${tr("pair.program")}</td><td>${esc(p.user_agent || tr("pair.unknown"))}</td></tr>
        <tr><td class="muted">${tr("pair.expiresIn")}</td><td>${tr("pair.minutes", { n: Math.ceil(p.expires_in / 60) })}</td></tr>
      </table>
      <label class="small muted" for="pn">${tr("pair.name")}</label>
      <input type="text" id="pn" value="${esc(p.name)}" maxlength="64">
      <div class="row" style="margin-top:12px"><button class="primary" id="ok">${tr("pair.allow")}</button><button class="danger" id="no">${tr("pair.deny")}</button></div>
      <div class="err" id="perr"></div></div>`));
  bindShell();
  const done = (msg) => {
    view(shell("devices", `<h1>${tr("pair.title")}</h1><div class="panel pad">${msg} <a href="#/devices">${tr("pair.toDevices")}</a></div>`));
    bindShell();
  };
  document.getElementById("ok").addEventListener("click", async (e) => {
    e.target.disabled = true;
    try {
      const r = await api("POST", `/admin/api/pair/${enc(p.code)}/approve`, { name: document.getElementById("pn").value });
      done(tr("pair.done", { name: esc(r.name) }));
    } catch (x) {
      if (x instanceof AuthError) return showLogin(tr("sessionExpired"));
      document.getElementById("perr").textContent = x.message;
      e.target.disabled = false;
    }
  });
  document.getElementById("no").addEventListener("click", async () => {
    try {
      await api("POST", `/admin/api/pair/${enc(p.code)}/deny`);
      done(tr("pair.deniedDone"));
    } catch (x) { fail(x); }
  });
}

// ---- settings --------------------------------------------------------------------------------

async function showSettings() {
  const st = await api("GET", "/admin/api/settings");
  const ov = await api("GET", "/admin/api/overview");
  cache.vaults = ov.vaults.map((v) => v.name);
  const vaultList = ov.vaults.map((v) => `<div class="row small" style="justify-content:space-between;padding:4px 0;border-bottom:1px solid var(--line)">
      <a href="#/v/${enc(v.name)}"><b>${esc(v.name)}</b></a><span class="muted">${filesText(v.files)} · ${esc(size(v.size))}</span></div>`).join("");
  const searchText = { off: tr("set.searchOff"), text: tr("set.searchText"), index: tr("set.searchIndex") }[st.search] || st.search;
  const ver = `osynced-server ${esc(st.version)}${st.commit ? ` (${esc(st.commit)})` : ""}`;
  view(shell("settings", `<h1>${tr("set.title")}</h1>
    <p class="small muted" style="margin:-8px 0 16px">${tr("set.version")}: <code>${ver}</code></p>
    <div class="grid">
    <div class="panel pad"><h2>${tr("vaults")}</h2>
      ${vaultList || `<p class="small muted">${tr("noData")}</p>`}
      <form id="nv" style="margin-top:12px">
        <label class="small muted" for="nvn">${tr("vault.new")}</label>
        <div class="row"><input type="text" id="nvn" placeholder="${tr("vault.namePh")}" maxlength="64" pattern="[A-Za-z0-9_\\-]+" required>
          <button class="primary" type="submit">${tr("vault.create")}</button></div>
        <div class="err" id="nverr"></div></form>
      <p class="small muted">${tr("vault.nameRule")}</p></div>
    <div class="panel pad"><h2 style="margin-top:0">${tr("set.history")}</h2>
    <form id="kf">
      <label class="small muted" for="kd">${tr("set.keepDays")}</label>
      <div class="row"><input type="number" id="kd" min="1" max="3650" value="${st.keep_days}" ${st.keep_days_fixed ? "disabled" : ""} style="max-width:120px;font:inherit;padding:8px 10px;border:1px solid var(--line);border-radius:6px;background:var(--panel);color:var(--text)">
      ${st.keep_days_fixed ? "" : `<button class="primary" type="submit">${tr("set.save")}</button>`}</div>
      <div class="err" id="kerr"></div></form>
    <p class="small muted">${st.keep_days_fixed
      ? tr("set.keepFixed")
      : tr("set.keepHelp")}</p></div>
    <div class="panel pad"><h2 style="margin-top:0">${tr("set.search")}</h2>
      ${st.search_fixed ? `<p class="small" style="margin:0">${esc(searchText)}</p>
      <p class="small muted">${tr("set.searchFixed")}</p>` : `<form id="sf">
        ${["off", "text", "index"].map((m) => `<label style="display:block;margin:6px 0"><input type="radio" name="sm" value="${m}" ${st.search === m ? "checked" : ""}>
          ${esc({ off: tr("set.searchOff"), text: tr("set.searchText"), index: tr("set.searchIndex") }[m])}</label>`).join("")}
        <div class="row" style="margin-top:8px"><button class="primary" type="submit">${tr("set.save")}</button></div>
        <div class="err" id="serr"></div></form>
      <p class="small muted">${tr("set.searchHelp")}</p>`}</div>
    <div class="panel pad"><h2 style="margin-top:0">${tr("set.pwTitle")}</h2>
    <form id="pf">
      <input type="password" id="old" placeholder="${tr("set.pwOld")}" autocomplete="current-password" required>
      <input type="password" id="new" placeholder="${tr("set.pwNew")}" autocomplete="new-password" minlength="12" required style="margin-top:8px">
      <input type="password" id="new2" placeholder="${tr("set.pwNew2")}" autocomplete="new-password" minlength="12" required style="margin-top:8px">
      <div class="row" style="margin-top:10px"><button class="primary" type="submit">${tr("set.pwButton")}</button></div>
      <div class="err" id="perr"></div></form>
    <p class="small muted">${tr("set.pwNote")}</p></div>
    </div>`));
  bindShell();
  document.getElementById("sf")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    const err = document.getElementById("serr");
    const mode = document.querySelector('input[name="sm"]:checked')?.value;
    e.submitter && (e.submitter.disabled = true);
    try {
      await api("POST", "/admin/api/settings", { search: mode });
      cache.search = mode;
      err.style.color = "var(--ok)";
      err.textContent = tr("set.saved");
    } catch (x) {
      if (x instanceof AuthError) return showLogin(tr("sessionExpired"));
      err.style.color = "";
      err.textContent = x.message;
    } finally {
      e.submitter && (e.submitter.disabled = false);
    }
  });
  document.getElementById("nv").addEventListener("submit", async (e) => {
    e.preventDefault();
    const err = document.getElementById("nverr");
    try {
      await api("POST", "/admin/api/vaults", { name: document.getElementById("nvn").value.trim() });
      await showSettings();
    } catch (x) {
      if (x instanceof AuthError) return showLogin(tr("sessionExpired"));
      err.style.color = "";
      err.textContent = x.message;
    }
  });
  document.getElementById("kf").addEventListener("submit", async (e) => {
    e.preventDefault();
    const err = document.getElementById("kerr");
    const days = Number(document.getElementById("kd").value);
    if (days < st.keep_days && !e.submitter?.dataset.confirmed) {
      err.style.color = "";
      err.textContent = tr("set.confirmShrink", { n: days });
      if (e.submitter) e.submitter.dataset.confirmed = "1";
      return;
    }
    try {
      const r = await api("POST", "/admin/api/settings", { keep_days: days });
      st.keep_days = days;
      err.style.color = "var(--ok)";
      err.textContent = `${tr("set.saved")}${r.pruned_versions ? " " + tr("set.pruned", { n: r.pruned_versions }) : ""}`;
    } catch (x) {
      if (x instanceof AuthError) return showLogin(tr("sessionExpired"));
      err.style.color = "";
      err.textContent = x.message;
    }
  });
  document.getElementById("pf").addEventListener("submit", async (e) => {
    e.preventDefault();
    const err = document.getElementById("perr");
    if (document.getElementById("new").value !== document.getElementById("new2").value) {
      err.style.color = "";
      err.textContent = tr("set.pwMismatch");
      return;
    }
    try {
      const r = await api("POST", "/admin/api/password", { old: document.getElementById("old").value, new: document.getElementById("new").value });
      if (r && r.csrf) csrf = r.csrf;
      err.style.color = "var(--ok)";
      err.textContent = tr("set.pwChanged");
      document.getElementById("pf").reset();
    } catch (x) {
      if (x instanceof AuthError) return showLogin(tr("sessionExpired"));
      err.style.color = "";
      err.textContent = x.message;
    }
  });
}

// ---- routing ---------------------------------------------------------------------------------

function fail(x) {
  if (x instanceof AuthError) return showLogin();
  view(shell("", `<div class="panel pad"><b>${tr("error")}</b> ${esc(x.message || x)}</div>`));
  bindShell();
}

async function route() {
  try {
    if (!csrf) {
      const me = await fetch("/admin/api/me", { credentials: "same-origin" });
      if (me.status !== 200) return showLogin();
      csrf = (await me.json()).csrf;
    }
    // RFC 8628 verification URI: /pair or /pair?user_code=XXXX-XXXX (only while no in-app route is chosen)
    if (location.pathname === "/pair" && !location.hash) {
      const code = new URLSearchParams(location.search).get("user_code");
      return code ? await showPair(code) : showPairEntry();
    }
    const h = decodeURIComponentSafe(location.hash.slice(1) || "/");
    let m;
    if (h === "/" || h === "") return await showOverview();
    if (h === "/devices") return await showDevices();
    if (h === "/settings") return await showSettings();
    if ((m = h.match(/^\/pair\/([A-Za-z0-9-]+)$/))) return await showPair(m[1]);
    if (h === "/pair") return showPairEntry();
    if ((m = h.match(/^\/v\/([^/]+)\/f\/(.+?)(?:@(\d+))?$/))) return await showFile(m[1], m[2], m[3] ? Number(m[3]) : 0);
    if ((m = h.match(/^\/v\/([^/]+)\/d\/(.+)$/))) return await showVault(m[1], m[2]);
    if ((m = h.match(/^\/v\/([^/]+)\/s\/(.+)$/))) return await showVault(m[1], "", m[2]);
    if ((m = h.match(/^\/search\/(.+)$/))) return await showSearchAll(m[1]);
    if ((m = h.match(/^\/v\/([^/]+)$/))) return await showVault(m[1], "");
    location.hash = "#/";
  } catch (x) {
    fail(x);
  }
}

function decodeURIComponentSafe(s) {
  // Hash parts are encoded per segment; decode each segment, keep "/" structure.
  return s.split("/").map((p) => { try { return decodeURIComponent(p); } catch { return p; } }).join("/");
}

window.addEventListener("hashchange", route);
route();
