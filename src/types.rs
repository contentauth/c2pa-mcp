//! Shared types for the Content Credentials API.

use serde::Serialize;
use thiserror::Error;

/// Result returned to MCP clients.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct C2PAResult {
    pub success: bool,
    pub has_credentials: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest_data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl C2PAResult {
    /// Embedded C2PA manifest was found.
    pub(crate) fn embedded(detailed_json: String) -> Self {
        let manifest_data = serde_json::from_str(&detailed_json)
            .unwrap_or_else(|_| serde_json::json!({ "raw": detailed_json }));
        Self {
            success: true,
            has_credentials: true,
            manifest_data: Some(manifest_data),
            error: None,
        }
    }

    /// No credentials found.
    pub(crate) fn none() -> Self {
        Self {
            success: true,
            has_credentials: false,
            manifest_data: None,
            error: None,
        }
    }

    /// Read failed (IO, network, or invalid input).
    pub fn from_error(msg: impl Into<String>) -> Self {
        Self {
            success: false,
            has_credentials: false,
            manifest_data: None,
            error: Some(msg.into()),
        }
    }
}

/// Errors that can occur when reading credentials.
#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("C2PA error: {0}")]
    C2PA(String),
    #[error("Download error: {0}")]
    Download(#[from] reqwest::Error),
    #[error("Invalid URL or path")]
    InvalidInput,
}

impl From<c2pa::Error> for Error {
    fn from(error: c2pa::Error) -> Self {
        Error::C2PA(error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
