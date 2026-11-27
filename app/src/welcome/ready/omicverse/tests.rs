//! sandhill-omicverse's words on Welcome, against the background program's
//! fields (`GuidedPythonReadiness`, `RuntimePlan`) and the drawings
//! (`docs/design/ui/single-cell-python/screens-page.html`), with the real
//! numbers in place of the drawings' placeholders.

use std::collections::BTreeMap;

use sandhill_proto::{
    EnvCard, GuidedOmicverseCompatibility, GuidedPythonKernel, GuidedPythonMeasurements,
    GuidedPythonPin, GuidedPythonPinProblem, GuidedPythonPinState, GuidedPythonReadiness, KITS,
    NewRuntime, OmicversePrivacy, PlannedPackage, QuickReadiness, RuntimeInstallDetails,
    RuntimePlan,
};

use super::*;
use crate::quick::single_cell::python as py;

/// The Mac's measurements (2026-11-27): 358,281,663 bytes to download,
/// 2,017,406,976 on disk, 54 seconds.
fn mac() -> GuidedPythonMeasurements {
    GuidedPythonMeasurements {
        download_bytes: 358_281_663,
        installed_bytes: Some(2_017_406_976),
        install_seconds: Some(54),
    }
}

/// Linux has only the download measured.
fn linux() -> GuidedPythonMeasurements {
    GuidedPythonMeasurements {
        download_bytes: 438_270_036,
        installed_bytes: None,
        install_seconds: None,
    }
}

fn package(name: &str, version: &str, source: &str, spec: &str) -> PlannedPackage {
    PlannedPackage {
        name: name.into(),
        spec: spec.into(),
        source: source.into(),
        version: Some(version.into()),
    }
}

/// A few of the pin's packages, as the background program lists them.
fn packages() -> Vec<PlannedPackage> {
    vec![
        package(
            "anndata",
            "0.13.4",
            "conda-forge",
            "anndata=0.13.4=pyhd8ed1ab_0",
        ),
        package(
            "python",
            "3.12.16",
            "conda-forge",
            "python=3.12.16=hd05a0c4_0_cpython",
        ),
        package(
            "scipy",
            "1.18.1",
            "conda-forge",
            "scipy=1.18.1=py312hc6ebad4_4",
        ),
        package("omicverse", "2.4.3", "PyPI", "omicverse[scanpy]==2.4.3"),
        package("pydeseq2", "0.7.0", "PyPI", "pydeseq2==0.7.0"),
        package("pyscdblfinder", "0.3.2", "PyPI", "pyscdblfinder==0.3.2"),
    ]
}

fn pin(state: GuidedPythonPinState, kernel: Option<&str>) -> GuidedPythonPin {
    GuidedPythonPin {
        name: PIN.into(),
        folder: Some("/Users/lab/miniforge3/envs/sandhill-omicverse".into()),
        kernel: kernel.map(str::to_owned),
        state,
        packages: packages(),
        measurements: Some(mac()),
        can_repair: kernel.is_some(),
        sccoda: Default::default(),
        problems: Vec::new(),
    }
}

fn kernel(
    id: &str,
    version: Option<&str>,
    compatibility: GuidedOmicverseCompatibility,
    missing: &[&str],
    installed: &[(&str, &str)],
) -> GuidedPythonKernel {
    GuidedPythonKernel {
        kernel: id.into(),
        display_name: format!("Python 3.12 ({id})"),
        environment: Some(id.into()),
        python_version: Some("3.12.4".into()),
        pinned: false,
        omicverse_version: version.map(str::to_owned),
        compatibility,
        package_versions: installed
            .iter()
            .map(|(name, version)| ((*name).to_owned(), (*version).to_owned()))
            .collect::<BTreeMap<_, _>>(),
        missing_packages: missing.iter().map(|p| (*p).to_owned()).collect(),
        omicverse_privacy: OmicversePrivacy::Reviewed,
    }
}

