use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{QuickAgain, QuickCard};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::*;
use crate::quick::test_common as common;

/// A card as Sandhill writes one for a session in its own storage: the
/// tables' own paths, where it was kept, a Guide's folder and a gene set
/// file outside it, all paths of this Mac.
fn card(dir: &Path) -> Value {
    json!({
        "tables": [
            {"name": "psa", "file": "psa.csv", "kind": {"value": "measurements", "from": "told"},
             "measure": null},
            {"name": "typed", "file": "tables/typed.tsv", "kind": {"value": "measurements", "from": "told"}}
        ],
        "organism": {"value": "Homo sapiens", "from": "told"},
        "enrichment": {"gmt": dir.join("elsewhere/sets.gmt").to_string_lossy()},
        "sources": [dir.join("source/psa.csv").to_string_lossy()],
        "scratch": true,
        "kept": dir.join("Desktop/PSA (Sandhill)").to_string_lossy(),
        "pages": [{"name": "Figure 1", "panels": [], "width_mm": 183.0, "columns": 2, "text_pt": 7.0}]
    })
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// A session in Sandhill's storage as Explore a Table leaves it: a link to
/// the table read in, a typed table, results, scripts, steps.R, the card,
/// and things that never go in a file.
fn session(dir: &Path) -> PathBuf {
    let source = dir.join("source/psa.csv");
    write(&source, b"Vehicle,Docetaxel\n12.1,8.4\n");
    let folder = dir.join("explore/abc");
    fs::create_dir_all(folder.join(".sandhill")).unwrap();
    symlink(&source, folder.join("psa.csv")).unwrap();
    write(&folder.join("tables/typed.tsv"), b"\tA\tB\n1\t2\t3\n");
    write(
        &folder.join("results/comparisons.tsv"),
        b"group\tp\nB\t0.01\n",
    );
    write(
        &folder.join("results/figures/psa.png"),
        &[0x89, b'P', b'N', b'G', 0, 1, 2],
    );
    write(&folder.join("scripts/compare.R"), b"library(ggplot2)\n");
    write(&folder.join("steps.R"), b"source(\".sandhill/quick.R\")\n");
    write(&folder.join(".sandhill/quick.R"), b"sandhill <- list()\n");
    fs::write(
        folder.join(".sandhill/quick.json"),
        serde_json::to_vec_pretty(&card(dir)).unwrap(),
    )
    .unwrap();
    // Never in the file: a link the card doesn't name, a link inside the
    // results, hidden files and Sandhill's other notes.
    symlink("/etc/hosts", folder.join("hosts.csv")).unwrap();
    symlink(&source, folder.join("results/linked.csv")).unwrap();
    write(&folder.join(".DS_Store"), b"x");
    write(&folder.join("results/.hidden"), b"x");
    write(&folder.join(".sandhill/chats/one.json"), b"{}");
    folder
}

fn entries(file: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut zip = ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (entry.name().unwrap().into_owned(), bytes)
        })
        .collect()
}

fn opened_card(folder: &str) -> QuickCard {
    super::super::folder::card(Path::new(folder)).unwrap()
}

#[test]
fn a_chosen_session_file_checks_replacements_and_does_not_pack_itself() {
    let dir = common::tempdir().unwrap();
    let folder = session(dir.path());
    let file = folder.join("PSA.sandhill-session");
    assert!(save(&folder, &file, None).is_err());
    assert!(!file.exists());
    let mut card = super::super::folder::card(&folder).unwrap();
    card.scratch = false;
    super::super::folder::save_card(&folder, &card).unwrap();
    let saved = save(&folder, &file, None).unwrap();
    let original = fs::read(&file).unwrap();
    for (stamp, prefix) in [
        (None, sandhill_proto::EXISTS_ERROR),
        (Some(saved.mtime_ms - 1), sandhill_proto::CONFLICT_ERROR),
    ] {
        assert!(
            save(&folder, &file, stamp)
                .unwrap_err()
                .to_string()
                .starts_with(prefix)
        );
        assert_eq!(fs::read(&file).unwrap(), original);
    }
    save(&folder, &file, Some(saved.mtime_ms)).unwrap();
    let contents = entries(&file);
    assert!(!contents.contains_key("PSA.sandhill-session"));
    assert_eq!(contents["psa.csv"], b"Vehicle,Docetaxel\n12.1,8.4\n");
}

