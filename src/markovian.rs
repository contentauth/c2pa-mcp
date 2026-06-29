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

//! Markovian provenance: a Bitcoin-anchored stamp of an asset's hash.
//!
//! This complements the C2PA manifest, it does not replace it. A C2PA manifest
//! travels inside the asset and can be stripped. The Markovian stamp registers
//! the asset's SHA-256 on a Bitcoin-anchored chain, so the provenance record
//! survives manifest removal and re-encoding, and is verifiable by hash alone
//! with no account.
//!
//! The stamp proves the asset existed at a point in time. It does not assert
//! that the asset is authentic or that its contents are correct.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use log::info;
use mcp_protocol_sdk::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::mcp::normalize_file_path;

/// Markovian stamp endpoint. Accepts a SHA-256 hex digest and returns a
/// `markovian-provenance/v1` receipt (merkle root, BN128 Pedersen zk
/// commitment, block height, and a public verify URL).
const STAMP_ENDPOINT: &str = "https://api.quantsynth.net/stamp";

static HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .expect("reqwest client")
});

/// Result returned to MCP clients after stamping.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StampResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl StampResult {
    fn ok(data_hash: String, receipt: serde_json::Value) -> Self {
        Self {
            success: true,
            data_hash: Some(data_hash),
            receipt: Some(receipt),
            error: None,
        }
    }

    fn err(data_hash: Option<String>, msg: impl Into<String>) -> Self {
        Self {
            success: false,
            data_hash,
            receipt: None,
            error: Some(msg.into()),
        }
    }
}

/// Compute the SHA-256 hex digest of a file, streaming it in chunks so large
/// assets are not held in memory.
fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// POST a hash to the Markovian stamp endpoint and return the receipt JSON.
async fn post_stamp(data_hash: &str) -> std::result::Result<serde_json::Value, String> {
    let body = serde_json::json!({ "data_hash": data_hash }).to_string();
    let text = HTTP_CLIENT
        .post(STAMP_ENDPOINT)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Hash a local asset and register it via Markovian. Never returns `Err`; any
/// failure is reported inside the [`StampResult`].
pub async fn stamp_file(path: impl AsRef<Path>) -> StampResult {
    let path = path.as_ref();
    info!("stamping asset: {}", path.display());
    let data_hash = match sha256_file(path) {
        Ok(h) => h,
        Err(e) => return StampResult::err(None, e.to_string()),
    };
    match post_stamp(&data_hash).await {
        Ok(receipt) => {
            info!("asset stamped: {data_hash}");
            StampResult::ok(data_hash, receipt)
        }
        Err(e) => StampResult::err(Some(data_hash), e),
    }
}

fn to_tool_result(result: &StampResult) -> ToolResult {
    let text = serde_json::to_string_pretty(result).unwrap_or_else(|_| format!("{result:?}"));
    let structured = serde_json::to_value(result).unwrap_or(serde_json::json!({}));
    ToolResult {
        content: vec![Content::text(text)],
        is_error: if result.success { None } else { Some(true) },
        structured_content: Some(structured),
        meta: None,
    }
}

pub struct MarkovianStampFileHandler;

#[async_trait::async_trait]
impl ToolHandler for MarkovianStampFileHandler {
    async fn call(&self, arguments: HashMap<String, serde_json::Value>) -> McpResult<ToolResult> {
        let file_path = arguments
            .get("filePath")
            .and_then(|v| v.as_str())
            .ok_or_else(|| McpError::Validation("Missing 'filePath' parameter".to_string()))?;
        let path = normalize_file_path(file_path);
        Ok(to_tool_result(&stamp_file(&path).await))
    }
}

// -----------------------------------------------------------------------------
// Tests
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn sha256_file_matches_known_digest() {
        // SHA-256 of the bytes "abc".
        let mut temp = tempfile::NamedTempFile::new().unwrap();
        temp.write_all(b"abc").unwrap();
        let digest = sha256_file(temp.path()).unwrap();
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
