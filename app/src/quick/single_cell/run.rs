//! The single-cell steps on the workbench (`app/src/quick/single_cell.rs`,
//! `compare.rs` and `pathways.rs`'s `impl Workbench`). The forms live in
//! `Guide::sc`; their text fields are signals made under the window's
//! owner.

use super::compare::{CompareEditor, CompareForm, condition_factor, condition_levels, design};
use super::pathways::{PathwaysForm, recorded_settings, source};
use super::*;
use crate::quick::guided::ai as guided_ai;
use crate::quick::guided::run::Asks;
use sandhill_proto::ScCompareSettings;

/// The names that Name the clusters was asked to save.
fn names_in(request: &QuickRequest) -> Option<Vec<ScClusterName>> {
    match request {
        QuickRequest::ScNames { names, .. } | QuickRequest::ScNamesPython { names, .. } => {
            Some(names.clone())
        }
        _ => None,
    }
}

fn asked_names(run: &sandhill_proto::StepRun) -> Option<Vec<ScClusterName>> {
    run.requests.iter().find_map(names_in)
}

/// What the steps between the samples and their names ask for, in R or
/// Python: the choices on their pages, and the files that the step before
/// each saves. `None` while a step before it hasn't run, or a number can't
/// be read.
pub(crate) fn asks(q: &Quick, sc: &ScGuide, id: GuidedStepId) -> Option<Asks> {
    let analysis = analysis(q).filter(|a| ready_before(a, id))?;
    let samples = || match step(analysis, GuidedStepId::Samples)?.requests.last() {
        Some(QuickRequest::ScRead { samples }) => Some(samples.clone()),
        _ => None,
    };
    let (words, request) = if python::is_python(analysis) {
        let form = sc.py.as_ref();
        let doublets = form.is_none_or(|form| form.cutoffs.doublets);
        if python::block(&q.python, id, doublets).is_some() {
            return None;
        }
        python::run::asks(form, samples, id)?
    } else {
        let form = sc.form.as_ref();
        match id {
            GuidedStepId::Quality => {
                let request = QuickRequest::ScQuality {
                    samples: samples()?,
                    cutoffs: form?.cutoffs,
                    output: FILTERED.into(),
                };
                ("Checking cell quality…", request)
            }
            GuidedStepId::Clusters => {
                let request = QuickRequest::ScCluster {
                    input: FILTERED.into(),
                    settings: untracked(|| form?.cluster_settings())?,
                    output: CLUSTERED.into(),
                };
                ("Finding clusters…", request)
            }
            GuidedStepId::Markers => {
                let request = QuickRequest::ScMarkers {
                    input: CLUSTERED.into(),
                    table: MARKERS.into(),
                };
                ("Finding marker genes…", request)
            }
            _ => return None,
        }
    };
    Some(Asks {
        words,
        requests: vec![request],
    })
}

impl Workbench {
    /// The single-cell forms, untracked.
    pub(crate) fn sc(&self) -> ScGuide {
        self.guide.sc.get_untracked()
    }

    /// The record as read when the session starts: a single-cell one makes
    /// its forms. Explore a Table's `quick_start` calls it with the
    /// daemon's answer to `GuidedRead`.
    pub fn sc_load_record(&self, read: anyhow::Result<GuidedAnalysis>) {
        self.sc_load_asked(read, None);
    }

