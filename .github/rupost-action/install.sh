#!/usr/bin/env bash
# Install a verified rupost binary for the GitHub Action.
set -euo pipefail

REPO="${RUPOST_ACTION_REPO:-zseyen/rupost}"
BIN_NAME="rupost"

curl_api() {
  if [ -n "${GITHUB_TOKEN:-}" ]; then
    curl -fsSL -H "Authorization: Bearer ${GITHUB_TOKEN}" "$@"
  else
    curl -fsSL "$@"
  fi
}

curl_download() {
  if [ "${RUPOST_ACTION_DOWNLOAD_AUTH:-false}" = "true" ] && [ -n "${GITHUB_TOKEN:-}" ]; then
    curl -fsSL -H "Authorization: Bearer ${GITHUB_TOKEN}" "$@"
  else
    curl -fsSL "$@"
  fi
}

emit_binary() {
  local bin="$1"
  if [ ! -f "$bin" ]; then
    echo "rupost binary not found: $bin" >&2
    exit 2
  fi
  local dir
  dir=$(cd "$(dirname "$bin")" && pwd)
  local resolved="$dir/$(basename "$bin")"
  if [ -n "${GITHUB_PATH:-}" ]; then
    echo "$dir" >> "$GITHUB_PATH"
  fi
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    echo "binary=$resolved" >> "$GITHUB_OUTPUT"
  fi
  echo "[✓] using rupost: $resolved"
}

if [ -n "${INPUT_BINARY:-}" ]; then
  emit_binary "$INPUT_BINARY"
  exit 0
fi

os=$(uname -s)
arch=$(uname -m)
case "$os/$arch" in
  Linux/x86_64) target="x86_64-unknown-linux-musl"; archive="tar.gz" ;;
  Linux/aarch64|Linux/arm64) target="aarch64-unknown-linux-musl"; archive="tar.gz" ;;
  Darwin/arm64) target="aarch64-apple-darwin"; archive="tar.gz" ;;
  Darwin/x86_64) target="x86_64-apple-darwin"; archive="tar.gz" ;;
  MINGW*|MSYS*|CYGWIN*)
    target="x86_64-pc-windows-msvc"
    archive="zip"
    BIN_NAME="rupost.exe"
    ;;
  *)
    echo "unsupported runner platform: $os/$arch" >&2
    exit 2
    ;;
esac

version="${INPUT_VERSION:-}"
version="${version#v}"
if [ -n "${RUPOST_ACTION_DOWNLOAD_BASE:-}" ]; then
  base="${RUPOST_ACTION_DOWNLOAD_BASE%/}"
  version="${version:-local}"
else
  if [ -z "$version" ]; then
    version=$(curl_api "https://api.github.com/repos/${REPO}/releases/latest" \
      | python3 -c 'import json,sys; print(json.load(sys.stdin)["tag_name"].lstrip("v"))')
  fi
  [ -n "$version" ] || { echo "cannot resolve rupost version" >&2; exit 2; }
  base="https://github.com/${REPO}/releases/download/v${version}"
fi

asset="rupost-${target}.${archive}"
tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT

echo "[*] downloading ${asset} (${version})..."
curl_download -o "$tmpdir/$asset" "$base/$asset"
curl_download -o "$tmpdir/$asset.sha256" "$base/$asset.sha256"

expected=$(cut -d' ' -f1 "$tmpdir/$asset.sha256" | tr -d '\r' | head -1)
if [[ ! "$expected" =~ ^[0-9a-fA-F]{64}$ ]]; then
  echo "invalid checksum format in $asset.sha256: '$expected'" >&2
  exit 2
fi
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$tmpdir/$asset" | cut -d' ' -f1)
else
  actual=$(shasum -a 256 "$tmpdir/$asset" | cut -d' ' -f1)
fi
if [ "$actual" != "$expected" ]; then
  echo "REFUSED: checksum mismatch (expected $expected, got $actual)" >&2
  exit 1
fi

if [ "$archive" = "zip" ]; then
  if command -v unzip >/dev/null 2>&1; then
    unzip -q "$tmpdir/$asset" -d "$tmpdir"
  else
    python3 -c "import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])" \
      "$tmpdir/$asset" "$tmpdir"
  fi
else
  tar -xzf "$tmpdir/$asset" -C "$tmpdir"
fi

found=$(find "$tmpdir" -name "$BIN_NAME" -type f | head -1)
[ -n "$found" ] || { echo "binary $BIN_NAME not found in $asset" >&2; exit 2; }

install_dir="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/rupost-action-bin"
mkdir -p "$install_dir"
cp "$found" "$install_dir/$BIN_NAME"
chmod +x "$install_dir/$BIN_NAME"
emit_binary "$install_dir/$BIN_NAME"