/// What a device answers, chosen as the Guide chooses.
fn answer(pinned: GuidedPythonPin, probed: Vec<(String, GuidedPythonKernel)>) -> Answer {
    let selected = pinned.kernel.as_ref().map(|id| {
        let mut own = kernel(
            id,
            Some("2.4.3"),
            GuidedOmicverseCompatibility::Tested,
            &[],
            &[],
        );
        own.pinned = true;
        own
    });
    let pin = GuidedPythonReadiness {
        pinned: pinned.clone(),
        selected,
    };
    let probed: Vec<(String, GuidedPythonReadiness)> = probed
        .into_iter()
        .map(|(id, selected)| {
            (
                id,
                GuidedPythonReadiness {
                    pinned: pinned.clone(),
                    selected: Some(selected),
                },
            )
        })
        .collect();
    let pythons = probed.len();
    Answer {
        chosen: py::choose(Some(&pin), &probed, pythons),
        pin,
    }
}

#[test]
fn python_reads_ready_when_the_pin_is() {
    let ready = answer(
        pin(GuidedPythonPinState::Ready, Some("sandhill-omicverse")),
        vec![],
    );
    assert_eq!(
        python_line(&ready),
        (
            "Runs in sandhill-omicverse: OmicVerse 2.4.3, at the versions Sandhill tested. Ready."
                .into(),
            Tone::Muted
        )
    );
}

#[test]
fn python_not_made_says_its_measured_size() {
    let missing = answer(pin(GuidedPythonPinState::NotMade, None), vec![]);
    assert_eq!(
        python_line(&missing),
        (
            "Needs its own environment, sandhill-omicverse: about 1.9 GB, made once on R and Python before the first step."
                .into(),
            Tone::Warn
        )
    );
    // Linux has only the download measured.
    let mut on_linux = pin(GuidedPythonPinState::NotMade, None);
    on_linux.measurements = Some(linux());
    assert_eq!(
        python_line(&answer(on_linux, vec![])).0,
        "Needs its own environment, sandhill-omicverse: about 418 MB, made once on R and Python before the first step."
    );
}

#[test]
fn a_persons_own_omicverse_says_its_version() {
    let untested = answer(
        pin(GuidedPythonPinState::NotMade, None),
        vec![(
            "omicverse".into(),
            kernel(
                "omicverse",
                Some("2.4.1"),
                GuidedOmicverseCompatibility::Untested,
                &[],
                &[],
            ),
        )],
    );
    assert_eq!(
        python_line(&untested),
        (
            "Runs in your environment omicverse (OmicVerse 2.4.1; tested with 2.4.3, so results carry a note)."
                .into(),
            Tone::Muted
        )
    );
    let tested = answer(
        pin(GuidedPythonPinState::NotMade, None),
        vec![(
            "ov".into(),
            kernel(
                "ov",
                Some("2.4.3"),
                GuidedOmicverseCompatibility::Tested,
                &[],
                &[],
            ),
        )],
    );
    assert_eq!(
        python_line(&tested).0,
        "Runs in your environment ov (OmicVerse 2.4.3, the version Sandhill tested)."
    );
    // A wrapper: its OmicVerse is read only once it starts.
    let wrapper = answer(
        pin(GuidedPythonPinState::NotMade, None),
        vec![(
            "wrapped".into(),
            kernel(
                "wrapped",
                None,
                GuidedOmicverseCompatibility::Unchecked,
                &[],
                &[],
            ),
        )],
    );
    assert_eq!(
        python_line(&wrapper),
        (
            "Runs in your environment wrapped; its OmicVerse version is read when the first step starts, and results carry a note."
                .into(),
            Tone::Muted
        )
    );
    // A package a step needs, missing: named, in the warn colour.
    let lacking = answer(
        pin(GuidedPythonPinState::NotMade, None),
        vec![(
            "omicverse".into(),
            kernel(
                "omicverse",
                Some("2.4.1"),
                GuidedOmicverseCompatibility::Untested,
                &["pyscdblfinder", "pydeseq2"],
                &[],
            ),
        )],
    );
    assert_eq!(
        python_line(&lacking),
        (
            "Runs in your environment omicverse (OmicVerse 2.4.1; tested with 2.4.3, so results carry a note). Missing Python packages: pyscdblfinder."
                .into(),
            Tone::Warn
        )
    );
}

