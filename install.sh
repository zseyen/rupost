#!/usr/bin/env sh
# RuPost 安装脚本（wedge P3 R3）
#
# 用法：
#   sh install.sh                     # 安装最新 release（默认 ~/.local/bin）
#   sh install.sh -v 0.5.0            # 指定版本（支持 v0.5.0 或 0.5.0；覆盖 RUPOST_INSTALL_VERSION）
#   sh install.sh -b /usr/local/bin   # 指定安装目录
#   RUPOST_INSTALL_VERSION=0.5.0 sh install.sh
#                                     # 通过环境变量指定版本（-v 优先级高于环境变量）
#   RUPOST_INSTALL_LOCAL=/path/to/dist sh install.sh -v 0.5.0
#                                     # 本地 dist 目录安装（离线/自证/CI 仪式）
#
# 安全姿态：下载产物必须通过随附 .sha256 校验，**校验失败拒绝安装**（退出 1）；
# `curl | sh` 不是唯一路径——也可从 Release 页手动下载后本地模式安装。
set -eu

REPO="zseyen/rupost"
BIN="rupost"
VERSION="${RUPOST_INSTALL_VERSION:-}"
INSTALL_DIR="${RUPOST_INSTALL_DIR:-$HOME/.local/bin}"
LOCAL_DIR="${RUPOST_INSTALL_LOCAL:-}"
# Release 产物基地址（本地模式不使用；fetch 远程分支必须拼上，否则会拿裸文件名当 URL）
BASE="https://github.com/$REPO/releases/download"

while [ $# -gt 0 ]; do
    case "$1" in
        -v) VERSION="$2"; shift 2 ;;
        -b) INSTALL_DIR="$2"; shift 2 ;;
        *) echo "unknown arg: $1"; exit 2 ;;
    esac
done
VERSION="${VERSION#v}"

# ---- 平台探测（覆盖首版矩阵；未覆盖平台诚实报错而非猜） ----
OS=$(uname -s)
ARCH=$(uname -m)
case "$OS/$ARCH" in
    Linux/x86_64)              TARGET="x86_64-unknown-linux-musl" ;;
    Linux/aarch64|Linux/arm64) TARGET="aarch64-unknown-linux-musl" ;;
    Linux/*)                   echo "Linux/$ARCH not shipped in this release; build from source:"; echo "  cargo install --path ."; exit 1 ;;
    Darwin/arm64)              TARGET="aarch64-apple-darwin" ;;
    Darwin/x86_64)             TARGET="x86_64-apple-darwin" ;;
    *)                         echo "unsupported platform: $OS/$ARCH"; exit 1 ;;
esac

curl_retry() {
    curl -fsSL --retry 5 --retry-delay 2 --retry-all-errors "$@"
}

fetch() {
    # fetch <relative-url-path> <dest>
    if [ -n "$LOCAL_DIR" ]; then
        cp "$LOCAL_DIR/$1" "$2"
    else
        # KI-17：必须拼接 Release 基地址——裸文件名会被 curl 当作无效 URL
        curl_retry "$BASE/v$VERSION/$1" -o "$2"
    fi
}

resolve_latest_via_redirect() {
    EFFECTIVE_URL=$(curl_retry -I -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest" 2>/dev/null || true)
    case "$EFFECTIVE_URL" in
        */releases/tag/v*) REDIRECT_VERSION="${EFFECTIVE_URL##*/releases/tag/v}" ;;
        */releases/tag/*) REDIRECT_VERSION="${EFFECTIVE_URL##*/releases/tag/}" ;;
        *) return 1 ;;
    esac
    [ -n "$REDIRECT_VERSION" ] || return 1
    printf '%s\n' "$REDIRECT_VERSION"
}

