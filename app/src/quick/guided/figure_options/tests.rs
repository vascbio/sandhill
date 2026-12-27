use sandhill_proto::{
    GuidedAnalysis, GuidedFigure, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep,
    GuidedStepId, ImageComparison, QpcrCompareSettings, QpcrPlotSettings, QuickColourScheme,
    QuickColours, QuickComparison, QuickFigure, QuickPlot, QuickRequest, QuickSettings,
};

use sandhill_daemon::quick::figure_choices::{apply_factors, apply_factors_all, carry_options};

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
        cutoffs: settings.cutoffs,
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
        unnamed: Vec::new(),
        no_changed: Vec::new(),
        same_for_all: false,
        keep_asked: false,
        preview_asked: false,
        keeping: false,
        other_colour: None,
        factors: Vec::new(),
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
fn label_cutoff_switch_survives_keep_and_running_again() {
    for plot in [QuickPlot::Volcano, QuickPlot::Ma] {
        let mut analysis = analysis();
        let mut p = panel(&analysis, plot, "t_r1881");
        assert!(p.only_beyond_cutoff());
        p.settings.label_beyond_threshold = Some(false);
        assert!(!p.only_beyond_cutoff());
        assert_eq!(p.drawn_settings().label_beyond_threshold, Some(false));
        apply_keep(&mut analysis, &p, &p.file);
        let kept = recorded(&analysis, plot, "t_r1881");
        assert_eq!(kept.label_beyond_threshold, Some(false));
        assert!(!panel(&analysis, plot, "t_r1881").only_beyond_cutoff());
        let previous = &step(&analysis, GuidedStepId::Changed).unwrap().requests;
        let mut again = [self::plot(plot, "new_table", "R1881")];
        carry_options(previous, &mut again, None);
        let QuickRequest::Plot { settings, .. } = &mut again[0] else {
            unreachable!()
        };
        use_current_label_rule(plot, settings);
        assert_eq!(settings.label_beyond_threshold, Some(false));
    }
}

#[test]
fn ma_gene_labels_start_at_ten_and_keep_the_names() {
    let mut analysis = analysis();
    let mut p = panel(&analysis, QuickPlot::Ma, "t_r1881");
    assert!(p.has(FigureOption::Labelled) && p.has(FigureOption::LabelGenes));
    assert_eq!(p.figure.labelled, Some(10));
    p.figure.labelled = Some(5);
    p.figure.label_genes = vec!["COL1A1".into()];
    apply_keep(&mut analysis, &p, &p.file);
    let kept = recorded(&analysis, QuickPlot::Ma, "t_r1881");
    assert_eq!(kept.label_beyond_threshold, Some(true));
    assert_eq!(kept.figure.unwrap(), p.figure);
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
    assert_eq!(kept.label_beyond_threshold, Some(true));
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

/// Quality check's PCA over six samples: treatment (the grouping, first)
/// and a made-up batch.
fn quality_factors() -> Vec<sandhill_proto::QuickFactor> {
    let samples = ["S1", "S2", "S3", "S4", "S5", "S6"];
    let factor = |name: &str, level: &dyn Fn(usize) -> &'static str| {
        sandhill_proto::QuickFactor::from_pairs(
            name.into(),
            samples
                .iter()
                .enumerate()
                .map(|(i, s)| (s.to_string(), level(i).to_string()))
                .collect(),
        )
    };
    vec![
        factor("treatment", &|i| {
            if i < 3 { "untreated" } else { "dexamethasone" }
        }),
        factor("batch", &|i| if i % 2 == 0 { "day 1" } else { "day 2" }),
    ]
}

fn pca_request(figure: Option<QuickFigure>) -> QuickRequest {
    let mut settings = QuickSettings {
        samples: ["S1", "S2", "S3", "S4", "S5", "S6"]
            .map(String::from)
            .to_vec(),
        figure,
        ..Default::default()
    };
    // As the step makes it: coloured by the grouping.
    apply_factors(&mut settings, &quality_factors());
    QuickRequest::Plot {
        plot: QuickPlot::Pca,
        table: "counts".into(),
        settings: Box::new(settings),
        output: None,
    }
}