#[test]
fn an_omicverse_too_old_is_refused_with_what_python_needs() {
    let old = answer(
        pin(GuidedPythonPinState::NotMade, None),
        vec![(
            "omicverse".into(),
            kernel(
                "omicverse",
                Some("2.3.2"),
                GuidedOmicverseCompatibility::TooOld,
                &[],
                &[],
            ),
        )],
    );
    assert_eq!(
        python_line(&old),
        (
            "OmicVerse 2.3.2 is older than the guided analysis needs (2.4 or newer). Needs its own environment, sandhill-omicverse: about 1.9 GB, made once on R and Python before the first step."
                .into(),
            Tone::Warn
        )
    );
}

#[test]
fn a_pin_that_differs_or_cant_be_made_says_so() {
    let differs = answer(
        pin(
            GuidedPythonPinState::NeedsAttention,
            Some("sandhill-omicverse"),
        ),
        vec![],
    );
    assert_eq!(
        python_line(&differs),
        (
            "sandhill-omicverse differs from the versions Sandhill tested: Check and Repair it on R and Python before the first step."
                .into(),
            Tone::Warn
        )
    );
    let mut elsewhere = pin(GuidedPythonPinState::UnsupportedPlatform, None);
    elsewhere.packages.clear();
    elsewhere.measurements = None;
    assert_eq!(
        python_line(&answer(elsewhere, vec![])).0,
        "Needs a Python with OmicVerse 2.4 or newer; sandhill-omicverse can't be made on this computer."
    );
}

#[test]
fn the_offer_names_the_tested_omicverse() {
    assert_eq!(
        offer_line(&pin(GuidedPythonPinState::NotMade, None)),
        "For single-cell analyses in Python: OmicVerse 2.4.3 and what it needs, at the versions Sandhill tested. Your own Python stays as it is."
    );
}

fn plan(runtime: NewRuntime, measurements: GuidedPythonMeasurements) -> RuntimePlan {
    let repair = runtime == NewRuntime::GuidedOmicverseRepair;
    RuntimePlan {
        runtime,
        tool: "/Users/lab/miniforge3/bin/mamba".into(),
        folder: "/Users/lab/miniforge3/envs/sandhill-omicverse".into(),
        command: "conda && pip".into(),
        download_mb: Some(359),
        details: Some(RuntimeInstallDetails {
            commands: vec![
                "env CONDA_CREATE_DEFAULT_PACKAGES= /Users/lab/miniforge3/bin/mamba create -y …"
                    .into(),
                "env PIP_CONFIG_FILE=/dev/null /Users/lab/miniforge3/envs/sandhill-omicverse/bin/python -I -m pip …"
                    .into(),
            ],
            packages: packages(),
            measurements,
            free_mb: Some(41_200),
            reason: if repair {
                "Restore the exact package versions Sandhill tested for the guided single-cell analysis in Python."
            } else {
                "For the guided single-cell analysis in Python."
            }
            .into(),
            privacy: "Sandhill sets up a block for OmicVerse’s known location lookup and usage report in every Python session it starts.".into(),
        }),
        notes: Vec::new(),
        refused: None,
        refused_fix: None,
    }
}

