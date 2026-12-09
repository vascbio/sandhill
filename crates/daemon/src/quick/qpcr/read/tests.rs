//! The readers on files the tests write: each layout, and each of phase
//! 0's findings (`docs/design/western-qpcr-plan.md`, "Phase 0: the
//! measured trial", changes 1 to 3). Made-up values; no species.

use std::io::Write;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use sandhill_proto::{
    QpcrColumnRole, QpcrLayout, QpcrReplicates, QpcrRole, QpcrTableAnswer, QpcrTableLayout,
};

use super::text::Cell;
use super::values::{NO_CQ, cq, number_of_well, well_of_number};
use super::*;

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A cell of a workbook the tests write.
enum X<'a> {
    S(&'a str),
    N(f64),
    E,
}

fn col_letters(mut col: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A minimal .xlsx with inline strings; `backslash` names its parts the
/// way Kerwin's CFX files do (`xl\workbook.xml`, lower-case content types).
fn xlsx(path: &Path, sheets: &[(&str, Vec<Vec<X<'_>>>)], backslash: bool) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let part = |name: &str| {
        if backslash {
            name.replace('/', "\\")
        } else {
            name.to_string()
        }
    };
    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    );
    for i in 1..=sheets.len() {
        types.push_str(&format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#));
    }
    types.push_str("</Types>");
    let types_name = if backslash {
        "[content_types].xml"
    } else {
        "[Content_Types].xml"
    };
    zip.start_file(types_name, options).unwrap();
    zip.write_all(types.as_bytes()).unwrap();
    zip.start_file(part("_rels/.rels"), options).unwrap();
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#).unwrap();
    let mut book = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
    );
    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (i, (name, _)) in sheets.iter().enumerate() {
        let n = i + 1;
        book.push_str(&format!(
            r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#,
            escape(name)
        ));
        rels.push_str(&format!(r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{n}.xml"/>"#));
    }
    book.push_str("</sheets></workbook>");
    rels.push_str("</Relationships>");
    zip.start_file(part("xl/workbook.xml"), options).unwrap();
    zip.write_all(book.as_bytes()).unwrap();
    zip.start_file(part("xl/_rels/workbook.xml.rels"), options)
        .unwrap();
    zip.write_all(rels.as_bytes()).unwrap();
    for (i, (_, rows)) in sheets.iter().enumerate() {
        let mut xml = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        );
        for (r, row) in rows.iter().enumerate() {
            xml.push_str(&format!(r#"<row r="{}">"#, r + 1));
            for (c, cell) in row.iter().enumerate() {
                let at = format!("{}{}", col_letters(c), r + 1);
                match cell {
                    X::S(text) => xml.push_str(&format!(
                        r#"<c r="{at}" t="inlineStr"><is><t>{}</t></is></c>"#,
                        escape(text)
                    )),
                    X::N(value) => xml.push_str(&format!(r#"<c r="{at}"><v>{value}</v></c>"#)),
                    X::E => {}
                }
            }
            xml.push_str("</row>");
        }
        xml.push_str("</sheetData></worksheet>");
        zip.start_file(part(&format!("xl/worksheets/sheet{}.xml", i + 1)), options)
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// A CFX Cq Results text export: the empty first column, `A01` wells.
fn cfx_csv(rows: &[(&str, &str, &str, &str, &str)], sep: char) -> String {
    let mut out = format!(
        "{s}Well{s}Fluor{s}Target{s}Content{s}Sample{s}Biological Set Name{s}Cq{s}Cq Mean{s}Cq Std. Dev{s}Starting Quantity (SQ)\n",
        s = sep
    );
    for (well, target, content, sample, cq) in rows {
        out.push_str(&format!(
            "{s}{well}{s}SYBR{s}{target}{s}{content}{s}{sample}{s}{s}{cq}{s}{s}{s}\n",
            s = sep
        ));
    }
    out
}

#[test]
fn cfx_text_reads_every_well_with_its_replicate_group_and_blanks() {
    let dir = tempfile::tempdir().unwrap();
    let text = cfx_csv(
        &[
            ("A01", "KLK3", "Unkn-1", "Veh_1", "27.58"),
            ("B01", "KLK3", "Unkn-1", "Veh_1", "27.66"),
            ("A02", "KLK3", "Unkn-2", "Veh_2", "28.09"),
            ("D01", "KLK3", "NTC", "", "NaN"),
            ("D02", "KLK3", "NRT", "Veh_1", ""),
            ("E01", "KLK3", "Std-3", "", "20.10"),
        ],
        ',',
    );
    let path = write(
        dir.path(),
        "run - Quantification Cq Results.csv",
        text.as_bytes(),
    );
    assert_eq!(sniff(&path), Some(QpcrLayout::Cfx));
    let plates = read(&path, QpcrLayout::Cfx, "data/run.csv", None).unwrap();
    assert_eq!(plates.len(), 1);
    let plate = &plates[0];
    assert_eq!(plate.id, "data/run.csv");
    assert_eq!(plate.size, Some(96));
    assert_eq!(plate.machine.as_deref(), Some("Bio-Rad CFX"));
    let wells: Vec<_> = plate.wells.iter().map(|w| w.well.as_str()).collect();
    assert_eq!(wells, ["A1", "B1", "A2", "D1", "D2", "E1"]);
    assert_eq!(plate.wells[0].cq, Some(27.58));
    assert_eq!(plate.wells[0].group, Some(1));
    assert_eq!(plate.wells[2].group, Some(2));
    assert_eq!(plate.wells[0].dye.as_deref(), Some("SYBR"));
    assert_eq!(plate.wells[3].role, QpcrRole::Ntc);
    assert_eq!(plate.wells[3].cq, None);
    assert_eq!(plate.wells[3].no_cq, "NaN");
    assert_eq!(plate.wells[4].role, QpcrRole::NoRt);
    assert_eq!(plate.wells[5].role, QpcrRole::Standard);
    assert_eq!(plate.wells[5].group, Some(3));
    assert!(plate.swap.is_none());
    assert!(!plate.needs_target);
}

#[test]
fn cfx_columns_renamed_in_custom_export_are_still_found() {
    let dir = tempfile::tempdir().unwrap();
    let text = "Well,Dye,Gene,Type,Sample Name,C(t)\nA1,FAM,PTEN,Unkn,s1,22.5\n";
    let path = write(dir.path(), "custom.csv", text.as_bytes());
    assert_eq!(sniff(&path), Some(QpcrLayout::Cfx));
    let plate = &read(&path, QpcrLayout::Cfx, "data/custom.csv", None).unwrap()[0];
    assert_eq!(plate.wells[0].target, "PTEN");
    assert_eq!(plate.wells[0].sample, "s1");
    assert_eq!(plate.wells[0].cq, Some(22.5));
    assert_eq!(plate.wells[0].dye.as_deref(), Some("FAM"));
}

#[test]
fn cfx_workbook_with_kerwins_backslash_parts_and_run_information() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plate1 -  Quantification Cq Results.xlsx");
    xlsx(
        &path,
        &[
            (
                "0",
                vec![
                    vec![
                        X::E,
                        X::S("Well"),
                        X::S("Fluor"),
                        X::S("Target"),
                        X::S("Content"),
                        X::S("Sample"),
                        X::S("Cq"),
                    ],
                    vec![
                        X::E,
                        X::S("A01"),
                        X::S("SYBR"),
                        X::S("ACTB"),
                        X::S("Unkn"),
                        X::S("c1"),
                        X::N(21.841_213_226_318_36),
                    ],
                    vec![
                        X::E,
                        X::S("H12"),
                        X::S("SYBR"),
                        X::S("ACTB"),
                        X::S("NTC"),
                        X::E,
                        X::S("NaN"),
                    ],
                ],
            ),
            (
                "Run Information",
                vec![
                    vec![X::S("File Name"), X::S("run1.pcrd")],
                    vec![X::S("CFX Manager Version"), X::S("3.1.1517.0823")],
                ],
            ),
        ],
        true,
    );
    assert_eq!(sniff(&path), Some(QpcrLayout::Cfx));
    let plate = &read(&path, QpcrLayout::Cfx, "data/plate1.xlsx", None).unwrap()[0];
    assert_eq!(plate.wells.len(), 2);
    // The number exactly as stored.
    assert_eq!(plate.wells[0].cq, Some(21.841_213_226_318_36));
    assert_eq!(plate.wells[1].well, "H12");
    assert_eq!(plate.wells[1].cq, None);
    assert_eq!(plate.software.as_deref(), Some("CFX Manager 3.1.1517.0823"));
}

#[test]
fn kerwins_pattern_is_seen_with_the_target_from_the_files_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = Vec::new();
    let names = ["siLUC-rep1", "siPTEN-rep1", "siLUC-rep2"];
    let wells = [
        "A01", "B01", "C01", "A02", "B02", "C02", "A03", "B03", "C03",
    ];
    for (i, well) in wells.iter().enumerate() {
        let group = i / 3;
        rows.push((
            *well,
            names[group],
            ["Unkn-1", "Unkn-2", "Unkn-3"][group],
            ["Sample 1", "Sample 2", "Sample 3"][i % 3],
            "24.5",
        ));
    }
    let text = cfx_csv(&rows, ',');
    let path = write(
        dir.path(),
        "PTENP1 -  Quantification Cq Results.csv",
        text.as_bytes(),
    );
    let plate = &read(&path, QpcrLayout::Cfx, "data/p.csv", None).unwrap()[0];
    let swap = plate.swap.as_ref().expect("the pattern is seen");
    assert_eq!(swap.names, names);
    assert_eq!(swap.places, ["Sample 1", "Sample 2", "Sample 3"]);
    assert_eq!(swap.target_guess.as_deref(), Some("PTENP1"));
    assert!(swap.groups_agree);
    // Nothing is swapped by the reader.
    assert_eq!(plate.wells[0].target, "siLUC-rep1");
    assert_eq!(plate.wells[0].sample, "Sample 1");
}

#[test]
fn samples_numbered_with_genes_as_targets_are_not_a_swap() {
    let dir = tempfile::tempdir().unwrap();
    let text = cfx_csv(
        &[
            ("A01", "GAPDH", "Unkn", "1", "18.2"),
            ("B01", "KLK3", "Unkn", "1", "25.1"),
            ("C01", "TBP", "Unkn", "2", "26.0"),
        ],
        ',',
    );
    let path = write(
        dir.path(),
        "x -  Quantification Cq Results.csv",
        text.as_bytes(),
    );
    let plate = &read(&path, QpcrLayout::Cfx, "data/x.csv", None).unwrap()[0];
    assert!(plate.swap.is_none());
}

#[test]
fn the_target_from_a_files_name() {
    assert_eq!(
        target_from_name("KLK3 - Quantification Cq Results.xlsx").as_deref(),
        Some("KLK3")
    );
    assert_eq!(
        target_from_name("2026-11-18 TMPRSS2 plate2.csv").as_deref(),
        Some("TMPRSS2")
    );
    assert_eq!(
        target_from_name("plate 1 - Quantification Cq Results.xlsx"),
        None
    );
}

#[test]
fn cfx_melt_peaks_come_from_the_peak_results_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let cq_file = write(
        dir.path(),
        "run7 -  Quantification Cq Results.csv",
        cfx_csv(
            &[
                ("A01", "KLK3", "Unkn", "a", "24.1"),
                ("A02", "KLK3", "Unkn", "b", "24.3"),
                ("A03", "KLK3", "Unkn", "c", "24.2"),
            ],
            ',',
        )
        .as_bytes(),
    );
    write(
        dir.path(),
        "run7 -  Melt Curve Peak Results.csv",
        b",Well,Fluor,Content,Target,Sample,Melt Temperature,Peak Height\n,A01,SYBR,Unkn,KLK3,a,82.50,300\n,A01,SYBR,Unkn,KLK3,a,74.00,40\n,A02,SYBR,Unkn,KLK3,b,None,\n,A03,SYBR,Unkn,KLK3,c,82.60,310\n",
    );
    write(dir.path(), "other -  Melt Curve Peak Results.csv", b"x");
    let partner = cfx_melt_partner(&cq_file).expect("found beside it");
    assert!(partner.ends_with("run7 -  Melt Curve Peak Results.csv"));
    // The companion is never an export of its own.
    assert_eq!(sniff(&partner), None);
    assert_eq!(aside_reason(&partner), None);
    let plate = &read(&cq_file, QpcrLayout::Cfx, "data/r.csv", Some(&partner)).unwrap()[0];
    assert_eq!(plate.wells[0].melt, [82.5, 74.0]);
    assert!(plate.wells[1].melt.is_empty());
    assert_eq!(plate.wells[2].melt, [82.6]);
}

fn stepone_text(cq_heading: &str) -> String {
    [
        "* Block Type = StepOnePlus 96-Well",
        "* Chemistry = TAQMAN_REAGENTS",
        "* Experiment File Name = C:\\runs\\plate2.eds",
        "* Instrument Type = steponeplus",
        "",
        "[Results]",
        &format!(
            "Well\tSample Name\tTarget Name\tTask\tReporter\tQuencher\t{cq_heading}\tCт Mean\tQuantity\tAutomatic Ct Threshold\tCt Threshold\tTm1\tTm2\tHIGHSD\tNOAMP\tOmit"
        ),
        "A1\tshA-1\tPTEN\tUNKNOWN\tFAM\tNFQ-MGB\t21.84121322631836\t21.9\t\tfalse\t0.4\t81.2\t\tN\tN\tfalse",
        "A2\tshA-1\tPTEN\tUNKNOWN\tFAM\tNFQ-MGB\tUndetermined\t21.9\t\tfalse\t0.4\t\t\tY\tY\ttrue",
        "A3\t\tPTEN\tNTC\tFAM\tNFQ-MGB\tUndetermined\t\t\tfalse\t0.4\t\t\tN\tN\tfalse",
        "B1\tstd-1\tGAPDH\tSTANDARD\tVIC\tNFQ-MGB\t17.5\t\t1000\tfalse\t1.5\t84.0\t75.1\tN\tN\tfalse",
        "",
        "Analysis Type\tSingleplex",
        "Endogenous Control\tPTEN",
        "RQ Min/Max Confidence Level\t95.0",
        "Reference Sample\tshA-1",
        "",
        "[Amplification Data]",
        "Well\tCycle\tTarget Name\tRn\tDelta Rn",
        "A1\t1\tPTEN\t0.5\t0.01",
    ]
    .join("\r\n")
}

/// Phase 5 (Q1163): a StepOne text export's raw curves, from its
/// "[Amplification Data]" section: Rn for each well and cycle.
#[test]
fn stepone_text_keeps_its_raw_curves() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!(
        "{}\r\nA1\t2\tPTEN\t0.52\t0.03\r\nA2\t1\tPTEN\t0.61\t0.0\r\n",
        stepone_text("Ct")
    );
    let path = write(dir.path(), "plate2.txt", text.as_bytes());
    let curves = super::curves::read_applied(&path).unwrap();
    assert_eq!(curves.values, super::curves::CurveValues::AppliedRn);
    assert_eq!(curves.wells["A1"], [0.5, 0.52]);
    assert_eq!(curves.wells["A2"], [0.61]);
    assert_eq!(curves.cycles(), 2);
}

#[test]
fn stepone_text_with_the_cyrillic_ct_flags_omit_and_melt() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "plate2.txt",
        stepone_text("C\u{0442}").as_bytes(),
    );
    assert_eq!(sniff(&path), Some(QpcrLayout::AppliedBiosystems));
    let plates = read(
        &path,
        QpcrLayout::AppliedBiosystems,
        "data/plate2.txt",
        None,
    )
    .unwrap();
    assert_eq!(plates.len(), 1);
    let plate = &plates[0];
    assert_eq!(plate.machine.as_deref(), Some("steponeplus"));
    assert_eq!(plate.wells.len(), 4);
    let a1 = &plate.wells[0];
    assert_eq!(a1.cq, Some(21.841_213_226_318_36));
    assert_eq!(a1.melt, [81.2]);
    assert!(a1.flags.is_empty());
    let a2 = &plate.wells[1];
    assert_eq!(a2.cq, None);
    assert_eq!(a2.no_cq, "Undetermined");
    assert!(a2.omitted);
    assert_eq!(a2.flags, ["HIGHSD", "NOAMP"]);
    assert_eq!(plate.wells[2].role, QpcrRole::Ntc);
    let b1 = &plate.wells[3];
    assert_eq!(b1.role, QpcrRole::Standard);
    assert_eq!(b1.quantity, Some(1000.0));
    assert_eq!(b1.melt, [84.0, 75.1]);
    // Each target's own threshold; the footer's Endogenous Control unread.
    assert_eq!(
        plate.thresholds,
        [("PTEN".to_string(), 0.4), ("GAPDH".to_string(), 1.5)]
    );
}

#[test]
fn a_384_well_export_names_wells_by_their_position_not_their_number() {
    let dir = tempfile::tempdir().unwrap();
    let text = "Block Type\t384-Well Block\nInstrument Type\tQuantStudio(TM) 6 Flex System\n\nWell\tWell Position\tSample Name\tTarget Name\tTask\tCT\n1\tA1\tp1\tACTB\tUNKNOWN\t19.123\n25\tB1\tp1\tACTB\tUNKNOWN\t19.2\n384\tP24\tp2\tACTB\tUNKNOWN\t35.5\n";
    let path = write(dir.path(), "qs6.txt", text.as_bytes());
    let plate = &read(&path, QpcrLayout::AppliedBiosystems, "data/qs6.txt", None).unwrap()[0];
    assert_eq!(plate.size, Some(384));
    let wells: Vec<_> = plate.wells.iter().map(|w| w.well.as_str()).collect();
    assert_eq!(wells, ["A1", "B1", "P24"]);
    assert_eq!(
        plate.machine.as_deref(),
        Some("QuantStudio(TM) 6 Flex System")
    );
}

#[test]
fn a_384_well_export_with_numbers_only_counts_along_the_rows() {
    let dir = tempfile::tempdir().unwrap();
    let text = "Well\tSample Name\tTarget Name\tTask\tCT\n1\tp1\tACTB\tUNKNOWN\t19\n25\tp1\tACTB\tUNKNOWN\t19\n384\tp2\tACTB\tUNKNOWN\t19\n";
    let path = write(dir.path(), "numbers.txt", text.as_bytes());
    let plate = &read(&path, QpcrLayout::AppliedBiosystems, "data/n.txt", None).unwrap()[0];
    let wells: Vec<_> = plate.wells.iter().map(|w| w.well.as_str()).collect();
    assert_eq!(wells, ["A1", "B1", "P24"]);
}

#[test]
fn a_workbook_with_four_plates_gives_one_plate_for_each_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ViiA7 export.xlsx");
    let plate_sheet = |cq: f64| {
        vec![
            vec![X::S("Instrument Type"), X::S("ViiA 7")],
            vec![],
            vec![
                X::S("Well"),
                X::S("Well Position"),
                X::S("Omit"),
                X::S("Sample Name"),
                X::S("Target Name"),
                X::S("Task"),
                X::S("CT"),
            ],
            vec![
                X::N(1.0),
                X::S("A1"),
                X::S("false"),
                X::S("pt1"),
                X::S("GAPDH"),
                X::S("UNKNOWN"),
                X::N(cq),
            ],
        ]
    };
    let sheets: Vec<(&str, Vec<Vec<X<'_>>>)> = vec![
        ("Plate 1", plate_sheet(20.125)),
        ("Plate 2", plate_sheet(21.5)),
        ("Plate 3", plate_sheet(22.0)),
        ("Plate 4", plate_sheet(23.75)),
        ("Notes", vec![vec![X::S("nothing here")]]),
    ];
    xlsx(&path, &sheets, false);
    assert_eq!(sniff(&path), Some(QpcrLayout::AppliedBiosystems));
    let plates = read(&path, QpcrLayout::AppliedBiosystems, "data/v.xlsx", None).unwrap();
    assert_eq!(plates.len(), 4);
    assert_eq!(plates[1].id, "data/v.xlsx#Plate 2");
    assert_eq!(plates[1].sheet.as_deref(), Some("Plate 2"));
    assert_eq!(plates[3].wells[0].cq, Some(23.75));
}

#[test]
fn quantstudio_2_text_with_semicolons_and_decimal_commas() {
    let dir = tempfile::tempdir().unwrap();
    let text = "# Instrument Type: QuantStudio 7 Pro\n# Software Name and Version: Design & Analysis 2.6.0\n\nWell;Well Position;Omit;Sample;Target;Task;Reporter;Amp Status;Cq;Threshold;Tm1\n1;A1;false;s1;KLK3;UNKNOWN;SYBR;AMP;23,456;0,2;82,4\n2;A2;false;s1;KLK3;UNKNOWN;SYBR;NO_AMP;Undetermined;0,2;\n3;A3;true;NTC;KLK3;NTC;SYBR;NO_AMP;;0,2;\n";
    let path = write(dir.path(), "qs7.csv", text.as_bytes());
    assert_eq!(sniff(&path), Some(QpcrLayout::QuantStudio2));
    let plate = &read(&path, QpcrLayout::QuantStudio2, "data/qs7.csv", None).unwrap()[0];
    assert_eq!(plate.layout, QpcrLayout::QuantStudio2);
    assert_eq!(plate.wells[0].cq, Some(23.456));
    assert_eq!(plate.wells[0].melt, [82.4]);
    assert_eq!(plate.wells[1].flags, ["NO_AMP"]);
    assert!(plate.wells[2].omitted);
    assert_eq!(plate.thresholds, [("KLK3".to_string(), 0.2)]);
    assert_eq!(plate.machine.as_deref(), Some("QuantStudio 7 Pro"));
    assert!(
        plate
            .notes
            .iter()
            .any(|n| n == "a comma before the decimals")
    );
    assert!(plate.notes.iter().any(|n| n == "separated by semicolons"));
}

fn utf16le(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

#[test]
fn lightcycler_text_in_utf16_needs_its_target_typed() {
    let dir = tempfile::tempdir().unwrap();
    let text = "Experiment: run 36B4  Selected Filter: SYBR Green I (465-510)\r\nInclude\tColor\tPos\tName\tCp\tConcentration\tStandard\tStatus\r\nTrue\t255\tA1\tc1\t22.31\t\t\t\r\nTrue\t255\tA2\tNTC\t\t\t\t\r\nFalse\t255\tA3\tc2\t35.2\t\t\tLate\r\nTrue\t255\tB1\tstd1\t18.0\t\t100\t\r\n";
    let path = write(dir.path(), "lc480.txt", &utf16le(text));
    assert_eq!(sniff(&path), Some(QpcrLayout::LightCycler));
    let plate = &read(&path, QpcrLayout::LightCycler, "data/lc.txt", None).unwrap()[0];
    assert!(plate.needs_target);
    assert!(plate.notes.iter().any(|n| n == "UTF-16 text"));
    assert_eq!(plate.wells[0].cq, Some(22.31));
    assert_eq!(plate.wells[0].target, "");
    assert_eq!(plate.wells[1].role, QpcrRole::Ntc);
    assert!(plate.wells[2].omitted);
    assert_eq!(plate.wells[2].flags, ["Late"]);
    assert_eq!(plate.wells[3].role, QpcrRole::Standard);
    assert_eq!(plate.wells[3].quantity, Some(100.0));
}

#[test]
fn utf16_without_a_mark_is_read_too() {
    let text = "Include\tColor\tPos\tName\tCp\nTrue\t1\tA1\tc1\t20.5\n";
    let bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let sheet = super::text::text_sheet(&bytes);
    assert_eq!(sheet.rows[1][4], Cell::Text("20.5".into()));
}

fn rdml_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<rdml version="1.3" xmlns="http://www.rdml.org">
  <sample id="s1"><type>unkn</type></sample>
  <sample id="water"><type>ntc</type></sample>
  <sample id="std 1"><type>std</type><quantity><value>1000</value><unit>cop</unit></quantity></sample>
  <target id="ACTB"><type>ref</type></target>
  <experiment id="e1"><run id="run 1">
    <instrument>CFX Opus 96</instrument>
    <pcrFormat><rows>8</rows><columns>12</columns><rowLabel>ABC</rowLabel><columnLabel>123</columnLabel></pcrFormat>
    <react id="1"><sample id="s1"/><data><tar id="ACTB"/><cq>17.25</cq><meltTemp>86.5</meltTemp></data></react>
    <react id="13"><sample id="water"/><data><tar id="ACTB"/><cq>-1</cq></data></react>
    <react id="96"><sample id="std 1"/><data><tar id="ACTB"/><cq>15.5</cq></data></react>
    <react id="2"><sample id="s1"/><data><tar id="ACTB"/></data></react>
  </run></experiment>
</rdml>"#
}

#[test]
fn rdml_zipped_or_plain_gives_wells_by_their_reaction_number() {
    let dir = tempfile::tempdir().unwrap();
    let zipped = dir.path().join("run.rdml");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zipped).unwrap());
        zip.start_file("rdml_data.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(rdml_xml().as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    let plain = write(dir.path(), "plain.rdml", rdml_xml().as_bytes());
    for path in [&zipped, &plain] {
        assert_eq!(sniff(path), Some(QpcrLayout::Rdml));
        let plate = &read(path, QpcrLayout::Rdml, "data/run.rdml", None).unwrap()[0];
        assert_eq!(plate.software.as_deref(), Some("RDML 1.3"));
        assert_eq!(plate.machine.as_deref(), Some("CFX Opus 96"));
        let wells: Vec<_> = plate.wells.iter().map(|w| w.well.as_str()).collect();
        assert_eq!(wells, ["A1", "B1", "H12", "A2"]);
        assert_eq!(plate.wells[0].cq, Some(17.25));
        assert_eq!(plate.wells[0].melt, [86.5]);
        assert_eq!(plate.wells[1].role, QpcrRole::Ntc);
        assert_eq!(plate.wells[1].cq, None);
        assert_eq!(plate.wells[1].no_cq, "-1");
        assert_eq!(plate.wells[2].role, QpcrRole::Standard);
        assert_eq!(plate.wells[2].quantity, Some(1000.0));
        assert_eq!(plate.wells[3].cq, None);
    }
}