fn settings_of(request: &QuickRequest) -> &QuickSettings {
    let QuickRequest::Plot { settings, .. } = request else {
        unreachable!()
    };
    settings
}

fn levels(pairs: &[(String, String)]) -> Vec<&str> {
    pairs.iter().map(|(_, level)| level.as_str()).collect()
}

/// Q1363: the PCA is coloured by the grouping unless Colour by… chose a
/// factor; Shape by… adds a second factor's shapes, none by default.
#[test]
fn quality_figures_are_coloured_by_the_grouping_or_the_factor_chosen() {
    let grouping = pca_request(None);
    let s = settings_of(&grouping);
    assert_eq!(s.group_name.as_deref(), Some("treatment"));
    assert_eq!(levels(&s.groups)[..2], ["untreated", "untreated"]);
    assert!(s.shapes.is_empty() && s.shape_name.is_none());

    let by_batch = pca_request(Some(QuickFigure {
        colour_by: Some("batch".into()),
        ..Default::default()
    }));
    let s = settings_of(&by_batch);
    assert_eq!(s.group_name.as_deref(), Some("batch"));
    assert_eq!(s.group_levels, ["day 1", "day 2"]);
    assert_eq!(levels(&s.groups)[..2], ["day 1", "day 2"]);

    let shaped = pca_request(Some(QuickFigure {
        shape_by: Some("batch".into()),
        ..Default::default()
    }));
    let s = settings_of(&shaped);
    assert_eq!(
        s.group_name.as_deref(),
        Some("treatment"),
        "the colour stays the grouping"
    );
    assert_eq!(s.shape_name.as_deref(), Some("batch"));
    assert_eq!(
        levels(&s.shapes),
        ["day 1", "day 2", "day 1", "day 2", "day 1", "day 2"]
    );
}

/// A factor chosen that the analysis no longer has (removed, or renamed):
/// the grouping's colours and one shape, and the panel names it.
#[test]
fn a_factor_gone_falls_back_to_the_grouping() {
    let gone = pca_request(Some(QuickFigure {
        colour_by: Some("donor".into()),
        shape_by: Some("lane".into()),
        ..Default::default()
    }));
    let s = settings_of(&gone);
    assert_eq!(s.group_name.as_deref(), Some("treatment"));
    assert!(s.shapes.is_empty());
    let analysis = analysis();
    let mut panel = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    panel.plot = QuickPlot::Pca;
    panel.settings = s.clone();
    panel.figure = s.figure.clone().unwrap();
    panel.factors = quality_factors();
    assert_eq!(panel.gone(), ["donor", "lane"]);
    assert_eq!(
        settings_of(&panel.request()).group_name.as_deref(),
        Some("treatment")
    );
    panel.figure.colour_by = Some("batch".into());
    panel.figure.shape_by = None;
    assert!(panel.gone().is_empty());
    assert_eq!(
        settings_of(&panel.request()).group_name.as_deref(),
        Some("batch")
    );
}

/// The choices are kept with the figure: Quality check run again makes
/// its requests fresh, coloured by the grouping, and they take the earlier
/// figure's choices and the factors' levels; the report's script reads
/// them from the recorded request.
#[test]
fn colour_and_shape_by_survive_a_run_again() {
    let earlier = vec![pca_request(Some(QuickFigure {
        colour_by: Some("batch".into()),
        shape_by: Some("treatment".into()),
        ..Default::default()
    }))];
    let mut fresh = vec![pca_request(None)];
    assert_eq!(
        settings_of(&fresh[0]).group_name.as_deref(),
        Some("treatment")
    );
    carry_options(&earlier, &mut fresh, None);
    apply_factors_all(&mut fresh, &quality_factors());
    let s = settings_of(&fresh[0]);
    assert_eq!(
        s.figure.as_ref().and_then(|f| f.colour_by.as_deref()),
        Some("batch")
    );
    assert_eq!(s.group_name.as_deref(), Some("batch"));
    assert_eq!(s.shape_name.as_deref(), Some("treatment"));
    assert_eq!(s, settings_of(&earlier[0]));
}

