use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{ImageCandidate, ImageRole, ImageSample};

pub(super) fn format(path: &Path) -> Option<&'static str> {
    Some(match super::extension(path).as_str() {
        "czi" => "czi",
        "lif" => "lif",
        "nd2" => "nd2",
        "oir" => "oir",
        "ims" => "ims",
        "vsi" => "vsi",
        "tif" | "tiff"
            if path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".ome") =>
        {
            "ome-tiff"
        }
        "tif" | "tiff" => "tiff",
        "jpg" | "jpeg" => "jpeg",
        "png" => "png",
        _ => return None,
    })
}

pub(crate) fn find(folder: &Path) -> Result<Vec<ImageCandidate>> {
    let folder = folder.canonicalize()?;
    ensure!(folder.is_dir(), "Choose a folder of microscope images.");
    let mut output = Vec::new();
    visit(&folder, &folder, &mut output)?;
    output.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(output)
}

fn visit(root: &Path, folder: &Path, output: &mut Vec<ImageCandidate>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if !path.join(sandhill_proto::GUIDED_RECORD).is_file() {
                visit(root, &path, output)?;
            }
            continue;
        }
        if !kind.is_file() || format(&path).is_none() {
            continue;
        }
        let relative = path
            .strip_prefix(root)?
            .to_str()
            .context("An image file name isn't valid UTF-8.")?;
        output.push(ImageCandidate {
            source: path
                .to_str()
                .context("An image file path isn't valid UTF-8.")?
                .into(),
            relative: relative.into(),
            format: format(&path).unwrap_or_default().into(),
            bytes: entry.metadata()?.len(),
        });
    }
    Ok(())
}

pub(super) fn export(path: &Path) -> String {
    let software = match super::extension(path).as_str() {
        "czi" => "ZEN",
        "lif" => "LAS X",
        "nd2" => "NIS-Elements",
        "oir" | "vsi" => "FluoView or cellSens",
        "ims" => "Imaris",
        _ => "the microscope software",
    };
    format!(
        "Open the original in {software} and export as OME-TIFF. Keep the original bit depth, separate channels, every z-slice and the microscope settings."
    )
}

/// A long ID some microscopes write right after the channel (Molecular
/// Devices' ImageXpress, as BBBC006's `…_s1_w197083f74-b742-4ab9-ae46-
/// d58ae8bfa7b6.tif`): a GUID, or 32 hex digits after a channel's number.
/// Each file has its own, so it is left out when files are joined.
fn without_id(base: &str) -> &str {
    let tail = |n: usize| {
        base.len()
            .checked_sub(n)
            .filter(|at| *at > 0 && base.is_char_boundary(*at))
            .map(|at| (&base[..at], &base[at..]))
    };
    if let Some((head, id)) = tail(36) {
        let groups: Vec<&str> = id.split('-').collect();
        let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        if lengths == [8, 4, 4, 4, 12]
            && groups
                .iter()
                .all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return head;
        }
    }
    if let Some((head, id)) = tail(32)
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && head.ends_with(|c: char| c.is_ascii_digit())
    {
        return head;
    }
    base
}

/// `s` without `suffix`, compared without case.
fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let n = suffix.chars().count();
    let at = s.char_indices().rev().nth(n.checked_sub(1)?)?.0;
    (at > 0 && s[at..].to_lowercase() == suffix.to_lowercase()).then(|| &s[..at])
}

/// A file's field name, its channel when its channels are in separate
/// files, and whether it is a display copy or a thumbnail. `endings` are
/// the person's own channel endings (Change the Endings…); empty, the
/// usual `_w1`, `_ch00`, `_c1` are found, a trailing ID after them left out.
pub(super) fn parts(path: &str, endings: &[String]) -> (String, Option<(String, u32)>, bool, bool) {
    static CHANNELS: LazyLock<Vec<&str>> = LazyLock::new(|| vec!["ch", "w", "c"]);
    let path = Path::new(path);
    let parent = path.parent().unwrap_or(Path::new(""));
    let mut base = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if base.to_ascii_lowercase().ends_with(".ome") {
        base.truncate(base.len() - 4);
    }
    let mut display = false;
    let mut thumbnail = false;
    if let Some((name, suffix)) = base.rsplit_once(['_', '-', ' ']) {
        match suffix.to_ascii_lowercase().as_str() {
            "thumb" | "thumbnail" | "preview" => {
                thumbnail = true;
                base = name.into();
            }
            "display" | "merged" | "rgb" | "export" => {
                display = true;
                base = name.into();
            }
            _ => {}
        }
    }
    let mut channel = None;
    if !endings.is_empty() {
        let bare = without_id(&base).to_string();
        for (ix, ending) in endings.iter().enumerate() {
            let ending = ending.trim();
            if ending.is_empty() {
                continue;
            }
            if let Some(name) = strip_suffix_ci(&bare, ending) {
                let label = ending.trim_matches(['_', '-', ' ', '.']);
                channel = Some((label.to_string(), ix as u32 + 1));
                base = name.into();
                break;
            }
        }
    } else {
        let plain = base.clone();
        for candidate in [without_id(&plain), plain.as_str()] {
            if let Some((name, suffix)) = candidate.rsplit_once(['_', '-', ' ']) {
                let lower = suffix.to_ascii_lowercase();
                if let Some((prefix, index)) = CHANNELS.iter().find_map(|prefix| {
                    lower
                        .strip_prefix(prefix)
                        .and_then(|digits| digits.parse::<u32>().ok())
                        .map(|index| (prefix, index))
                }) {
                    channel = Some((format!("{prefix}{index}"), index));
                    base = name.into();
                    break;
                }
            }
        }
    }
    (
        parent.join(base).to_string_lossy().into_owned(),
        channel,
        display,
        thumbnail,
    )
}