#[test]
fn a_long_table_reads_one_well_for_each_row() {
    let dir = tempfile::tempdir().unwrap();
    let text =
        "Well,Sample,Gene,Ct\nA1,Veh_1,KLK3,27.58\nA2,Veh_1,KLK3,Undetermined\nA3,NTC,KLK3,\n";
    let path = write(dir.path(), "long.csv", text.as_bytes());
    assert_eq!(sniff(&path), Some(QpcrLayout::Table));
    let plate = &read(&path, QpcrLayout::Table, "data/long.csv", None).unwrap()[0];
    let table = plate.table.as_ref().unwrap();
    assert_eq!(table.guess.layout, QpcrTableLayout::Long);
    assert!(!table.guess.confirmed);
    let roles: Vec<_> = table.guess.columns.iter().map(|c| c.role).collect();
    assert_eq!(
        roles,
        [
            QpcrColumnRole::Well,
            QpcrColumnRole::Sample,
            QpcrColumnRole::Target,
            QpcrColumnRole::Cq
        ]
    );
    assert_eq!(table.columns[3].first, ["27.58", "Undetermined"]);
    assert_eq!(plate.size, Some(96));
    assert_eq!(plate.wells.len(), 3);
    assert_eq!(plate.wells[0].well, "A1");
    assert_eq!(plate.wells[1].cq, None);
    assert_eq!(plate.wells[2].role, QpcrRole::Ntc);
    assert!(!plate.needs_target);
}