/// Keep records the choices with the figure, and the levels it was drawn
/// with, on the step's request: what the report's script writes.
#[test]
fn keep_records_colour_and_shape_by_with_the_figure() {
    let mut quality = GuidedStep::new(GuidedStepId::Quality);
    quality.status = GuidedStatus::Done;
    quality.requests.push(pca_request(None));
    quality.set_figures(vec![GuidedFigure {
        file: "results/figures/quality-check-pca.png".into(),
        label: "PCA".into(),
        plot: Some(QuickPlot::Pca),
        table: Some("counts".into()),
    }]);
    let mut analysis = analysis();
    analysis.steps.insert(0, quality);
    let request = pca_request(None);
    let mut panel = panel(&analysis, QuickPlot::Volcano, "t_r1881");
    panel.step = GuidedStepId::Quality;
    panel.plot = QuickPlot::Pca;
    panel.table = "counts".into();
    panel.label = "PCA".into();
    panel.comparison = None;
    panel.settings = settings_of(&request).clone();
    panel.factors = quality_factors();
    panel.figure.colour_by = Some("batch".into());
    panel.figure.shape_by = Some("treatment".into());
    apply_keep(
        &mut analysis,
        &panel,
        "results/figures/quality-check-pca.png",
    );
    let kept = step(&analysis, GuidedStepId::Quality).unwrap().requests[0].clone();
    let s = settings_of(&kept);
    assert_eq!(
        s.figure.as_ref().and_then(|f| f.shape_by.as_deref()),
        Some("treatment")
    );
    assert_eq!(s.group_name.as_deref(), Some("batch"));
    assert_eq!(s.shape_name.as_deref(), Some("treatment"));
}

/// A count table of the six samples, as Quality check reads it.
fn quality_card() -> sandhill_proto::QuickCard {
    use sandhill_proto::{Known, QuickCardTable, QuickTableKind, QuickValues};
    sandhill_proto::QuickCard {
        tables: vec![QuickCardTable {
            name: "counts".into(),
            file: "data/counts.tsv".into(),
            sheet: None,
            kind: Known::found(QuickTableKind::Counts),
            measure: None,
            gene: None,
            gene_ids: None,
            fc: None,
            padj: None,
            mean: None,
            mean_log: false,
            samples: Some(Known::found(
                ["S1", "S2", "S3", "S4", "S5", "S6"]
                    .map(String::from)
                    .to_vec(),
            )),
            values: Some(Known::found(QuickValues::Counts)),
            term: None,
            count: None,
            ratio: None,
            labels: None,
            differential: None,
            dates: 0,
            question: None,
        }],
        factors: Some(Known::told(quality_factors())),
        ..Default::default()
    }
}

/// With nothing chosen, the figure is the step's own: the settings
/// Quality check makes (`settings`, the step's grouping) come out the same.
#[test]
fn nothing_chosen_draws_the_steps_own_grouping() {
    let card = quality_card();
    let made = crate::quick::settings(&card, &card.tables[0], "");
    assert_eq!(made.group_name.as_deref(), Some("treatment"));
    let mut drawn = made.clone();
    apply_factors(&mut drawn, &quality_factors());
    assert_eq!(drawn, made);
}

/// The heatmap of changed genes keeps the step's grouping as its default,
/// even when the first factor of the analysis is different.
#[test]
fn a_figure_without_colour_by_keeps_its_groups() {
    let analysis = analysis();
    let mut panel = panel(&analysis, QuickPlot::ResultsHeatmap, "t_r1881");
    panel.settings.groups = vec![("S1".into(), "day 1".into()), ("S2".into(), "day 2".into())];
    panel.settings.group_name = Some("batch".into());
    panel.settings.samples = vec!["S1".into(), "S2".into()];
    panel.factors = quality_factors();
    let drawn = panel.request();
    assert_eq!(settings_of(&drawn).group_name.as_deref(), Some("batch"));
    assert_eq!(settings_of(&drawn).groups, panel.settings.groups);
}

