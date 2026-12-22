"use strict";
var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __export = (target, all) => {
  for (var name in all)
    __defProp(target, name, { get: all[name], enumerable: true });
};
var __copyProps = (to, from, except, desc) => {
  if (from && typeof from === "object" || typeof from === "function") {
    for (let key of __getOwnPropNames(from))
      if (!__hasOwnProp.call(to, key) && key !== except)
        __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
  }
  return to;
};
var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

// src/main.ts
var main_exports = {};
__export(main_exports, {
  default: () => OSync,
  findRegions: () => findRegions,
  resolveLines: () => resolveLines
});
module.exports = __toCommonJS(main_exports);

// src/i18n.ts
var import_obsidian = require("obsidian");
var NAME = "osynced";
var en = {
  "cmd.sync": "Sync now",
  "cmd.keepThis": "Conflict: keep the block under the cursor",
  "cmd.keepAll": "Conflict: keep all blocks (only remove the markers)",
  "status.idle": "{name} \u2713",
  "status.busy": "{name} \u21BB",
  "status.offline": "{name} \u26A0 offline",
  "status.setup": "{name}: not connected",
  "status.checking": "checking {i}/{n}",
  "status.tooltip": "{name}: click for recent activity",
  "status.downFile": "{name} \u2193 {file}",
  "status.downMany": "{name} \u2193 {n} files",
  "notice.needHttps": "{name}: the server URL must start with https://",
  "notice.serverStatus": "{name}: server responded with {status}",
  "notice.stale": "{name}: {path}: your local version was too old, the server version was kept (yours is in the server history)",
  "notice.conflict": "{name}: conflict in {path} (marked in the text)",
  "notice.restored": "{name}: {path} was changed elsewhere and has been restored",
  "notice.syncing": "{name}: syncing, progress in the status bar",
  "log.stale": "too old, server version kept; local version in the history",
  "log.conflict": "conflict, both versions in the text",
  "log.merged": "merged with a change from another device",
  "log.deleted": "deleted",
  "log.restored": "changed elsewhere, restored",
  "log.remoteDeleted": "deleted on another device",
  "log.error": "error: {msg}",
  "conflict.noRegion": "The cursor is not inside a conflict block",
  "conflict.noBlock": "Put the cursor into the block you want to keep",
  "pair.title": "Connect device",
  "pair.intro": "The approval page has opened in your browser. Check that it shows this code, then click \u201CAllow\u201D:",
  "pair.notOpened": "Didn't open? ",
  "pair.openLink": "Open link",
  "pair.waiting": "Waiting for approval \u2026",
  "pair.connected": "Connected as \u201C{device}\u201D. The first sync runs in the background, progress in the status bar.",
  "pair.denied": "The request was denied.",
  "pair.expired": "The request has expired. Please connect again.",
  "settings.server": "Server",
  "settings.serverDesc": "e.g. https://sync.example.com",
  "settings.vault": "Vault",
  "settings.vaultDesc": "Name of the vault on the server",
  "settings.connected": "\u2713 Connected",
  "settings.connectedDesc": "as \u201C{device}\u201D \xB7 {status}",
  "settings.thisDevice": "this device",
  "settings.syncNow": "Sync now",
  "settings.disconnect": "Disconnect",
  "settings.connect": "Connect to server",
  "settings.connectDesc": "Opens a link. Sign in there and allow this device. No token to type.",
  "settings.connectButton": "Connect",
  "activity.empty": "Nothing has been transferred since Obsidian started.",
  "activity.legend": "\u2191 uploaded \xB7 \u2193 downloaded \xB7 \u2195 merged \xB7 \u2715 deleted \xB7 \u26A0 conflict/error"
};
var de = {
  "cmd.sync": "Jetzt synchronisieren",
  "cmd.keepThis": "Konflikt: Block unter dem Cursor behalten",
  "cmd.keepAll": "Konflikt: alle Bl\xF6cke behalten (nur Marker entfernen)",
  "status.offline": "{name} \u26A0 offline",
  "status.setup": "{name}: nicht verbunden",
  "status.checking": "pr\xFCfe {i}/{n}",
  "status.tooltip": "{name}: klicken f\xFCr die letzten Aktionen",
  "status.downMany": "{name} \u2193 {n} Dateien",
  "notice.needHttps": "{name}: Server-URL muss mit https:// beginnen",
  "notice.serverStatus": "{name}: Server antwortet {status}",
  "notice.stale": "{name}: {path}: lokale Version war zu alt, Server-Stand \xFCbernommen (deine Version liegt im Verlauf am Server)",
  "notice.conflict": "{name}: Konflikt in {path} (im Text markiert)",
  "notice.restored": "{name}: {path} wurde woanders ge\xE4ndert und wiederhergestellt",
  "notice.syncing": "{name}: Abgleich l\xE4uft, Fortschritt unten in der Statusleiste",
  "log.stale": "zu alt, Server-Stand \xFCbernommen; lokale Version im Verlauf",
  "log.conflict": "Konflikt, beide Versionen im Text",
  "log.merged": "mit \xC4nderung von anderem Ger\xE4t zusammengef\xFChrt",
  "log.deleted": "gel\xF6scht",
  "log.restored": "woanders ge\xE4ndert, wiederhergestellt",
  "log.remoteDeleted": "auf anderem Ger\xE4t gel\xF6scht",
  "log.error": "Fehler: {msg}",
  "conflict.noRegion": "Cursor steht in keinem Konflikt-Block",
  "conflict.noBlock": "Cursor in den Block setzen, der bleiben soll",
  "pair.title": "Ger\xE4t verbinden",
  "pair.intro": "Im Browser hat sich die Freigabeseite ge\xF6ffnet. Pr\xFCfe, ob dort dieser Code steht, und klicke \u201EZulassen\u201C:",
  "pair.notOpened": "Nicht ge\xF6ffnet? ",
  "pair.openLink": "Link \xF6ffnen",
  "pair.waiting": "Warte auf Freigabe \u2026",
  "pair.connected": "Verbunden als \u201E{device}\u201C. Der erste Abgleich l\xE4uft im Hintergrund, Fortschritt unten in der Statusleiste.",
  "pair.denied": "Die Anfrage wurde abgelehnt.",
  "pair.expired": "Die Anfrage ist abgelaufen. Bitte neu verbinden.",
  "settings.serverDesc": "z. B. https://sync.example.com",
  "settings.vaultDesc": "Name des Vaults am Server",
  "settings.connected": "\u2713 Verbunden",
  "settings.connectedDesc": "als \u201E{device}\u201C \xB7 {status}",
  "settings.thisDevice": "dieses Ger\xE4t",
  "settings.syncNow": "Jetzt synchronisieren",
  "settings.disconnect": "Trennen",
  "settings.connect": "Mit Server verbinden",
  "settings.connectDesc": "\xD6ffnet einen Link. Dort meldest du dich an und l\xE4sst dieses Ger\xE4t zu. Kein Token zum Abtippen.",
  "settings.connectButton": "Verbinden",
  "activity.empty": "Seit dem Start von Obsidian wurde noch nichts \xFCbertragen.",
  "activity.legend": "\u2191 hochgeladen \xB7 \u2193 heruntergeladen \xB7 \u2195 zusammengef\xFChrt \xB7 \u2715 gel\xF6scht \xB7 \u26A0 Konflikt/Fehler"
};
var languages = { en, de };
function detect() {
  const lang = (0, import_obsidian.getLanguage)() || "en";
  return languages[lang] ? lang : languages[lang.split("-")[0]] ? lang.split("-")[0] : "en";
}
var current = languages[detect()];
function t(key, vars = {}) {
  const text = current[key] ?? en[key];
  return text.replace(/\{(\w+)\}/g, (m, k) => k === "name" ? NAME : k in vars ? String(vars[k]) : m);
}

