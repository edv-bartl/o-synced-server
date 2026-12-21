# o-synced: Spezifikation

Einfacher Sync für Obsidian-Vaults und normale Markdown-Ordner. Bewusst mit festen Regeln.

## Grundsätze

1. **Der Server ist die einzige Wahrheit.** Jede Datei hat eine lineare Revisionsnummer
   (1, 2, 3, …). Jede Änderung bekommt eine globale Sequenznummer `seq`.
2. **Der Server merged, die Clients sind dünn.** Ein Client lädt „meine Version,
   basierend auf Revision N“ hoch. Der Server antwortet mit dem Ergebnis. Es gibt
   keine Retry-Schleife und keinen Merge-Dialog.
3. **Nichts geht verloren.** Jede Version bleibt als Blob auf dem Server.
4. **Keine Konfliktdateien.** Konflikte landen als Callout in derselben Datei.
5. **Kein Obsidian-Wissen.** Für den Server ist Markdown einfach Text in Zeilen.

## Merge-Regeln (nur `.md` und `.txt`, gültiges UTF-8)

Gegeben sind `base` (die Revision, auf der der Client aufgesetzt hat), `cur`
(der aktuelle Stand auf dem Server) und `mine` (der Upload).

| Situation | Ergebnis |
|---|---|
| `base_rev` == aktuelle Revision | Fast-Forward, `mine` wird übernommen |
| `mine` == `cur` | nichts zu tun |
| `base` leer oder nicht vorhanden (beide fangen leer an) | **Aneinanderhängen:** `cur` + Leerzeile + `mine` |
| Beide Seiten ändern verschiedene Zeilen | automatischer Zeilen-Merge (diff3) |
| Beide Seiten ändern dieselben oder direkt angrenzende Zeilen | Konflikt-Callout mit beiden Blöcken |
| Server mit `--no-auto-merge` gestartet | jeder Merge mit Änderungen auf beiden Seiten wird ein Callout |

Es wird nie unterhalb der Zeilenebene gemerged.

Konflikt-Format:

```
> [!conflict] laptop · 2026-12-21 14:02
Zeilen vom Server
> [!conflict] ai-box · 2026-12-21 14:03
Zeilen vom Upload
> [!conflict] end
```

Liegt der Konflikt in einem bereits offenen Callout, kommt der neue Block als
weiterer Block in diesen Callout. Callouts werden nie verschachtelt.

**Abgelaufene Basis:** Versionen werden nur eine begrenzte Zeit aufgehoben (Standard 40
Tage, `OSYNCED_KEEP_DAYS` oder Weboberfläche). Gibt es die Basis eines Uploads nicht mehr,
wird nicht gemerged: Der Server-Stand bleibt aktuell, der Upload wird nur als Revision
„veraltet, nicht übernommen“ abgelegt, und der Client übernimmt den Server-Stand
(`stale: true` in der Antwort). Dateien, die es am Server nicht gibt, werden immer
angenommen.

**Andere Dateien (Anhänge):** Die neueste Version gewinnt, die ältere bleibt im
Verlauf auf dem Server.

**Löschen gegen Bearbeiten:** Die Bearbeitung gewinnt. Ein Delete auf einer
veralteten Revision wird abgelehnt, und der Client stellt die Datei wieder her.

## Keine Endlosschleifen

- **Echo-Unterdrückung:** Ein Client lädt nur hoch, wenn sich der Hash der lokalen
  Datei vom zuletzt synchronisierten Hash unterscheidet.
- Gemerged wird nur bei einem Upload auf einer veralteten Basis, und das genau
  einmal. Die Antwort ist der neueste Stand, und der Client übernimmt ihn als Basis.
- Der Server verarbeitet alle Schreibzugriffe strikt nacheinander (ein
  Schreib-Lock).
- **Notbremse:** mehr als 60 Schreibzugriffe pro Minute auf dieselbe Datei vom
  selben Gerät führen zu HTTP 429. Der Client pausiert dann diese Datei.

## API

Alle Aufrufe brauchen `Authorization: Bearer <token>`. Beim WebSocket aus dem Browser
(Plugin) kommt der Token als Subprotokoll (`Sec-WebSocket-Protocol: osynced, <token>`),
nie in der URL.

| Aufruf | Zweck |
|---|---|
| `GET  /v1/{vault}/changes?since=SEQ` | Dateien, deren letzte Änderung `seq > SEQ` hat |
| `GET  /v1/blob/{sha256}` | Inhalt einer Version |
| `PUT  /v1/{vault}/file?path=P&base_rev=N` | Body = Rohbytes; Antwort `{rev, seq, hash, merged, conflicts}` |
| `DELETE /v1/{vault}/file?path=P&base_rev=N` | Antwort `{deleted, rev, hash}` |
| `GET  /v1/{vault}/history?path=P` | alle Revisionen einer Datei |
| `GET  /v1/{vault}/ws` | WebSocket, sendet `{"seq":N}` bei jeder Änderung |

`base_rev=0` bedeutet: „Ich kenne diese Datei noch nicht.“

## Speicher

- **Server:** SQLite-Datei `osync.db` mit den Tabellen `devices`, `files` und
  `revisions`. Dazu der Ordner `blobs/xx/<sha256>` mit Inhalten, adressiert über
  ihren Hash.
- **Daemon:** `<ordner>/.osynced/state.db` mit `path → (rev, hash)` und `last_seq`.
- **Plugin:** derselbe Zustand in den Plugin-Daten.

## Was synchronisiert wird

Alle Dateien außer Pfaden mit einer Komponente, die mit `.` beginnt (also nicht
`.obsidian`, `.trash`, `.git`, `.osynced` und `.DS_Store`). Leere Ordner werden nicht
synchronisiert.