#[test]
fn kerwins_wide_table_with_cr_line_ends_has_one_column_for_each_target() {
    let dir = tempfile::tempdir().unwrap();
    let text = "Sample,KLK3,TMPRSS2,GAPDH,Notes\rVeh_1,27.58,25.42,18.24,pipetted again\rVeh_1,27.66,25.49,18.24,\rVeh_2,28.09,25.12,18.33,\r";
    let path = write(dir.path(), "LNCaP_Cq.csv", text.as_bytes());
    assert_eq!(sniff(&path), Some(QpcrLayout::Table));
    let plate = &read(&path, QpcrLayout::Table, "data/LNCaP_Cq.csv", None).unwrap()[0];
    let table = plate.table.as_ref().unwrap();
    assert_eq!(table.guess.layout, QpcrTableLayout::PerTarget);
    assert!(
        table
            .notes
            .iter()
            .any(|n| n == "an old Mac's line ends (a lone CR)")
    );
    assert_eq!(table.lines, 4);
    let targets: Vec<_> = table
        .guess
        .columns
        .iter()
        .filter_map(|c| c.target.clone())
        .collect();
    assert_eq!(targets, ["KLK3", "TMPRSS2", "GAPDH"]);
    assert_eq!(table.guess.columns[4].role, QpcrColumnRole::NotUsed);
    assert_eq!(plate.wells.len(), 9);
    assert_eq!(plate.wells[0].well, "line 2 · KLK3");
    assert_eq!(plate.wells[0].sample, "Veh_1");
    assert_eq!(plate.wells[1].target, "TMPRSS2");
    assert_eq!(plate.wells[1].cq, Some(25.42));
    assert_eq!(plate.size, None);
    assert!(!plate.needs_target);
    assert!(!table_needs_target(&table.guess));
    // Without its target column, a long table's target is typed once.
    let mut long = table.guess.clone();
    long.layout = QpcrTableLayout::Long;
    assert!(table_needs_target(&long));
}

