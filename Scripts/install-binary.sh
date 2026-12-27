#!/bin/sh
set -eu

REPO="KazukiKuriyama/native-computer-use-mcp"
VERSION="${NATIVE_COMPUTER_USE_VERSION:-latest}"
INSTALL_DIR="${NATIVE_COMPUTER_USE_DIR:-$HOME/.local/bin}"

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS/$ARCH" in
  Darwin/arm64) ASSET="native-computer-use-mcp-aarch64-apple-darwin" ;;
  Linux/x86_64) ASSET="native-computer-use-mcp-x86_64-unknown-linux-gnu" ;;
  *)
    echo "Error: Unsupported platform '$OS/$ARCH' for prebuilt Rust binary." >&2
    exit 1
    ;;
esac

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

TMPDIR_PATH="$(mktemp -d)"
trap 'rm -rf "$TMPDIR_PATH"' EXIT

echo "Downloading $ASSET ($TAG)..."
curl -fsSL "$BASE_URL/$ASSET" -o "$TMPDIR_PATH/$ASSET"
curl -fsSL "$BASE_URL/SHA256SUMS-rust.txt" -o "$TMPDIR_PATH/SHA256SUMS-rust.txt"

EXPECTED="$(awk -v file="$ASSET" '$2 == file || $2 == "*" file { print $1; exit }' "$TMPDIR_PATH/SHA256SUMS-rust.txt")"
if [ -z "$EXPECTED" ]; then
  echo "Error: Could not find checksum entry for $ASSET." >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "$TMPDIR_PATH/$ASSET" | awk '{ print $1 }')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL="$(shasum -a 256 "$TMPDIR_PATH/$ASSET" | awk '{ print $1 }')"
else
  echo "Error: sha256sum or shasum is required to verify download integrity." >&2
  exit 1
fi

if [ "$EXPECTED" != "$ACTUAL" ]; then
  echo "Error: SHA256 checksum mismatch for $ASSET." >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
DEST="$INSTALL_DIR/native-computer-use-mcp"
install -m 755 "$TMPDIR_PATH/$ASSET" "$DEST"

echo "Installed $TAG (single binary, no Python/Node required) to $DEST"
cat <<EOF

Add this to your MCP client config (add "--background-only" to args to hide foreground tools):
{
  "mcpServers": {
    "desktop-control": {
      "command": "$DEST",
      "args": []
    }
  }
}
EOF
