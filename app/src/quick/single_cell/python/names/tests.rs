//! Name the clusters' words, against `python_names.py`, the background
//! program's SCSA plan (`crates/daemon/src/quick/scsa.rs`) and the drawing.

use sandhill_proto::{
    GuidedStatus, GuidedStep, GuidedStepId, ScClusterName, ScsaDatabaseState, ScsaDownloadPlan,
};
use serde_json::json;

use super::*;

fn plan(state: ScsaDatabaseState) -> ScsaDownloadPlan {
    ScsaDownloadPlan {
        state,
        what: "SCSA marker database for human and mouse".into(),
        reason: match state {
            ScsaDatabaseState::Missing => {
                "SCSA needs its marker database once. It works offline afterwards."
            }
            ScsaDatabaseState::Ready => "SCSA’s marker database is ready. It works offline.",
            ScsaDatabaseState::Invalid => {
                "The local SCSA database is incomplete or different from Sandhill’s copy. Download the checked copy to use SCSA offline."
            }
        }
        .into(),
        file: "/Users/someone/lab/PBMC3k/results/genesets/scsa/pySCSA_2023_v2_plus.db".into(),
        source: "https://stacks.stanford.edu/file/cv694yk7414/pySCSA_2023_v2_plus.db".into(),
        bytes: 14_772_644,
        sha256: "a41d04e6cb54e8ce8389c8854b7b6862d83463535157fec3058ca5f255020c5a".into(),
        free_mb: Some(41_234),
        refused: None,
    }
}

#[test]
fn each_suggestion_says_where_it_comes_from_and_waits_for_use() {
    // As sc_suggest_scsa returns them.
    let facts = json!({"suggestions": [
        {"cluster": "1", "name": "Monocyte", "score": 14.1369, "markers": ["LYZ", "S100A9"], "source": "scsa"},
        {"cluster": "7", "name": "B cell", "score": 10.894, "markers": [], "source": "scsa"},
    ], "species": "human", "database": "results/genesets/scsa/pySCSA_2023_v2_plus.db"});
    let found = scsa_suggestions(&facts);
    assert_eq!(found.len(), 2);
    assert_eq!(
        scsa_line(&found[0]),
        "SCSA suggests Monocyte (score 14.14), from LYZ, S100A9"
    );
    // No supporting genes: just the name and score.
    assert_eq!(scsa_line(&found[1]), "SCSA suggests B cell (score 10.89)");
    assert!(scsa_suggestions(&json!({})).is_empty());
    // The AI helper's, as R words it.
    assert_eq!(
        ai_line(&ScClusterName {
            cluster: "1".into(),
            name: "CD4 T naive".into(),
            markers: vec!["CCR7".into(), "LEF1".into()],
        }),
        "AI suggests CD4 T naive, from CCR7, LEF1"
    );
}

#[test]
fn the_database_line_and_review_give_its_real_size_and_where_it_goes() {
    // Missing: the drawn line with the real size (the drawing's 12 MB was a
    // placeholder).
    assert_eq!(
        database_line(&plan(ScsaDatabaseState::Missing)).as_deref(),
        Some(
            "SCSA needs its marker database once: about 14.8 MB, kept in results/genesets/scsa so it works offline afterwards."
        )
    );
    // Damaged: the background program's words; ready: nothing.
    assert_eq!(
        database_line(&plan(ScsaDatabaseState::Invalid)).as_deref(),
        Some(
            "The local SCSA database is incomplete or different from Sandhill’s copy. Download the checked copy to use SCSA offline."
        )
    );
    assert_eq!(database_line(&plan(ScsaDatabaseState::Ready)), None);

    // The review: what and where (inside the analysis, never the home
    // folder), why, the size and free space, and the source.
    assert_eq!(
        database_review(
            &plan(ScsaDatabaseState::Missing),
            Some("/Users/someone/lab/PBMC3k")
        ),
        [
            "Download the SCSA marker database for human and mouse into results/genesets/scsa.",
            "SCSA needs its marker database once. It works offline afterwards.",
            "14.8 MB to download · 41.2 GB free",
            "From https://stacks.stanford.edu/file/cv694yk7414/pySCSA_2023_v2_plus.db",
        ]
    );
    let mut refused = plan(ScsaDatabaseState::Missing);
    refused.refused = Some("Only 8 MB is free on this disk; 15 MB is needed.".into());
    assert_eq!(
        refused.refused(),
        Some("Only 8 MB is free on this disk; 15 MB is needed.")
    );
    assert!(!refused.ready());
    assert!(plan(ScsaDatabaseState::Ready).ready());
}

#[test]
fn the_rail_says_how_many_clusters_are_named() {
    let names = GuidedStep {
        status: GuidedStatus::Done,
        facts: json!({"names": [
            {"cluster": "1", "name": "Monocyte", "cells": 580, "markers": ["LYZ"]},
            {"cluster": "2", "name": "Unknown", "cells": 400, "markers": []},
            {"cluster": "3", "name": "B cell", "cells": 335, "markers": []},
        ], "named": 2, "unknown": 1}),
        ..GuidedStep::new(GuidedStepId::Names)
    };
    assert_eq!(
        super::super::step_summary(&names, None, "what each cluster may be"),
        "2 of 3 named"
    );
}