#[test]
fn wangs_table_with_a_mark_has_no_wells_until_its_replicate_columns_are_answered() {
    let dir = tempfile::tempdir().unwrap();
    let text = "\u{FEFF}Group,Gene,Exp 1,Exp 2,Exp 3\nVehicle,KLK3,27.63,28.03,27.94\nR1881,KLK3,22.9,23.1,22.8\n";
    let path = write(dir.path(), "by_experiment.csv", text.as_bytes());
    let plate = &read(&path, QpcrLayout::Table, "data/b.csv", None).unwrap()[0];
    let table = plate.table.as_ref().unwrap();
    assert!(table.notes.iter().any(|n| n == "a byte-order mark"));
    assert_eq!(table.guess.layout, QpcrTableLayout::PerReplicate);
    assert_eq!(table.guess.replicates, None);
    assert_eq!(table.columns[0].name, "Group");
    assert_eq!(table.guess.columns[0].role, QpcrColumnRole::Group);
    assert_eq!(table.guess.columns[1].role, QpcrColumnRole::Target);
    assert!(plate.wells.is_empty());
    let wells_answer = QpcrTableAnswer {
        replicates: Some(QpcrReplicates::Wells),
        ..table.guess.clone()
    };
    let wells = table_wells(&path, None, &wells_answer).unwrap();
    assert_eq!(wells.len(), 6);
    assert_eq!(wells[0].sample, "Vehicle");
    assert_eq!(wells[0].well, "line 2 · Exp 1");
    assert_eq!(wells[2].cq, Some(27.94));
    assert_eq!(wells[0].experiment, None);
    let experiments = QpcrTableAnswer {
        replicates: Some(QpcrReplicates::Experiments),
        ..table.guess.clone()
    };
    let wells = table_wells(&path, None, &experiments).unwrap();
    assert_eq!(wells[1].sample, "Vehicle Exp 2");
    assert_eq!(wells[1].experiment.as_deref(), Some("Exp 2"));
    assert_eq!(wells[1].target, "KLK3");
}

