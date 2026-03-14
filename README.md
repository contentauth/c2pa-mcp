# c2pa-mcp-rs

MCP server for reading **Content Credentials (C2PA)** from images and media using the official [c2pa](https://crates.io/crates/c2pa) Rust SDK.

Validates against the official C2PA trust list and the Interim Trust List (ITL), fetched at startup so trust decisions are always current.

## Install

```bash
cd /path/to/c2pa-mcp-rs
./setup.sh
```

If Rust isn't installed, the script prints the install command; restart your terminal and run `./setup.sh` again.

**Manual:** Install [Rust](https://rustup.rs/) 1.88+, then `cargo build --release`. Binary: `target/release/c2pa-mcp-rs`.

## Config

Add to your MCP client config (e.g. Claude Desktop: `~/Library/Application Support/Claude/claude_desktop_config.json`, or Cursor MCP settings):

```json
{
  "mcpServers": {
    "content-credentials": {
      "command": "/path/to/c2pa-mcp-rs/target/release/c2pa-mcp-rs"
    }
  }
}
```

Use the full path to the binary. Restart the client after editing config.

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
./target/release/c2pa-mcp-rs /path/to/image.jpg

# URL
./target/release/c2pa-mcp-rs https://example.com/image.jpg
```

Prints pretty-printed JSON to stdout. Set `RUST_LOG=c2pa_mcp_rs=info` for log output.

## Links

[C2PA Rust SDK](https://opensource.contentauthenticity.org/docs/rust-sdk/) · [C2PA Trust Lists](https://opensource.contentauthenticity.org/docs/conformance/trust-lists) · [MCP](https://modelcontextprotocol.io/)

**License:** MIT OR Apache-2.0
