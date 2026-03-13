//! MCP Content Credentials Server (Rust)
//!
//! Reads C2PA Content Credentials from images and media: embedded manifest first,
//! then TrustMark watermark when available. Exposes MCP tools over stdio.
//!
//! # Modes
//!
//! - **Server mode** (no arguments): starts the MCP stdio server.
//! - **CLI mode** (one argument: file path or URL): reads credentials and prints JSON to stdout.
//!
//! # Module layout (review order)
//!
//! - [`types`] — API types and result constructors
//! - [`trustmark`] — TrustMark watermark decoding (Rust crate, cached)
//! - [`reader`] — Orchestration: file/URL → C2PA then TrustMark
//! - [`mcp`] — Tool handlers and result formatting for MCP

mod mcp;
mod reader;
mod trustmark;
mod types;

use mcp_protocol_sdk::prelude::*;
use mcp_protocol_sdk::transport::StdioServerTransport;
use serde_json::json;
use env_logger;

use mcp::{ReadCredentialsFileHandler, ReadCredentialsUrlHandler};

const SERVER_NAME: &str = "content-credentials";
const SERVER_VERSION: &str = "0.1.0";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    env_logger::init();

    let args: Vec<String> = std::env::args().collect();

    // Encode mode: --encode <input> <payload> <output>
    // Creates a TrustMark watermarked copy of the input image for testing.
    if args.get(1).map(|s| s.as_str()) == Some("--encode") {
        let (input, payload, output) = match (args.get(2), args.get(3), args.get(4)) {
            (Some(i), Some(p), Some(o)) => (i, p, o),
            _ => {
                eprintln!("Usage: {} --encode <input_image> <payload> <output_image>", args[0]);
                eprintln!("Example: {} --encode photo.jpg https://example.com/manifest.json watermarked.jpg", args[0]);
                std::process::exit(1);
            }
        };
        trustmark::encode_watermark(input, payload, output)?;
        eprintln!("Watermarked image written to: {output}");
        return Ok(());
    }

    // CLI mode: single argument is a file path or URL.
    if let Some(arg) = args.get(1) {
        let result = if arg.starts_with("http://") || arg.starts_with("https://") {
            reader::read_credentials_from_url(arg).await
        } else {
            reader::read_credentials_from_file(mcp::normalize_file_path(arg)).await
        };
        let output = match result {
            Ok(r) => serde_json::to_string_pretty(&r)?,
            Err(e) => serde_json::to_string_pretty(&types::C2PAResult::from_error(e.to_string()))?,
        };
        println!("{output}");
        return Ok(());
    }

    // Server mode: start the MCP stdio server.
    let mut server = McpServer::new(SERVER_NAME.to_string(), SERVER_VERSION.to_string());

    server
        .add_tool(
            "read_credentials_file".to_string(),
            Some(
                "Read Content Credentials from a local file. USE THIS TOOL when the user drops a file or provides a file path AND asks about who made it, how it was made, whether it has Content Credentials, or mentions c2pa. Path can be absolute, relative, or file:// URI.".to_string(),
            ),
            json!({
                "type": "object",
                "properties": {
                    "filePath": {
                        "type": "string",
                        "description": "Path to the file (absolute, relative, or file:// URI)"
                    }
                },
                "required": ["filePath"]
            }),
            ReadCredentialsFileHandler,
        )
        .await?;

    server
        .add_tool(
            "read_credentials_url".to_string(),
            Some(
                "Read Content Credentials from a file at a URL. USE THIS TOOL when the user provides a URL and asks about credentials, provenance, or c2pa. Downloads the file temporarily, checks for C2PA manifest, then cleans up.".to_string(),
            ),
            json!({
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "HTTP or HTTPS URL of the file"
                    }
                },
                "required": ["url"]
            }),
            ReadCredentialsUrlHandler,
        )
        .await?;

    let transport = StdioServerTransport::new();
    server.start(transport).await?;
    Ok(())
}