#[test]
fn a_cutoff_draft_previews_locally_and_keeps_the_whole_steps_cutoffs_together() {
    for plot in [QuickPlot::Volcano, QuickPlot::Ma] {
        let original = analysis();
        let mut draft = original.clone();
        let mut p = panel(&original, plot, "t_r1881");
        let old = p.settings.cutoffs;
        p.cutoffs = sandhill_proto::QuickCutoffs {
            padj: 0.01,
            lfc: 1.5,
        };
        p.figure.labelled = Some(15);
        assert!(p.edits_cutoffs());
        assert!(still_current(&original, &p));
        assert_eq!(p.drawn_settings().cutoffs, p.cutoffs);
        assert_eq!(p.settings.cutoffs, old);

        super::prepare_cutoff_options(&mut draft, &p);
        let plots = super::super::recut(&mut draft, p.cutoffs);
        assert!(plots.len() > 1);
        assert!(plots.iter().any(|r| super::same_request(r, &p.request())));
        for request in &plots {
            let QuickRequest::Plot { settings, .. } = request else {
                panic!("A cutoff edit should only run plot requests");
            };
            assert_eq!(settings.cutoffs, p.cutoffs);
            if super::same_request(request, &p.request()) {
                assert_eq!(settings.figure.as_ref().unwrap().labelled, Some(15));
            }
        }
        assert!(!still_current(&draft, &p));
    }
}

#[test]
fn heatmap_factors_keep_selection_order_and_leave_the_comparison_groups_intact() {
    let mut original = analysis();
    let mut p = panel(&original, QuickPlot::ResultsHeatmap, "t_r1881");
    p.label = "Heatmap".into();
    p.settings = settings_of(&p.request()).clone();
    p.settings.samples = ["S4", "S2", "S3", "S1"].map(String::from).to_vec();
    p.settings.group_name = Some("comparison".into());
    p.settings.groups = vec![("S1".into(), "low".into()), ("S4".into(), "high".into())];
    p.factors = quality_factors();
    assert!(p.has(FigureOption::HeatmapFactors));
    p.toggle_heatmap_factor("batch");
    p.toggle_heatmap_factor("treatment");
    let drawn = p.drawn_settings();
    assert_eq!(drawn.group_name.as_deref(), Some("comparison"));
    assert_eq!(drawn.groups, p.settings.groups);
    let annotations = &drawn.heatmap_annotations;
    assert_eq!(
        annotations
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["batch", "treatment"]
    );
    assert!(annotations.iter().all(|f| f.assignments.len() == 4));

    let changed = step_mut(&mut original, p.step).unwrap();
    let req = changed
        .requests
        .iter_mut()
        .find(|r| same_request(r, &p.request()))
        .unwrap();
    if let QuickRequest::Plot { settings, .. } = req {
        **settings = p.settings.clone();
    }
    apply_keep(&mut original, &p, &p.file.clone());
    let old = &step(&original, p.step).unwrap().requests;
    let kept = old.iter().find(|r| same_request(r, &p.request())).unwrap();
    assert_eq!(
        settings_of(kept).heatmap_annotations,
        drawn.heatmap_annotations
    );

    let mut rerun = vec![QuickRequest::Plot {
        plot: p.plot,
        table: p.table.clone(),
        settings: Box::new(p.settings.clone()),
        output: None,
    }];
    carry_options(old, &mut rerun, None);
    let factors = [p.factors[0].clone()];
    apply_factors_all(&mut rerun, &factors);
    assert_eq!(
        settings_of(&rerun[0])
            .heatmap_annotations
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["treatment"]
    );
    assert_eq!(
        settings_of(&rerun[0]).group_name.as_deref(),
        Some("comparison")
    );
    p.toggle_heatmap_factor("batch");
    p.toggle_heatmap_factor("treatment");
    assert!(p.drawn_settings().heatmap_annotations.is_empty());
}

