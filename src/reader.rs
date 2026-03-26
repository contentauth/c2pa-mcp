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

//! C2PA context initialisation and credential reading.
//!
//! The shared [`c2pa::Context`] is stored in a [`OnceLock`] and populated by
//! [`init_context`] at startup with the fetched trust anchors. If [`init_context`]
//! is never called (e.g. in tests) the context is lazily initialised without trust
//! anchors the first time [`read_credentials_from_file`] or [`read_credentials_from_url`]
//! is called.
//!
//! [`OnceLock`]: std::sync::OnceLock

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use log::{debug, info, warn};

use crate::types::{C2PAResult, Error, Result};

const BASE_SETTINGS: &str = include_str!("settings.json");

static C2PA_CONTEXT: OnceLock<Arc<c2pa::Context>> = OnceLock::new();

/// Initialize the shared C2PA context with fetched trust anchors.
///
/// Call once at startup before any reads. If not called (e.g. in tests),
/// `context()` initializes lazily without trust anchors.
/// Silently ignored if called more than once.
pub fn init_context(trust_anchors: Option<&str>) -> Result<()> {
    let mut settings = c2pa::Settings::new().with_json(BASE_SETTINGS)?;
    if let Some(pem) = trust_anchors {
        settings.set_value("trust.trust_anchors", pem)?;
    }
    let context = Arc::new(c2pa::Context::new().with_settings(settings)?);
    let has_trust = context.settings().trust.trust_anchors.is_some();
    info!(
        "C2PA context initialised (trust_anchors: {})",
        if has_trust { "set" } else { "none" }
    );
    C2PA_CONTEXT.set(context).ok();
    Ok(())
}

fn context() -> &'static Arc<c2pa::Context> {
    C2PA_CONTEXT.get_or_init(|| {
        warn!("C2PA context lazy-initialised without trust anchors — call init_context first");
        let settings = c2pa::Settings::new()
            .with_json(BASE_SETTINGS)
            .expect("base settings are always valid");
        Arc::new(
            c2pa::Context::new()
                .with_settings(settings)
                .expect("c2pa context creation failed"),
        )
    })
}

static HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .expect("reqwest client")
});

// -----------------------------------------------------------------------------
// File
// -----------------------------------------------------------------------------

/// Read from a local file: try embedded C2PA, then return "none".
pub async fn read_credentials_from_file(path: impl AsRef<Path>) -> Result<C2PAResult> {
    let path = path.as_ref();
    info!("reading credentials from file: {}", path.display());
    let format = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    debug!("detected format: {format}");
    let mut stream = BufReader::new(File::open(path)?);

    if let Ok(reader) =
        c2pa::Reader::from_shared_context(context()).with_stream(format, &mut stream)
    {
        info!("found embedded C2PA manifest");
        return Ok(C2PAResult::embedded(reader.detailed_json()));
    }

    info!("no credentials found");
    Ok(C2PAResult::none())
}

// -----------------------------------------------------------------------------
// URL
// -----------------------------------------------------------------------------

/// Read from a URL: stream response bytes directly into the C2PA decoder.
pub async fn read_credentials_from_url(url: &str) -> Result<C2PAResult> {
    let url = url.trim();
    if url.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
        return Err(Error::InvalidInput);
    }

    info!("reading credentials from URL: {url}");
    let response = HTTP_CLIENT.get(url).send().await?;
    let format = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|ct| ct.split(';').next())
        .map(str::trim)
        .unwrap_or("application/octet-stream")
        .to_string();
    debug!("content-type: {format}");

    let bytes = response.bytes().await?;
    debug!("downloaded {} bytes", bytes.len());
    let mut cursor = std::io::Cursor::new(bytes);

    if let Ok(reader) =
        c2pa::Reader::from_shared_context(context()).with_stream(&format, &mut cursor)
    {
        info!("found embedded C2PA manifest");
        return Ok(C2PAResult::embedded(reader.detailed_json()));
    }

    info!("no credentials found");
    Ok(C2PAResult::none())
}

// -----------------------------------------------------------------------------
// Tests
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn read_credentials_from_file_no_credentials_returns_success() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        let result = read_credentials_from_file(temp.path()).await.unwrap();
        assert!(result.success);
        assert!(!result.has_credentials);
        assert!(result.manifest_data.is_none());
    }
}