    /// The same as the project opens; the forms say what its `run` was
    /// asked for, which the record says only once the run has finished.
    pub(crate) fn sc_load_asked(
        &self,
        read: anyhow::Result<GuidedAnalysis>,
        run: Option<&sandhill_proto::StepRun>,
    ) {
        match read {
            Ok(mut analysis) => {
                analysis.add_missing_steps();
                pathways::outdate_legacy(&mut analysis);
                let shown = crate::quick::guided::carried::as_asked(&analysis, run);
                if analysis.kind == GuidedKind::SingleCell {
                    let settings = last_cluster_settings(&shown);
                    let cutoffs = last_cutoffs(&shown);
                    let python = python::is_python(&analysis);
                    let (form, py, compare, pathways, py_pathways) = self.in_window(|| {
                        (
                            ScForm {
                                cutoffs,
                                cutoff_fields: None,
                                dims: field(settings.dims.to_string()),
                                resolution: field(settings.resolution.to_string()),
                                integrate: settings.integrate,
                            },
                            python.then(|| python::PyForm::new(&shown)),
                            CompareForm::new(&shown),
                            PathwaysForm::new(&shown),
                            python.then(|| python::pathways::PyPathwaysForm::new(&shown)),
                        )
                    });
                    self.guide.sc.update(|sc| {
                        sc.form = Some(form);
                        sc.py = py;
                        sc.compare = Some(compare);
                        sc.pathways = Some(pathways);
                        sc.py_pathways = py_pathways;
                        sc.database = Default::default();
                        sc.libraries = None;
                        sc.gene_sets = Default::default();
                    });
                }
                let python = python::is_python(&analysis);
                let reads = crate::quick::guided::reads::is_reads(&analysis);
                self.update_quick(|q| {
                    q.de.each_by_default = true;
                    // Find changed genes' form shows what it last ran
                    // with, so a suggestion's card says the change from
                    // there (`guided::ai`).
                    let ran =
                        guided_ai::ran_with(&shown).or_else(|| guided_ai::ran_with(&analysis));
                    if let Some(ran) = ran {
                        guided_ai::restore(&mut q.de, ran, &analysis);
                        if let (Some(inputs), Some(filter)) = (q.inputs, ran.low_expression) {
                            inputs.filter_min_count.set(filter.min_count.to_string());
                            inputs
                                .filter_min_samples
                                .set(filter.min_samples.to_string());
                        }
                    }
                    // An applied suggestion is in History, so the page has
                    // it until it has run.
                    let runs = run.is_some_and(|run| {
                        run.kind == sandhill_proto::StepRunKind::Step
                            && run.step == Some(GuidedStepId::Changed)
                    });
                    if !runs {
                        for chosen in guided_ai::applied(&analysis) {
                            guided_ai::apply(&mut q.de, &chosen);
                        }
                    }
                    q.analysis = Some(analysis);
                });
                self.guide_suggestions_load();
                if reads {
                    self.reads_open();
                }
                if let Some(analysis) = self
                    .guided_analysis()
                    .filter(crate::quick::guided::images::is_images)
                {
                    self.images_open(&analysis);
                }
                if let Some(analysis) = self
                    .guided_analysis()
                    .filter(crate::quick::guided::qpcr::is_qpcr)
                {
                    self.qpcr_open(&analysis);
                }
                if let Some(analysis) = self
                    .guided_analysis()
                    .filter(crate::quick::guided::blots::is_blots)
                {
                    self.blots_open(&analysis);
                }
                self.sc_fill_names(run.and_then(asked_names));
                if python {
                    self.py_check_references(None);
                }
            }
            Err(err) => self
                .update_quick(|q| q.error = Some(format!("The analysis can't be read: {err:#}"))),
        }
    }

    /// Reads the Cell Ranger matrices when Your samples shows and they
    /// haven't been read (or a located input asks for it).
    pub fn sc_maybe_read(&self) {
        if self.guide_is_python() && self.py_blocked(GuidedStepId::Samples) {
            return;
        }
        let links = self.guide.links.get_untracked();
        let wanted = self.with_quick_untracked(|q| {
            let waiting_for_reads = analysis(q).is_some_and(|a| {
                crate::quick::guided::reads::is_cell_reads(a)
                    && !crate::quick::guided::reads::counted(a)
            });
            !(waiting_for_reads
                || q.loaded_in.is_none()
                || q.busy.is_some()
                || q.sheet.reading()
                || links.locating.is_some()
                || links.has_missing()
                || !links.reread_matrices
                    && (q.step_open.is_some_and(|id| id != GuidedStepId::Samples)
                        || !analysis(q)
                            .and_then(|a| step(a, GuidedStepId::Samples))
                            .is_some_and(|s| s.facts.is_null())))
        });
        if wanted == Some(true) {
            self.sc_read();
        }
    }

    pub fn sc_read(&self) {
        if self.guided_starts_again(None, Self::sc_read) {
            return;
        }
        let Some(samples) = self
            .with_quick_untracked(|q| analysis(q).map(|a| samples(a, factors(&q.card))))
            .flatten()
        else {
            return;
        };
        if samples.is_empty() {
            return self.quick_fail("The analysis has no Cell Ranger samples.");
        }
        // Python reads them as the Your samples step (`guided_step: samples`).
        let python = self.guide_is_python();
        self.guided_carry(
            python.then_some(GuidedStepId::Samples),
            "Reading the Cell Ranger matrices…",
            vec![QuickRequest::ScRead { samples }],
        );
    }

    pub fn sc_sample_checks(&self) -> Vec<GuidedCheck> {
        self.with_quick_untracked(sc_sample_checks_of)
            .unwrap_or_default()
    }