#[test]
fn a_table_sheet_gone_from_the_workbook_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.xlsx");
    xlsx(
        &path,
        &[(
            "Cq",
            vec![
                vec![X::S("Sample"), X::S("Target"), X::S("Cq")],
                vec![X::S("a"), X::S("KLK3"), X::N(20.0)],
            ],
        )],
        false,
    );
    let plate = &read(&path, QpcrLayout::Table, "data/t.xlsx", None).unwrap()[0];
    let answer = plate.table.as_ref().unwrap().guess.clone();
    let error = table_wells(&path, Some("Gone"), &answer).unwrap_err();
    assert!(format!("{error:#}").contains("Gone"), "{error:#}");
    assert_eq!(table_wells(&path, Some("Cq"), &answer).unwrap().len(), 1);
}

#[test]
fn run_files_are_set_aside_with_how_to_export_and_other_files_ignored() {
    let dir = tempfile::tempdir().unwrap();
    for (name, says) in [
        ("run.pcrd", "Quantification Cq Results"),
        ("run.eds", "Results"),
        ("run.ixo", "Cp table"),
        ("run.lc96p", "RDML"),
        ("run.rex", "RDML"),
        ("run.amxd", "RDML"),
    ] {
        let path = write(dir.path(), name, b"\0\x01binary");
        assert_eq!(sniff(&path), None, "{name}");
        assert!(aside_reason(&path).unwrap().contains(says), "{name}");
    }
    let notes = write(dir.path(), "notes.txt", b"just some notes\n");
    assert_eq!(sniff(&notes), None);
    assert_eq!(aside_reason(&notes), None);
    let summary = write(
        dir.path(),
        "run -  Quantification Summary.csv",
        cfx_csv(&[("A01", "KLK3", "Unkn", "a", "20")], ',').as_bytes(),
    );
    assert_eq!(sniff(&summary), None);
}