pub(super) fn sample_guess(path: &str) -> (String, ImageRole) {
    let path = Path::new(path);
    let stem = path.file_name().unwrap_or_default().to_string_lossy();
    let mut sample = stem.as_ref();
    let lower = stem.to_ascii_lowercase();
    for label in ["_field", "-field", "_position", "-position", "_f", "_s"] {
        if let Some((_, index)) = lower.rsplit_once(label)
            && !index.is_empty()
            && index.bytes().all(|c| c.is_ascii_digit())
        {
            sample = &stem[..stem.len() - label.len() - index.len()];
            break;
        }
    }
    if sample == stem.as_ref()
        && let Some(parent) = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
    {
        sample = parent;
    }
    let combined: String = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let role = if combined.contains("noprimary") || combined.contains("secondaryonly") {
        ImageRole::NoPrimary
    } else if combined.contains("isotype") {
        ImageRole::Isotype
    } else if combined.contains("singlestain") {
        ImageRole::SingleStained
    } else {
        ImageRole::Sample
    };
    (sample.into(), role)
}

pub(crate) fn sample_sheet(path: &Path, worksheet: Option<&str>) -> Result<Vec<ImageSample>> {
    let file = path
        .to_str()
        .context("The sample sheet path isn't valid UTF-8.")?;
    let rows = if super::super::guide_workbook::is_excel(file) {
        super::super::guide_workbook::values(file, worksheet)?
            .into_iter()
            .map(|row| row.into_iter().map(Option::unwrap_or_default).collect())
            .collect()
    } else {
        let separator = if super::extension(path) == "csv" {
            ','
        } else {
            '\t'
        };
        let text = fs::read_to_string(path)?;
        delimited(text.trim_start_matches('\u{feff}'), separator)?
    };
    let mut rows = rows.into_iter();
    let header = rows.next().context("The sample sheet is empty.")?;
    let mut names = HashSet::new();
    ensure!(
        header
            .iter()
            .all(|name| !name.trim().is_empty() && names.insert(name.trim().to_lowercase())),
        "Give every column a distinct name in the sample sheet."
    );
    let sample_column = header
        .iter()
        .position(|name| name.trim().eq_ignore_ascii_case("sample"))
        .context("Name the sample column Sample.")?;
    let mut seen = HashSet::new();
    rows.filter(|row| row.iter().any(|cell| !cell.is_empty()))
        .map(|row| {
            ensure!(
                row.len() == header.len(),
                "A sample sheet row has a different number of columns."
            );
            let sample = row[sample_column].trim().to_string();
            ensure!(
                !sample.is_empty() && seen.insert(sample.clone()),
                "Use each sample name once."
            );
            Ok(ImageSample {
                sample,
                fields: 0,
                usable_fields: 0,
                keep: true,
                factors: header
                    .iter()
                    .zip(row)
                    .enumerate()
                    .filter(|(i, _)| *i != sample_column)
                    .map(|(_, (name, value))| (name.trim().to_string(), value.trim().to_string()))
                    .collect::<BTreeMap<_, _>>(),
            })
        })
        .collect()
}

fn delimited(text: &str, separator: char) -> Result<Vec<Vec<String>>> {
    let mut result = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut iter = text.chars().peekable();
    let mut quote = false;
    while let Some(ch) = iter.next() {
        match ch {
            '"' if quote && iter.peek() == Some(&'"') => {
                iter.next();
                cell.push('"');
            }
            '"' if quote || cell.is_empty() => quote = !quote,
            sep if sep == separator && !quote => row.push(std::mem::take(&mut cell)),
            '\r' if !quote && iter.peek() == Some(&'\n') => {}
            '\n' if !quote => {
                row.push(std::mem::take(&mut cell));
                result.push(std::mem::take(&mut row));
            }
            _ => cell.push(ch),
        }
    }
    ensure!(!quote, "The sample sheet has an unclosed quote.");
    if !row.is_empty() || !cell.is_empty() {
        row.push(cell);
        result.push(row);
    }
    Ok(result)
}

