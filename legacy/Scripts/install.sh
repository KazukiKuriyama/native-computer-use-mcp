#!/bin/sh
set -eu

REPO="KazukiKuriyama/native-computer-use-mcp"
VERSION="${NATIVE_COMPUTER_USE_VERSION:-latest}"
INSTALL_DIR="${NATIVE_COMPUTER_USE_DIR:-$HOME/.local/share/native-computer-use-mcp}"

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Error: '$1' is required but was not found on PATH." >&2
    exit 1
  fi
}

need curl
need tar

OS_NAME="$(uname -s)"
if [ "$OS_NAME" = "Darwin" ] && command -v uv >/dev/null 2>&1; then
  RUNNER="uv"
elif command -v python3 >/dev/null 2>&1; then
  RUNNER="python3"
else
  echo "Error: Install uv (https://docs.astral.sh/uv/) or Python 3.12+ and re-run this installer." >&2
  exit 1
fi

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/$REPO/releases/latest/download"
  FINAL_URL="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest")"
  TAG="${FINAL_URL##*/}"
  if [ -z "$TAG" ] || [ "$TAG" = "latest" ]; then
    echo "Error: Could not resolve latest release tag from GitHub." >&2
    exit 1
  fi
else
  TAG="$VERSION"
  BASE_URL="https://github.com/$REPO/releases/download/$TAG"
fi

ARCHIVE="native-computer-use-mcp-$TAG.tar.gz"
TMPDIR_PATH="$(mktemp -d)"
trap 'rm -rf "$TMPDIR_PATH"' EXIT

echo "Downloading $ARCHIVE ($TAG)..."
curl -fsSL "$BASE_URL/$ARCHIVE" -o "$TMPDIR_PATH/$ARCHIVE"
curl -fsSL "$BASE_URL/SHA256SUMS.txt" -o "$TMPDIR_PATH/SHA256SUMS.txt"

EXPECTED="$(awk -v file="$ARCHIVE" '$2 == file || $2 == "*" file { print $1; exit }' "$TMPDIR_PATH/SHA256SUMS.txt")"
if [ -z "$EXPECTED" ]; then
  echo "Error: Could not find checksum entry for $ARCHIVE." >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "$TMPDIR_PATH/$ARCHIVE" | awk '{ print $1 }')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL="$(shasum -a 256 "$TMPDIR_PATH/$ARCHIVE" | awk '{ print $1 }')"
else
  echo "Error: sha256sum or shasum is required to verify download integrity." >&2
  exit 1
fi

if [ "$EXPECTED" != "$ACTUAL" ]; then
  echo "Error: SHA256 checksum mismatch for $ARCHIVE." >&2
  exit 1
fi

mkdir -p "$TMPDIR_PATH/extract"
tar -xzf "$TMPDIR_PATH/$ARCHIVE" -C "$TMPDIR_PATH/extract"
SRC_DIR="$(find "$TMPDIR_PATH/extract" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
if [ -z "$SRC_DIR" ]; then
  echo "Error: Extracted archive did not contain a source directory." >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
# Preserve existing .venv if re-installing, replace source files cleanly.
for entry in "$SRC_DIR"/* "$SRC_DIR"/.[!.]*; do
  [ -e "$entry" ] || continue
  base="$(basename "$entry")"
  rm -rf "$INSTALL_DIR/$base"
  cp -R "$entry" "$INSTALL_DIR/$base"
done
rm -rf "$INSTALL_DIR/.build"

echo "Installed $TAG to $INSTALL_DIR"
cd "$INSTALL_DIR"
if [ "$RUNNER" = "uv" ]; then
  exec uv run --no-project --python 3.12 Scripts/setup.py "$@"
else
  exec python3 Scripts/setup.py "$@"
fi