#[test]
fn well_names_are_written_one_way() {
    assert_eq!(well_name("A01").as_deref(), Some("A1"));
    assert_eq!(well_name(" b12 ").as_deref(), Some("B12"));
    assert_eq!(well_name("P24").as_deref(), Some("P24"));
    for bad in ["", "A0", "Q1", "A25", "11", "A1x", "line 2"] {
        assert_eq!(well_name(bad), None, "{bad}");
    }
}

proptest! {
    /// No bytes make a reader panic, whatever the file says it is.
    #[test]
    fn a_reader_never_panics_on_any_bytes(
        bytes in proptest::collection::vec(any::<u8>(), 0..1500),
        ext in prop::sample::select(vec!["csv", "txt", "tsv", "xlsx", "xls", "rdml", "xml"]),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), &format!("x - Quantification Cq Results.{ext}"), &bytes);
        let other = write(dir.path(), &format!("plain.{ext}"), &bytes);
        let _ = sniff(&path);
        let _ = sniff(&other);
        let _ = aside_reason(&other);
        let _ = cfx_melt_partner(&path);
        for layout in [
            QpcrLayout::Cfx,
            QpcrLayout::AppliedBiosystems,
            QpcrLayout::QuantStudio2,
            QpcrLayout::LightCycler,
            QpcrLayout::Rdml,
            QpcrLayout::Table,
        ] {
            let _ = read(&other, layout, "data/plain", Some(&path));
        }
        for layout in [QpcrTableLayout::Long, QpcrTableLayout::PerTarget, QpcrTableLayout::PerReplicate] {
            let answer = QpcrTableAnswer {
                plate: "data/plain".into(),
                layout,
                columns: Vec::new(),
                replicates: Some(QpcrReplicates::Experiments),
                confirmed: true,
            };
            let _ = table_wells(&other, None, &answer);
        }
    }

    /// Text in the shape of an export, with arbitrary cells, never panics
    /// either.
    #[test]
    fn an_export_with_any_cells_never_panics(
        cells in proptest::collection::vec("[ -~т,;\t]{0,12}", 0..60),
        sep in prop::sample::select(vec![",", ";", "\t"]),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let mut text = format!("Well{sep}Sample Name{sep}Target Name{sep}Task{sep}CT\n");
        for row in cells.chunks(5) {
            text.push_str(&row.join(sep));
            text.push('\n');
        }
        let path = write(dir.path(), "any.txt", text.as_bytes());
        let _ = sniff(&path);
        for layout in [QpcrLayout::AppliedBiosystems, QpcrLayout::Cfx, QpcrLayout::Table] {
            let _ = read(&path, layout, "data/any.txt", None);
        }
    }

    /// A well's Cq is exactly the number its cell shows, with a point in a
    /// comma-separated file or a comma in a semicolon-separated one.
    #[test]
    fn a_cq_is_exactly_the_number_its_cell_shows(
        whole in 0u32..60,
        fraction in "[0-9]{0,8}",
    ) {
        let shown = if fraction.is_empty() { whole.to_string() } else { format!("{whole}.{fraction}") };
        let expected: f64 = shown.parse().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let point = write(
            dir.path(),
            "p -  Quantification Cq Results.csv",
            cfx_csv(&[("A01", "KLK3", "Unkn", "a", &shown)], ',').as_bytes(),
        );
        let plate = &read(&point, QpcrLayout::Cfx, "data/p.csv", None).unwrap()[0];
        prop_assert_eq!(plate.wells[0].cq, Some(expected));
        let comma = shown.replace('.', ",");
        let with_comma = write(
            dir.path(),
            "c -  Quantification Cq Results.csv",
            cfx_csv(&[("A01", "KLK3", "Unkn", "a", &comma), ("A02", "KLK3", "Unkn", "a", "1,5")], ';').as_bytes(),
        );
        let plate = &read(&with_comma, QpcrLayout::Cfx, "data/c.csv", None).unwrap()[0];
        prop_assert_eq!(plate.wells[0].cq, Some(expected));
        prop_assert_eq!(cq(&Cell::Text(shown.clone()), false).0, Some(expected));
        prop_assert_eq!(cq(&Cell::Text(comma), true).0, Some(expected));
        prop_assert_eq!(cq(&Cell::Number(expected), false).0, Some(expected));
    }

    /// No way of writing "no Cq" becomes a number, in any case, in a cell
    /// or in a file.
    #[test]
    fn no_spelling_of_no_cq_becomes_a_number(
        spelling in prop::sample::select(NO_CQ.to_vec()),
        upper in any::<bool>(),
        pad in prop::sample::select(vec!["", " ", "  "]),
        comma in any::<bool>(),
    ) {
        let written = if upper { spelling.to_uppercase() } else { spelling.to_string() };
        let written = format!("{pad}{written}{pad}");
        prop_assert_eq!(cq(&Cell::Text(written.clone()), comma).0, None);
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            "n -  Quantification Cq Results.csv",
            cfx_csv(&[("A01", "KLK3", "Unkn", "a", written.trim())], ',').as_bytes(),
        );
        let plate = &read(&path, QpcrLayout::Cfx, "data/n.csv", None).unwrap()[0];
        prop_assert_eq!(plate.wells[0].cq, None);
    }

    /// Well names and numbers map one to one on 96 and 384 wells.
    #[test]
    fn well_names_and_numbers_map_one_to_one(size in prop::sample::select(vec![96u32, 384]), n in 1u32..=384) {
        let n = (n - 1) % size + 1;
        let name = well_of_number(n, size).unwrap();
        prop_assert_eq!(number_of_well(&name, size), Some(n));
        prop_assert_eq!(well_name(&name), Some(name.clone()));
        let padded = format!("{}{:02}", &name[..1], name[1..].parse::<u32>().unwrap());
        prop_assert_eq!(well_name(&padded), Some(name));
    }
}

