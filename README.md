# osynced-server

Server und Daemon von osynced: einfacher Sync für Obsidian-Vaults und normale Markdown-Ordner. Der Server ist die
einzige Wahrheit und merged zeilenweise. Konflikte landen als Callout in derselben
Datei. Konzept und Regeln stehen in [SPEC.md](SPEC.md).

| Teil | Was |
|---|---|
| `crates/osynced-server` | Server (Rust, SQLite + Blob-Ordner) |
| `crates/osyncedd` | Daemon, synchronisiert einen normalen Ordner (für Rechner ohne Obsidian, z. B. für den KI-Client) |
| `crates/osynced-proto` | gemeinsame API-Typen |
| `crates/osynced-server/plugin-dist/` | gebaute Kopie des Obsidian-Plugins für die Start-ZIP |

Das Obsidian-Plugin liegt in einem eigenen Projekt: **osynced-plugin**.

## Bauen

```sh
cargo build --release            # target/release/osynced-server, target/release/osyncedd
cargo test                       # Merge-Regeln, Sicherheit, End-to-End mit zwei Clients
docker buildx build --platform linux/arm64 -f deploy/Dockerfile -t <image> .
```

**Neue Plugin-Version in den Server übernehmen** (für den Start-Vault):

```sh
scripts/update-plugin.sh            # neuestes Plugin-Release von GitHub (= Katalog-Version)
scripts/update-plugin.sh 0.3.0      # bestimmte Version
scripts/update-plugin.sh --local    # stattdessen ../osynced-plugin lokal bauen
```

Node wird nur zum Bauen des Plugins gebraucht, nicht für den Server.

## Server

```sh
OSYNCED_ADMIN_PASSWORD=… osynced-server --data ./data serve --listen 127.0.0.1:8787
```

- **Weboberfläche** unter `/`: Notizen ansehen (Markdown wird im Browser gerendert), Verlauf,
  alte Versionen wiederherstellen, Geräte ansehen und sperren.
- **Admin-Passwort:** kommt aus `OSYNCED_ADMIN_PASSWORD`. Ohne die Variable erzeugt der Server
  beim ersten Start ein zufälliges Passwort und schreibt es **einmal** ins Log. Neu setzen
  mit `osynced-server reset-admin-password`. Ändern geht auch in der Weboberfläche.
- **Sicherheit der Weboberfläche:**
  - Passwort als argon2id-Hash, Login auf 10 Fehlversuche pro 10 Minuten begrenzt.
  - Cookie `__Host-osynced` (`HttpOnly`, `Secure`, `SameSite=Strict`), Session-Ende nach
    8 h Inaktivität, spätestens nach 7 Tagen.
  - Für jede Änderung: CSRF-Token, passender `Origin`-Header und JSON-Body.
  - Strikte CSP, HSTS, kein Einbetten in Frames.
- Der Server spricht nur HTTP. TLS kommt vom Reverse Proxy oder Tunnel, der WebSockets
  durchlassen muss (`/v1/<vault>/ws`).
- **Verlauf:** Alte Versionen bleiben 40 Tage (einstellbar in der Weboberfläche oder fest
  über `OSYNCED_KEEP_DAYS`, das dann Vorrang hat). Die aktuelle Version jeder Datei bleibt immer.
  Kommt ein Gerät mit einer Basis, die älter ist, gibt es keinen Merge: Der Server-Stand
  gewinnt, die Version des Geräts landet als „veraltet, nicht übernommen“ im Verlauf. Neue
  Dateien werden normal hochgeladen.
- **Suche:** `off` (nur Dateinamen), `text` (Standard, Exakt-Suche über den Text) oder `index`
  (zusätzlich Wörter-Suche mit FTS5-Index). Umschaltbar in der Weboberfläche, oder fest über
  `OSYNCED_SEARCH`, das dann Vorrang hat.
- `--no-auto-merge`: nie automatisch zusammenführen. Wenn beide Seiten geändert haben,
  wird es immer ein Callout.
- **Backup:** den Ordner `data/` sichern. `backup/osync.db` ist eine stündliche,
  konsistente Kopie der Datenbank, `blobs/` enthält jede jemals synchronisierte Version.

## Geräte koppeln (OAuth 2.0 Device Flow, RFC 8628)

Kein Token zum Abtippen. Das Gerät zeigt einen Link an
(`https://<server>/pair?user_code=ABCD-EFGH`). Du öffnest ihn, meldest dich an, prüfst den
Code und klickst „Zulassen“. Das Gerät bekommt seinen Token dann selbst.

- Endpunkte: `POST /oauth/device_authorization` und `POST /oauth/token`.
- Anfragen verfallen nach 10 Minuten. Der Token wird genau einmal ausgeliefert.
- Nur das Gerät kennt den `device_code`. Wer nur den Link hat, kann den Token nicht abholen.

## Daemon (Ordner ohne Obsidian)

`osyncedd` hält einen normalen Ordner synchron, z. B. für einen KI-Client oder einen
Rechner ohne Obsidian.

**Schnell installieren** (Linux und macOS, x86_64 und arm64; lädt das passende Binary aus den
GitHub-Releases, prüft die SHA-256-Summe, verbindet den Ordner und richtet unter Linux den
systemd-Benutzerdienst ein):

```sh
curl -fsSL https://raw.githubusercontent.com/edv-bartl/osynced-server/main/scripts/install-osyncedd.sh \
  | sh -s -- --server https://osynced.example.com --dir ~/Notes --vault main
```

Ohne `--server`/`--dir` wird nur das Binary nach `~/.local/bin/osyncedd` installiert.

```sh
osyncedd connect ~/Obsidian/main --server https://osynced.example.com   # einmalig: Link öffnen, zulassen
osyncedd run ~/Obsidian/main                                            # synchron halten
osyncedd run ~/Obsidian/main --once                                     # einmal abgleichen und beenden
```

- `connect` legt den Ordner an, falls er fehlt, zeigt einen Link zur Freigabe in der
  Weboberfläche und speichert Server, Vault (`--vault`, Standard `main`) und Token in
  `<ordner>/.osynced/` (Token mit Rechten `0600`).
- `run` braucht danach keine weiteren Angaben. Ist ein Ordner noch nicht gekoppelt, koppelt
  `run` selbst und schreibt den Link ins Log bzw. Journal.
- Lädt Änderungen 1 s nach dem letzten Schreiben hoch und empfängt Änderungen sofort per
  WebSocket. Fällt der WebSocket aus, fragt er alle 30 s nach. Alle 10 Minuten prüft er den
  ganzen Ordner.
- **Bestehende Ordner:** Identische Dateien werden übernommen. Unterschiedliche Markdown-Dateien
  werden beim ersten Abgleich aneinandergehängt. Am saubersten startet man mit einem leeren
  Ordner.

### Linux-Binary bauen

Ohne Rust auf dem Zielrechner, per Cross-Compile in Docker (ohne Emulation):

```sh
docker buildx build -f deploy/Dockerfile.osyncedd-linux --build-arg TARGET=x86_64  --output dist .
docker buildx build -f deploy/Dockerfile.osyncedd-linux --build-arg TARGET=aarch64 --output dist .
```

### Als systemd-Benutzerdienst

Läuft als normaler Benutzer, ohne root:

```sh
# 1. Binary installieren
install -Dm755 osyncedd-x86_64-linux ~/.local/bin/osyncedd

# 2. Ordner einmal verbinden (Link im Browser öffnen, Code vergleichen, „Zulassen“)
~/.local/bin/osyncedd connect ~/Obsidian/main --server https://osynced.example.com

# 3. Dienst einrichten und starten
install -Dm644 deploy/osyncedd.service ~/.config/systemd/user/osyncedd.service
systemctl --user daemon-reload
systemctl --user enable --now osyncedd

# 4. Auch ohne angemeldete Sitzung laufen lassen (einmalig, braucht sudo)
sudo loginctl enable-linger $USER
```

Kontrolle:

```sh
systemctl --user status osyncedd
journalctl --user -u osyncedd -f      # Log, inkl. Kopplungslink falls nötig
```

Ein anderer Ordner: in `~/.config/systemd/user/osyncedd.service` den Pfad bei `ExecStart`
anpassen. Mehrere Ordner: die Datei kopieren (z. B. `osyncedd-gesundheit.service`).

## Plugin

Das Obsidian-Plugin **osynced** ist im Community-Katalog von Obsidian
([Plugin-Seite](https://obsidian.md/plugins?id=osynced), Quellcode:
[edv-bartl/osynced-plugin](https://github.com/edv-bartl/osynced-plugin)). In Obsidian unter
Einstellungen → Community-Plugins nach „osynced“ suchen, installieren, Server und Vault eintragen,
„Verbinden“.

Die Weboberfläche zeigt unter **Geräte** alle Wege mit den passenden Werten, inklusive eines
**Start-Vaults** (leerer Vault mit dem Katalog-Plugin, Server und Vault vorausgefüllt).
Dafür liegt im Server eine Kopie des veröffentlichten Plugins (`crates/osynced-server/plugin-dist/`),
aktualisiert mit `scripts/update-plugin.sh [VERSION]` direkt aus dem Plugin-Release.

## Erster Einrichtungsweg

- Gerät 1 bringt den bestehenden Vault mit und lädt alles hoch.
- Jedes weitere Gerät startet am besten mit einem **leeren Ordner** oder einer
  **identischen Kopie**. Identische Dateien werden einfach übernommen. Eine Datei,
  die auf beiden Seiten existiert, aber unterschiedlich ist, wird nach der Regel
  „beide fangen leer an“ aneinandergehängt.
- Obsidian-Plugin und Daemon nicht gleichzeitig auf denselben Ordner loslassen.

## Nicht synchronisiert

Alles, dessen Pfad eine Komponente mit führendem `.` enthält: `.obsidian/`,
`.trash/`, `.git/`, `.DS_Store`.

## CI/CD

- `.github/workflows/ci.yml`: bei jedem Push `cargo fmt --check`, `clippy -D warnings` und alle
  Tests. Auf `main` und bei Tags `v*` zusätzlich das Server-Image für amd64 und arm64 (jeweils
  nativ gebaut) nach `ghcr.io/<owner>/osynced-server` (Tags: `sha-xxxxxxx`, `latest`, Version).
- `.github/workflows/release.yml`: bei Tags `v*` die Binaries `osyncedd` und `osynced-server`
  für Linux (x86_64, aarch64; glibc ≥ 2.35) und macOS (aarch64, x86_64) als GitHub-Release
  mit `SHA256SUMS` und dem Installationsskript.

Release: `git tag v0.3.0 && git push origin v0.3.0`.

## Lizenz

Wahlweise unter einer dieser beiden Lizenzen:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

Beiträge werden, sofern nicht ausdrücklich anders angegeben, unter denselben beiden Lizenzen
angenommen (wie bei Rust üblich).