#[test]
fn a_session_packs_its_own_files_with_no_path_of_this_mac_and_opens_as_it_was() {
    let dir = common::tempdir().unwrap();
    let folder = session(dir.path());
    let file = dir.path().join("PSA ELISA.sandhill-session");
    let packed = pack(&folder, &file).unwrap();
    assert_eq!((packed.tables, packed.results, packed.scripts), (2, 2, 2));
    assert_eq!(packed.bytes, fs::metadata(&file).unwrap().len());
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&file).unwrap().permissions())
            & 0o777,
        0o644
    );
    assert_eq!(size(&folder).unwrap().tables, 2);

    let inside = entries(&file);
    let names: Vec<&str> = inside.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            ".sandhill/quick.R",
            ".sandhill/quick.json",
            ".sandhill/session-file.json",
            "psa.csv",
            "results/comparisons.tsv",
            "results/figures/psa.png",
            "scripts/compare.R",
            "steps.R",
            "tables/typed.tsv",
        ]
    );
    // The table the link named, as it is.
    assert_eq!(inside["psa.csv"], b"Vehicle,Docetaxel\n12.1,8.4\n");
    let home = std::env::var("HOME").unwrap();
    for (name, bytes) in &inside {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains(&*dir.path().to_string_lossy()) && !text.contains(&home),
            "{name} names a path of this Mac: {text}"
        );
    }
    let packed_card: QuickCard = serde_json::from_slice(&inside[".sandhill/quick.json"]).unwrap();
    assert!(!packed_card.scratch && packed_card.kept.is_none() && packed_card.sources.is_empty());
    assert_eq!(packed_card.enrichment.gmt, None);
    assert_eq!(packed_card.pages[0].name, "Figure 1");

    // Saved again under the same name: refused, the file left as it is.
    let again = pack(&folder, &file).unwrap_err().to_string();
    assert!(again.contains("already there"), "{again}");

    let explore = dir.path().join("their-explore");
    let opened = unpack(&explore, &file, false, &[]).unwrap();
    assert_eq!(opened.again, None);
    let copy = Path::new(&opened.folder);
    assert_eq!(copy.parent(), Some(explore.as_path()));
    // The table a file now, not a link.
    let table = copy.join("psa.csv");
    assert!(fs::symlink_metadata(&table).unwrap().is_file());
    assert_eq!(fs::read(&table).unwrap(), b"Vehicle,Docetaxel\n12.1,8.4\n");
    assert_eq!(
        fs::read(copy.join("results/figures/psa.png")).unwrap(),
        [0x89, b'P', b'N', b'G', 0, 1, 2]
    );
    let card = opened_card(&opened.folder);
    assert!(card.scratch && card.kept.is_none());
    let from = card.opened_from.unwrap();
    assert_eq!(from.name, "PSA ELISA");
    assert_eq!(from.file, file.to_string_lossy());
    assert_eq!(from.made_with, env!("CARGO_PKG_VERSION"));
    assert!(!from.newer && from.left_out.is_empty(), "{from:?}");
    assert_eq!(card.organism.unwrap().value, "Homo sapiens");
    // Nothing is left beside it but the copy.
    let left: Vec<_> = fs::read_dir(&explore).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_table_whose_file_is_gone_is_named_instead_of_packed() {
    let dir = common::tempdir().unwrap();
    let folder = session(dir.path());
    fs::remove_file(dir.path().join("source/psa.csv")).unwrap();
    let file = dir.path().join("PSA ELISA.sandhill-session");
    let err = pack(&folder, &file).unwrap_err().to_string();
    assert!(err.contains("psa.csv can't be found"), "{err}");
    assert!(!file.exists());
    let named = pack(&folder, &dir.path().join("PSA.zip"))
        .unwrap_err()
        .to_string();
    assert!(named.contains(".sandhill-session"), "{named}");
}