#[test]
fn the_review_says_what_why_size_tool_commands_and_privacy() {
    let words = review_words(&plan(NewRuntime::GuidedOmicverse, mac()));
    assert_eq!(
        words.what,
        "Make sandhill-omicverse with Python 3.12, OmicVerse 2.4.3 and the packages on Sandhill's tested list in /Users/lab/miniforge3/envs/sandhill-omicverse."
    );
    assert_eq!(
        words.why.as_deref(),
        Some("Why: the guided single-cell analysis in Python.")
    );
    assert_eq!(
        words.size.as_deref(),
        Some("About 342 MB to download · 38.4 GB free · about 1 minute")
    );
    assert_eq!(
        words.tool.as_deref(),
        Some(
            "Tool: mamba for what conda-forge has at these versions, then pip for OmicVerse and the few packages it doesn't."
        )
    );
    // Both commands, conda's first, one per line.
    let lines: Vec<&str> = words.command.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("mamba create"), "{lines:?}");
    assert!(lines[1].contains("-m pip"), "{lines:?}");
    assert_eq!(
        words.privacy.as_deref(),
        Some(
            "Sandhill sets up a block for OmicVerse’s known location lookup and usage report in every Python session it starts."
        )
    );
    assert_eq!(words.verb, "Make");
    // Linux: the download only.
    let words = review_words(&plan(NewRuntime::GuidedOmicverse, linux()));
    assert_eq!(
        words.size.as_deref(),
        Some("About 418 MB to download · 38.4 GB free")
    );
}

#[test]
fn the_repair_review_says_where_and_repairs() {
    let words = review_words(&plan(NewRuntime::GuidedOmicverseRepair, mac()));
    assert_eq!(
        words.what,
        "Repair sandhill-omicverse in /Users/lab/miniforge3/envs/sandhill-omicverse."
    );
    assert_eq!(
        words.why.as_deref(),
        Some(
            "Restore the exact package versions Sandhill tested for the guided single-cell analysis in Python."
        )
    );
    assert_eq!(words.verb, "Repair");
    assert_eq!(words.command.lines().count(), 2);
}

fn item(name: &str, detail: &str, warn: bool) -> Item {
    Item {
        name: name.into(),
        detail: detail.into(),
        warn,
    }
}

#[test]
fn the_made_card_lists_the_pinned_versions() {
    let ready = answer(
        pin(GuidedPythonPinState::Ready, Some("sandhill-omicverse")),
        vec![],
    );
    assert_eq!(
        pin_status(&ready.pin.pinned),
        ("Ready for single-cell in Python".into(), false)
    );
    let guided = pin_guided(&ready.pin);
    assert_eq!(
        guided.title,
        "Single-cell in Python, guided (OmicVerse 2.4.3)"
    );
    assert_eq!(guided.mark, Mark::Done);
    assert!(guided.open);
    assert_eq!(
        guided.items,
        [
            item("omicverse 2.4.3", "PyPI, with its scanpy extra", false),
            item("pyscdblfinder 0.3.2", "PyPI", false),
            item("pydeseq2 0.7.0", "PyPI", false),
            item("Python 3.12.16", "conda-forge", false),
        ]
    );
    // The rest of the list, under Show All.
    assert_eq!(
        guided.rest,
        [
            item("anndata 0.13.4", "conda-forge", false),
            item("scipy 1.18.1", "conda-forge", false),
        ]
    );
}

