//! How CUT&RUN and CUT&Tag find a study's peaks (Q1229, Q1234): SEACR
//! against IgG or with no control, MACS2 against Input DNA, none when both
//! kinds are controls.

use sandhill_proto::{AtacAssignment, ChipControlKind, CutCaller};

fn row(sample: &str, kind: Option<ChipControlKind>) -> AtacAssignment {
    AtacAssignment {
        sample: sample.into(),
        control_kind: kind,
        ..AtacAssignment::default()
    }
}

#[test]
fn the_controls_choose_the_caller() {
    let sample = row("R1881_rep1", None);
    let igg = row("R1881_IgG_rep1", Some(ChipControlKind::Igg));
    let input = row("R1881_Input_rep1", Some(ChipControlKind::InputDna));
    assert_eq!(CutCaller::of([&sample]), Some(CutCaller::Seacr));
    assert_eq!(CutCaller::of([&sample, &igg]), Some(CutCaller::Seacr));
    assert_eq!(CutCaller::of([&sample, &input]), Some(CutCaller::Macs2));
    assert_eq!(CutCaller::of([&sample, &igg, &input]), None);
    assert_eq!(CutCaller::Macs2.name(), "macs2");
    assert_eq!(CutCaller::Seacr.name(), "seacr");
}
