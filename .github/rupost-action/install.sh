#!/usr/bin/env bash
# Install a verified rupost binary for the GitHub Action.
set -euo pipefail

REPO="${RUPOST_ACTION_REPO:-zseyen/rupost}"
BIN_NAME="rupost"

emit_binary() {
  local bin="$1"
  if [ ! -x "$bin" ] && [ ! -f "$bin" ]; then
    echo "rupost binary not found: $bin" >&2
    exit 2
  fi
  local dir
  dir=$(cd "$(dirname "$bin")" && pwd)
  if [ -n "${GITHUB_PATH:-}" ]; then
    echo "$dir" >> "$GITHUB_PATH"
  fi
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    echo "binary=$dir/$(basename "$bin")" >> "$GITHUB_OUTPUT"
  fi
  echo "[✓] using rupost: $dir/$(basename "$bin")"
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
if [ -z "$version" ]; then
  version=$(curl -fsSL ${GITHUB_TOKEN:+-H "Authorization: Bearer $GITHUB_TOKEN"} \
    "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name":[[:space:]]*"v\{0,1\}\([^"]*\)".*/\1/p' | head -1)
fi
[ -n "$version" ] || { echo "cannot resolve rupost version" >&2; exit 2; }

asset="rupost-${target}.${archive}"
base="https://github.com/${REPO}/releases/download/v${version}"
tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT

echo "[*] downloading ${asset} (v${version})..."
curl -fsSL ${GITHUB_TOKEN:+-H "Authorization: Bearer $GITHUB_TOKEN"} \
  -o "$tmpdir/$asset" "$base/$asset"
curl -fsSL ${GITHUB_TOKEN:+-H "Authorization: Bearer $GITHUB_TOKEN"} \
  -o "$tmpdir/$asset.sha256" "$base/$asset.sha256"

expected=$(cut -d' ' -f1 "$tmpdir/$asset.sha256" | head -1)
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
chmod +x "$found" || true

install_dir="${RUNNER_TEMP:-$tmpdir}/rupost-action-bin"
mkdir -p "$install_dir"
cp "$found" "$install_dir/$BIN_NAME"
chmod +x "$install_dir/$BIN_NAME"
emit_binary "$install_dir/$BIN_NAME"