#[test]
fn every_well_of_both_plates_has_its_own_name_and_number() {
    for size in [96u32, 384] {
        let names: std::collections::HashSet<String> = (1..=size)
            .map(|n| well_of_number(n, size).unwrap())
            .collect();
        assert_eq!(names.len(), size as usize);
        assert_eq!(well_of_number(0, size), None);
        assert_eq!(well_of_number(size + 1, size), None);
    }
    assert_eq!(number_of_well("I1", 96), None);
}

// ---- What the reading gates found on real files (2026-12-08) --------------

/// A run's file name holds a date, a time and the machine's serial number
/// before the gene (Kerwin's `20160711_122845_CT017641_PTEN`).
#[test]
fn a_serial_number_in_a_file_name_is_no_gene() {
    assert_eq!(
        target_from_name("20160711_122845_CT017641_PTEN -  Quantification Cq Results.xlsx")
            .as_deref(),
        Some("PTEN")
    );
    assert_eq!(
        target_from_name("36B4 Primer Plate_Run1_08JUL2016 -  Quantification Cq Results.xlsx")
            .as_deref(),
        Some("36B4")
    );
}

proptest! {
    /// No token with five digits or more is ever taken for a gene.
    #[test]
    fn a_token_with_five_digits_is_never_a_gene(
        letters in "[A-Z]{0,3}",
        digits in "[0-9]{5,9}",
        gene in proptest::option::of("[A-Z]{3,5}[0-9]?"),
    ) {
        let token = format!("{letters}{digits}");
        let name = match &gene {
            Some(g) => format!("{token}_{g} -  Quantification Cq Results.xlsx"),
            None => format!("{token} -  Quantification Cq Results.xlsx"),
        };
        prop_assert_ne!(target_from_name(&name), Some(token));
    }

    /// A Cq column named for its gene gives that gene, whatever its case;
    /// a Cq column with only a number after it gives none. A gene named
    /// like a Cq word makes the column ambiguous (see
    /// `a_column_of_two_cq_words_names_no_gene`).
    #[test]
    fn a_cq_column_named_for_its_gene_gives_the_gene(
        word in "(Cq|CT|Ct|cq|Cp)",
        sep in "[_ .-]",
        gene in "[A-Za-z][A-Za-z0-9]{1,7}",
        n in 0u32..100,
    ) {
        prop_assume!(!["cq", "ct", "cp"].contains(&gene.to_lowercase().as_str()));
        prop_assert_eq!(table::cq_target(&format!("{word}{sep}{gene}")), Some(gene.clone()));
        prop_assert_eq!(table::cq_target(&format!("{gene}{sep}{word}")), Some(gene));
        prop_assert_eq!(table::cq_target(&format!("{word}{sep}{n}")), None);
    }
}