/// Classify ordinary 8-bit TIFFs before offering to install Python. Only
/// the first directory is read. Unrecognised TIFFs are routed to the reader.
pub(super) fn plain_tiff(path: &Path) -> Option<bool> {
    let mut file = File::open(path).ok()?;
    let mut header = [0; 8];
    file.read_exact(&mut header).ok()?;
    let le = match &header[..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16 = |b: &[u8]| {
        if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        }
    };
    let u32 = |b: &[u8]| {
        if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }
    };
    if u16(&header[2..]) != 42 {
        return None;
    }
    file.seek(SeekFrom::Start(u32(&header[4..]).into())).ok()?;
    let mut count = [0; 2];
    file.read_exact(&mut count).ok()?;
    let tags = u16(&count);
    if tags > 4096 {
        return None;
    }
    let mut bits = 8;
    let mut colour = false;
    let mut descriptions = Vec::new();
    for _ in 0..tags {
        let mut tag = [0; 12];
        file.read_exact(&mut tag).ok()?;
        match u16(&tag) {
            258 if u32(&tag[4..]) <= 2 => bits = u16(&tag[8..]),
            258 => descriptions.push((u32(&tag[8..]), 2, true)),
            262 => colour = matches!(u16(&tag[8..]), 2 | 3),
            270 if u32(&tag[4..]) > 4 => {
                descriptions.push((u32(&tag[8..]), u32(&tag[4..]).min(512), false));
            }
            _ => {}
        }
    }
    let mut next = [0; 4];
    file.read_exact(&mut next).ok()?;
    for (address, size, is_bits) in descriptions {
        file.seek(SeekFrom::Start(address.into())).ok()?;
        let mut data = vec![0; size as usize];
        file.read_exact(&mut data).ok()?;
        if is_bits {
            bits = u16(&data);
        } else if let Ok(text) = std::str::from_utf8(&data)
            && (text.contains("<OME")
                || text.starts_with("ImageJ=")
                    && (text.contains("images=") || text.contains("hyperstack=true")))
        {
            return Some(false);
        }
    }
    Some(bits < 12 && (colour || u32(&next) == 0))
}

pub(super) fn original(project: &Path, input: &sandhill_proto::GuidedInput) -> Result<PathBuf> {
    let link = super::super::guided::input_link(project, input)?
        .with_context(|| format!("The image link is missing: {}", input.file))?;
    let target = link
        .canonicalize()
        .with_context(|| format!("The linked image is missing: {}", input.file))?;
    ensure!(
        target.is_file(),
        "The linked image is no longer a file: {}",
        input.file
    );
    if target != Path::new(&input.source) {
        ensure!(
            !input.sha256.is_empty() && super::super::guided::file_sha256(&target)? == input.sha256,
            "The linked image changed: {}",
            input.file
        );
    }
    Ok(target)
}

#[cfg(test)]
mod name_tests {
    use super::parts;

    #[test]
    fn channels_are_found_past_an_imagexpress_id() {
        // BBBC006's own names (bbbc.broadinstitute.org/BBBC006).
        let (base, channel, display, thumbnail) = parts(
            "z16/mcf-z-stacks-03212011_a01_s1_w197083f74-b742-4ab9-ae46-d58ae8bfa7b6.tif",
            &[],
        );
        assert_eq!(base, "z16/mcf-z-stacks-03212011_a01_s1");
        assert_eq!(channel, Some(("w1".to_string(), 1)));
        assert!(!display && !thumbnail);
        let (other, channel, ..) = parts(
            "z16/mcf-z-stacks-03212011_a01_s1_w2376ffd1ae96b43ca9d96fd2a282c9573.tif",
            &[],
        );
        assert_eq!(other, base);
        assert_eq!(channel, Some(("w2".to_string(), 2)));
        // The usual endings, and a plain name.
        assert_eq!(
            parts("P01_field03_ch00.tif", &[]).1,
            Some(("ch0".to_string(), 0))
        );
        assert_eq!(parts("P01_field03.czi", &[]).1, None);
    }

    #[test]
    fn the_persons_endings_win_and_name_the_channels() {
        let endings = vec!["-DAPI".to_string(), "-Actin".to_string()];
        let (base, channel, ..) = parts("well/fieldA-actin.tif", &endings);
        assert_eq!(base, "well/fieldA");
        assert_eq!(channel, Some(("Actin".to_string(), 2)));
        assert_eq!(parts("fieldA-GFP.tif", &endings).1, None);
    }
}