#[test]
fn needs_attention_lists_what_differs() {
    let mut pinned = pin(
        GuidedPythonPinState::NeedsAttention,
        Some("sandhill-omicverse"),
    );
    pinned.problems = vec![
        GuidedPythonPinProblem {
            package: "omicverse".into(),
            expected: "2.4.3".into(),
            installed: Some("2.4.1".into()),
            expected_build: None,
            installed_build: None,
        },
        GuidedPythonPinProblem {
            package: "scipy".into(),
            expected: "1.18.1".into(),
            installed: None,
            expected_build: Some("py312hc6ebad4_4".into()),
            installed_build: None,
        },
        GuidedPythonPinProblem {
            package: "numpy".into(),
            expected: "2.5.5".into(),
            installed: Some("2.5.5".into()),
            expected_build: Some("py312h5b140a5_1".into()),
            installed_build: Some("py312h5b140a5_0".into()),
        },
    ];
    assert_eq!(
        pin_status(&pinned),
        (
            "Needs repair: 3 packages differ from Sandhill's tested list".into(),
            true
        )
    );
    assert_eq!(
        check_line(&pinned),
        "3 packages differ from Sandhill's tested list."
    );
    let differs = answer(pinned, vec![]);
    let guided = pin_guided(&differs.pin);
    assert_eq!(guided.mark, Mark::Warn);
    assert_eq!(
        guided.items,
        [
            item(
                "omicverse",
                "2.4.1 installed · Sandhill's list has 2.4.3",
                true
            ),
            item("scipy", "Not installed · Sandhill's list has 1.18.1", true),
            item(
                "numpy",
                "2.5.5 (py312h5b140a5_0) installed · Sandhill's list has 2.5.5 (py312h5b140a5_1)",
                true
            ),
        ]
    );
    // One package, and the matching list Check and Repair finds.
    let mut one = pin(
        GuidedPythonPinState::NeedsAttention,
        Some("sandhill-omicverse"),
    );
    one.problems = differs.pin.pinned.problems[..1].to_vec();
    assert_eq!(
        pin_status(&one).0,
        "Needs repair: 1 package differs from Sandhill's tested list"
    );
    assert_eq!(
        check_line(&pin(
            GuidedPythonPinState::Ready,
            Some("sandhill-omicverse")
        )),
        "Matches Sandhill's tested list."
    );
}

#[test]
fn a_persons_own_omicverse_runs_with_a_note() {
    let own = kernel(
        "omicverse",
        Some("2.4.1"),
        GuidedOmicverseCompatibility::Untested,
        &["pyscdblfinder"],
        &[("pydeseq2", "0.5.2"), ("scanpy", "1.11.0")],
    );
    assert_eq!(
        own_status(&own),
        Some((
            "Ready for notebooks and single-cell in Python, with a note".into(),
            false
        ))
    );
    let guided = own_guided(&own, "2.4.3").unwrap();
    assert_eq!(guided.title, "Single-cell in Python, guided");
    assert_eq!(guided.mark, Mark::Done);
    assert_eq!(
        guided.items,
        [
            item(
                "omicverse 2.4.1",
                "yours · tested with 2.4.3: runs, and every result says which version ran",
                false
            ),
            item(
                "pyscdblfinder",
                "Not installed · the Quality check needs it to find doublets",
                true
            ),
            item("pydeseq2 0.5.2", "yours", false),
        ]
    );
    // The tested version: no note.
    let tested = kernel(
        "ov",
        Some("2.4.3"),
        GuidedOmicverseCompatibility::Tested,
        &[],
        &[("pyscdblfinder", "0.3.2"), ("pydeseq2", "0.7.0")],
    );
    assert_eq!(
        own_status(&tested).unwrap().0,
        "Ready for notebooks and single-cell in Python"
    );
    assert_eq!(
        own_guided(&tested, "2.4.3").unwrap().items[0],
        item(
            "omicverse 2.4.3",
            "yours · the version Sandhill tested",
            false
        )
    );
    // Missing something every step reads: named, and the card keeps its
    // own line.
    let lacking = kernel(
        "ov",
        Some("2.4.1"),
        GuidedOmicverseCompatibility::Untested,
        &["scanpy"],
        &[],
    );
    assert_eq!(own_status(&lacking), None);
    let guided = own_guided(&lacking, "2.4.3").unwrap();
    assert_eq!(guided.mark, Mark::Warn);
    assert_eq!(guided.items[1], item("scanpy", "Not installed", true));
}

#[test]
fn an_old_omicverse_is_refused_on_its_card() {
    let old = kernel(
        "omicverse",
        Some("2.3.2"),
        GuidedOmicverseCompatibility::TooOld,
        &[],
        &[("pyscdblfinder", "0.3.2"), ("pydeseq2", "0.5.2")],
    );
    assert_eq!(
        own_status(&old),
        Some((
            "OmicVerse 2.3.2 is older than the guided analysis needs (2.4 or newer)".into(),
            true
        ))
    );
    let guided = own_guided(&old, "2.4.3").unwrap();
    assert_eq!(guided.mark, Mark::Warn);
    assert_eq!(
        guided.items[0],
        item(
            "omicverse 2.3.2",
            "yours · older than 2.4.0, whose defaults changed: refused",
            true
        )
    );
}

