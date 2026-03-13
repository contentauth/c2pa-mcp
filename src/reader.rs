//! Orchestrates reading Content Credentials: embedded C2PA first, then TrustMark fallback.
//!
//! Entry points: `read_credentials_from_file` and `read_credentials_from_url`.

use std::fs::File;
use std::io::{BufReader, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use crate::trustmark;
use crate::types::{C2PAReadError, C2PAResult};

use log::{debug, info, warn};

const SETTINGS: &str = include_str!("settings.json");

static C2PA_CONTEXT: LazyLock<Arc<c2pa::Context>> = LazyLock::new(|| {
    let settings = c2pa::Settings::new()
        .with_json(SETTINGS)
        .expect("valid settings.json");
    Arc::new(
        c2pa::Context::new()
            .with_settings(settings)
            .expect("valid c2pa context"),
    )
});

static HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .expect("reqwest client")
});

// -----------------------------------------------------------------------------
// Helpers
// -----------------------------------------------------------------------------

/// If a TrustMark payload is a URL, fetch the manifest it points to.
/// Box::pin is required to break the async recursion cycle with read_credentials_from_url.
async fn fetch_manifest_for_url(url: &str) -> Option<serde_json::Value> {
    Box::pin(read_credentials_from_url(url)).await.ok()?.manifest_data
}

// -----------------------------------------------------------------------------
// File
// -----------------------------------------------------------------------------

/// Read from a local file: try embedded C2PA, then TrustMark (+ manifest fetch), then "none".
pub async fn read_credentials_from_file(
    path: impl AsRef<Path>,
) -> Result<C2PAResult, C2PAReadError> {
    let path = path.as_ref();
    info!("reading credentials from file: {}", path.display());
    let format = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    debug!("detected format: {format}");
    let mut stream = BufReader::new(File::open(path)?);

    if let Ok(reader) = c2pa::Reader::from_shared_context(&C2PA_CONTEXT)
        .with_stream(format, &mut stream)
    {
        info!("found embedded C2PA manifest");
        return Ok(C2PAResult::embedded(reader.detailed_json()));
    }

    debug!("no embedded C2PA manifest, trying TrustMark");
    stream.seek(SeekFrom::Start(0))?;
    if let Some(data) = trustmark::run_decoder_from_stream(&mut stream) {
        info!("found TrustMark watermark: identifier={}", data.identifier);
        let manifest_data = match &data.manifest_url {
            Some(url) => {
                info!("fetching manifest from TrustMark URL: {url}");
                fetch_manifest_for_url(url).await
            }
            None => None,
        };
        if manifest_data.is_none() && data.manifest_url.is_some() {
            warn!("failed to fetch manifest from TrustMark URL");
        }
        let mut result = C2PAResult::trust_mark(data);
        result.manifest_data = manifest_data;
        return Ok(result);
    }

    info!("no credentials found");
    Ok(C2PAResult::none())
}

// -----------------------------------------------------------------------------
// URL
// -----------------------------------------------------------------------------

/// Read from a URL: stream response bytes directly into C2PA and TrustMark decoders.
pub async fn read_credentials_from_url(url: &str) -> Result<C2PAResult, C2PAReadError> {
    let url = url.trim();
    if url.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
        return Err(C2PAReadError::InvalidInput);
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

    if let Ok(reader) = c2pa::Reader::from_shared_context(&C2PA_CONTEXT)
        .with_stream(&format, &mut cursor)
    {
        info!("found embedded C2PA manifest");
        return Ok(C2PAResult::embedded(reader.detailed_json()));
    }

    debug!("no embedded C2PA manifest, trying TrustMark");
    cursor.set_position(0);
    if let Some(data) = trustmark::run_decoder_from_stream(&mut cursor) {
        info!("found TrustMark watermark: identifier={}", data.identifier);
        let manifest_data = match &data.manifest_url {
            Some(url) => {
                info!("fetching manifest from TrustMark URL: {url}");
                fetch_manifest_for_url(url).await
            }
            None => None,
        };
        if manifest_data.is_none() && data.manifest_url.is_some() {
            warn!("failed to fetch manifest from TrustMark URL");
        }
        let mut result = C2PAResult::trust_mark(data);
        result.manifest_data = manifest_data;
        return Ok(result);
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
        assert!(result.trust_mark_data.is_none());
    }
}
