//! Conversion between Neural Amp Modeler `.nam` JSON and the PRO's fixed-size
//! gzip slot representation.

use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

use crate::{Error, Result};

/// Validate a source `.nam`, pad its uncompressed representation to the slot
/// capacity, gzip it, then pad the compressed representation to that same
/// capacity. This matches the representation read from firmware 1.5.12.
pub fn encode(source: &[u8], capacity: usize) -> Result<Vec<u8>> {
    validate_document(source)?;
    encode_validated(source, capacity)
}

/// The same fixed-size representation for a Parametric NAM model (`.pnam`),
/// which firmware 2.4 keeps in libraries of its own.
pub fn encode_parametric(source: &[u8], capacity: usize) -> Result<Vec<u8>> {
    validate_parametric(source)?;
    encode_validated(source, capacity)
}

fn encode_validated(source: &[u8], capacity: usize) -> Result<Vec<u8>> {
    if source.len() > capacity {
        return Err(Error::Format(format!(
            "NAM document is {} bytes; the device slot holds {capacity}",
            source.len()
        )));
    }
    let mut padded = Vec::with_capacity(capacity);
    padded.extend_from_slice(source);
    padded.resize(capacity, 0);

    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&padded)
        .map_err(|error| Error::Format(format!("compressing NAM document: {error}")))?;
    let mut compressed = encoder
        .finish()
        .map_err(|error| Error::Format(format!("finishing NAM compression: {error}")))?;
    if compressed.len() > capacity {
        return Err(Error::Format(format!(
            "compressed NAM is {} bytes; the device slot holds {capacity}",
            compressed.len()
        )));
    }
    compressed.resize(capacity, 0);
    Ok(compressed)
}

/// Recover the ordinary `.nam` JSON from a fixed-size device blob. Both gzip's
/// checksum and the exact uncompressed capacity are verified.
pub fn decode(blob: &[u8], capacity: usize) -> Result<Vec<u8>> {
    let content = decode_content(blob, capacity)?;
    validate_document(&content)?;
    Ok(content)
}

/// Recover the `.pnam` JSON of a Parametric NAM model from its device blob.
pub fn decode_parametric(blob: &[u8], capacity: usize) -> Result<Vec<u8>> {
    let content = decode_content(blob, capacity)?;
    validate_parametric(&content)?;
    Ok(content)
}

fn decode_content(blob: &[u8], capacity: usize) -> Result<Vec<u8>> {
    if blob.len() != capacity {
        return Err(Error::Format(format!(
            "NAM device blob is {} bytes; expected {capacity}",
            blob.len()
        )));
    }
    let mut decoder = GzDecoder::new(blob);
    let mut padded = Vec::with_capacity(capacity + 1);
    let limit = u64::try_from(capacity)
        .ok()
        .and_then(|value| value.checked_add(1))
        .unwrap_or(u64::MAX);
    decoder
        .by_ref()
        .take(limit)
        .read_to_end(&mut padded)
        .map_err(|error| Error::Format(format!("decompressing NAM device blob: {error}")))?;
    if padded.len() != capacity {
        return Err(Error::Format(format!(
            "NAM blob expands to {} bytes; expected exactly {capacity}",
            padded.len()
        )));
    }
    let content = padded
        .iter()
        .rposition(|byte| *byte != 0)
        .map(|end| padded[..=end].to_vec())
        .unwrap_or_default();
    Ok(content)
}

/// Whether a parsed `config` object belongs to a Parametric NAM model: it lists
/// the knobs the model exposes in `params`, or it carries a hypernetwork.
fn is_parametric_config(config: &serde_json::Map<String, serde_json::Value>) -> bool {
    config.contains_key("hypernet")
        || config
            .get("params")
            .is_some_and(serde_json::Value::is_array)
}

/// Whether raw file bytes are a Parametric NAM model (`.pnam`), so a caller can
/// route a file to the parametric libraries. Bytes that are not JSON, or have no
/// `config` object, are not parametric.
pub fn is_parametric(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .as_ref()
        .and_then(|value| value.get("config"))
        .and_then(serde_json::Value::as_object)
        .is_some_and(is_parametric_config)
}

