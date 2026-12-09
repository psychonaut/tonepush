//! VxAmp models (`.vxamp`), which firmware 2.4 and later keeps in `vxamp_list`.
//!
//! A `.vxamp` file is the pedal's slot byte for byte: the file Sonulab
//! publishes (MagicMatch) and the slot VoidX Control writes have the same
//! layout. The payload from byte 20 is Sonulab's own (high entropy, and no
//! standard compression opens it), so TonePush checks the container and moves
//! the bytes unchanged instead of converting anything.
//!
//! The layout, as seen in ten published models and one slot read back from a
//! pedal:
//!
//! - bytes 0 to 3: the used length, a little-endian `u32`;
//! - bytes 4 to 7: zero;
//! - bytes 8 to 19: the text `Amp model`, padded with NULs;
//! - bytes 20 up to the used length: the payload;
//! - the rest of the slot: zero.

use crate::{Error, Result};

/// The text at bytes 8 to 19 that tells a VxAmp model from any other file.
const TAG: &[u8; 12] = b"Amp model\0\0\0";

/// Where the payload starts, which is also the smallest possible model.
const HEADER: usize = 20;

/// Check a `.vxamp` file and zero pad it to the slot size.
pub fn encode(source: &[u8], capacity: usize) -> Result<Vec<u8>> {
    if source.len() > capacity {
        return Err(Error::Format(format!(
            "VxAmp file is {} bytes; the device slot holds {capacity}",
            source.len()
        )));
    }
    validate(source)?;
    let mut blob = source.to_vec();
    blob.resize(capacity, 0);
    Ok(blob)
}

/// Check a slot and return it as the file TonePush writes out: the whole slot,
/// exactly as the published models are.
pub fn decode(blob: &[u8], capacity: usize) -> Result<Vec<u8>> {
    if blob.len() != capacity {
        return Err(Error::Format(format!(
            "VxAmp device blob is {} bytes; expected {capacity}",
            blob.len()
        )));
    }
    validate(blob)?;
    Ok(blob.to_vec())
}

/// Whether raw bytes look like a VxAmp model, so a caller can tell one from a
/// NAM or Parametric NAM file.
pub fn is_vxamp(bytes: &[u8]) -> bool {
    validate(bytes).is_ok()
}

/// The header says how much of the file is used and what it is, and everything
/// after the used length is zero.
fn validate(bytes: &[u8]) -> Result<()> {
    let not_a_model = |why: &str| Error::Format(format!("not a VxAmp model: {why}"));
    if bytes.len() <= HEADER {
        return Err(not_a_model("the file is too short"));
    }
    if &bytes[8..HEADER] != TAG {
        return Err(not_a_model("the \"Amp model\" tag is missing"));
    }
    if bytes[4..8] != [0; 4] {
        return Err(not_a_model("the header has unknown bytes"));
    }
    let used = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let used = usize::try_from(used).unwrap_or(usize::MAX);
    if used <= HEADER || used > bytes.len() {
        return Err(not_a_model("the used length does not fit the file"));
    }
    if bytes[used..].iter().any(|byte| *byte != 0) {
        return Err(not_a_model("there are bytes after the used length"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPACITY: usize = 12_288;

    /// A model shaped like the published ones: 8256 bytes used, the rest zero.
    fn model(used: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; CAPACITY];
        bytes[..4].copy_from_slice(&u32::try_from(used).unwrap().to_le_bytes());
        bytes[8..HEADER].copy_from_slice(TAG);
        for (index, byte) in bytes[HEADER..used].iter_mut().enumerate() {
            *byte = u8::try_from(index % 251).unwrap() | 1;
        }
        bytes
    }

    #[test]
    fn a_model_survives_a_round_trip_unchanged() {
        let file = model(8256);
        let blob = encode(&file, CAPACITY).expect("a model encodes");
        assert_eq!(blob, file);
        assert_eq!(decode(&blob, CAPACITY).expect("a slot decodes"), file);
        assert!(is_vxamp(&file));
    }

    #[test]
    fn a_file_without_trailing_zeros_is_padded_to_the_slot() {
        let file = model(8256)[..8256].to_vec();
        let blob = encode(&file, CAPACITY).expect("the used bytes encode");
        assert_eq!(blob.len(), CAPACITY);
        assert_eq!(&blob[..8256], &file[..]);
        assert!(blob[8256..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn other_files_are_refused() {
        assert!(encode(b"{}", CAPACITY).is_err());
        assert!(encode(&[0; CAPACITY], CAPACITY).is_err());
        assert!(!is_vxamp(
            br#"{"version":"0.5.4","architecture":"WaveNet"}"#
        ));
        let mut wrong_tag = model(8256);
        wrong_tag[8] = b'X';
        assert!(encode(&wrong_tag, CAPACITY).is_err());
        let mut unknown = model(8256);
        unknown[5] = 1;
        assert!(encode(&unknown, CAPACITY).is_err());
    }

    #[test]
    fn a_wrong_length_or_trailing_bytes_are_refused() {
        let mut too_long = model(8256);
        too_long[..4].copy_from_slice(&20_000u32.to_le_bytes());
        assert!(encode(&too_long, CAPACITY).is_err());
        let mut short = model(8256);
        short[..4].copy_from_slice(&20u32.to_le_bytes());
        assert!(encode(&short, CAPACITY).is_err(), "no payload at all");
        let mut stray = model(8256);
        stray[CAPACITY - 1] = 7;
        assert!(encode(&stray, CAPACITY).is_err());
        assert!(encode(&vec![1u8; CAPACITY + 1], CAPACITY).is_err());
    }

    #[test]
    fn a_slot_of_the_wrong_size_is_refused() {
        assert!(decode(&model(8256)[..8256], CAPACITY).is_err());
    }
}
