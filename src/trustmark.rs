//! TrustMark watermark detection using the [Rust TrustMark crate](https://docs.rs/trustmark/latest/trustmark/).
//!
//! When embedded C2PA is not present, we decode pixel-based watermarks via the
//! CAI TrustMark implementation. The decoder is lazily initialized and cached
//! so ONNX models are loaded once per process. Set `TRUSTMARK_MODELS` to the
//! path of the models directory or place them in `./models`. See
//! <https://opensource.contentauthenticity.org/docs/trustmark/rust/>.

use std::io::{BufRead, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use log::{debug, info};

use ::trustmark::{Trustmark, Variant, Version};

use crate::types::TrustMarkWatermarkData;

/// Default variant for decoding (matches common production use; same as Python 'P').
const DECODE_VARIANT: Variant = Variant::P;

/// Cached decoder: initialized once on first use to avoid reloading ONNX models per request.
static DECODER: OnceLock<Option<Trustmark>> = OnceLock::new();

// -----------------------------------------------------------------------------
// Model resolution
// -----------------------------------------------------------------------------

/// Resolve the directory containing TrustMark ONNX models.
fn find_models_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("TRUSTMARK_MODELS") {
        let path = PathBuf::from(p);
        if path.is_dir() {
            return Some(path);
        }
    }
    for c in ["models", "../models"] {
        let p = PathBuf::from(c);
        if p.is_dir() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let models = dir.join("../models");
            if models.is_dir() {
                return Some(models);
            }
        }
    }
    None
}

/// Returns the cached Trustmark decoder, or initializes it from the first valid models dir.
fn get_decoder() -> Option<&'static Trustmark> {
    DECODER
        .get_or_init(|| {
            find_models_dir()
                .and_then(|path| Trustmark::new(path, DECODE_VARIANT, Version::default()).ok())
        })
        .as_ref()
}

// -----------------------------------------------------------------------------
// Schema and result mapping
// -----------------------------------------------------------------------------

fn version_to_schema(v: Version) -> &'static str {
    match v {
        Version::BchSuper => "BCH_SUPER",
        Version::Bch5 => "BCH_5",
        Version::Bch4 => "BCH_4",
        Version::Bch3 => "BCH_3",
    }
}

fn decoded_payload_to_result(decoded: &str, version: Version) -> TrustMarkWatermarkData {
    let decoded = decoded.trim();
    let manifest_url = if decoded.starts_with("http://") || decoded.starts_with("https://") {
        Some(decoded.to_string())
    } else {
        None
    };
    TrustMarkWatermarkData {
        identifier: decoded.to_string(),
        schema: version_to_schema(version).to_string(),
        raw: decoded.to_string(),
        manifest_url,
    }
}

// -----------------------------------------------------------------------------
// Public API
// -----------------------------------------------------------------------------

/// Run the TrustMark decoder on a stream; returns watermark data if found.
/// Uses a cached decoder so model loading happens at most once per process.
pub(crate) fn run_decoder_from_stream<R: Read + BufRead + Seek>(
    stream: R,
) -> Option<TrustMarkWatermarkData> {
    let tm = get_decoder().or_else(|| {
        debug!("TrustMark decoder unavailable (no models found); skipping watermark check");
        None
    })?;

    let img = image::ImageReader::new(stream)
        .with_guessed_format()
        .ok()
        .and_then(|r| {
            r.decode().map_err(|e| {
                debug!("TrustMark: image decode failed: {e}");
                e
            }).ok()
        })?;

    let decoded = tm.decode(img).map_err(|e| {
        debug!("TrustMark: watermark decode failed: {e}");
        e
    }).ok()?;

    if decoded.trim().is_empty() {
        debug!("TrustMark: no watermark payload found");
        return None;
    }

    Some(decoded_payload_to_result(&decoded, Version::default()))
}

/// Encode a TrustMark watermark into an image file (for testing).
/// Requires both encoder_P.onnx and decoder_P.onnx to be present in the models directory.
pub fn encode_watermark(
    input: impl AsRef<Path>,
    payload: &str,
    output: impl AsRef<Path>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let models_dir = find_models_dir().ok_or("TrustMark models directory not found. Run setup.sh first.")?;
    let tm = ::trustmark::Trustmark::new(models_dir, DECODE_VARIANT, Version::default())
        .map_err(|e| format!("Failed to load TrustMark models: {e}"))?;
    let img = image::open(input.as_ref())
        .map_err(|e| format!("Failed to open input image: {e}"))?;
    info!("Encoding TrustMark watermark: payload={payload:?}");
    let watermarked = tm.encode(payload.to_string(), img, 0.95)
        .map_err(|e| format!("Failed to encode watermark: {e}"))?;
    watermarked.save(output.as_ref())
        .map_err(|e| format!("Failed to save output image: {e}").into())
}