#[test]
fn the_same_file_opened_again_goes_back_to_its_copy_and_says_what_changed() {
    let dir = common::tempdir().unwrap();
    let folder = session(dir.path());
    let file = dir.path().join("PSA ELISA.sandhill-session");
    pack(&folder, &file).unwrap();
    let explore = dir.path().join("their-explore");
    let first = unpack(&explore, &file, false, &[]).unwrap().folder;

    let again = unpack(&explore, &file, false, &[]).unwrap();
    assert_eq!(
        (again.folder.as_str(), again.again),
        (first.as_str(), Some(QuickAgain::Same))
    );

    // A result drawn again as it was, as each opening in R does: not a
    // change.
    let copy = PathBuf::from(&first);
    fs::write(copy.join("results/figures/psa.png"), b"drawn again").unwrap();
    let redrawn = unpack(&explore, &file, false, &[]).unwrap();
    assert_eq!(redrawn.again, Some(QuickAgain::Same));

    // A table retyped and compared again, then an answer changed.
    fs::write(copy.join("tables/typed.tsv"), b"\tA\tB\n1\t2\t4\n").unwrap();
    fs::write(copy.join("results/comparisons.tsv"), b"group\tp\nB\t0.02\n").unwrap();
    let mut steps = fs::read_to_string(copy.join("steps.R")).unwrap();
    steps.push_str("compare_groups(\"tables/typed.tsv\")\n");
    fs::write(copy.join("steps.R"), steps).unwrap();
    let changed = unpack(&explore, &file, false, &[]).unwrap();
    let Some(QuickAgain::Changed {
        changed,
        opened_on,
        fresh,
    }) = changed.again
    else {
        panic!("{changed:?}");
    };
    assert_eq!(changed, ["the tables", "the results"]);
    assert_eq!(fresh, "PSA ELISA 2");
    assert_eq!(opened_on, crate::quick::design::today());
    let mut card = opened_card(&first);
    card.organism = None;
    super::super::folder::save_card(&copy, &card).unwrap();
    let Some(QuickAgain::Changed { changed, .. }) =
        unpack(&explore, &file, false, &[]).unwrap().again
    else {
        panic!("What we know changed");
    };
    assert_eq!(changed, ["the tables", "What we know", "the results"]);

    // Open the File Again: a fresh copy beside the changed one, which stays.
    let fresh = unpack(&explore, &file, true, &[]).unwrap();
    assert_eq!(fresh.again, None);
    assert_ne!(fresh.folder, first);
    assert_eq!(
        opened_card(&fresh.folder).opened_from.unwrap().name,
        "PSA ELISA 2"
    );
    assert_eq!(
        fs::read(copy.join("tables/typed.tsv")).unwrap(),
        b"\tA\tB\n1\t2\t4\n"
    );
    // The latest copy is the one gone back to.
    let latest = unpack(&explore, &file, false, &[]).unwrap();
    assert_eq!(
        (latest.folder.as_str(), latest.again),
        (fresh.folder.as_str(), Some(QuickAgain::Same))
    );
    let third = unpack(&explore, &file, true, &[]).unwrap();
    assert_eq!(
        opened_card(&third.folder).opened_from.unwrap().name,
        "PSA ELISA 3"
    );
}

#[test]
fn a_copy_kept_where_the_user_chose_is_gone_back_to() {
    let dir = common::tempdir().unwrap();
    let folder = session(dir.path());
    let file = dir.path().join("PSA ELISA.sandhill-session");
    pack(&folder, &file).unwrap();
    let explore = dir.path().join("their-explore");
    let copy = unpack(&explore, &file, false, &[]).unwrap().folder;
    let desktop = dir.path().join("Desktop");
    fs::create_dir_all(&desktop).unwrap();
    let kept = super::super::folder::keep(
        Path::new(&copy),
        &desktop.to_string_lossy(),
        "PSA ELISA (Sandhill)",
    )
    .unwrap();
    // The session closed: its copy in Sandhill's storage goes.
    fs::remove_dir_all(&copy).unwrap();
    let kept = kept.to_string_lossy().into_owned();
    let opened = unpack(&explore, &file, false, std::slice::from_ref(&kept)).unwrap();
    assert_eq!(
        (opened.folder, opened.again),
        (kept, Some(QuickAgain::Same))
    );
}