resolve_latest_version() {
    resolve_latest_via_redirect && return 0
    TOKEN="${GITHUB_TOKEN:-${GH_TOKEN:-}}"
    if [ -n "$TOKEN" ]; then
        curl_retry -H "Authorization: Bearer $TOKEN" "https://api.github.com/repos/$REPO/releases/latest"
    else
        curl_retry "https://api.github.com/repos/$REPO/releases/latest"
    fi | grep '"tag_name"' | head -1 | sed 's/.*"v\([^"]*\)".*/\1/'
}

api_get() {
    if [ -n "$LOCAL_DIR" ]; then
        # 本地模式：版本必须显式给出
        [ -n "$VERSION" ] || { echo "local mode requires -v <version> or RUPOST_INSTALL_VERSION"; exit 2; }
        echo "$VERSION"
    else
        resolve_latest_version
    fi
}

# ---- 解析版本与产物名 ----
if [ -z "$VERSION" ]; then
    VERSION=$(api_get latest)
    VERSION="${VERSION#v}"
    [ -n "$VERSION" ] || { echo "cannot resolve latest version"; exit 1; }
fi
# 产物名：taiki-e 实测命名为 $BIN-$TARGET.tar.gz（无版本中缀，2026-11-30 真机
# 冒烟修正）；另兼容带版本两种形态（本地自证 dist 可自行组织命名）
TARBALL=""
if [ -n "$LOCAL_DIR" ]; then
    for cand in "$BIN-$TARGET.tar.gz" "$BIN-$VERSION-$TARGET.tar.gz" "$BIN-v$VERSION-$TARGET.tar.gz"; do
        [ -f "$LOCAL_DIR/$cand" ] && TARBALL="$cand" && break
    done
else
    for cand in "$BIN-$TARGET.tar.gz" "$BIN-$VERSION-$TARGET.tar.gz" "$BIN-v$VERSION-$TARGET.tar.gz"; do
        if curl_retry -I "$BASE/v$VERSION/$cand" >/dev/null 2>&1; then TARBALL="$cand"; break; fi
    done
fi
[ -n "$TARBALL" ] || { echo "artifact for $TARGET not found in v$VERSION"; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# ---- 下载 + 强校验 ----
echo "[*] downloading $TARBALL (v$VERSION, $TARGET)..."
fetch "$TARBALL" "$TMP/$TARBALL"
if fetch "$TARBALL.sha256" "$TMP/$TARBALL.sha256" 2>/dev/null; then
    EXPECTED=$(cut -d' ' -f1 "$TMP/$TARBALL.sha256" | head -1)
    if command -v sha256sum >/dev/null 2>&1; then
        ACTUAL=$(sha256sum "$TMP/$TARBALL" | cut -d' ' -f1)
    else
        ACTUAL=$(shasum -a 256 "$TMP/$TARBALL" | cut -d' ' -f1)
    fi
    if [ "$ACTUAL" != "$EXPECTED" ]; then
        echo "REFUSED: checksum mismatch (expected $EXPECTED, got $ACTUAL)"
        exit 1
    fi
    echo "[✓] checksum verified: $ACTUAL"
else
    echo "REFUSED: no .sha256 sidecar for $TARBALL (supply-chain guard)"
    exit 1
fi

# ---- 解压 + 安装 ----
tar xzf "$TMP/$TARBALL" -C "$TMP"
BIN_PATH=$(find "$TMP" -name "$BIN" -type f | head -1)
[ -n "$BIN_PATH" ] || { echo "binary not found in tarball"; exit 1; }
mkdir -p "$INSTALL_DIR"
install -m 755 "$BIN_PATH" "$INSTALL_DIR/$BIN"

# ---- 冒烟 ----
if "$INSTALL_DIR/$BIN" --version >/dev/null 2>&1; then
    echo "[✓] installed $INSTALL_DIR/$BIN ($("$INSTALL_DIR/$BIN" --version 2>/dev/null | head -1))"
else
    echo "[✓] installed $INSTALL_DIR/$BIN"
fi
case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *) echo "[!] add to PATH:  export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac
