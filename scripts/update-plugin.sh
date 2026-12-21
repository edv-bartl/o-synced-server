#!/bin/sh
# Build the Obsidian plugin and copy it into the server, which ships it in the starter-vault ZIP.
# Usage: scripts/update-plugin.sh [path/to/o-synced-plugin]   (default: ../o-synced-plugin)
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
plugin=$(cd "${1:-$here/../o-synced-plugin}" && pwd)
(cd "$plugin" && npm run build)
cp "$plugin/main.js" "$plugin/manifest.json" "$plugin/styles.css" "$here/crates/osynced-server/plugin-dist/"
echo "plugin $(grep '"version"' "$plugin/manifest.json" | tr -d ' ,') copied to crates/osynced-server/plugin-dist/"