/// A zip written by hand: `files` as they are, `links` as links.
fn zip_of(path: &Path, files: &[(&str, &[u8])], links: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    for (name, target) in links {
        zip.add_symlink(*name, *target, SimpleFileOptions::default())
            .unwrap();
    }
    zip.finish().unwrap();
}

fn manifest_of(made_with: &str, format: u32) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "format": format, "made_with": made_with, "made_on": "2027-03-01",
        "id": "0123456789abcdef", "name": "PSA ELISA", "comment": "a key this Sandhill doesn't know"
    }))
    .unwrap()
}

#[test]
fn a_file_from_a_newer_sandhill_opens_what_this_one_reads_and_names_the_rest() {
    let dir = common::tempdir().unwrap();
    let file = dir.path().join("PSA ELISA.sandhill-session");
    let card = json!({
        "tables": [
            {"name": "psa", "file": "psa.csv", "kind": {"value": "measurements", "from": "told"},
             "glow": {"strength": 2}},
            {"name": "dose", "file": "dose.csv", "kind": {"value": "measurements", "from": "told"},
             "measure": "a form this Sandhill can't read"},
            {"name": "hologram", "file": "h.csv", "kind": {"value": "hologram", "from": "told"}}
        ],
        "organism": {"value": "Homo sapiens", "from": "told"},
        "notebook": {"cells": 3},
        "comparison": 7,
        "pages": [
            {"name": "Figure 1", "panels": [], "width_mm": 183.0, "columns": 2, "text_pt": 7.0,
             "shadow": {"depth": 2}, "letters": "greek"}
        ]
    });
    zip_of(
        &file,
        &[
            (".sandhill/session-file.json", &manifest_of("0.3.0", 2)),
            (".sandhill/quick.json", &serde_json::to_vec(&card).unwrap()),
            ("psa.csv", b"Vehicle\n1\n"),
            ("dose.csv", b"0\n1\n"),
            ("models3d/cell.obj", b"v 0 0 0\n"),
            (".sandhill/analysis.json", b"{}"),
        ],
        &[],
    );
    let explore = dir.path().join("explore");
    let opened = unpack(&explore, &file, false, &[]).unwrap();
    let card = opened_card(&opened.folder);
    let from = card.opened_from.clone().unwrap();
    assert!(from.newer);
    assert_eq!(from.made_with, "0.3.0");
    // Each table's and page's settings apart, then the session's own, then
    // the files: a key unknown, a value of a form unknown, a whole table.
    assert_eq!(
        from.left_out,
        [
            "2 settings of Figure 1",
            "2 settings of the session",
            "1 setting of the table dose.csv",
            "1 setting of the table psa.csv",
            "what was known about the table h.csv",
            "2 files this Sandhill does not use",
        ]
    );
    // What this Sandhill reads opened: the tables, the answer, the page.
    assert_eq!(
        card.tables
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["psa", "dose"]
    );
    assert!(card.tables[1].measure.is_none());
    assert_eq!(card.organism.unwrap().value, "Homo sapiens");
    assert_eq!(card.pages[0].name, "Figure 1");
    let copy = Path::new(&opened.folder);
    assert!(copy.join("psa.csv").is_file());
    // Never a guided analysis, nor a folder this Sandhill doesn't use.
    assert!(!copy.join(".sandhill/analysis.json").exists());
    assert!(!copy.join("models3d").exists());
}

