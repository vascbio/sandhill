//! Device-wide barcode lists. Only the reviewed, verified files are
//! ever passed to simpleaf, and the shared lock protects them while in use.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ReadsAction, ReadsBarcodeList, ReadsFailureKind, ReadsKit, ReadsReferenceFile,
    ReadsStoredBarcodeList, ReadsTransfer,
};

use super::{check_download, fetch, open_lock};
use crate::quick::reads::{FileLock, failure, run::plain_dir};

pub(in crate::quick::reads) fn plan(
    root: &Path,
    kits: impl IntoIterator<Item = ReadsKit>,
) -> Vec<ReadsBarcodeList> {
    let folder = root.join("barcodes");
    pins(kits)
        .into_iter()
        .map(|mut list| {
            list.ready = fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir())
                && check_download(&path(root, &list), &reference_file(&list), &|| Ok(()))
                    .unwrap_or(false);
            list
        })
        .collect()
}

pub(super) fn pins(kits: impl IntoIterator<Item = ReadsKit>) -> Vec<ReadsBarcodeList> {
    let kits: Vec<_> = kits.into_iter().map(ReadsKit::barcode_kit).collect();
    ReadsKit::ALL
        .into_iter()
        .filter(|kit| kits.contains(kit))
        .map(|kit| {
            let (url, sha256, bytes) = match kit {
                ReadsKit::TenxV2 => (
                    "https://umd.box.com/shared/static/jbs2wszgbj7k4ic2hass9ts6nhqkwq1p",
                    "b0dda4b114d8fc7ea8def94fb472e6205c1831a72e3ac245ed13cc332d9f20d1",
                    12_533_760,
                ),
                ReadsKit::TenxV3 => (
                    "https://umd.box.com/shared/static/vc9zd4qyjj581gvtolw5kj638wmg4f3s",
                    "843a6f7038db8cb3c06f3dc21cc69d04139ffa10689780518d7a9e42dc2e819b",
                    115_512_960,
                ),
                ReadsKit::TenxV4 => (
                    "https://umd.box.com/shared/static/4a2q2lxngogaq4vkniptpu2gts5a38fb.txt",
                    "62df04844ed0d1281b302f862ec0d005d3298fc169f507f68dd6e8d4cb5ccccd",
                    125_337_600,
                ),
                ReadsKit::TenxV35Prime => (
                    "https://umd.box.com/shared/static/cbpv1c4zi6ty81nvcgy3pyta2oj7vea1.txt",
                    "b402db8acbcd3a076bf50991538d6c08464ddb137e0b81916a9fa92cf222dd0d",
                    62_668_800,
                ),
                ReadsKit::TenxV25Prime => unreachable!("the shared list uses the 3′ v2 pin"),
            };
            ReadsBarcodeList {
                kit,
                name: kit.barcode_name().into(),
                url: url.into(),
                sha256: sha256.into(),
                bytes,
                ready: false,
            }
        })
        .collect()
}

pub(super) fn reference_file(list: &ReadsBarcodeList) -> ReadsReferenceFile {
    ReadsReferenceFile {
        name: format!("{}.txt", list.name),
        url: list.url.clone(),
        md5: String::new(),
        bytes: list.bytes,
        sha256: Some(list.sha256.clone()),
        ready: list.ready,
        input: None,
        role: None,
    }
}

pub(in crate::quick::reads) fn path(root: &Path, list: &ReadsBarcodeList) -> PathBuf {
    root.join("barcodes").join(format!("{}.txt", list.name))
}

pub(super) fn check_pins(pins: &[ReadsBarcodeList], reviewed: &[ReadsBarcodeList]) -> Result<()> {
    ensure!(
        pins.len() == reviewed.len()
            && pins.iter().cloned().zip(reviewed).all(|(mut pin, seen)| {
                pin.ready = seen.ready;
                pin == *seen
            }),
        "Review the pinned barcode lists before counting."
    );
    Ok(())
}