#[test]
fn a_saved_correlation_colour_choice_becomes_one_heatmap_factor() {
    let mut request = pca_request(Some(QuickFigure {
        colour_by: Some("batch".into()),
        ..Default::default()
    }));
    if let QuickRequest::Plot { plot, .. } = &mut request {
        *plot = QuickPlot::Correlation;
    }
    apply_factors_all(std::slice::from_mut(&mut request), &quality_factors());
    let drawn = settings_of(&request);
    assert_eq!(drawn.group_name.as_deref(), Some("treatment"));
    assert_eq!(drawn.heatmap_annotations[0].name, "batch");
    assert_eq!(drawn.figure.as_ref().unwrap().heatmap_factors, ["batch"]);
}

#[test]
fn heatmap_factor_palettes_belong_to_the_project_and_redraw_a_pca() {
    use sandhill_proto::QuickFactorPalette::{Dark2, Set2};
    let mut analysis = analysis();
    let mut quality = GuidedStep::new(GuidedStepId::Quality);
    quality.status = GuidedStatus::Done;
    quality.requests.push(pca_request(Some(QuickFigure {
        colour_by: Some("batch".into()),
        ..Default::default()
    })));

    let mut previous_heatmap = pca_request(Some(QuickFigure {
        heatmap_factors: vec!["batch".into()],
        ..Default::default()
    }));
    if let QuickRequest::Plot { plot, settings, .. } = &mut previous_heatmap {
        *plot = QuickPlot::VariableHeatmap;
        settings.samples = ["S1", "S3", "S5"].map(String::from).to_vec();
        settings.heatmap_annotations = vec![QuickFactor::from_pairs(
            "batch".into(),
            settings
                .samples
                .iter()
                .map(|name| (name.clone(), "day 1".into()))
                .collect(),
        )];
    }
    quality.requests.push(previous_heatmap);
    quality.set_figures(vec![
        GuidedFigure {
            file: "results/figures/quality-check-pca.png".into(),
            label: "PCA".into(),
            plot: Some(QuickPlot::Pca),
            table: Some("counts".into()),
        },
        GuidedFigure {
            file: "results/figures/quality-check-variable-heatmap.png".into(),
            label: "Heatmap of variable features".into(),
            plot: Some(QuickPlot::VariableHeatmap),
            table: Some("counts".into()),
        },
    ]);
    analysis.steps.insert(0, quality);
    let mut p = panel(&analysis, QuickPlot::ResultsHeatmap, "t_r1881");
    p.settings.samples = ["S1", "S2", "S3", "S4", "S5", "S6"]
        .map(String::from)
        .to_vec();
    p.factors = quality_factors();
    p.toggle_heatmap_factor("batch");
    p.toggle_heatmap_factor("treatment");
    p.set_factor_palette("batch", Some(Set2));
    p.set_factor_palette("treatment", Some(Dark2));
    assert!(p.group_swatches().is_empty());
    assert!(analysis.figure_colours.is_none());

    p.colours.set_scheme(QuickColourScheme::ColourBlind);
    assert_eq!(p.colours.factor_palettes.get("batch"), Some(&Set2));
    assert_eq!(p.colours.factor_palettes.get("treatment"), Some(&Dark2));
    let preview = p.request();
    assert_eq!(settings_of(&preview).colours.as_ref(), Some(&p.colours));
    apply_keep(&mut analysis, &p, "results/figures/kept-heatmap.png");
    assert_eq!(analysis.figure_colours.as_ref(), Some(&p.colours));
    let redraw = redraws(&analysis, &p);
    let (_, pca) = redraw
        .iter()
        .find(|(id, _)| *id == GuidedStepId::Quality)
        .unwrap();
    assert_eq!(settings_of(pca).group_name.as_deref(), Some("batch"));
    assert_eq!(settings_of(pca).colours.as_ref(), Some(&p.colours));
    let (_, heatmap) = redraw
        .iter()
        .find(|(_, r)| {
            matches!(
                r,
                QuickRequest::Plot {
                    plot: QuickPlot::VariableHeatmap,
                    ..
                }
            )
        })
        .unwrap();
    assert_eq!(
        settings_of(heatmap).heatmap_annotations[0].levels,
        ["day 1", "day 2"]
    );

    p.set_factor_palette("batch", None);
    assert!(!p.group_swatches().is_empty());
    assert!(!p.colours.factor_palettes.contains_key("batch"));
    assert_eq!(p.colours.factor_palettes.get("treatment"), Some(&Dark2));
}