#[test]
fn a_wrapper_is_read_only_when_it_runs() {
    let wrapper = kernel(
        "wrapped",
        None,
        GuidedOmicverseCompatibility::Unchecked,
        &[],
        &[],
    );
    assert_eq!(own_status(&wrapper), None);
    let guided = own_guided(&wrapper, "2.4.3").unwrap();
    assert_eq!(guided.mark, Mark::Nothing);
    assert_eq!(
        guided.items,
        [item(
            "omicverse",
            "Not checked · its version is known once the guided analysis runs in it",
            false
        )]
    );
    // Without OmicVerse there is no row.
    let none = kernel(
        "plain",
        None,
        GuidedOmicverseCompatibility::Missing,
        &["omicverse"],
        &[],
    );
    assert_eq!(own_guided(&none, "2.4.3"), None);
}

#[test]
fn the_lines_after_ready_for_read_as_drawn() {
    assert_eq!(
        PINNED_LINE,
        "Pinned by Sandhill: these versions move only after Sandhill's tests pass with the new ones, and you see what changed."
    );
    assert_eq!(
        OWN_LINE,
        "Sandhill never changes this environment; the guided analysis asks before it would."
    );
}

#[test]
fn the_single_cell_in_python_kit_points_to_the_guided_environment() {
    let line = |id: &str| {
        let kit = KITS.iter().find(|kit| kit.id == id).unwrap();
        super::super::environment::kit_line(kit)
    };
    assert_eq!(
        line("singlecell-python"),
        Some(
            "The guided single-cell analysis in Python uses its own environment, sandhill-omicverse, made when you start one."
        )
    );
    // The kit itself stays Scanpy for notebooks.
    let kit = KITS
        .iter()
        .find(|kit| kit.id == "singlecell-python")
        .unwrap();
    assert_eq!(kit.about, "Scanpy, clustering, joining batches, plots.");
    for id in ["bulk", "singlecell-r", "plots", "pathways"] {
        assert_eq!(line(id), None, "{id}");
    }
}

fn card(language: &str, kernel: Option<&str>, folder: &str) -> EnvCard {
    serde_json::from_value(serde_json::json!({
        "id": format!("{language}:{folder}"), "language": language,
        "name": "Python 3.12 (x)", "kind": "conda", "program": "/x/bin/python",
        "folder": folder, "status": "Ready", "kernel": kernel,
    }))
    .unwrap()
}

#[test]
fn the_pins_card_is_found_by_kernel_or_folder() {
    let made = pin(GuidedPythonPinState::Ready, Some("sandhill-omicverse"));
    let folder = "/Users/lab/miniforge3/envs/sandhill-omicverse";
    assert!(is_pin_card(
        &card("python", Some("sandhill-omicverse"), "/elsewhere"),
        &made
    ));
    assert!(is_pin_card(
        &card("python", None, &format!("{folder}/")),
        &made
    ));
    assert!(!is_pin_card(
        &card("python", Some("omicverse"), "/opt/ov"),
        &made
    ));
    assert!(!is_pin_card(&card("r", None, folder), &made));
    // Not made: no card is it.
    assert!(!is_pin_card(
        &card("python", None, folder),
        &pin(GuidedPythonPinState::NotMade, None)
    ));
}

#[test]
fn only_kernels_with_omicverse_or_unread_are_asked_about() {
    let found: QuickReadiness = serde_json::from_value(serde_json::json!({
        "packages": [],
        "python": {"omicverse_privacy": {
            "omicverse": "not_reviewed",
            "wrapped": "protection_not_confirmed",
            "plain": "not_installed",
            "sandhill-omicverse": "reviewed",
        }},
    }))
    .unwrap();
    let cards = [
        card("python", Some("omicverse"), "/a"),
        card("python", Some("wrapped"), "/b"),
        card("python", Some("plain"), "/c"),
        card("python", Some("unlisted"), "/d"),
        card("python", Some("sandhill-omicverse"), "/e"),
        card("python", None, "/f"),
        card("r", Some("ir"), "/g"),
    ];
    assert_eq!(
        kernels_to_ask(&cards, &found, Some("sandhill-omicverse")),
        ["omicverse", "wrapped"]
    );
}