pub(in crate::quick::reads) fn prepare(
    root: &Path,
    reviewed: &[ReadsBarcodeList],
    check: &dyn Fn() -> Result<()>,
    mut progress: impl FnMut(ReadsTransfer) -> Result<()>,
) -> Result<FileLock> {
    let pins = pins(reviewed.iter().map(|list| list.kit));
    ensure!(
        !pins.is_empty(),
        "Review the pinned barcode lists before counting."
    );
    check_pins(&pins, reviewed)?;
    ensure!(
        root.canonicalize()? == root,
        "The reference folder points to another location."
    );
    let folder = root.join("barcodes");
    plain_dir(&folder)?;
    let _transfer = loop {
        check()?;
        match open_lock(&folder.join(".download.lock"), false, false) {
            Ok(lock) => break FileLock(lock),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(200))
            }
            Err(error) => return Err(error.into()),
        }
    };
    let use_lock = FileLock(open_lock(&folder.join(".use.lock"), true, true)?);
    let mut missing = Vec::new();
    for list in reviewed {
        if !check_download(&path(root, list), &reference_file(list), check)? {
            ensure!(
                !list.ready,
                "The {} barcode list has changed since the review.",
                list.kit.barcode_label()
            );
            missing.push(list);
        }
    }
    let total: u64 = missing.iter().map(|list| list.bytes).sum();
    if total != 0 {
        crate::quick::reads::plan::check_disk(&folder, "10x barcode lists", total)?;
    }
    let agent = crate::quick::download::agent();
    let mut done = 0;
    for list in missing {
        let file = reference_file(list);
        println!(
            "Getting 10x's barcode list for {}.",
            list.kit.barcode_label()
        );
        fetch(&agent, &file, &path(root, list), check, |bytes| {
            progress(ReadsTransfer {
                file: file.name.clone(),
                bytes: done + bytes,
                total_bytes: total,
            })
        })
        .with_context(|| {
            let label = list.kit.barcode_label();
            failure::Reported(failure::issue(
                ReadsFailureKind::BarcodeDownload,
                None,
                Some(&file.name),
                format!("Couldn't get the {label} barcode list."),
                "Try again, or download on this Mac and send the files if the count is on a server.",
                &[ReadsAction::TryAgain, ReadsAction::DownloadAndSend],
            ))
        })?;
        done += list.bytes;
    }
    Ok(use_lock)
}

pub(super) fn stored(root: &Path) -> Vec<ReadsStoredBarcodeList> {
    let folder = root.join("barcodes");
    if !folder.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Vec::new();
    }
    let in_use = open_lock(&folder.join(".use.lock"), false, false).is_err();
    plan(root, ReadsKit::ALL)
        .into_iter()
        .filter_map(|list| {
            Some(ReadsStoredBarcodeList {
                folder: root.to_str()?.to_owned(),
                bytes: super::file_size(&path(root, &list))?,
                list,
                in_use,
            })
        })
        .collect()
}

pub(super) fn remove(root: &Path, kit: ReadsKit) -> Result<()> {
    let folder = root.join("barcodes");
    ensure!(
        folder.canonicalize()? == folder && folder.symlink_metadata()?.is_dir(),
        "The barcode list folder has moved."
    );
    let _lock = FileLock(
        open_lock(&folder.join(".use.lock"), false, false)
            .context("A read count is using the barcode lists.")?,
    );
    let list = plan(root, [kit]).pop().context("Unknown barcode list.")?;
    let file = path(root, &list);
    ensure!(
        file.symlink_metadata()?.is_file(),
        "The barcode list has moved."
    );
    fs::remove_file(file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::test_common::tempdir;
    use std::io::Write;

    #[test]
    fn a_barcode_download_reports_progress_and_discards_a_bad_checksum() {
        let root = tempdir().unwrap();
        let data = b"ACGTACGTACGTACGT\n";
        let (address, web) = super::super::tests::serve(2, move |attempt, _, client| {
            write!(
                client,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                data.len()
            )
            .unwrap();
            if attempt == 0 {
                client.write_all(data).unwrap();
            } else {
                client.write_all(b"ACGTACGTACGTACGA\n").unwrap();
            }
        });
        let source = root.path().join("good.txt");
        let target = root.path().join("list.txt");
        fs::write(&source, data).unwrap();
        let pin = ReadsReferenceFile {
            name: "list.txt".into(),
            url: address,
            md5: String::new(),
            bytes: data.len() as u64,
            ready: false,
            input: None,
            role: None,
            sha256: Some(crate::quick::guided::file_sha256(&source).unwrap()),
        };
        let mut progress = Vec::new();
        let agent = crate::quick::download::agent();
        fetch(&agent, &pin, &target, &|| Ok(()), |bytes| {
            progress.push(bytes);
            Ok(())
        })
        .unwrap();
        assert_eq!(progress, [0, pin.bytes]);
        assert!(check_download(&target, &pin, &|| Ok(())).unwrap());

        let bad = root.path().join("damaged.txt");
        let error = fetch(&agent, &pin, &bad, &|| Ok(()), |_| Ok(())).unwrap_err();
        assert!(format!("{error:#}").contains("pinned checksum"));
        assert!(!bad.exists());
        assert!(!super::super::download_part(root.path(), &pin).exists());
        web.join().unwrap();
    }
}
