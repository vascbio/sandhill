//! What a picture's file name says: the protein and what it is for, the
//! exposure, and which blot it is of (section 3: "Guessed from the names,
//! sizes and times; confirmed in the table").

use sandhill_proto::{BLOT_HOUSEKEEPING, BLOT_MARKER_WORDS, BLOT_TOTAL_STAINS, BlotRole};

fn squeeze(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_uppercase()
        .replace('Β', "B")
}

/// The name without its folders and extension, cut into words; "StainFree"
/// stays one word.
fn words(file: &str) -> Vec<String> {
    let name = file.rsplit('/').next().unwrap_or(file);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.split(['_', '-', ' ', '.', ',', '+'])
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The exposure in seconds: "30s", "7min", "3.5 min", "15min exposure".
pub(crate) fn exposure(file: &str) -> Option<f64> {
    let name = file.rsplit('/').next().unwrap_or(file).to_lowercase();
    let bytes: Vec<char> = name.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == '.') {
                i += 1;
            }
            let number: String = bytes[start..i].iter().collect();
            let mut j = i;
            while j < bytes.len() && bytes[j] == ' ' {
                j += 1;
            }
            let unit: String = bytes[j..]
                .iter()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            let value: f64 = match number.trim_end_matches('.').parse() {
                Ok(v) => v,
                Err(_) => continue,
            };
            let factor = match unit.as_str() {
                "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
                "min" | "mins" | "minute" | "minutes" | "m" | "mt" | "mts" => 60.0,
                "ms" => 0.001,
                _ => continue,
            };
            return Some(value * factor);
        }
        i += 1;
    }
    None
}

fn is_noise(word: &str) -> bool {
    let w = squeeze(word);
    w.is_empty()
        || w.chars().all(|c| c.is_ascii_digit())
        || exposure(word).is_some()
        || matches!(
            w.as_str(),
            "RAW"
                | "IMAGE"
                | "IMAGES"
                | "EXPOSURE"
                | "PROTOCOL"
                | "TIF"
                | "TIFF"
                | "BLOT"
                | "WB"
                | "WESTERN"
                | "FINAL"
                | "EXPORT"
                | "ANALYSIS"
                | "CHEMI"
                | "MEMBRANE"
                | "GEL"
                | "FIG"
                | "FIGURE"
                | "REPEAT"
                | "REP"
                | "EXP"
                | "DAY"
                | "AND"
                | "ONLY"
                | "S"
                | "MIN"
                | "SEC"
                | "THE"
                | "FOR"
                | "OF"
                | "COPY"
                | "800"
                | "700"
                // "PAN-AKT": pan- is every form of the protein, not a
                // protein (phase 5's real run guessed PAN); PANX1 and PAN2
                // are one word and stay.
                | "PAN"
        )
        || blot_word(&w).is_some()
        || (w.starts_with("FIG") && w[3..].starts_with(|c: char| c.is_ascii_digit() || c == 'S'))
        || (w.len() >= 5 && w.chars().filter(|c| c.is_ascii_digit()).count() >= 5)
}

/// "blot1", "BLOT2", "gel3", "membrane A".
fn blot_word(w: &str) -> Option<String> {
    for prefix in ["BLOT", "GEL", "MEMBRANE", "WB"] {
        if let Some(rest) = w.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.chars().all(|c| c.is_ascii_alphanumeric())
            && rest.chars().any(|c| c.is_ascii_digit())
        {
            return Some(format!("{prefix}{rest}"));
        }
    }
    None
}

/// The blot a picture is of, from its name: "BLOT1" in "Protocol 1- BLOT1
/// raw image 15min exposure.tif", else none.
pub(crate) fn blot_of(file: &str) -> Option<String> {
    words(file).iter().find_map(|w| blot_word(&squeeze(w)))
}

/// The protein a picture shows and what it is for, guessed from its name.
pub(crate) fn guess(file: &str) -> (Option<String>, BlotRole) {
    let all = words(file);
    let squeezed: Vec<String> = all.iter().map(|w| squeeze(w)).collect();
    let joined: String = squeezed.concat();
    if BLOT_MARKER_WORDS
        .iter()
        .any(|m| squeezed.iter().any(|w| w == m))
        || joined.contains("WHITELIGHT")
    {
        return (None, BlotRole::Marker);
    }
    if BLOT_TOTAL_STAINS
        .iter()
        .any(|s| squeezed.iter().any(|w| w == s) || joined.contains(s) && s.len() > 5)
    {
        return (Some("Total protein".into()), BlotRole::LoadingTotal);
    }
    let protein = all.iter().find(|w| !is_noise(w)).cloned();
    let role = match &protein {
        Some(p) if BLOT_HOUSEKEEPING.contains(&squeeze(p).as_str()) => BlotRole::LoadingProtein,
        _ => BlotRole::Interest,
    };
    (protein, role)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Phase 5's real run: Starost's PAN-AKT.raw16.tif was guessed PAN.
    #[test]
    fn pan_before_a_protein_is_every_form_of_it() {
        assert_eq!(guess("PAN-AKT.raw16.tif").0.as_deref(), Some("AKT"));
        assert_eq!(guess("pan_ERK_blot1.tif").0.as_deref(), Some("ERK"));
        assert_eq!(guess("PANX1_blot2.tif").0.as_deref(), Some("PANX1"));
        assert_eq!(guess("PAN2.tif").0.as_deref(), Some("PAN2"));
    }

    #[test]
    fn a_pictures_name_says_its_protein_role_exposure_and_blot() {
        assert_eq!(guess("Fig2_PSA_final.jpg").0.as_deref(), Some("PSA"));
        assert_eq!(
            guess("blot1_PSA.tif"),
            (Some("PSA".into()), BlotRole::Interest)
        );
        assert_eq!(
            guess("blot1_GAPDH.tif"),
            (Some("GAPDH".into()), BlotRole::LoadingProtein)
        );
        assert_eq!(
            guess("blot1_StainFree.tif"),
            (Some("Total protein".into()), BlotRole::LoadingTotal)
        );
        assert_eq!(guess("Ponceau S.jpg").1, BlotRole::LoadingTotal);
        assert_eq!(guess("blot2 marker white light.tif").1, BlotRole::Marker);
        assert_eq!(
            guess("Protocol 1- BLOT1 raw image 15min exposure.tif").0,
            None
        );
        assert_eq!(
            blot_of("Protocol 1- BLOT1 raw image 15min exposure.tif").as_deref(),
            Some("BLOT1")
        );
        assert_eq!(blot_of("blot1_PSA.tif").as_deref(), Some("BLOT1"));
        assert_eq!(
            exposure("Protocol 1- BLOT1 raw image 15min exposure.tif"),
            Some(900.0)
        );
        assert_eq!(
            exposure("Blot 2 actin + cMyc 3.5min exposure.jpg"),
            Some(210.0)
        );
        assert_eq!(exposure("PTEN_30s.tif"), Some(30.0));
        assert_eq!(exposure("blot1_PSA.tif"), None);
    }
}
