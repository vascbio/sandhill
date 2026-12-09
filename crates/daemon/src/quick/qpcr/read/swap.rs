//! Sample and Target the wrong way round (phase 0's change 1, Q1044):
//! Kerwin's CFX files had the sample ("siLUC-rep5") in Target and the
//! well's place in its group ("Sample 1", "Sample 2", "Sample 3") in
//! Sample; the gene was only in the file's name. Seen here, never undone
//! here: Your plates asks the person.

use std::collections::BTreeMap;

use sandhill_proto::{QpcrRole, QpcrSwapSeen, QpcrWell};

use super::values::gene_like;

/// `Sample 1`, `1`, `Rep 2`, `S3`, `Well 2`: a place in a group, not a name.
pub(crate) fn place(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    let rest = ["sample", "replicate", "rep", "well", "tube", "s", "r", "#"]
        .iter()
        .find_map(|word| lower.strip_prefix(word))
        .unwrap_or(&lower);
    let rest = rest.trim_start_matches([' ', '_', '-', '.']);
    !rest.is_empty() && rest.len() <= 3 && rest.bytes().all(|b| b.is_ascii_digit())
}

/// The pattern, when every sample well's Sample is a place in a group
/// while Target holds several names, most of which don't look like genes,
/// and either more names than places or CFX's groups lining up with them.
pub(crate) fn detect(wells: &[QpcrWell], file_name: &str) -> Option<QpcrSwapSeen> {
    let samples: Vec<&QpcrWell> = wells
        .iter()
        .filter(|w| w.role == QpcrRole::Sample)
        .collect();
    if samples.len() < 2 || !samples.iter().all(|w| place(&w.sample)) {
        return None;
    }
    let mut places: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for well in &samples {
        if !places.contains(&well.sample) {
            places.push(well.sample.clone());
        }
        if !well.target.is_empty() && !names.contains(&well.target) {
            names.push(well.target.clone());
        }
    }
    if names.len() < 2 {
        return None;
    }
    let genes = names.iter().filter(|n| gene_like(n)).count();
    if genes * 2 >= names.len() {
        return None;
    }
    // CFX numbered each name's wells as one replicate group.
    let mut by_name: BTreeMap<&str, Option<u32>> = BTreeMap::new();
    let mut agree = samples.iter().all(|w| w.group.is_some());
    for well in &samples {
        match by_name.get(well.target.as_str()) {
            Some(group) if *group != well.group => agree = false,
            Some(_) => {}
            None => {
                by_name.insert(&well.target, well.group);
            }
        }
    }
    let groups: Vec<_> = by_name.values().collect();
    let mut unique = groups.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != groups.len() {
        agree = false;
    }
    // More names than places, or CFX's own groups saying each name is one
    // sample's wells.
    if names.len() <= places.len() && !agree {
        return None;
    }
    Some(QpcrSwapSeen {
        names,
        places,
        target_guess: target_from_name(file_name),
        groups_agree: agree,
    })
}

/// The gene a file's name gives: "KLK3 - Quantification Cq Results.xlsx"
/// is KLK3; none when no word of the name looks like a gene.
pub(crate) fn target_from_name(file_name: &str) -> Option<String> {
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    stem.split(|c: char| c.is_whitespace() || matches!(c, '_' | ',' | '(' | ')' | '[' | ']'))
        .map(|token| token.trim_matches(|c: char| c == '-' || c == '.'))
        .find(|token| {
            // A date, a time or a machine's serial number is no gene
            // (`20160711_122845_CT017641_PTEN`).
            gene_like(token)
                && !token.bytes().all(|b| b.is_ascii_digit() || b == b'-')
                && token.bytes().filter(u8::is_ascii_digit).count() < 5
        })
        .map(str::to_string)
}