/// The property test's counterexample (2026-12-09): "Cp-CT" could be gene
/// CT's Cp or gene Cp's Ct, so it names no gene and the person chooses.
#[test]
fn a_column_of_two_cq_words_names_no_gene() {
    assert_eq!(table::cq_target("Cp-CT"), None);
    assert_eq!(table::cq_target("Ct_Cq"), None);
    assert_eq!(table::cq_target("Cq_CP3"), Some("CP3".into()));
}

#[test]
fn gene_named_cq_columns_read_as_genes() {
    assert_eq!(table::cq_target("Cq_36B4").as_deref(), Some("36B4"));
    assert_eq!(table::cq_target("Cq_Actin").as_deref(), Some("Actin"));
    assert_eq!(table::cq_target("GAPDH Ct").as_deref(), Some("GAPDH"));
    assert_eq!(table::cq_target("Ct"), None);
    assert_eq!(table::cq_target("Cq_1"), None);
}

/// Kerwin's own table: one Cq column for each gene, named `Cq_…`, the
/// condition in a column headed Target and the experiment numbered in
/// Replicate; an old Mac's line ends.
#[test]
fn a_table_with_a_cq_column_for_each_gene_and_an_experiment_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("Target,Replicate,Cq_36B4,Cq_Actin\r");
    for (condition, exp) in [
        ("untransfected", 1),
        ("siLuc", 1),
        ("untransfected", 2),
        ("siLuc", 2),
    ] {
        for well in 0..3 {
            text.push_str(&format!(
                "{condition},{exp},{},{}\r",
                17.4 + f64::from(well) * 0.1,
                16.0 + f64::from(well) * 0.1
            ));
        }
    }
    let path = write(dir.path(), "Cq_P3.csv", text.as_bytes());
    assert_eq!(sniff(&path), Some(QpcrLayout::Table));
    let plate = read(&path, QpcrLayout::Table, "data/Cq_P3.csv", None)
        .unwrap()
        .remove(0);
    let table = plate.table.as_ref().unwrap();
    assert!(table.notes.iter().any(|n| n.contains("a lone CR")));
    let roles: Vec<(&str, QpcrColumnRole, Option<&str>)> = table
        .guess
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.role, c.target.as_deref()))
        .collect();
    assert_eq!(table.guess.layout, QpcrTableLayout::PerTarget);
    assert_eq!(
        roles,
        [
            ("Target", QpcrColumnRole::Group, None),
            ("Replicate", QpcrColumnRole::Experiment, None),
            ("Cq_36B4", QpcrColumnRole::Cq, Some("36B4")),
            ("Cq_Actin", QpcrColumnRole::Cq, Some("Actin")),
        ]
    );
    assert_eq!(plate.wells.len(), 24);
    assert_eq!(plate.wells[0].sample, "untransfected 1");
    assert_eq!(plate.wells[0].experiment.as_deref(), Some("1"));
    let samples: std::collections::BTreeSet<&str> =
        plate.wells.iter().map(|w| w.sample.as_str()).collect();
    assert_eq!(
        samples.len(),
        4,
        "a condition in each experiment, 3 wells each"
    );
}

/// Wang's own table: a byte-order mark, the gene in Gene, and one Cq
/// column for each repeated experiment, which is never read until the
/// person says what the columns are (Q1055).
#[test]
fn a_table_with_a_cq_column_for_each_repeat_waits_for_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let mut text =
        String::from("\u{feff}Cell,Gene,Condition,Replicate,Repeat 1,Repeat 2,Repeat 3\n");
    for cell in ["WT", "MUT"] {
        for condition in ["siNC", "siVAPA"] {
            for rep in 1..=3 {
                text.push_str(&format!(
                    "{cell},VAPA,{condition},{rep},21.8{rep},22.0{rep},22.6{rep}\n"
                ));
            }
        }
    }
    let path = write(dir.path(), "qRT-PCR_Data.csv", text.as_bytes());
    assert_eq!(sniff(&path), Some(QpcrLayout::Table));
    let plate = read(&path, QpcrLayout::Table, "data/qRT-PCR_Data.csv", None)
        .unwrap()
        .remove(0);
    let table = plate.table.as_ref().unwrap();
    assert!(table.notes.iter().any(|n| n.contains("byte-order mark")));
    assert_eq!(table.guess.layout, QpcrTableLayout::PerReplicate);
    assert_eq!(table.guess.replicates, None);
    assert!(plate.wells.is_empty(), "no wells before the answer");
    let mut answer: QpcrTableAnswer = table.guess.clone();
    answer.replicates = Some(QpcrReplicates::Experiments);
    for c in &mut answer.columns {
        if c.name == "Cell" {
            c.role = QpcrColumnRole::Group;
        }
    }
    let wells = table_wells(&path, None, &answer).unwrap();
    assert_eq!(wells.len(), 36);
    assert_eq!(wells[0].sample, "WT siNC Repeat 1");
    assert_eq!(wells[0].target, "VAPA");
    assert_eq!(wells[0].experiment.as_deref(), Some("Repeat 1"));
    // Each experiment's sample has the three wells of its rows.
    assert_eq!(
        wells
            .iter()
            .filter(|w| w.sample == "WT siNC Repeat 1")
            .count(),
        3
    );
}