// src/main.ts
var import_obsidian2 = require("obsidian");
var DEBOUNCE_MS = 2e3;
var POLL_MS = 3e4;
var MARK = "> [!conflict]";
var MARK_END = "> [!conflict] end";
var Throttled = class extends Error {
};
var isIgnored = (p) => p.split("/").some((c) => c === "" || c.startsWith("."));
var isText = (p) => /\.(md|txt)$/i.test(p);
async function sha256(data) {
  const d = await crypto.subtle.digest("SHA-256", data);
  return Array.from(new Uint8Array(d), (b) => b.toString(16).padStart(2, "0")).join("");
}
var OSync = class extends import_obsidian2.Plugin {
  constructor() {
    super(...arguments);
    this.queue = /* @__PURE__ */ new Set();
    this.failed = /* @__PURE__ */ new Set();
    this.timer = null;
    this.running = false;
    this.again = false;
    this.pullWanted = false;
    this.ws = null;
    this.wsBackoff = 1e3;
    this.wsTimer = null;
    /** Last sync actions, newest first (shown when clicking the status bar). */
    this.activity = [];
    this.lastSync = 0;
    this.runDown = [];
    this.flashTimer = null;
    this.statusText = "";
    this.saveTimer = null;
  }
  async onload() {
    const saved = await this.loadData() ?? {};
    this.data = {
      settings: { server: "", token: "", vault: "main", deviceName: "", ...saved.settings ?? {} },
      binding: saved.binding ?? "",
      lastSeq: saved.lastSeq ?? 0,
      files: saved.files ?? {}
    };
    this.status = this.addStatusBarItem();
    this.status.addClass("mod-clickable");
    this.status.addEventListener("click", () => new ActivityModal(this.app, this).open());
    this.setStatus("idle");
    this.addSettingTab(new OSyncSettings(this.app, this));
    this.addCommand({ id: "sync-now", name: t("cmd.sync"), callback: () => this.fullSync() });
    this.addCommand({
      id: "conflict-keep-this",
      name: t("cmd.keepThis"),
      editorCallback: (e) => resolveConflict(e, "this")
    });
    this.addCommand({
      id: "conflict-keep-all",
      name: t("cmd.keepAll"),
      editorCallback: (e) => resolveConflict(e, "all")
    });
    this.app.workspace.onLayoutReady(() => {
      const onChange = (f) => this.schedule(f.path);
      this.registerEvent(this.app.vault.on("create", onChange));
      this.registerEvent(this.app.vault.on("modify", onChange));
      this.registerEvent(this.app.vault.on("delete", onChange));
      this.registerEvent(this.app.vault.on("rename", (f, old) => {
        this.schedule(f.path);
        this.schedule(old);
      }));
      void this.start();
    });
    this.registerInterval(window.setInterval(() => this.requestPull(), POLL_MS));
    this.registerDomEvent(activeDocument, "visibilitychange", () => {
      if (activeDocument.visibilityState === "visible") {
        this.connectWs();
        this.requestPull();
      }
    });
  }
  onunload() {
    this.closeWs();
  }
  // ---- lifecycle -----------------------------------------------------------------------
  configured() {
    const s = this.data.settings;
    return !!(s.server && s.token && s.vault);
  }
  /** Called after settings change. A different server/vault means a fresh start. */
  async start() {
    this.closeWs();
    if (!this.configured()) {
      this.setStatus("setup");
      return;
    }
    const binding = `${this.server()}|${this.data.settings.vault}`;
    if (this.data.binding !== binding) {
      this.data.binding = binding;
      this.data.lastSeq = 0;
      this.data.files = {};
      await this.saveData(this.data);
    }
    this.connectWs();
    await this.fullSync();
  }
  server() {
    return this.data.settings.server.replace(/\/+$/, "");
  }
  /** Pair this device: show a link, wait until it is approved in the web interface, store the token. */
  async pair() {
    const server = this.server();
    if (!/^https:\/\//.test(server) && !/^http:\/\/(localhost|127\.0\.0\.1)(:|\/|$)/.test(server)) {
      new import_obsidian2.Notice(t("notice.needHttps"));
      return;
    }
    const platform = import_obsidian2.Platform.isIosApp ? "iOS" : import_obsidian2.Platform.isAndroidApp ? "Android" : import_obsidian2.Platform.isMacOS ? "Mac" : import_obsidian2.Platform.isWin ? "Windows" : "Linux";
    const name = `Obsidian ${this.app.vault.getName()} (${platform})`;
    const form = (o) => new URLSearchParams(o).toString();
    const ct = "application/x-www-form-urlencoded";
    const r = await (0, import_obsidian2.requestUrl)({
      url: `${server}/oauth/device_authorization`,
      method: "POST",
      contentType: ct,
      body: form({ client_id: "osynced-obsidian", device_name: name }),
      throw: false
    });
    if (r.status !== 200) {
      new import_obsidian2.Notice(t("notice.serverStatus", { status: r.status }));
      return;
    }
    const d = r.json;
    const url = d.verification_uri_complete ?? d.verification_uri;
    let interval = Math.max(1, d.interval ?? 5) * 1e3;
    const modal = new PairModal(this.app, url, d.user_code);
    modal.open();
    window.open(url);
    for (; ; ) {
      await sleep(interval);
      if (modal.closedByUser) return;
      const p = await (0, import_obsidian2.requestUrl)({
        url: `${server}/oauth/token`,
        method: "POST",
        contentType: ct,
        throw: false,
        body: form({ grant_type: "urn:ietf:params:oauth:grant-type:device_code", device_code: d.device_code, client_id: "osynced-obsidian" })
      });
      if (p.status === 200) {
        const tok = p.json;
        this.data.settings.token = tok.access_token;
        this.data.settings.deviceName = tok.device_name ?? name;
        await this.saveData(this.data);
        modal.finish(t("pair.connected", { device: this.data.settings.deviceName }));
        void this.start();
        return;
      }
      const err = p.json?.error;
      if (err === "authorization_pending") continue;
      if (err === "slow_down") {
        interval += 5e3;
        continue;
      }
      modal.finish(err === "access_denied" ? t("pair.denied") : t("pair.expired"));
      return;
    }
  }
  async unpair() {
    this.closeWs();
    this.data.settings.token = "";
    this.data.settings.deviceName = "";
    await this.saveData(this.data);
    this.setStatus("setup");
  }
  setStatus(s, detail = "") {
    const time = this.lastSync ? new Date(this.lastSync).toLocaleTimeString(void 0, { hour: "2-digit", minute: "2-digit" }) : "";
    const text = {
      idle: `${t("status.idle")}${time ? " " + time : ""}`,
      busy: `${t("status.busy")}${detail ? " " + detail : ""}`,
      offline: t("status.offline"),
      setup: t("status.setup")
    }[s];
    this.statusText = text;
    this.status.setText(text);
    this.status.setAttr("aria-label", t("status.tooltip"));
  }
  log(icon, path, note) {
    this.activity.unshift({ t: Date.now(), icon, path, note });
    if (this.activity.length > 50) this.activity.length = 50;
  }
  /** Briefly show what just came in, then fall back to the idle text. */
  flash(text) {
    if (this.flashTimer) window.clearTimeout(this.flashTimer);
    this.status.setText(text);
    this.flashTimer = window.setTimeout(() => {
      this.flashTimer = null;
      if (!this.running) this.setStatus("idle");
    }, 8e3);
  }
  persist() {
    if (this.saveTimer) window.clearTimeout(this.saveTimer);
    this.saveTimer = window.setTimeout(() => this.saveData(this.data), 500);
  }
  // ---- scheduling ----------------------------------------------------------------------
  schedule(path) {
    if (isIgnored(path) || !this.configured()) return;
    this.queue.add(path);
    if (this.timer) window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.kick(), DEBOUNCE_MS);
  }
  requestPull() {
    if (!this.configured()) return;
    this.pullWanted = true;
    void this.kick();
  }
  async fullSync() {
    if (!this.configured()) return;
    for (const f of this.app.vault.getFiles()) if (!isIgnored(f.path)) this.queue.add(f.path);
    for (const [p, s] of Object.entries(this.data.files)) if (s.hash) this.queue.add(p);
    this.pullWanted = true;
    await this.kick();
  }
  /** Single worker: everything runs one after another, never in parallel. */
  async kick() {
    if (this.running) {
      this.again = true;
      return;
    }
    this.running = true;
    this.runDown = [];
    this.setStatus("busy");
    let ok = true;
    try {
      do {
        this.again = false;
        const doPull = this.pullWanted;
        this.pullWanted = false;
        const paths = new Set(this.queue);
        this.queue.clear();
        if (doPull) {
          for (const p of this.failed) paths.add(p);
          this.failed.clear();
          try {
            for (const p of await this.pull()) paths.add(p);
          } catch (e) {
            ok = false;
            console.warn("osynced pull", e);
          }
        }
        let i = 0;
        for (const p of paths) {
          i++;
          if (paths.size > 5) this.setStatus("busy", t("status.checking", { i, n: paths.size }));
          if (i % 100 === 0) this.persist();
          try {
            if (!await this.pushRetrying(p)) this.failed.add(p);
          } catch (e) {
            ok = false;
            this.failed.add(p);
            console.warn("osynced push", p, e);
            this.log("\u26A0", p, t("log.error", { msg: String(e.message ?? e) }));
          }
        }
      } while (this.again || this.pullWanted);
    } finally {
      this.running = false;
      this.persist();
      if (ok) this.lastSync = Date.now();
      this.setStatus(ok ? "idle" : "offline");
      if (ok && this.runDown.length === 1) this.flash(t("status.downFile", { file: this.runDown[0].split("/").pop() ?? "" }));
      else if (ok && this.runDown.length > 1) this.flash(t("status.downMany", { n: this.runDown.length }));
    }
  }
  // ---- server --------------------------------------------------------------------------
  async api(method, path, query, body) {
    const qs = new URLSearchParams(Object.entries(query).map(([k, v]) => [k, String(v)])).toString();
    const r = await (0, import_obsidian2.requestUrl)({
      url: `${this.server()}${path}${qs ? "?" + qs : ""}`,
      method,
      headers: { Authorization: `Bearer ${this.data.settings.token}` },
      body,
      contentType: body ? "application/octet-stream" : void 0,
      throw: false
    });
    if (r.status === 429) throw new Throttled(path);
    if (r.status >= 400) throw new Error(`${r.status} ${r.text}`);
    return r;
  }
  async blob(hash) {
    const data = (await this.api("GET", `/v1/blob/${hash}`, {})).arrayBuffer;
    if (await sha256(data) !== hash) throw new Error(`blob ${hash} corrupted`);
    return data;
  }
  // ---- local files ---------------------------------------------------------------------
  async readLocal(path) {
    const f = this.app.vault.getAbstractFileByPath(path);
    if (f instanceof import_obsidian2.TFile) return this.app.vault.readBinary(f);
    return null;
  }
  /** Write only if the file still has hash `expected` (null = missing). Returns false otherwise. */
  async writeLocal(path, data, expected) {
    const cur = await this.readLocal(path);
    const curHash = cur ? await sha256(cur) : null;
    if (curHash !== expected && curHash !== await sha256(data)) return false;
    const f = this.app.vault.getAbstractFileByPath(path);
    if (f instanceof import_obsidian2.TFile) {
      if (isText(path)) await this.app.vault.modify(f, new TextDecoder().decode(data));
      else await this.app.vault.modifyBinary(f, data);
    } else {
      const dir = path.split("/").slice(0, -1).join("/");
      if (dir) await this.ensureFolder(dir);
      await this.app.vault.createBinary(path, data);
    }
    return true;
  }
  async ensureFolder(dir) {
    let cur = "";
    for (const part of dir.split("/")) {
      cur = cur ? `${cur}/${part}` : part;
      const f = this.app.vault.getAbstractFileByPath(cur);
      if (!(f instanceof import_obsidian2.TFolder)) await this.app.vault.createFolder(cur);
    }
  }
  // ---- sync ----------------------------------------------------------------------------
  async pushRetrying(path) {
    for (let i = 0; i < 5; i++) {
      const r = await this.push(path);
      if (r === "ok") return true;
      if (r === "throttled") return false;
      await sleep(300);
    }
    return false;
  }
  async push(path) {
    const vault = this.data.settings.vault;
    const st = this.data.files[path];
    try {
      const bytes = await this.readLocal(path);
      if (bytes) {
        const hash = await sha256(bytes);
        if (st?.hash === hash) return "ok";
        const r = (await this.api("PUT", `/v1/${vault}/file`, { path, base_rev: st?.rev ?? 0 }, bytes)).json;
        if (r.hash !== hash) {
          const data = await this.blob(r.hash);
          if (!await this.writeLocal(path, data, hash)) return "retry";
          if (r.stale) {
            new import_obsidian2.Notice(t("notice.stale", { path }));
            this.log("\u2913", path, t("log.stale"));
          } else if (r.conflicts > 0) {
            new import_obsidian2.Notice(t("notice.conflict", { path }));
            this.log("\u26A0", path, t("log.conflict"));
          } else {
            this.log("\u2195", path, t("log.merged"));
          }
        } else {
          this.log("\u2191", path);
        }
        this.data.files[path] = { rev: r.rev, hash: r.hash };
      } else if (st?.hash) {
        const r = (await this.api("DELETE", `/v1/${vault}/file`, { path, base_rev: st.rev })).json;
        if (r.deleted) {
          this.data.files[path] = { rev: r.rev, hash: null };
          this.log("\u2715", path, t("log.deleted"));
        } else if (r.hash) {
          if (!await this.writeLocal(path, await this.blob(r.hash), null)) return "retry";
          this.data.files[path] = { rev: r.rev, hash: r.hash };
          new import_obsidian2.Notice(t("notice.restored", { path }));
          this.log("\u21BA", path, t("log.restored"));
        }
      }
      return "ok";
    } catch (e) {
      if (e instanceof Throttled) return "throttled";
      throw e;
    }
  }
  /** Apply remote changes. Returns paths with unsynced local edits (to be pushed; the server merges). */
  async pull() {
    const dirty = [];
    const startSeq = this.data.lastSeq;
    for (; ; ) {
      const r = (await this.api("GET", `/v1/${this.data.settings.vault}/changes`, { since: this.data.lastSeq })).json;
      const total = r.latest - startSeq;
      for (const c of r.changes) {
        if (total > 20) this.setStatus("busy", `\u2193 ${Math.min(c.seq - startSeq, total)}/${total}`);
        if ((c.seq - startSeq) % 100 === 0) this.persist();
        try {
          await this.apply(c, dirty);
        } catch (e) {
          console.warn("osynced apply", c.path, e);
          dirty.push(c.path);
        }
        this.data.lastSeq = c.seq;
      }
      if (!r.more) break;
    }
    return dirty;
  }
  async apply(c, dirty) {
    if (isIgnored(c.path) || c.path !== (0, import_obsidian2.normalizePath)(c.path) || c.path.split("/").includes("..")) return;
    const st = this.data.files[c.path];
    if (st && st.rev >= c.rev) return;
    const cur = await this.readLocal(c.path);
    const local = cur ? await sha256(cur) : null;
    if (local && local === c.hash) {
      this.data.files[c.path] = { rev: c.rev, hash: c.hash };
      return;
    }
    const clean = local === null || st !== void 0 && st.hash === local;
    if (!clean) {
      dirty.push(c.path);
      return;
    }
    if (c.hash === null) {
      const f = this.app.vault.getAbstractFileByPath(c.path);
      if (f instanceof import_obsidian2.TFile) await this.app.fileManager.trashFile(f);
      this.data.files[c.path] = { rev: c.rev, hash: null };
      this.log("\u2715", c.path, t("log.remoteDeleted"));
      this.runDown.push(c.path);
    } else if (await this.writeLocal(c.path, await this.blob(c.hash), local)) {
      this.data.files[c.path] = { rev: c.rev, hash: c.hash };
      this.log("\u2193", c.path);
      this.runDown.push(c.path);
    } else {
      dirty.push(c.path);
    }
  }
  // ---- live notifications --------------------------------------------------------------
  connectWs() {
    if (!this.configured() || this.ws && this.ws.readyState <= WebSocket.OPEN) return;
    const url = `${this.server().replace(/^http/, "ws")}/v1/${encodeURIComponent(this.data.settings.vault)}/ws`;
    const ws = new WebSocket(url, ["osynced", this.data.settings.token]);
    this.ws = ws;
    ws.onopen = () => {
      this.wsBackoff = 1e3;
    };
    ws.onmessage = () => this.requestPull();
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.wsTimer = window.setTimeout(() => this.connectWs(), this.wsBackoff);
      this.wsBackoff = Math.min(this.wsBackoff * 2, 6e4);
    };
  }
  closeWs() {
    if (this.wsTimer) window.clearTimeout(this.wsTimer);
    const ws = this.ws;
    this.ws = null;
    ws?.close();
  }
};
function sleep(ms) {
  return new Promise((r) => window.setTimeout(r, ms));
}
function findRegions(lines) {
  const out = [];
  let cur = null;
  lines.forEach((l, i) => {
    if (l.startsWith(MARK_END)) {
      if (cur) {
        cur.end = i;
        out.push(cur);
        cur = null;
      }
    } else if (l.startsWith(MARK)) {
      if (!cur) cur = { start: i, end: -1, headers: [] };
      cur.headers.push(i);
    }
  });
  return out;
}
function resolveLines(lines, cursor, mode) {
  const r = findRegions(lines).find((r2) => cursor >= r2.start && cursor <= r2.end);
  if (!r) return t("conflict.noRegion");
  const blocks = r.headers.map((h, k) => ({ head: h, from: h + 1, to: r.headers[k + 1] ?? r.end }));
  let kept;
  if (mode === "all") {
    kept = blocks.flatMap((b) => lines.slice(b.from, b.to));
  } else {
    const b = blocks.find((b2) => cursor >= b2.head && cursor < b2.to);
    if (!b) return t("conflict.noBlock");
    kept = lines.slice(b.from, b.to);
  }
  return [...lines.slice(0, r.start), ...kept, ...lines.slice(r.end + 1)];
}
function resolveConflict(editor, mode) {
  const res = resolveLines(editor.getValue().split("\n"), editor.getCursor().line, mode);
  if (typeof res === "string") {
    new import_obsidian2.Notice(`${NAME}: ${res}`);
    return;
  }
  const last = editor.lastLine();
  editor.replaceRange(res.join("\n"), { line: 0, ch: 0 }, { line: last, ch: editor.getLine(last).length });
}
var OSyncSettings = class extends import_obsidian2.PluginSettingTab {
  constructor(app, plugin) {
    super(app, plugin);
    this.plugin = plugin;
  }
  getSettingDefinitions() {
    const s = this.plugin.data.settings;
    const connected = () => !!this.plugin.data.settings.token;
    return [
      {
        name: t("settings.server"),
        desc: t("settings.serverDesc"),
        aliases: ["url", "sync", "osynced"],
        control: {
          type: "text",
          key: "server",
          placeholder: "https://sync.example.com",
          validate: (v) => !v || /^https:\/\//.test(v) || /^http:\/\/(localhost|127\.0\.0\.1)(:|\/|$)/.test(v) ? void 0 : t("notice.needHttps")
        }
      },
      {
        name: t("settings.vault"),
        desc: t("settings.vaultDesc"),
        control: { type: "text", key: "vault", placeholder: "main" }
      },
      {
        name: t("settings.connect"),
        desc: t("settings.connectDesc"),
        visible: () => !connected(),
        action: () => void this.plugin.pair().then(() => this.update())
      },
      {
        id: "status",
        name: t("settings.connected"),
        desc: t("settings.connectedDesc", { device: s.deviceName || t("settings.thisDevice"), status: this.plugin.statusText }),
        visible: connected
      },
      {
        name: t("settings.syncNow"),
        visible: connected,
        action: () => {
          void this.plugin.fullSync();
          new import_obsidian2.Notice(t("notice.syncing"));
        }
      },
      {
        name: t("settings.disconnect"),
        visible: connected,
        action: () => void this.plugin.unpair().then(() => this.update())
      }
    ];
  }
  getControlValue(key) {
    return this.plugin.data.settings[key];
  }
  async setControlValue(key, value) {
    this.plugin.data.settings[key] = typeof value === "string" ? value.trim() : value;
    await this.plugin.saveData(this.plugin.data);
  }
};
var PairModal = class extends import_obsidian2.Modal {
  constructor(app, url, code) {
    super(app);
    this.url = url;
    this.code = code;
    this.closedByUser = false;
    this.done = false;
  }
  onOpen() {
    const { contentEl } = this;
    contentEl.createEl("h3", { text: t("pair.title") });
    contentEl.createEl("p", { text: t("pair.intro") });
    contentEl.createDiv({ text: this.code, attr: { style: "font-size:2em;letter-spacing:.12em;text-align:center;font-family:var(--font-monospace);margin:.6em 0" } });
    const p = contentEl.createEl("p", { text: t("pair.notOpened") });
    p.createEl("a", { text: t("pair.openLink"), href: this.url });
    contentEl.createEl("p", { text: t("pair.waiting"), cls: "osynced-wait" });
  }
  finish(msg) {
    this.done = true;
    const w = this.contentEl.querySelector(".osynced-wait");
    if (w) w.textContent = msg;
    window.setTimeout(() => this.close(), 2500);
  }
  onClose() {
    if (!this.done) this.closedByUser = true;
    this.contentEl.empty();
  }
};
var ActivityModal = class extends import_obsidian2.Modal {
  constructor(app, plugin) {
    super(app);
    this.plugin = plugin;
  }
  onOpen() {
    const { contentEl } = this;
    contentEl.createEl("h3", { text: NAME });
    contentEl.createEl("p", { text: this.plugin.statusText, cls: "setting-item-description" });
    if (!this.plugin.activity.length) {
      contentEl.createEl("p", { text: t("activity.empty") });
      return;
    }
    const list = contentEl.createDiv({ attr: { style: "max-height:60vh;overflow:auto;font-size:var(--font-ui-small)" } });
    for (const a of this.plugin.activity) {
      const row = list.createDiv({ attr: { style: "display:flex;gap:8px;padding:3px 0;border-bottom:1px solid var(--background-modifier-border)" } });
      row.createSpan({ text: new Date(a.t).toLocaleTimeString(), attr: { style: "color:var(--text-muted);min-width:5.5em" } });
      row.createSpan({ text: a.icon, attr: { style: "min-width:1.2em" } });
      const name = row.createSpan({ text: a.path, attr: { style: "flex:1;overflow-wrap:anywhere" } });
      if (a.note) name.createDiv({ text: a.note, attr: { style: "color:var(--text-muted)" } });
    }
    contentEl.createEl("p", { text: t("activity.legend"), cls: "setting-item-description" });
  }
  onClose() {
    this.contentEl.empty();
  }
};