#[test]
fn r_is_ready_for_single_cell_with_its_packages() {
    let found = |seurat: Option<&str>| -> QuickReadiness {
        serde_json::from_value(serde_json::json!({
            "r": {"path": "/r", "version": "4.6.2", "new_enough": true},
            "kernel": "ir",
            "packages": [
                {"name": "Seurat", "source": {"from": "cran"}, "tool": "single_cell", "version": seurat},
                {"name": "scop", "source": {"from": "cran"}, "tool": "single_cell", "version": "0.8.0"},
                {"name": "ggplot2", "source": {"from": "cran"}, "tool": "plot", "version": null},
            ],
        }))
        .unwrap()
    };
    assert!(r_single_cell_ready(&found(Some("5.3.0"))));
    assert!(!r_single_cell_ready(&found(None)));
    let mut no_kernel = found(Some("5.3.0"));
    no_kernel.kernel = None;
    assert!(!r_single_cell_ready(&no_kernel));
}

/// The review as drawn ("Before anything installs"): both commands, the
/// privacy line, Cancel and Make (or Repair); a refusal says why, with no
/// verb; the rest of the list shows on Show All. Nothing runs here.
mod review_view {
    use std::rc::Rc;
    use std::time::Duration;

    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use sandhill_proto::NewRuntime;

    use super::super::super::super::install_confirm::Actions;
    use super::super::review;
    use super::{mac, plan};

    #[component]
    fn Reviews() -> impl IntoElement {
        let actions = Actions {
            cancel: Rc::new(|| {}),
            run: Rc::new(|| {}),
            space: Rc::new(|| {}),
            pick: Rc::new(|_, _| {}),
        };
        let mut refused = plan(NewRuntime::GuidedOmicverse, mac());
        refused.command.clear();
        refused.refused = Some("sandhill-omicverse already exists on this computer.".into());
        view()
            .child(view().test_id("make").child(review(
                &plan(NewRuntime::GuidedOmicverse, mac()),
                &actions,
                signal(false),
            )))
            .child(view().test_id("repair").child(review(
                &plan(NewRuntime::GuidedOmicverseRepair, mac()),
                &actions,
                signal(false),
            )))
            .child(
                view()
                    .test_id("refused")
                    .child(review(&refused, &actions, signal(false))),
            )
    }

    #[test]
    fn the_review_shows_both_commands_and_its_verb() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Reviews>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1100.0), px(1600.0));
        let mut app = Headless::start(config).unwrap();
        let limit = Duration::from_secs(5);
        app.wait_for_within(
            "id:make >> text:Why: the guided single-cell analysis in Python.",
            limit,
        )
        .unwrap();
        for words in [
            "/mamba create -y …/",
            "/-m pip …/",
            "/^Sandhill sets up a block for OmicVerse’s known location lookup/",
            "About 342 MB to download · 38.4 GB free · about 1 minute",
            "omicverse 2.4.3",
            "PyPI, with its scanpy extra",
        ] {
            assert!(
                app.screen()
                    .matches(&format!("id:make >> text:{words}"))
                    .unwrap(),
                "{words}"
            );
        }
        assert!(
            app.screen()
                .matches("id:make >> id:install-run >> text:Make")
                .unwrap()
        );
        assert!(
            app.screen()
                .matches("id:repair >> id:install-run >> text:Repair")
                .unwrap()
        );
        // Refused: why, and no verb.
        assert!(
            app.screen()
                .matches("id:refused >> text:sandhill-omicverse already exists on this computer.")
                .unwrap()
        );
        assert!(
            !app.screen()
                .matches("id:refused >> id:install-run")
                .unwrap()
        );
        // Show All shows the rest of Sandhill's list.
        assert!(
            !app.screen()
                .matches("id:make >> text:anndata 0.13.4")
                .unwrap()
        );
        app.press("id:make >> id:omicverse-show-all").unwrap();
        app.wait_for_within("id:make >> text:anndata 0.13.4", limit)
            .unwrap();
    }
}

