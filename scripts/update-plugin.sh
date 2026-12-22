#!/bin/sh
# Put the published Obsidian plugin into the server, which ships it in the starter-vault ZIP.
# Takes the files from the plugin's GitHub release, the same source Obsidian's community
# catalogue installs from, so a starter vault holds exactly the catalogue version (and Obsidian
# updates it through the catalogue later).
#
# Usage: scripts/update-plugin.sh [VERSION]       default: latest release
#        scripts/update-plugin.sh --local [DIR]   build ../osynced-plugin locally instead
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
dest="$here/crates/osynced-server/plugin-dist"
repo="${OSYNCED_PLUGIN_REPO:-edv-bartl/osynced-plugin}"

if [ "${1:-}" = "--local" ]; then
  plugin=$(cd "${2:-$here/../osynced-plugin}" && pwd)
  (cd "$plugin" && npm run build)
  cp "$plugin/main.js" "$plugin/manifest.json" "$plugin/styles.css" "$dest/"
else
  if [ -n "${1:-}" ]; then base="https://github.com/$repo/releases/download/$1"
  else base="https://github.com/$repo/releases/latest/download"; fi
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  for f in main.js manifest.json styles.css; do
    curl -fsSL "$base/$f" -o "$tmp/$f" || { echo "download failed: $base/$f" >&2; exit 1; }
  done
  cp "$tmp/main.js" "$tmp/manifest.json" "$tmp/styles.css" "$dest/"
fi
echo "plugin $(grep '"version"' "$dest/manifest.json" | tr -d ' ,') in crates/osynced-server/plugin-dist/"
