#!/bin/sh
# Install the osynced daemon (osyncedd) from the GitHub releases.
#
# Just install the binary to ~/.local/bin:
#   curl -fsSL https://raw.githubusercontent.com/edv-bartl/osynced-server/main/scripts/install-osyncedd.sh | sh
#
# Install, connect a folder (shows a link to approve) and run it as a systemd --user service:
#   curl -fsSL https://raw.githubusercontent.com/edv-bartl/osynced-server/main/scripts/install-osyncedd.sh \
#     | sh -s -- --server https://sync.example.com --dir ~/Notes --vault main
#
# Options:  --server URL   --dir PATH   --vault NAME (default main)   --version vX.Y.Z (default latest)
#           --no-service   (don't set up the systemd user service)
# Environment: BIN_DIR (default ~/.local/bin), OSYNCED_REPO (default edv-bartl/osynced-server)
set -eu

REPO="${OSYNCED_REPO:-edv-bartl/osynced-server}"
BIN_DIR="${BIN_DIR:-$HOME/.local/bin}"
VERSION=latest
SERVER=""
DIR=""
VAULT=main
SERVICE=1

while [ $# -gt 0 ]; do
  case "$1" in
    --server) SERVER="$2"; shift 2 ;;
    --dir) DIR="$2"; shift 2 ;;
    --vault) VAULT="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --no-service) SERVICE=0; shift ;;
    -h|--help) sed -n '2,16p' "$0" 2>/dev/null || true; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

say() { printf '%s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  *) die "unsupported system $(uname -s) (Linux and macOS are supported)" ;;
esac
case "$(uname -m)" in
  x86_64|amd64) arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  *) die "unsupported CPU $(uname -m)" ;;
esac
asset="osyncedd-$os-$arch"

if [ "$VERSION" = latest ]; then
  base="https://github.com/$REPO/releases/latest/download"
else
  base="https://github.com/$REPO/releases/download/$VERSION"
fi

fetch() { # url dest
  if command -v curl >/dev/null 2>&1; then curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then wget -qO "$2" "$1"
  else die "need curl or wget"; fi
}
sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
say "Downloading $asset ($VERSION) from github.com/$REPO …"
fetch "$base/$asset" "$tmp/$asset" || die "download failed: $base/$asset"
fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" || die "download failed: $base/SHA256SUMS"
want=$(grep " $asset\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)
[ -n "$want" ] || die "$asset is not listed in SHA256SUMS"
[ "$(sha256 "$tmp/$asset")" = "$want" ] || die "checksum mismatch for $asset"

mkdir -p "$BIN_DIR"
install -m 755 "$tmp/$asset" "$BIN_DIR/osyncedd" 2>/dev/null || { cp "$tmp/$asset" "$BIN_DIR/osyncedd" && chmod 755 "$BIN_DIR/osyncedd"; }
say "Installed $BIN_DIR/osyncedd ($("$BIN_DIR/osyncedd" --version 2>/dev/null || echo ok))"
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "Note: $BIN_DIR is not in your PATH." ;; esac

if [ -z "$SERVER" ] || [ -z "$DIR" ]; then
  say ""
  say "Next steps:"
  say "  osyncedd connect ~/Notes --server https://sync.example.com --vault main   # once: approve via the link"
  say "  osyncedd run ~/Notes                                                      # keep it in sync"
  exit 0
fi

# Absolute folder path (expand a leading ~).
case "$DIR" in "~"|"~/"*) DIR="$HOME${DIR#\~}" ;; esac
case "$DIR" in /*) ;; *) DIR="$(pwd)/$DIR" ;; esac

say ""
"$BIN_DIR/osyncedd" connect "$DIR" --server "$SERVER" --vault "$VAULT"

if [ "$SERVICE" = 1 ] && [ "$os" = linux ] && command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
  unit="$HOME/.config/systemd/user/osyncedd.service"
  mkdir -p "$(dirname "$unit")"
  cat > "$unit" <<EOF
[Unit]
Description=osynced daemon (keeps $DIR in sync)
After=network-online.target
Wants=network-online.target

[Service]
ExecStart=$BIN_DIR/osyncedd run $DIR
Restart=always
RestartSec=10
Environment=RUST_LOG=info NO_COLOR=1
NoNewPrivileges=yes
# Safety limits: even a runaway bug can't eat the machine (systemd restarts it).
MemoryMax=256M
CPUQuota=25%

[Install]
WantedBy=default.target
EOF
  systemctl --user daemon-reload
  systemctl --user enable --now osyncedd >/dev/null
  say ""
  say "Service started:  systemctl --user status osyncedd   ·   log: journalctl --user -u osyncedd -f"
  if [ "$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null || echo no)" != yes ]; then
    say "To keep it running without a login session:  sudo loginctl enable-linger $(id -un)"
  fi
else
  say ""
  say "Start syncing:  $BIN_DIR/osyncedd run $DIR"
fi
