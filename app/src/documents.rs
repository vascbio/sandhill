//! Opening files that aren't notebooks: whether a file reads as text from
//! its first bytes, and reading at most its first 5 MB. Carried over from
//! `app/src/editor/documents.rs` (the parts that draw nothing); the
//! routing is `Workbench::open_file_now`.

use std::rc::Rc;

use anyhow::{Result, ensure};
use base64::Engine;
use sandhill_proto::{Call, FileBytes, FileText, MAX_READ_BYTES};

use crate::daemon::Daemon;
use crate::notebook::Format;

/// Text files open up to this size; larger ones show their first part,
/// read-only (`app/src/editor/delimited.rs`).
pub const TEXT_LIMIT: u64 = 5_000_000;

/// How much of a file is looked at to tell text from binary.
pub const PREFIX: u64 = 8192;

/// Whether the first bytes of a file (all of it when `complete`) read as
/// text, the file being `size` bytes and of a `known` text kind.
pub fn opens_from_prefix(bytes: &[u8], size: u64, known: bool) -> bool {
    let complete = size <= bytes.len() as u64;
    // A known type over the limit still shows its first part.
    !(!known && size > TEXT_LIMIT) && opens_as_text(bytes, complete)
}

/// The first bytes of `path`, its size and whether they read as text.
pub async fn sniff(daemon: &Daemon, path: &str, known: bool) -> Result<bool> {
    let prefix: FileBytes = daemon
        .call(Call::ReadBytes {
            path: path.to_string(),
            offset: 0,
            limit: Some(PREFIX),
        })
        .await?;
    ensure!(
        prefix.path == path
            && prefix.offset == 0
            && prefix.data.len() <= (PREFIX as usize).div_ceil(3) * 4,
        "Invalid file prefix response"
    );
    let bytes = base64::engine::general_purpose::STANDARD.decode(prefix.data.trim())?;
    ensure!(
        bytes.len() as u64 == prefix.size.min(PREFIX),
        "Incomplete file prefix response"
    );
    Ok(opens_from_prefix(&bytes, prefix.size, known))
}

/// The last codepoint may be cut by the prefix request, but invalid UTF-8
/// anywhere else and NULs identify a binary-looking file.
fn text_prefix(bytes: &[u8], complete: bool) -> bool {
    !bytes.contains(&0)
        && match std::str::from_utf8(bytes) {
            Ok(_) => true,
            Err(error) => !complete && error.error_len().is_none(),
        }
}

/// PLINK's binary genotypes begin with these two bytes. They are `.bed`
/// files, as BED intervals are, and small ones can be free of NULs and
/// invalid UTF-8, so the prefix alone would pass for text.
const PLINK_BED: [u8; 2] = [0x6c, 0x1b];

/// Whether a file beginning with `bytes` opens as text.
fn opens_as_text(bytes: &[u8], complete: bool) -> bool {
    !bytes.starts_with(&PLINK_BED) && text_prefix(bytes, complete)
}

fn trim_preview(bytes: &mut Vec<u8>) -> Result<()> {
    let end = match std::str::from_utf8(bytes) {
        Ok(_) => bytes.len(),
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        Err(error) => return Err(error.into()),
    };
    bytes.truncate(end);
    // Keep a complete last line when there is one; a single huge line still
    // shows its bounded prefix rather than a blank editor.
    if let Some(newline) = bytes.iter().rposition(|byte| *byte == b'\n') {
        bytes.truncate(newline + 1);
    }
    Ok(())
}

/// A notebook or a Quarto document whole, as it opens: a notebook with the
/// big values of its outputs as blob references.
pub async fn read_whole(daemon: &Daemon, path: &str, format: Format) -> Result<FileText> {
    let path = path.to_string();
    let read = daemon.call(Call::ReadDocument {
        path: path.clone(),
        max_bytes: None,
    });
    match read.await {
        Ok(text) => Ok(text),
        // An older daemon.
        Err(_) if format == Format::Ipynb => daemon.call(Call::ReadNotebook { path }).await,
        Err(_) => daemon.call(Call::ReadFile { path }).await,
    }
}

