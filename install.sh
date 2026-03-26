#!/bin/sh
set -e

REPO="contentauth/c2pa-mcp"
BINARY="c2pa-mcp"
INSTALL_DIR="${INSTALL_DIR:-/usr/local/bin}"

OS=$(uname -s | tr '[:upper:]' '[:lower:]')
case "$OS" in
  linux*)  OS="unknown-linux-gnu" ;;
  darwin*) OS="apple-darwin" ;;
  *)       echo "Unsupported OS: $OS"; exit 1 ;;
esac

ARCH=$(uname -m)
case "$ARCH" in
  x86_64)       ARCH="x86_64" ;;
  arm64|aarch64) ARCH="aarch64" ;;
  *)            echo "Unsupported architecture: $ARCH"; exit 1 ;;
esac

TARGET="${ARCH}-${OS}"
ASSET="${BINARY}-${TARGET}"

VERSION=$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
  | grep '"tag_name"' \
  | sed 's/.*"tag_name": *"\([^"]*\)".*/\1/')

if [ -z "$VERSION" ]; then
  echo "Failed to fetch latest release version"; exit 1
fi

URL="https://github.com/${REPO}/releases/download/${VERSION}/${ASSET}"

echo "Installing ${BINARY} ${VERSION} (${TARGET})..."

curl -fsSL "$URL" -o "/tmp/${BINARY}"
curl -fsSL "${URL}.sha256" -o "/tmp/${BINARY}.sha256"

EXPECTED=$(awk '{print $1}' "/tmp/${BINARY}.sha256")
if command -v shasum >/dev/null 2>&1; then
  ACTUAL=$(shasum -a 256 "/tmp/${BINARY}" | awk '{print $1}')
elif command -v sha256sum >/dev/null 2>&1; then
  ACTUAL=$(sha256sum "/tmp/${BINARY}" | awk '{print $1}')
else
  echo "Warning: could not verify checksum (no sha256sum or shasum found)"
  ACTUAL="$EXPECTED"
fi
if [ "$EXPECTED" != "$ACTUAL" ]; then
  echo "Checksum verification failed!"; exit 1
fi

chmod +x "/tmp/${BINARY}"

if [ -w "$INSTALL_DIR" ]; then
  mv "/tmp/${BINARY}" "${INSTALL_DIR}/${BINARY}"
else
  sudo mv "/tmp/${BINARY}" "${INSTALL_DIR}/${BINARY}"
fi
rm -f "/tmp/${BINARY}.sha256"

echo "Installed ${BINARY} ${VERSION} to ${INSTALL_DIR}/${BINARY}"