#[test]
fn named_gene_switch_defaults_on_and_carries_the_kept_off_state() {
    for plot in [QuickPlot::Volcano, QuickPlot::Ma, QuickPlot::ResultsHeatmap] {
        let mut study = analysis();
        let mut p = panel(&study, plot, "t_r1881");
        assert!(p.has(FigureOption::OnlyNamedGenes));
        assert_eq!(p.figure.only_named_genes, Some(true));
        p.figure.only_named_genes = Some(false);
        apply_keep(&mut study, &p, &p.file.clone());
        let (_, kept) = figure_request(&study, p.step, &p.file).unwrap();
        assert_eq!(
            settings_of(kept).figure.as_ref().unwrap().only_named_genes,
            Some(false)
        );
        let mut fresh = vec![QuickRequest::Plot {
            plot,
            table: p.table,
            settings: Box::new(p.settings),
            output: None,
        }];
        carry_options(std::slice::from_ref(kept), &mut fresh, None);
        assert_eq!(
            settings_of(&fresh[0])
                .figure
                .as_ref()
                .unwrap()
                .only_named_genes,
            Some(false)
        );
    }
}

/// A new R reads what the figures on the pages were drawn from, once
/// each: not the tables of a step out of date, whose file may be newer
/// than its figure, nor one that no figure shows.
#[test]
fn a_new_r_reads_the_tables_behind_the_figures() {
    let read = |name: &str| QuickRequest::Load {
        file: format!("results/qpcr/{name}.tsv"),
        sheet: None,
        name: name.into(),
    };
    let drawn = |name: &str| QuickRequest::Plot {
        plot: QuickPlot::QpcrByGroup,
        table: name.into(),
        settings: Box::default(),
        output: None,
    };
    let with_tests = |name: &str, tests: &str| QuickRequest::Plot {
        plot: QuickPlot::QpcrByGroup,
        table: name.into(),
        settings: Box::new(QuickSettings {
            qpcr: Some(Box::new(QpcrPlotSettings {
                tests: Some(tests.into()),
                ..Default::default()
            })),
            ..Default::default()
        }),
        output: None,
    };
    let step = |id, status, requests: &[QuickRequest]| GuidedStep {
        status,
        requests: requests.to_vec(),
        ..GuidedStep::new(id)
    };
    let compare = QuickRequest::QpcrCompare {
        table: "samples".into(),
        settings: Box::new(QpcrCompareSettings {
            output: "fold-changes".into(),
            file: String::new(),
            comparison: ImageComparison::default(),
            group_levels: Vec::new(),
            blots: false,
        }),
    };
    let of = |compared| GuidedAnalysis {
        steps: vec![
            step(
                GuidedStepId::ReferenceGenes,
                GuidedStatus::Warning,
                &[read("cq"), drawn("cq"), drawn("cq"), read("wells")],
            ),
            step(
                GuidedStepId::CompareGroups,
                compared,
                &[
                    read("samples"),
                    compare.clone(),
                    with_tests("samples", "fold-changes"),
                    read("cq"),
                    drawn("cq"),
                ],
            ),
        ],
        ..analysis()
    };
    assert_eq!(
        drawn_from(&of(GuidedStatus::Done)),
        [read("cq"), read("samples"), read("fold-changes")]
    );
    assert_eq!(drawn_from(&of(GuidedStatus::OutOfDate)), [read("cq")]);
}