/// Keep small-file exact reads on the established bounded-read path. Only a
/// known text file may be truncated; unknown large files use the external app.
pub async fn read_text_preview(
    daemon: Rc<Daemon>,
    path: String,
    project: Option<String>,
) -> Result<(FileText, bool)> {
    let before: FileBytes = daemon
        .call(Call::ReadBytes {
            path: path.clone(),
            offset: 0,
            limit: Some(0),
        })
        .await?;
    ensure!(
        before.path == path && before.offset == 0 && before.data.is_empty(),
        "Invalid file metadata response"
    );
    if before.size <= TEXT_LIMIT {
        return Ok((
            daemon
                .call_in_project(
                    project,
                    Call::ReadDocument {
                        path,
                        max_bytes: Some(TEXT_LIMIT),
                    },
                )
                .await?,
            false,
        ));
    }
    let mut bytes = Vec::with_capacity(TEXT_LIMIT as usize);
    while (bytes.len() as u64) < TEXT_LIMIT {
        let offset = bytes.len() as u64;
        let count = (TEXT_LIMIT - offset).min(MAX_READ_BYTES);
        let part: FileBytes = daemon
            .call(Call::ReadBytes {
                path: path.clone(),
                offset,
                limit: Some(count),
            })
            .await?;
        ensure!(
            part.path == path
                && part.offset == offset
                && part.size == before.size
                && part.mtime_ms == before.mtime_ms,
            "File changed while it was being read; try again"
        );
        ensure!(
            part.data.len() as u64 == count.div_ceil(3) * 4,
            "Invalid file chunk length"
        );
        let decoded = base64::engine::general_purpose::STANDARD.decode(part.data.trim())?;
        ensure!(decoded.len() as u64 == count, "File read was truncated");
        bytes.extend_from_slice(&decoded);
    }
    let after: FileBytes = daemon
        .call(Call::ReadBytes {
            path: path.clone(),
            offset: 0,
            limit: Some(0),
        })
        .await?;
    ensure!(
        after.path == path
            && after.offset == 0
            && after.data.is_empty()
            && after.size == before.size
            && after.mtime_ms == before.mtime_ms,
        "File changed while it was being read; try again"
    );
    trim_preview(&mut bytes)?;
    Ok((
        FileText {
            path,
            text: String::from_utf8(bytes)?,
            mtime_ms: before.mtime_ms,
        },
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::{opens_as_text, text_prefix, trim_preview};

    #[test]
    fn plink_genotypes_are_not_text_but_bed_intervals_are() {
        // Magic, the SNP-major mode, then genotypes that are valid ASCII.
        assert!(!opens_as_text(&[0x6c, 0x1b, 0x01, 0x55, 0x55], true));
        assert!(opens_as_text(b"chr1\t10\t20\n", true));
        assert!(opens_as_text(b"track name=l\n", true));
        assert!(!opens_as_text(&[0xff, 0xfe], true));
    }

    #[test]
    fn prefix_accepts_text_and_only_a_cut_final_codepoint() {
        assert!(text_prefix(b"", true));
        assert!(text_prefix("hello\nα".as_bytes(), true));
        assert!(text_prefix(&[b'a', 0xe2, 0x82], false));
        assert!(!text_prefix(&[b'a', 0xe2, 0x82], true));
        assert!(!text_prefix(&[0xff, b'a'], false));
        assert!(!text_prefix(b"abc\0def", false));
    }

    #[test]
    fn preview_ends_on_a_complete_line_or_codepoint() {
        let mut bytes = b"first\r\npartial\xe2\x82".to_vec();
        trim_preview(&mut bytes).unwrap();
        assert_eq!(bytes, b"first\r\n");
        let mut bytes = b"single line\xe2\x82".to_vec();
        trim_preview(&mut bytes).unwrap();
        assert_eq!(bytes, b"single line");
        assert!(trim_preview(&mut vec![0xff]).is_err());
    }
}