#[test]
fn the_sccoda_add_on_is_offered_on_the_pin_sandhill_made() {
    use sandhill_proto::GuidedScCodaState::*;
    let mut made = pin(
        GuidedPythonPinState::Ready,
        Some("conda-env-sandhill-omicverse-py"),
    );
    made.sccoda = NotInstalled;
    assert_eq!(
        sccoda_line(&made),
        Some((
            "Optional: tests whether cell type shares changed between conditions in the guided analysis. sandhill-omicverse's versions stay as they are.",
            false,
            true
        ))
    );
    // Not Sandhill's own environment: nothing to offer.
    made.can_repair = false;
    assert_eq!(sccoda_line(&made), None);
    made.can_repair = true;
    made.sccoda = Ready;
    assert_eq!(
        sccoda_line(&made),
        Some((
            "Added: Compare conditions tests whether cell type shares changed.",
            false,
            false
        ))
    );
    // Differing: Check and Repair covers it, in the warn colour.
    made.sccoda = NeedsAttention;
    assert_eq!(
        sccoda_line(&made),
        Some((
            "It differs from Sandhill's tested list: Check and Repair restores it.",
            true,
            false
        ))
    );
    made.sccoda = Unavailable;
    assert_eq!(sccoda_line(&made), None);
}

#[test]
fn the_sccoda_review_says_what_it_adds_with_its_measured_size() {
    // The Mac's measured add-on (2026-11-27): 72,677,940 bytes to
    // download, 360,235,008 on disk, 20 seconds.
    let mut plan = plan(
        NewRuntime::GuidedOmicverseScCoda,
        GuidedPythonMeasurements {
            download_bytes: 72_677_940,
            installed_bytes: Some(360_235_008),
            install_seconds: Some(20),
        },
    );
    if let Some(details) = plan.details.as_mut() {
        details.reason = "Add scCODA with pertpy and CPU JAX to test changes in cell-type shares. The existing sandhill-omicverse versions stay as they are.".into();
        details.packages = vec![
            package("blitzgsea", "1.3.40", "conda-forge", "blitzgsea=1.3.40"),
            package("pertpy", "1.4.0", "PyPI", "pertpy==1.4.0"),
            package("jax", "0.12.1", "PyPI", "jax==0.12.1"),
        ];
    }
    let words = review_words(&plan);
    assert_eq!(
        words.what,
        "Add scCODA to sandhill-omicverse in /Users/lab/miniforge3/envs/sandhill-omicverse."
    );
    assert_eq!(
        words.why.as_deref(),
        Some(
            "Add scCODA with pertpy and CPU JAX to test changes in cell-type shares. The existing sandhill-omicverse versions stay as they are."
        )
    );
    assert_eq!(
        words.size.as_deref(),
        Some(
            format!(
                "About {} to download · 38.4 GB free · about 1 minute",
                crate::units::file_size(72_677_940)
            )
            .as_str()
        )
    );
    assert_eq!(
        words.tool.as_deref(),
        Some(
            "Tool: mamba for what conda-forge has at these versions, then pip for pertpy, JAX and the rest."
        )
    );
    assert_eq!(words.command.lines().count(), 2);
    assert_eq!(words.verb, "Add");
    // pertpy and JAX first, the rest under Show All.
    let (first, rest) = lists(&plan.details.as_ref().unwrap().packages, SCCODA_FIRST);
    assert_eq!(
        first.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        ["pertpy 1.4.0", "jax 0.12.1"]
    );
    assert_eq!(rest.len(), 1);
}
