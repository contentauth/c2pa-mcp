// Copyright 2026 Adobe. All rights reserved.
// This file is licensed to you under the Apache License,
// Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0)
// or the MIT license (http://opensource.org/licenses/MIT),
// at your option.

// Unless required by applicable law or agreed to in writing,
// this software is distributed on an "AS IS" BASIS, WITHOUT
// WARRANTIES OR REPRESENTATIONS OF ANY KIND, either express or
// implied. See the LICENSE-MIT and LICENSE-APACHE files for the
// specific language governing permissions and limitations under
// each license.

//! MCP Content Credentials Server (Rust)
//!
//! Reads C2PA Content Credentials from images and media. Exposes three MCP tools over stdio.
//!
//! At startup the server fetches the official C2PA trust lists and the frozen Interim Trust
//! List (ITL) concurrently, then initialises the shared [`c2pa::Context`] with the combined
//! trust anchors. This ensures content signed by both legacy signers (ITL period, pre-2026)
//! and new conformant signers is validated correctly.
//!
//! # Modes
//!
//! - **Server mode** (no arguments): starts the MCP stdio server.
//! - **CLI mode** (one argument — file path or URL): reads credentials and prints JSON to stdout.
//!
//! # Module layout
//!
//! - [`types`] — `C2PAResult` and `C2PAReadError`
//! - [`reader`] — context initialisation, file/URL → C2PA reader
//! - [`mcp`] — tool handlers, result formatting, path normalisation
//! - [`markovian`] — Bitcoin-anchored provenance stamp that survives manifest stripping

mod markovian;
mod mcp;
mod reader;
mod types;

use log::{info, warn};
use mcp_protocol_sdk::prelude::*;
use mcp_protocol_sdk::transport::StdioServerTransport;
use serde_json::json;

use markovian::MarkovianStampFileHandler;
use mcp::{ReadCredentialsFileHandler, ReadCredentialsUrlHandler};

const SERVER_NAME: &str = "content-credentials";
const SERVER_VERSION: &str = "0.1.0";

/// Current C2PA trust lists (official, updated).
const C2PA_TRUST_LIST_URL: &str =
    "https://raw.githubusercontent.com/c2pa-org/conformance-public/main/trust-list/C2PA-TRUST-LIST.pem";
const C2PA_TSA_TRUST_LIST_URL: &str =
    "https://raw.githubusercontent.com/c2pa-org/conformance-public/main/trust-list/C2PA-TSA-TRUST-LIST.pem";

/// Interim Trust List (ITL) — frozen Jan 2026, still needed for content signed before then.
const ITL_ANCHORS_URL: &str =
    "https://raw.githubusercontent.com/contentauth/verify-site/main/static/trust/anchors.pem";
const ITL_ALLOWED_URL: &str =
    "https://raw.githubusercontent.com/contentauth/verify-site/main/static/trust/allowed.pem";

/// Fetch all four trust lists concurrently and concatenate into one PEM bundle.
/// Partial success is fine — any lists that load are included.
/// Returns `None` only if every fetch fails.
async fn fetch_trust_lists() -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .ok()?;

    let fetch = |url: &'static str| {
        let client = client.clone();
        async move {
            client
                .get(url)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .text()
                .await
                .ok()
        }
    };

    let (trust, tsa, itl_anchors, itl_allowed) = tokio::join!(
        fetch(C2PA_TRUST_LIST_URL),
        fetch(C2PA_TSA_TRUST_LIST_URL),
        fetch(ITL_ANCHORS_URL),
        fetch(ITL_ALLOWED_URL),
    );

    let parts: Vec<String> = [trust, tsa, itl_anchors, itl_allowed]
        .into_iter()
        .flatten()
        .collect();

    if parts.is_empty() {
        warn!("Failed to fetch any C2PA trust lists — proceeding without trust anchors");
        None
    } else {
        info!(
            "C2PA trust lists fetched ({} of 4 sources loaded)",
            parts.len()
        );
        Some(parts.join("\n"))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    env_logger::init();

    // Fetch official trust lists before initialising the C2PA context.
    let trust_anchors = fetch_trust_lists().await;
    if let Err(e) = reader::init_context(trust_anchors.as_deref()) {
        warn!("Failed to initialise C2PA context with trust anchors: {e}");
    }

    let args: Vec<String> = std::env::args().collect();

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

    server
        .add_tool(
            "markovian_stamp_file".to_string(),
            Some(
                "Stamp a local file's SHA-256 on the Markovian Bitcoin-anchored chain and return a provenance receipt that SURVIVES C2PA manifest stripping. USE THIS TOOL when the user wants a tamper-evident, account-free provenance record that persists even if the embedded C2PA manifest is removed or the asset is re-encoded. This complements the C2PA manifest, it does not replace it. The receipt proves the asset existed at a point in time; it does not assert the asset is authentic or correct. The returned verify URL checks the record by hash with no account.".to_string(),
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
            MarkovianStampFileHandler,
        )
        .await?;

    let transport = StdioServerTransport::new();
    server.start(transport).await?;
    Ok(())
}
