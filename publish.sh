#!/bin/sh
set -e

REPO="contentauth/c2pa-mcp"
SERVER_JSON="server.json"

TARGETS="aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu x86_64-pc-windows-msvc"

VERSION=$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
  | grep '"tag_name"' \
  | sed 's/.*"tag_name": *"v\([^"]*\)".*/\1/')

if [ -z "$VERSION" ]; then
  echo "Failed to fetch latest release version"; exit 1
fi

echo "Updating ${SERVER_JSON} for v${VERSION}..."

cp "$SERVER_JSON" "${SERVER_JSON}.bak"

TEMP="$SERVER_JSON"
for TARGET in $TARGETS; do
  URL="https://github.com/${REPO}/releases/download/v${VERSION}/c2pa-mcp-${TARGET}.mcpb"
  echo "  Fetching hash for ${TARGET}..."
  HASH=$(curl -fsSL "$URL" | openssl dgst -sha256 -r | awk '{print $1}')
  if [ -z "$HASH" ]; then
    echo "  Failed to fetch ${URL}"; exit 1
  fi
  echo "    ${HASH}"

  OLD_URL="https://github.com/${REPO}/releases/download/v[^\"]*/${TARGET}.mcpb"
  python3 -c "
import json, sys
with open('$TEMP') as f:
    data = json.load(f)
for pkg in data['packages']:
    if '${TARGET}' in pkg['identifier']:
        pkg['identifier'] = '${URL}'
        pkg['fileSha256'] = '${HASH}'
data['version'] = '${VERSION}'
with open('$TEMP', 'w') as f:
    json.dump(data, f, indent=2)
    f.write('\n')
"
done

echo ""
echo "Updated ${SERVER_JSON} to v${VERSION}:"
cat "$SERVER_JSON"
echo ""

if command -v mcp-publisher >/dev/null 2>&1; then
  printf "Publish to MCP Registry? [y/N] "
  read -r REPLY
  if [ "$REPLY" = "y" ] || [ "$REPLY" = "Y" ]; then
    mcp-publisher publish "$SERVER_JSON"
  else
    echo "Skipped. Run manually: mcp-publisher publish ${SERVER_JSON}"
  fi
else
  echo "mcp-publisher not found. Install with: brew install mcp-publisher"
  echo "Then run: mcp-publisher publish ${SERVER_JSON}"
fi

rm -f "${SERVER_JSON}.bak"
