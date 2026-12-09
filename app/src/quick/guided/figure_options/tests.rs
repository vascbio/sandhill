use sandhill_proto::{
    GuidedAnalysis, GuidedFigure, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep,
    GuidedStepId, QuickColourScheme, QuickColours, QuickComparison, QuickFigure, QuickPlot,
    QuickRequest, QuickSettings,
};

use super::view::{look_alike_line, set_colour};
use super::*;

fn settings(table_method: &str, higher: &str) -> QuickSettings {
    let _ = table_method;
    QuickSettings {
        gene: Some("gene_id".into()),
        mean: Some("baseMean".into()),
        comparison: Some(QuickComparison {
            higher: higher.into(),
            lower: "Vehicle".into(),
        }),
        ..Default::default()
    }
}

fn plot(plot: QuickPlot, table: &str, higher: &str) -> QuickRequest {
    QuickRequest::Plot {
        plot,
        table: table.into(),
        settings: Box::new(settings(table, higher)),
        output: None,
    }
}

fn figure(plot: QuickPlot, table: &str, name: &str, label: &str) -> GuidedFigure {
    GuidedFigure {
        file: format!("results/figures/find-changed-genes-{name}.png"),
        label: label.into(),
        plot: Some(plot),
        table: Some(table.into()),
    }
}

/// Find changed genes done for R1881 and DHT against Vehicle, with its
/// counts and sentence, and the Report written.
fn analysis() -> GuidedAnalysis {
    let mut changed = GuidedStep::new(GuidedStepId::Changed);
    changed.status = GuidedStatus::Done;
    changed.sentence = Some("R1881 vs Vehicle: 634 higher and 421 lower.".into());
    changed.facts = serde_json::json!({"comparisons": [{"table": "t_r1881", "counts": {"up": 634, "down": 421}}]});
    let mut figures = Vec::new();
    for (table, higher, slug) in [("t_r1881", "R1881", "r1881"), ("t_dht", "DHT", "dht")] {
        for (kind, name, label) in [
            (QuickPlot::Volcano, "volcano", "Volcano"),
            (QuickPlot::Ma, "ma", "MA plot"),
            (QuickPlot::ResultsHeatmap, "heatmap", "Heatmap"),
        ] {
            changed.requests.push(plot(kind, table, higher));
            figures.push(figure(
                kind,
                table,
                &format!("{name}-{slug}-vs-vehicle"),
                label,
            ));
        }
    }
    changed.set_figures(figures);
    let mut report = GuidedStep::new(GuidedStepId::Report);
    report.status = GuidedStatus::Done;
    GuidedAnalysis {
        version: 1,
        kind: GuidedKind::BulkRnaseq,
        language: GuidedLanguage::R,
        name: "Prostate".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: vec![changed, report],
        report_file: None,
        report_sha256: None,
        design: None,
        figure_colours: None,
    }
}

fn panel(analysis: &GuidedAnalysis, plot: QuickPlot, table: &str) -> Panel {
    let file = step(analysis, GuidedStepId::Changed)
        .unwrap()
        .figures
        .iter()
        .find(|f| f.plot == Some(plot) && f.table.as_deref() == Some(table))
        .unwrap()
        .file
        .clone();
    let (_, request) = figure_request(analysis, GuidedStepId::Changed, &file).unwrap();
    let QuickRequest::Plot { settings, .. } = request else {
        unreachable!()
    };
    Panel {
        opened: 1,
        step: GuidedStepId::Changed,
        plot,
        table: table.into(),
        file,
        label: "Volcano".into(),
        comparison: Some("R1881 vs Vehicle".into()),
        settings: (**settings).clone(),
        figure: QuickFigure::drawn(plot, settings),
        colours: QuickColours::sandhill(),
        kept_colours: QuickColours::sandhill(),
        preview: Some("data:image/png;base64,".into()),
        generation: 1,
        drawn: Some(1),
        drawing: None,
        waiting: false,
        note: None,
        not_found: Vec::new(),
        no_changed: Vec::new(),
        same_for_all: false,
        keep_asked: false,
        keeping: false,
        other_colour: None,
    }
}

fn recorded(analysis: &GuidedAnalysis, plot: QuickPlot, table: &str) -> QuickSettings {
    step(analysis, GuidedStepId::Changed)
        .unwrap()
        .requests
        .iter()
        .find_map(|r| match r {
            QuickRequest::Plot {
                plot: p,
                table: t,
                settings,
                ..
            } if *p == plot && t == table => Some((**settings).clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn keep_replaces_one_figure_and_leaves_the_rest() {
    let mut analysis = analysis();
    let before = analysis.clone();
    assert_eq!(
        figure_has_options(
            &analysis,
            GuidedStepId::Changed,
            &panel(&analysis, QuickPlot::Volcano, "t_r1881").file
        ),
        Some(false)
    );
    let mut p = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    p.figure.labelled = Some(5);
    p.figure.label_genes = vec!["TMPRSS2".into()];
    let file = p.file.clone();
    apply_keep(&mut analysis, &p, &file);
    let changed = step(&analysis, GuidedStepId::Changed).unwrap();
    let was = step(&before, GuidedStepId::Changed).unwrap();
    // The one request records its options and colours…
    let kept = recorded(&analysis, QuickPlot::Volcano, "t_r1881");
    assert_eq!(kept.figure.as_ref().unwrap().labelled, Some(5));
    assert_eq!(kept.colours, Some(QuickColours::sandhill()));
    assert_eq!(
        figure_has_options(&analysis, GuidedStepId::Changed, &file),
        Some(true)
    );
    // …and nothing else changes: the other requests, the figures, the
    // counts and the sentence.
    let others = |s: &GuidedStep| -> Vec<QuickRequest> {
        s.requests
            .iter()
            .filter(|r| !sandhill_proto::draws(r, QuickPlot::Volcano, "t_r1881", ""))
            .cloned()
            .collect()
    };
    assert_eq!(others(changed), others(was));
    assert_eq!(changed.figures, was.figures);
    assert_eq!(changed.outputs, was.outputs);
    assert_eq!(changed.facts, was.facts);
    assert_eq!(changed.sentence, was.sentence);
    assert_eq!(changed.status, GuidedStatus::Done);
    // Sandhill's colours kept: the project still has none of its own.
    assert_eq!(analysis.figure_colours, None);
    assert_eq!(
        step(&analysis, GuidedStepId::Report).unwrap().status,
        GuidedStatus::OutOfDate
    );
}

#[test]
fn new_colours_draw_the_steps_other_figures_again() {
    let mut analysis = analysis();
    let mut p = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    p.colours = QuickColours::colour_blind();
    let file = p.file.clone();
    apply_keep(&mut analysis, &p, &file);
    assert_eq!(analysis.figure_colours, Some(QuickColours::colour_blind()));
    let again = redraws(&analysis, &p);
    // The five other figures, each in the new colours, its options as they were.
    assert_eq!(again.len(), 5);
    for (id, request) in &again {
        assert_eq!(*id, GuidedStepId::Changed);
        let QuickRequest::Plot { settings, .. } = request else {
            unreachable!()
        };
        assert_eq!(settings.colours, Some(QuickColours::colour_blind()));
        assert_eq!(settings.figure, None);
    }
    // The same colours again: nothing to draw.
    p.kept_colours = p.colours.clone();
    assert!(redraws(&analysis, &p).is_empty());
}

#[test]
fn the_same_options_for_every_volcano_keep_each_ones_group_names() {
    let analysis = analysis();
    let mut p = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    p.same_for_all = true;
    p.figure.fold_change_limit = Some(6.0);
    p.figure.group_titles = Some(("R1881 10 nM".into(), "Vehicle".into()));
    let again = redraws(&analysis, &p);
    assert_eq!(again.len(), 1);
    let QuickRequest::Plot {
        table, settings, ..
    } = &again[0].1
    else {
        unreachable!()
    };
    assert_eq!(table, "t_dht");
    let figure = settings.figure.as_ref().unwrap();
    assert_eq!(figure.fold_change_limit, Some(6.0));
    // DHT's volcano keeps its own names above it.
    assert_eq!(figure.group_titles, None);
    assert_eq!(
        QuickFigure::drawn(QuickPlot::Volcano, settings).group_titles,
        Some(("DHT".into(), "Vehicle".into()))
    );
}

#[test]
fn options_carry_over_when_the_method_changes() {
    let mut earlier = vec![plot(
        QuickPlot::Volcano,
        "counts_deseq2_R1881_vs_Vehicle",
        "R1881",
    )];
    if let QuickRequest::Plot { settings, .. } = &mut earlier[0] {
        settings.figure = Some(QuickFigure {
            labelled: Some(20),
            ..Default::default()
        });
    }
    let mut fresh = vec![
        plot(QuickPlot::Volcano, "counts_edger_R1881_vs_Vehicle", "R1881"),
        plot(QuickPlot::Volcano, "counts_edger_DHT_vs_Vehicle", "DHT"),
        plot(
            QuickPlot::TopGenes,
            "counts_edger_R1881_vs_Vehicle",
            "R1881",
        ),
    ];
    let colours = QuickColours::colour_blind();
    carry_options(&earlier, &mut fresh, Some(&colours));
    let get = |r: &QuickRequest| match r {
        QuickRequest::Plot { settings, .. } => (**settings).clone(),
        _ => unreachable!(),
    };
    // Matched by kind and comparison, never by the table's name.
    assert_eq!(get(&fresh[0]).figure.unwrap().labelled, Some(20));
    assert_eq!(get(&fresh[0]).colours, Some(colours.clone()));
    // Another comparison has none of its own; it takes the colours.
    assert_eq!(get(&fresh[1]).figure, None);
    assert_eq!(get(&fresh[1]).colours, Some(colours));
    // A table, not a figure: nothing.
    assert_eq!(get(&fresh[2]).colours, None);
}

#[test]
fn a_figure_without_options_has_no_button() {
    let mut analysis = analysis();
    let changed = step_mut(&mut analysis, GuidedStepId::Changed).unwrap();
    changed.figures.push(GuidedFigure {
        file: "results/figures/read-pairs.png".into(),
        label: "Read pairs".into(),
        plot: None,
        table: None,
    });
    assert_eq!(
        figure_has_options(
            &analysis,
            GuidedStepId::Changed,
            "results/figures/read-pairs.png"
        ),
        None
    );
    analysis.kind = GuidedKind::SingleCell;
    let volcano = panel(&analysis, QuickPlot::Volcano, "t_r1881").file;
    assert_eq!(
        figure_has_options(&analysis, GuidedStepId::Changed, &volcano),
        None
    );
}

#[test]
fn the_colour_line_warns_only_for_colours_picked_by_hand() {
    let groups: Vec<String> = ["Vehicle", "R1881", "DHT"].map(String::from).to_vec();
    // Sandhill's own colours never warn (Q873), even its light red and
    // grey or NPG's teal and salmon, and the colour-blind safe ones don't.
    for colours in [QuickColours::sandhill(), QuickColours::colour_blind()] {
        for plot in [QuickPlot::Volcano, QuickPlot::Ma, QuickPlot::Pca] {
            assert_eq!(look_alike_line(plot, &colours, &groups), None);
        }
    }
    // Your own: green for higher and red for lower, picked by hand.
    let mut own = QuickColours::sandhill();
    set_colour(&mut own, Swatch::Higher, "#2CA02C", &groups);
    set_colour(&mut own, Swatch::Lower, "#D62728", &groups);
    assert_eq!(
        look_alike_line(QuickPlot::Ma, &own, &groups).as_deref(),
        Some("Green and red look alike to some colour-blind readers.")
    );
    // Pinned NPG colours are still presets when a different swatch is edited.
    let mut own = QuickColours::sandhill();
    let groups: Vec<String> = (1..=6).map(|n| format!("Group {n}")).collect();
    set_colour(&mut own, Swatch::Group(3), "#000000", &groups);
    assert_eq!(look_alike_line(QuickPlot::Pca, &own, &groups), None);
    // Moving NPG's brown next to its tomato red makes it a hand-picked colour.
    set_colour(&mut own, Swatch::Group(1), "#7E6148", &groups);
    assert_eq!(
        look_alike_line(QuickPlot::Pca, &own, &groups).as_deref(),
        Some("Tomato red and brown look alike to some colour-blind readers.")
    );
    assert_eq!(
        look_alike_line(QuickPlot::Pca, &QuickColours::colour_blind(), &groups),
        None
    );
}

#[test]
fn your_own_colour_brings_its_light_shade() {
    let mut colours = QuickColours::colour_blind();
    let groups: Vec<String> = ["Vehicle", "R1881"].map(String::from).to_vec();
    set_colour(&mut colours, Swatch::Higher, "#7B3294", &groups);
    assert_eq!(colours.scheme, QuickColourScheme::Own);
    assert_eq!(colours.higher, "#7B3294");
    assert_eq!(
        Some(colours.higher_light.clone()),
        sandhill_proto::light_shade("#7B3294")
    );
    assert_eq!(colours.lower, "#0072B2");
    set_colour(&mut colours, Swatch::Unchanged, "grey85", &groups);
    assert_eq!(colours.unchanged, "grey85");
    // The groups keep the colour-blind safe colours they showed…
    assert_eq!(colours.group("Vehicle", 0, groups.len()), "#0072B2");
    assert_eq!(colours.group("R1881", 1, groups.len()), "#D55E00");
    // …and one group takes its own.
    set_colour(&mut colours, Swatch::Group(1), "#7B3294", &groups);
    assert_eq!(colours.group("R1881", 1, groups.len()), "#7B3294");
    assert_eq!(colours.group("Vehicle", 0, groups.len()), "#0072B2");
}

#[test]
fn typed_limits_and_titles_read_as_automatic_when_empty() {
    assert_eq!(limit(""), None);
    assert_eq!(limit(" 4 "), Some(4.0));
    assert_eq!(limit("-2"), None);
    assert_eq!(limit("x"), None);
    assert_eq!(typed("  "), None);
    assert_eq!(typed(" Prostate "), Some("Prostate".into()));
}

#[test]
fn new_colours_draw_every_figure_with_options_in_the_project_again() {
    let mut analysis = analysis();
    // Quality check ran: its PCA and library sizes show the groups.
    let mut quality = GuidedStep::new(GuidedStepId::Quality);
    quality.status = GuidedStatus::Done;
    let mut groups = QuickSettings {
        groups: vec![
            ("Vehicle_1".into(), "Vehicle".into()),
            ("R1881_1".into(), "R1881".into()),
        ],
        group_levels: vec!["Vehicle".into(), "R1881".into()],
        ..Default::default()
    };
    groups.samples = vec!["Vehicle_1".into(), "R1881_1".into()];
    let mut figures = Vec::new();
    for (kind, name) in [
        (QuickPlot::Pca, "pca"),
        (QuickPlot::LibrarySizes, "library-sizes"),
    ] {
        quality.requests.push(QuickRequest::Plot {
            plot: kind,
            table: "counts".into(),
            settings: Box::new(groups.clone()),
            output: None,
        });
        figures.push(GuidedFigure {
            file: format!("results/figures/quality-check-{name}.png"),
            label: name.into(),
            plot: Some(kind),
            table: Some("counts".into()),
        });
    }
    quality.set_figures(figures);
    analysis.steps.insert(0, quality);
    let mut p = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    p.colours = QuickColours::colour_blind();
    let again = redraws(&analysis, &p);
    // The other five in Find changed genes and both in Quality check.
    assert_eq!(again.len(), 7);
    assert_eq!(
        again
            .iter()
            .filter(|(id, _)| *id == GuidedStepId::Quality)
            .count(),
        2
    );
    // The PCA's own options: the dots, names and title it offers.
    assert_eq!(
        sandhill_proto::group_names(&groups),
        vec!["Vehicle".to_string(), "R1881".to_string()]
    );
    let pca = QuickFigure::sandhill(QuickPlot::Pca, &groups);
    assert_eq!(pca.sample_names, Some(true));
    assert_eq!(pca.dots, Some(sandhill_proto::QuickDots::Medium));
    assert!(
        figure_has_options(
            &analysis,
            GuidedStepId::Quality,
            "results/figures/quality-check-pca.png"
        )
        .is_some()
    );
}

#[test]
fn keep_refuses_once_the_figure_was_made_anew() {
    let mut analysis = analysis();
    let p = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    assert!(still_current(&analysis, &p));
    // Options kept since don't count: only the request's own settings.
    let mut kept = analysis.clone();
    apply_keep(&mut kept, &p, &p.file.clone());
    assert!(still_current(&kept, &p));
    // New cutoffs.
    let changed = step_mut(&mut analysis, GuidedStepId::Changed).unwrap();
    for request in &mut changed.requests {
        if let QuickRequest::Plot { settings, .. } = request {
            settings.cutoffs.lfc = 2.0;
        }
    }
    assert!(!still_current(&analysis, &p));
    // The step ran again with another method: another table.
    let mut rerun = kept.clone();
    let changed = step_mut(&mut rerun, GuidedStepId::Changed).unwrap();
    changed.requests.clear();
    assert!(!still_current(&rerun, &p));
}