#[test]
fn a_file_reaching_outside_the_session_or_holding_a_link_never_writes_outside() {
    let dir = common::tempdir().unwrap();
    let explore = dir.path().join("explore");
    let card = serde_json::to_vec(&json!({"tables": []})).unwrap();
    let manifest = manifest_of(env!("CARGO_PKG_VERSION"), 1);

    let outside = dir.path().join("outside.sandhill-session");
    zip_of(
        &outside,
        &[
            (".sandhill/session-file.json", &manifest),
            (".sandhill/quick.json", &card),
            ("../escaped.txt", b"x"),
        ],
        &[],
    );
    let err = unpack(&explore, &outside, false, &[])
        .unwrap_err()
        .to_string();
    assert!(err.contains("reaches outside"), "{err}");
    assert!(!dir.path().join("escaped.txt").exists());
    assert_eq!(
        fs::read_dir(&explore).unwrap().count(),
        0,
        "no copy is left half made"
    );

    let linked = dir.path().join("linked.sandhill-session");
    zip_of(
        &linked,
        &[
            (".sandhill/session-file.json", &manifest),
            (".sandhill/quick.json", &card),
        ],
        &[("results/hosts.csv", "/etc/hosts")],
    );
    let opened = unpack(&explore, &linked, false, &[]).unwrap();
    let copy = Path::new(&opened.folder);
    assert!(fs::symlink_metadata(copy.join("results/hosts.csv")).is_err());
    assert_eq!(
        opened_card(&opened.folder).opened_from.unwrap().left_out,
        ["1 file this Sandhill does not use"]
    );

    let plain = dir.path().join("plain.sandhill-session");
    zip_of(&plain, &[("psa.csv", b"x")], &[]);
    let err = unpack(&explore, &plain, false, &[])
        .unwrap_err()
        .to_string();
    assert!(err.contains("isn't a Sandhill session"), "{err}");
}

#[test]
fn a_card_this_sandhill_wrote_is_read_with_nothing_left_out() {
    let dir = common::tempdir().unwrap();
    let mut written: QuickCard = serde_json::from_value(card(dir.path())).unwrap();
    written.opened_from = None;
    let (read, left_out) = lenient(serde_json::to_value(&written).unwrap()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(read, written);
}

/// A name a session's files may have: lower case (names that differ only
/// in case are one file on a Mac), always with an ending, so none is also
/// a folder's name.
fn file_name() -> impl Strategy<Value = String> {
    (
        prop::sample::select(vec![
            "",
            "tables/",
            "results/",
            "results/figures/",
            "data/",
            "scripts/",
        ]),
        "[a-z][a-z0-9 _-]{0,10}\\.[a-z]{1,4}",
    )
        .prop_map(|(folder, name)| format!("{folder}{name}"))
}

proptest! {
    /// Packing a session then opening its file gives back the same files,
    /// byte for byte, and the same card (Juanjose, 2026-12-10).
    #[test]
    fn packing_then_unpacking_gives_back_the_same_files(
        files in prop::collection::btree_map(file_name(), prop::collection::vec(any::<u8>(), 0..512), 1..16),
        organism in prop::option::of("[A-Z][a-z]{2,8} [a-z]{3,9}"),
    ) {
        // Nothing runs here whose processes would have to be ended.
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("session");
        for (name, bytes) in &files {
            write(&folder.join(name), bytes);
        }
        let mut card = QuickCard {
            scratch: true,
            ..QuickCard::default()
        };
        card.organism = organism.map(sandhill_proto::Known::told);
        super::super::folder::save_card(&folder, &card).unwrap();
        let file = dir.path().join("out/Session.sandhill-session");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        pack(&folder, &file).unwrap();
        let opened = unpack(&dir.path().join("explore"), &file, false, &[]).unwrap();
        let copy = PathBuf::from(&opened.folder);
        let back = super::files(&copy, &opened_card(&opened.folder), true).unwrap();
        let back: BTreeMap<String, Vec<u8>> = back
            .into_iter()
            .map(|(name, path)| (name, fs::read(path).unwrap()))
            .collect();
        prop_assert_eq!(&back, &files);
        let mut read = opened_card(&opened.folder);
        prop_assert!(read.opened_from.take().is_some_and(|f| f.left_out.is_empty()));
        prop_assert_eq!(read, card);
    }
}
