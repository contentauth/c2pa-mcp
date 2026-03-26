# c2pa-mcp

MCP server for reading **Content Credentials (C2PA)** from images and media using the official [c2pa](https://crates.io/crates/c2pa) Rust SDK.

Validates against the official C2PA trust list and the Interim Trust List (ITL), fetched at startup so trust decisions are always current.

## Install

**Claude Desktop:** Download the `.mcpb` bundle for your platform from the [latest release](https://github.com/contentauth/c2pa-mcp/releases/latest) and double-click to install.

**macOS / Linux:**

```bash
curl -fsSL https://raw.githubusercontent.com/contentauth/c2pa-mcp/main/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://raw.githubusercontent.com/contentauth/c2pa-mcp/main/install.ps1 | iex
```

To install to a custom directory:

```bash
INSTALL_DIR=~/.local/bin curl -fsSL https://raw.githubusercontent.com/contentauth/c2pa-mcp/main/install.sh | sh
```

On macOS, unsigned binaries are blocked by Gatekeeper. If prompted, run:

```bash
xattr -dr com.apple.quarantine "$(which c2pa-mcp)"
```

## Config

Add to your MCP client config (e.g. Claude Desktop `~/Library/Application Support/Claude/claude_desktop_config.json`, or Cursor MCP settings):

```json
{
  "mcpServers": {
    "content-credentials": {
      "command": "c2pa-mcp"
    }
  }
}
```

Restart the client after editing config.

## Build from source

Requires [Rust](https://rustup.rs/) 1.88+. On macOS you may also need Xcode Command Line Tools (`xcode-select --install`).

```bash
cargo build --release
```

The binary is written to `target/release/c2pa-mcp`.

## Test

```bash
cargo test
```

To run a single test by name:

```bash
cargo test <test_name>
```

## Tools

| Tool | Description |
|------|-------------|
| `read_credentials_file` | Read credentials from a local path (absolute, relative, or `file://`). |
| `read_credentials_url`  | Read credentials from a URL. |

Response fields (camelCase JSON): `success`, `hasCredentials`, optional `manifestData`, optional `error`.

## Trust

At startup the server fetches four trust lists concurrently:

- **C2PA trust list** — official conformance list (Google, DigiCert, Adobe, SSL.com, …)
- **C2PA TSA trust list** — time-stamping authority certificates
- **ITL anchors** — Interim Trust List roots (Microsoft, Adobe, and others who pre-date the conformance list)
- **ITL allowed list** — specific end-entity certificates from the interim period

Content signed before January 2026 (e.g. by Microsoft Designer) validates against the ITL. Newer content validates against the official C2PA list. If the network is unavailable at startup the server continues without trust anchors and logs a warning.

## CLI

The binary also works as a one-shot CLI tool:

```bash
# Local file
./target/release/c2pa-mcp /path/to/image.jpg

# URL
./target/release/c2pa-mcp https://example.com/image.jpg
```

Prints pretty-printed JSON to stdout. Set `RUST_LOG=c2pa_mcp=info` for log output.

## Publishing to MCP Registry

After a release, update `server.json` with the new version and SHA-256 hashes of each `.mcpb` bundle, then publish:

```bash
brew install mcp-publisher
mcp-publisher login github
mcp-publisher publish server.json
```

## Links

[C2PA Rust SDK](https://opensource.contentauthenticity.org/docs/rust-sdk/) · [C2PA Trust Lists](https://opensource.contentauthenticity.org/docs/conformance/trust-lists) · [MCP](https://modelcontextprotocol.io/) · [MCP Registry](https://modelcontextprotocol.io/registry)

**License:** MIT OR Apache-2.0