    /// A condition changed in Your samples: a finished first step whose
    /// samples or condition order no longer match is out of date.
    pub fn sc_conditions_changed(&self) {
        let outdated = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                let s = step(a, GuidedStepId::Samples).filter(|s| finished(s.status))?;
                let factors = factors(&q.card);
                let current = samples(a, factors);
                let order = condition_levels(&current, condition_factor(factors));
                Some(matches!(
                    s.requests.last(),
                    Some(QuickRequest::ScRead { samples: saved })
                        if *saved != current
                            || compare::recorded_condition_levels(s)
                                .is_some_and(|levels| levels != order)
                ))
            })
            .flatten()
            .unwrap_or(false);
        if outdated {
            self.guided_update(|a| outdate_run(a, GuidedStepId::Samples));
        }
    }

    pub fn sc_continue_samples(&self) {
        let checks = self.sc_sample_checks();
        let status = run_status(&checks);
        if checks.is_empty() || !finished(status) {
            return;
        }
        let Some((methods, samples, order)) = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                let factors = factors(&q.card);
                let methods = groups_text(factors, &[]);
                let samples = samples(a, factors);
                let order = condition_levels(&samples, condition_factor(factors));
                Some(((!methods.is_empty()).then_some(methods), samples, order))
            })
            .flatten()
        else {
            return;
        };
        let request = QuickRequest::ScRead { samples };
        self.guided_accept_samples(move |a| {
            if let Some(s) = step_mut(a, GuidedStepId::Samples) {
                let changed = s.requests.last() != Some(&request)
                    || s.methods != methods
                    || compare::recorded_condition_levels(s).is_some_and(|levels| levels != order);
                s.status = status;
                s.checks = checks;
                s.requests = vec![request];
                s.methods = methods;
                s.facts["condition_levels"] = serde_json::json!(order);
                if changed {
                    outdate_after(a, GuidedStepId::Samples);
                }
            }
        });
    }

    /// Change… on the quality check: its cutoffs as fields.
    pub fn sc_open_cutoffs(&self) {
        let Some(cutoffs) = self.sc().form.map(|f| f.cutoffs) else {
            return;
        };
        let optional = |n: Option<f64>| field(n.map(|n| n.to_string()).unwrap_or_default());
        let fields = self.in_window(|| CutoffFields {
            lower_mads: field(cutoffs.lower_mads.to_string()),
            upper_mads: field(cutoffs.upper_mads.to_string()),
            min_genes: optional(cutoffs.min_genes),
            min_counts: optional(cutoffs.min_counts),
            max_mito: field(cutoffs.max_mito.to_string()),
            doublets: cutoffs.doublets,
            remove_hb: cutoffs.remove_hb,
            max_hb: field(cutoffs.max_hb.to_string()),
            max_ribo: field(cutoffs.max_ribo.map(|n| n.to_string()).unwrap_or_default()),
        });
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.form.as_mut() {
                form.cutoff_fields = Some(fields);
            }
        });
    }

    pub fn sc_change_cutoff_switch(&self, change: impl FnOnce(&mut CutoffFields)) {
        self.guide.sc.update(|sc| {
            if let Some(fields) = sc.form.as_mut().and_then(|f| f.cutoff_fields.as_mut()) {
                change(fields);
            }
        });
    }

    pub fn sc_close_cutoffs(&self, apply: bool) {
        let Some(form) = self.sc().form else {
            return;
        };
        if apply {
            let Some(value) = form
                .cutoff_fields
                .as_ref()
                .and_then(|f| untracked(|| f.value()))
            else {
                return;
            };
            let changed = form.cutoffs != value;
            self.guide.sc.update(|sc| {
                if let Some(form) = sc.form.as_mut() {
                    form.cutoffs = value;
                    form.cutoff_fields = None;
                }
            });
            if changed {
                self.guided_update(|a| change_cutoffs(a, value));
            }
        } else {
            self.guide.sc.update(|sc| {
                if let Some(form) = sc.form.as_mut() {
                    form.cutoff_fields = None;
                }
            });
        }
    }

    pub fn sc_run_quality(&self) {
        self.sc_run_asks(GuidedStepId::Quality);
    }

    /// Runs a step whose page says all that it asks for ([`asks`]).
    pub(super) fn sc_run_asks(&self, id: GuidedStepId) {
        let sc = self.sc();
        if let Some(Some(asks)) = self.with_quick_untracked(|q| asks(q, &sc, id)) {
            self.guided_carry(Some(id), asks.words, asks.requests);
        }
    }

    /// The clusters' choices changed: a finished Find clusters is out of
    /// date when they differ from the ones it ran with.
    pub fn sc_cluster_settings_changed(&self) {
        let typed = self
            .sc()
            .form
            .and_then(|f| untracked(|| f.cluster_settings()));
        let outdated = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                let differs = typed != Some(last_cluster_settings(a));
                Some(differs && takes_change(a, GuidedStepId::Clusters))
            })
            .flatten()
            .unwrap_or(false);
        if outdated {
            self.guided_update(|a| outdate_choices(a, GuidedStepId::Clusters));
        }
    }

    pub fn sc_set_integration(&self, enabled: bool) {
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.form.as_mut() {
                form.integrate = enabled;
            }
        });
        self.sc_cluster_settings_changed();
    }

    pub fn sc_run_clusters(&self) {
        self.sc_run_asks(GuidedStepId::Clusters);
    }

    pub fn sc_run_markers(&self) {
        self.sc_run_asks(GuidedStepId::Markers);
    }

    /// A name field for each cluster, filled with the names last saved.
    fn sc_fill_names(&self, asked: Option<Vec<ScClusterName>>) {
        let Some(found) = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                let saved = asked.or_else(|| {
                    step(a, GuidedStepId::Names)
                        .filter(|s| finished(s.status))
                        .and_then(|s| s.requests.last())
                        .and_then(names_in)
                });
                Some(
                    clusters(a)
                        .into_iter()
                        .map(|c| {
                            let evidence = saved
                                .as_ref()
                                .and_then(|names| names.iter().find(|n| n.cluster == c.cluster))
                                .cloned();
                            (c.cluster, evidence)
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .flatten()
        else {
            return;
        };
        let names = self.in_window(|| {
            found
                .into_iter()
                .map(|(cluster, evidence)| {
                    let label = evidence
                        .as_ref()
                        .map(|n| n.name.clone())
                        .unwrap_or_default();
                    (
                        cluster,
                        NameField {
                            input: field(label),
                            evidence,
                        },
                    )
                })
                .collect()
        });
        self.guide.sc.update(|sc| {
            sc.suggestions.clear();
            sc.scsa.clear();
            sc.scsa_checks.clear();
            sc.names = names;
        });
    }

    /// The AI helper's suggestion for a cluster, accepted into its field.
    pub fn sc_use_suggestion(&self, cluster: &str) {
        self.guide.sc.update(|sc| {
            if let Some(suggestion) = sc.suggestions.remove(cluster)
                && let Some(field) = sc.names.get_mut(cluster)
            {
                field.input.set(suggestion.name.clone());
                field.evidence = Some(suggestion);
            }
        });
    }

    /// A cluster's name typed in its field (the check aid's `guide sc-name`).
    pub fn sc_type_name(&self, cluster: &str, name: &str) -> Result<(), String> {
        let field = self
            .sc()
            .names
            .get(cluster)
            .map(|f| f.input)
            .ok_or(format!("no name field for cluster {cluster}"))?;
        field.set(name.to_string());
        Ok(())
    }

    pub fn sc_run_names(&self) {
        let Some(clusters) = self
            .with_quick_untracked(|q| analysis(q).map(clusters))
            .flatten()
        else {
            return;
        };
        if clusters.is_empty() {
            return;
        }
        let sc = self.sc();
        let request = names_request(&clusters, |id| {
            sc.names.get(id).map(NameField::value).unwrap_or_default()
        });
        self.sc_run_step(GuidedStepId::Names, "Saving cluster names…", request);
    }

    pub(super) fn sc_run_step(&self, id: GuidedStepId, busy: &str, request: QuickRequest) {
        if !self
            .with_quick_untracked(|q| analysis(q).is_some_and(|a| ready_before(a, id)))
            .unwrap_or(false)
        {
            return;
        }
        self.guided_carry(Some(id), busy, vec![request]);
    }

    /// What the next step needs from the one that just ran.
    pub(crate) fn sc_step_kept(&self, id: GuidedStepId) {
        if id == GuidedStepId::Markers {
            self.sc_fill_names(None);
        }
        if self.guide_is_python() {
            self.py_check_references(Some(id));
        }
    }

    /// Ask AI: the AI pane opens for the helper to suggest cluster names
    /// from their markers.
    pub fn sc_ask_for_names(&self) {
        self.layout.open(crate::layout::RightTab::Ai);
    }

    // ---- Compare conditions ------------------------------------------------

    pub fn sc_open_compare_choices(&self) {
        let Some(settings) = self.sc().compare.map(|f| f.settings) else {
            return;
        };
        let editor = self.in_window(|| CompareEditor {
            settings,
            padj: field(settings.cutoffs.padj.to_string()),
            lfc: field(settings.cutoffs.lfc.to_string()),
            min_cells: field(settings.min_cells.to_string()),
        });
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.compare.as_mut() {
                form.editor = Some(editor);
            }
        });
    }

    pub fn sc_change_compare_choice(&self, change: impl FnOnce(&mut ScCompareSettings)) {
        self.guide.sc.update(|sc| {
            if let Some(editor) = sc.compare.as_mut().and_then(|f| f.editor.as_mut()) {
                change(&mut editor.settings);
            }
        });
    }

    pub fn sc_close_compare_choices(&self, apply: bool) {
        let Some(form) = self.sc().compare else {
            return;
        };
        if apply {
            let Some(settings) = form.editor.as_ref().and_then(|e| untracked(|| e.value())) else {
                return;
            };
            let changed = settings != form.settings;
            self.guide.sc.update(|sc| {
                if let Some(form) = sc.compare.as_mut() {
                    form.settings = settings;
                    form.editor = None;
                }
            });
            // After Stop, back to what its results were made with is no change.
            let ran =
                self.with_quick_untracked(|q| analysis(q).and_then(compare::compare_settings));
            if changed && ran.flatten() != Some(settings) {
                self.guided_update(|a| outdate_choices(a, GuidedStepId::Compare));
            }
        } else {
            self.guide.sc.update(|sc| {
                if let Some(form) = sc.compare.as_mut() {
                    form.editor = None;
                }
            });
        }
    }

    pub fn sc_run_compare(&self) {
        if self.guided_starts_again(Some(GuidedStepId::Compare), Self::sc_run_compare) {
            return;
        }
        let Some(settings) = self.sc().compare.map(|f| f.settings) else {
            return;
        };
        let Some(request) = self
            .with_quick_untracked(|q| design(q).and_then(|d| d.request(settings)))
            .flatten()
        else {
            return;
        };
        self.sc_run_step(GuidedStepId::Compare, "Comparing conditions…", request);
    }

    /// A comparison's table, loaded on demand when the project reopened,
    /// then shown in the data explorer.
    pub fn sc_open_result_table(&self, table: String, file: String) {
        let loaded = self
            .with_quick_untracked(|q| q.tables.iter().any(|t| t.name == table && t.file == file))
            .unwrap_or(false);
        if loaded {
            self.guided_view_table(table);
            return;
        }
        let request = QuickRequest::Load {
            file,
            sheet: None,
            name: table,
        };
        self.guided_run(
            "Opening the table…",
            vec![request],
            async |wb, mut results| {
                let Some(table) = results.pop().and_then(|result| result.table) else {
                    return wb.quick_fail("The table couldn't be read.");
                };
                let name = table.name.clone();
                wb.quick_add_tables([table]);
                wb.guided_view_table(name);
            },
        );
    }

    // ---- Pathways ------------------------------------------------------------

    /// A pathways choice changed: a finished Pathways is out of date when
    /// they differ from the ones it ran with.
    pub fn sc_pathways_choice_changed(&self) {
        let typed = self.sc().pathways.and_then(|f| f.value());
        let outdated = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                let differs = typed.as_ref() != recorded_settings(a);
                Some(differs && takes_change(a, GuidedStepId::Pathways))
            })
            .flatten()
            .unwrap_or(false);
        if outdated {
            self.guided_update(pathways::outdate_pathways);
        }
    }

    pub fn sc_change_pathways(&self, change: impl FnOnce(&mut PathwaysForm)) {
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.pathways.as_mut() {
                change(form);
            }
        });
        self.sc_pathways_choice_changed();
    }

    pub fn sc_run_pathways(&self) {
        let Some(settings) = self.sc().pathways.and_then(|f| f.value()) else {
            return;
        };
        let request = self.with_quick_untracked(|q| {
            let a = analysis(q).ok_or("")?;
            let source = source(a, &q.card)?;
            if let Some(reason) = source.blocked(settings.method, &settings.db) {
                return Err(reason);
            }
            Ok(source.request(settings.clone()))
        });
        match request {
            Some(Ok(request)) => self.sc_run_step(
                GuidedStepId::Pathways,
                "Finding enriched pathways…",
                request,
            ),
            Some(Err("")) | None => {}
            Some(Err(reason)) => self.quick_fail(reason),
        }
    }
}

/// The first step's checks as the card has the conditions now.
pub fn sc_sample_checks_of(q: &Quick) -> Vec<GuidedCheck> {
    let Some(a) = analysis(q) else {
        return Vec::new();
    };
    let Some(s) = step(a, GuidedStepId::Samples) else {
        return Vec::new();
    };
    read_checks(
        &s.facts,
        &samples(a, factors(&q.card)),
        python::is_python(a),
    )
}