/// A Parametric NAM model lists the knobs it exposes in `config.params`; its
/// hypernetwork is optional. A plain `.nam` has no `params`, and the pedal's
/// parametric player refuses it, so it is kept out of these libraries (and the
/// other way round).
fn validate_parametric(bytes: &[u8]) -> Result<()> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| Error::Format(format!("PNAM file is not valid JSON: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| Error::Format("PNAM document root is not an object".into()))?;
    let config = object.get("config").and_then(serde_json::Value::as_object);
    let parametric = object.get("version").is_some()
        && object
            .get("architecture")
            .is_some_and(serde_json::Value::is_string)
        && object
            .get("weights")
            .is_some_and(serde_json::Value::is_array)
        && config.is_some_and(|config| {
            config
                .get("params")
                .is_some_and(serde_json::Value::is_array)
        });
    if !parametric {
        return Err(Error::Format(
            "not a Parametric NAM model: a .pnam has an architecture, weights, and a config with params".into(),
        ));
    }
    Ok(())
}

fn validate_document(bytes: &[u8]) -> Result<()> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| Error::Format(format!("NAM file is not valid JSON: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| Error::Format("NAM document root is not an object".into()))?;
    if object
        .get("config")
        .and_then(serde_json::Value::as_object)
        .is_some_and(is_parametric_config)
    {
        return Err(Error::Format(
            "this is a Parametric NAM model (.pnam); use the Parametric amps or drives library"
                .into(),
        ));
    }
    let current_shape = object.contains_key("architecture")
        && object.contains_key("config")
        && object.contains_key("weights");
    if !object.contains_key("version") || !(object.contains_key("model") || current_shape) {
        return Err(Error::Format(
            "NAM document has no supported model/configuration fields".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_round_trips_through_fixed_gzip_slot() {
        let source = br#"{"version":"0.5.4","model":{"config":{},"weights":[1,2,3]}}"#;
        let encoded = encode(source, 1024).unwrap();
        assert_eq!(encoded.len(), 1024);
        assert_eq!(&encoded[..3], &[0x1f, 0x8b, 0x08]);
        assert_eq!(decode(&encoded, 1024).unwrap(), source);
    }

    const PARAMETRIC: &[u8] = br#"{"version":"1.0.0","architecture":"HyperA2","config":{"hypernet":{"mode":"low_rank"},"params":[{"name":"gain"}]},"weights":[0.5,-0.5],"sample_rate":48000}"#;
    const PLAIN: &[u8] =
        br#"{"version":"0.5.4","architecture":"WaveNet","config":{"layers":[]},"weights":[1,2,3]}"#;

    #[test]
    fn a_parametric_model_round_trips_through_the_same_fixed_slot() {
        let encoded = encode_parametric(PARAMETRIC, 4096).unwrap();
        assert_eq!(encoded.len(), 4096);
        assert_eq!(&encoded[..3], &[0x1f, 0x8b, 0x08]);
        assert_eq!(decode_parametric(&encoded, 4096).unwrap(), PARAMETRIC);
    }

    #[test]
    fn parametric_and_plain_models_stay_in_their_own_libraries() {
        assert!(encode_parametric(PLAIN, 4096).is_err());
        assert!(encode(PARAMETRIC, 4096).is_err());
        let plain = encode(PLAIN, 4096).unwrap();
        assert!(decode_parametric(&plain, 4096).is_err());
        let parametric = encode_parametric(PARAMETRIC, 4096).unwrap();
        assert!(decode(&parametric, 4096).is_err());
        assert!(encode_parametric(br#"{"version":"1"}"#, 4096).is_err());
        assert!(encode_parametric(b"not json", 4096).is_err());
    }

    #[test]
    fn an_oversized_parametric_model_is_rejected() {
        assert!(encode_parametric(PARAMETRIC, 64).is_err());
    }

    /// Public parametric models such as ConcatWaveNet list `params` without a
    /// hypernetwork, and must still be accepted as Parametric NAM.
    const CONCAT: &[u8] = br#"{"version":"1.0.0","architecture":"ConcatWaveNet","config":{"layers":[],"head":null,"head_scale":1.0,"params":[{"name":"gain","min":0.0,"max":1.0}]},"weights":[0.5,-0.5],"sample_rate":48000}"#;

    #[test]
    fn a_parametric_model_without_a_hypernet_is_accepted() {
        let encoded = encode_parametric(CONCAT, 4096).unwrap();
        assert_eq!(decode_parametric(&encoded, 4096).unwrap(), CONCAT);
        assert!(encode(CONCAT, 4096).is_err());
    }

    #[test]
    fn is_parametric_tells_plain_and_parametric_files_apart() {
        assert!(!is_parametric(PLAIN));
        assert!(is_parametric(PARAMETRIC));
        assert!(is_parametric(CONCAT));
        assert!(!is_parametric(b"not json"));
        assert!(!is_parametric(b""));
        assert!(!is_parametric(br#"{"version":"1"}"#));
    }

    #[test]
    fn malformed_or_oversized_models_are_rejected() {
        assert!(encode(b"not json", 128).is_err());
        assert!(encode(br#"{"version":"x"}"#, 128).is_err());
        let huge = format!(
            "{{\"version\":\"x\",\"model\":{{\"weights\":\"{}\"}}}}",
            "x".repeat(200)
        );
        assert!(encode(huge.as_bytes(), 128).is_err());
    }
}
