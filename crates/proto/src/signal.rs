//! The Signal tab's calls: the signal of bigWig tracks over a window of
//! one chromosome, summarised by the daemon beside the files
//! (`docs/design/genome-browser-plan.md`, section 3).

use serde::{Deserialize, Serialize};

/// The most columns [`crate::Call::SignalRead`] summarises a window into.
pub const SIGNAL_MAX_COLUMNS: u32 = 8192;
/// The most tracks one [`crate::Call::SignalRead`] reads.
pub const SIGNAL_MAX_TRACKS: usize = 64;

/// The answer to [`crate::Call::SignalRead`]: each track's signal over
/// `start..end` of `chromosome` (0-based, end excluded), in `columns`
/// columns. Column `i` covers `start + i * (end - start) / columns` up to
/// the next column's start, in whole bases, so the columns cover the
/// window with no gap or overlap. `columns` is the number asked for, or
/// the window's width when that is smaller.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignalColumns {
    pub chromosome: String,
    pub start: u32,
    pub end: u32,
    pub columns: u32,
    pub tracks: Vec<SignalTrack>,
}

/// One track's columns, in the order the tracks were asked for.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignalTrack {
    pub path: String,
    /// The file's size and date when it was read; a change means the
    /// columns kept for it are out of date.
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime_ms: i64,
    /// The detail read: 0 for the file's base-by-base data, otherwise the
    /// bases summarised by each record of the summary level used.
    #[serde(default)]
    pub level: u32,
    /// The mean signal over the bases with data in each column, as
    /// little-endian 32-bit floats in base64; NaN where a column has none.
    #[serde(default)]
    pub mean: String,
    /// The highest value in each column, the same way.
    #[serde(default)]
    pub max: String,
    /// Why the track couldn't be read (its file is gone, or isn't a
    /// bigWig); the other tracks are still answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `values` as little-endian 32-bit floats in base64, as
/// [`SignalTrack::mean`] and [`SignalTrack::max`] carry them.
pub fn encode_signal(values: &[f32]) -> String {
    use base64::Engine;
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The numbers of [`SignalTrack::mean`] or [`SignalTrack::max`].
pub fn decode_signal(text: &str) -> Result<Vec<f32>, base64::DecodeError> {
    let bytes = crate::decode_base64(text)?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|four| f32::from_le_bytes(*four))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Every float, NaN included, comes back as the same bits.
        #[test]
        fn signal_numbers_round_trip(bits in proptest::collection::vec(any::<u32>(), 0..300)) {
            let values: Vec<f32> = bits.iter().map(|b| f32::from_bits(*b)).collect();
            let back = decode_signal(&encode_signal(&values)).unwrap();
            prop_assert_eq!(
                back.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                bits
            );
        }
    }
}
