//! The Python steps on the workbench: finding and starting the Python a
//! Python analysis runs in (the pinned sandhill-omicverse, else the
//! person's own OmicVerse), following what a running step prints,
//! Change… and the runs. Nothing here holds the session across an await.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, Event, GuidedStepId, QuickRequest, RunStarted, SC_PYTHON_CLUSTERED, SC_PYTHON_FILTERED,
    SC_PYTHON_NORMALISED, ScPythonQualityMode, Variables,
};

use super::{
    PyCutoffFields, PyForm, PythonUse, STARTING, ask_pin, block, choose, is_python,
    last_clustering, last_cutoffs, last_normalisation, probe_order, probe_pythons, progress_line,
};
use crate::quick::guided::{finished, step};
use crate::quick::single_cell::{analysis, outdate_run};
use crate::workbench::Workbench;

impl Workbench {
    /// The project's analysis runs in Python (untracked).
    pub fn guide_is_python(&self) -> bool {
        self.with_quick_untracked(|q| q.analysis.as_ref().is_some_and(is_python))
            .unwrap_or(false)
    }

    fn py_form(&self) -> Option<PyForm> {
        self.guide.sc.with_untracked(|sc| sc.py.clone())
    }

    /// Finds the Python the analysis runs in and starts it in the Console,
    /// as R's is started: sandhill-omicverse's kernel when it has one,
    /// else the best of the Python kernels (those named for omicverse
    /// asked about first): the tested OmicVerse, then another 2.4, then a
    /// wrapper. With none, the Guide says what is missing; an OmicVerse
    /// older than 2.4 is refused with its version and never started.
    pub fn py_start(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let order = probe_order(&self.kernels.get_untracked());
        self.update_quick(|q| {
            q.not_ready = false;
            q.busy = Some(STARTING.into());
            q.python = PythonUse::default();
        });
        let wb = self.clone();
        self.task(async move {
            let mut failed = None;
            let pin = match ask_pin(&daemon, Some(project.clone())).await {
                Ok(answer) => Some(answer),
                Err(err) => {
                    failed = Some(err);
                    None
                }
            };
            let mut probed = Vec::new();
            if pin.as_ref().is_none_or(|p| p.pinned.kernel.is_none()) {
                let (answers, error) = probe_pythons(&daemon, &order, Some(project.clone())).await;
                probed = answers;
                failed = error.or(failed);
            }
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match choose(pin.as_ref(), &probed, order.len()) {
                Ok((kernel, ready)) => {
                    wb.update_quick(|q| {
                        q.python = PythonUse {
                            kernel: Some(kernel.clone()),
                            ready: Some(ready),
                            unusable: None,
                        }
                    });
                    // The Console may show that kernel's session already.
                    let console = &wb.bottom.console;
                    let current = console.current_session_untracked();
                    let shown = current
                        .as_ref()
                        .and_then(|(id, _)| console.session_info(id))
                        .is_some_and(|s| s.kernel == kernel);
                    if shown {
                        wb.quick_session_changed(current, None);
                    } else {
                        console.use_kernel(&wb, kernel);
                    }
                }
                // Nothing starts: the page and the footer say why, with
                // Open R and Python.
                Err(refusal) => wb.update_quick(|q| {
                    q.busy = None;
                    q.rerun = None;
                    q.not_ready = true;
                    q.python.unusable = Some(refusal);
                    if pin.is_none() && probed.is_empty() {
                        q.error = failed;
                    }
                }),
            }
        });
    }

    /// The Console's session changed (`quick_session_changed`): a session
    /// of the chosen Python is the analysis's; any other is left alone,
    /// so the Guide never runs in a notebook's kernel.
    pub(crate) fn py_session_changed(
        &self,
        current: Option<(String, String)>,
        failed: Option<String>,
    ) {
        let Some((wanted, loaded_in, card_read)) = self
            .with_quick_untracked(|q| (q.python.kernel.clone(), q.loaded_in.clone(), q.card_read))
        else {
            return;
        };
        let kernel = current
            .as_ref()
            .and_then(|(id, _)| self.bottom.console.session_info(id))
            .map(|s| s.kernel);
        let ours = wanted.is_some() && kernel == wanted;
        if !ours {
            if let Some(err) = failed {
                self.update_quick(|q| {
                    if q.busy.as_deref() == Some(STARTING) {
                        q.busy = None;
                        q.error = Some(format!("Python didn't start: {err}"));
                        q.rerun = None;
                    }
                });
            }
            return;
        }
        let Some((session, language)) = current else {
            return;
        };
        if !card_read || !language.eq_ignore_ascii_case("python") {
            return;
        }
        self.update_quick(|q| {
            q.loaded_in = Some(session.clone());
            q.stopped = None;
            if q.busy.as_deref() == Some(STARTING) {
                q.busy = None;
            }
        });
        if loaded_in.as_deref() == Some(&session) {
            return;
        }
        self.quick_load(session, crate::quick::TableLoad::All);
    }

    /// The reference files the steps after a finished one read, as the
    /// background program has them: SCSA's database once Marker genes ran,
    /// the gene set libraries once Compare conditions ran.
    /// `after` is the step that just ran; `None` reads all, as the record
    /// loads.
    pub fn py_check_references(&self, after: Option<GuidedStepId>) {
        let ran = |id| {
            self.with_quick_untracked(|q| {
                analysis(q)
                    .and_then(|a| step(a, id))
                    .is_some_and(|s| finished(s.status))
            })
            .unwrap_or(false)
        };
        if after.is_none_or(|id| id == GuidedStepId::Markers) && ran(GuidedStepId::Markers) {
            self.py_check_database();
        }
        if after.is_none_or(|id| id == GuidedStepId::Compare) && ran(GuidedStepId::Compare) {
            self.py_list_libraries();
        }
    }

    /// Opening a step that can't run in the chosen Python asks again, so
    /// a package installed or sandhill-omicverse made since is found; Name
    /// the clusters reads SCSA's database again, Pathways its libraries.
    pub fn py_recheck(&self, id: GuidedStepId) {
        if self.guide_is_python() {
            match id {
                GuidedStepId::Names => self.py_check_references(Some(GuidedStepId::Markers)),
                GuidedStepId::Pathways => self.py_check_references(Some(GuidedStepId::Compare)),
                _ => {}
            }
        }
        let doublets = self.py_form().is_none_or(|f| f.cutoffs.doublets);
        let blocked = self
            .with_quick_untracked(|q| {
                q.analysis.as_ref().is_some_and(is_python)
                    && q.busy.is_none()
                    && block(&q.python, id, doublets).is_some()
            })
            .unwrap_or(false);
        if blocked {
            self.py_start();
        }
    }

    /// A Python step's printed line becomes the footer's busy line while
    /// it runs (R keeps its fixed lines); from R and Python alike, a
    /// `SANDHILL_QUICK_PROGRESS` line counts a phase, with its thin bar,
    /// which goes when a line of another phase comes (Juanjose,
    /// 2026-12-07, Q927).
    pub fn guided_progress(&self, event: &Event) {
        if event.msg_type != "stream" || event.content["name"] != "stdout" {
            return;
        }
        let Some(text) = event.content["text"].as_str() else {
            return;
        };
        let Some(python) = self
            .with_quick_untracked(|q| {
                (q.busy.is_some() && q.loaded_in.as_deref() == Some(event.session.as_str()))
                    .then(|| q.analysis.as_ref().is_some_and(is_python))
            })
            .flatten()
        else {
            return;
        };
        let line = python.then(|| progress_line(text)).flatten();
        let phase = crate::quick::guided::running::progress_phase(text);
        if line.is_none() && phase.is_none() {
            return;
        }
        self.update_quick(|q| {
            if let Some(line) = line {
                if q.phase.as_ref().is_some_and(|p| !p.goes_on_in(&line)) {
                    q.phase = None;
                }
                q.progress = Some(line);
            }
            if phase.is_some() {
                q.phase = phase;
            }
        });
    }

    // ---- Change… --------------------------------------------------------------

    /// Change… on the Quality check: its cutoffs as fields.
    pub fn py_open_cutoffs(&self) {
        let Some(form) = self.py_form() else {
            return;
        };
        let fields = self.in_window(|| PyCutoffFields::new(form.cutoffs));
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.py.as_mut() {
                form.cutoff_fields = Some(fields);
            }
        });
    }

    pub fn py_change_cutoffs(&self, change: impl FnOnce(&mut PyCutoffFields)) {
        self.guide.sc.update(|sc| {
            if let Some(fields) = sc.py.as_mut().and_then(|f| f.cutoff_fields.as_mut()) {
                change(fields);
            }
        });
    }

    /// Apply Cutoffs (or Cancel): applied cutoffs that differ from the
    /// last run's put the Quality check and the steps after it out of
    /// date, as R's Change does.
    pub fn py_close_cutoffs(&self, apply: bool) {
        let Some(form) = self.py_form() else {
            return;
        };
        let value = if apply {
            match form
                .cutoff_fields
                .as_ref()
                .and_then(|f| untracked(|| f.value()))
            {
                Some(value) => Some(value),
                None => return,
            }
        } else {
            None
        };
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.py.as_mut() {
                if let Some(value) = value {
                    form.cutoffs = value;
                }
                form.cutoff_fields = None;
            }
        });
        if let Some(value) = value.filter(|v| *v != form.cutoffs) {
            self.guided_update(|a| {
                if last_cutoffs(a) != value {
                    outdate_run(a, GuidedStepId::Quality);
                }
            });
        }
    }

    /// Fixed cutoffs or Deviations in each sample, in Change….
    pub fn py_cutoffs_mode(&self, mode: ScPythonQualityMode) {
        self.py_change_cutoffs(|f| f.mode = mode);
    }

    /// Normalise's or Clusters' choices changed: a finished step whose
    /// choices now differ from the ones it ran with is out of date, with
    /// the steps after it.
    pub fn py_settings_changed(&self) {
        let Some(form) = self.py_form() else {
            return;
        };
        let (normalisation, clustering) = untracked(|| (form.normalisation(), form.clustering()));
        let outdated = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                let ran = |id| step(a, id).is_some_and(|s| finished(s.status));
                if ran(GuidedStepId::Normalise) && normalisation != Some(last_normalisation(a)) {
                    Some(GuidedStepId::Normalise)
                } else if ran(GuidedStepId::Clusters) && clustering != Some(last_clustering(a)) {
                    Some(GuidedStepId::Clusters)
                } else {
                    None
                }
            })
            .flatten();
        if let Some(id) = outdated {
            self.guided_update(|a| outdate_run(a, id));
        }
    }

    /// Correct for Sample Differences, in Normalise.
    pub fn py_set_integration(&self, on: bool) {
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.py.as_mut() {
                form.integrate = on;
            }
        });
        self.py_settings_changed();
    }

    /// Choose Automatically (`true`) or Set It, in Clusters.
    pub fn py_set_automatic(&self, automatic: bool) {
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.py.as_mut() {
                form.automatic = automatic;
            }
        });
        self.py_settings_changed();
    }

    /// A number typed in one of the Python forms' fields (the check aid's
    /// `guide py-counts N`…), as typing it does.
    pub fn py_type(&self, field: &str, value: &str) -> Result<(), String> {
        let form = self.py_form().ok_or("no Python analysis is open")?;
        let cutoffs = || {
            form.cutoff_fields
                .clone()
                .ok_or("the Quality check's Change… isn't open")
        };
        let signal = match field {
            "counts" => cutoffs()?.min_counts,
            "genes" => cutoffs()?.min_genes,
            "mito" => cutoffs()?.max_mito,
            "variable-genes" => form.variable_genes,
            "dims" => form.dims,
            "resolution" => form.resolution,
            other => return Err(format!("no field {other:?}")),
        };
        signal.set(value.to_string());
        if matches!(field, "variable-genes" | "dims" | "resolution") {
            self.py_settings_changed();
        }
        Ok(())
    }

    // ---- Runs --------------------------------------------------------------------

    /// Why the open Python step can't run, if it can't (untracked).
    pub(crate) fn py_blocked(&self, id: GuidedStepId) -> bool {
        let doublets = self.py_form().is_none_or(|f| f.cutoffs.doublets);
        self.with_quick_untracked(|q| block(&q.python, id, doublets).is_some())
            .unwrap_or(true)
    }

    /// Run the Quality Check: OmicVerse's quality check on the samples as
    /// read, with their conditions, and the cutoffs applied.
    pub fn py_run_quality(&self) {
        if self.py_blocked(GuidedStepId::Quality) {
            return;
        }
        let Some(cutoffs) = self.py_form().map(|f| f.cutoffs) else {
            return;
        };
        let Some(samples) = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                match step(a, GuidedStepId::Samples).and_then(|s| s.requests.last()) {
                    Some(QuickRequest::ScRead { samples }) => Some(samples.clone()),
                    _ => None,
                }
            })
            .flatten()
        else {
            return;
        };
        self.sc_run_step(
            GuidedStepId::Quality,
            "Checking cell quality…",
            QuickRequest::ScQualityPython {
                samples,
                cutoffs,
                output: SC_PYTHON_FILTERED.into(),
            },
        );
    }

    /// Normalise Cells, from the filtered cells.
    pub fn py_run_normalise(&self) {
        if self.py_blocked(GuidedStepId::Normalise) {
            return;
        }
        let Some(settings) = self.py_form().and_then(|f| untracked(|| f.normalisation())) else {
            return;
        };
        self.sc_run_step(
            GuidedStepId::Normalise,
            "Normalising cells…",
            QuickRequest::ScNormalisePython {
                input: SC_PYTHON_FILTERED.into(),
                settings,
                output: SC_PYTHON_NORMALISED.into(),
            },
        );
    }

    /// Find Clusters, from the normalised cells.
    pub fn py_run_clusters(&self) {
        if self.py_blocked(GuidedStepId::Clusters) {
            return;
        }
        let Some(settings) = self.py_form().and_then(|f| untracked(|| f.clustering())) else {
            return;
        };
        self.sc_run_step(
            GuidedStepId::Clusters,
            "Finding clusters…",
            QuickRequest::ScClusterPython {
                input: SC_PYTHON_NORMALISED.into(),
                settings,
                output: SC_PYTHON_CLUSTERED.into(),
            },
        );
    }

    /// Find Marker Genes: OmicVerse's Wilcoxon test on the clustered cells
    /// (no method to choose).
    pub fn py_run_markers(&self) {
        if self.py_blocked(GuidedStepId::Markers) {
            return;
        }
        self.sc_run_step(
            GuidedStepId::Markers,
            "Finding marker genes…",
            QuickRequest::ScMarkersPython {
                input: SC_PYTHON_CLUSTERED.into(),
            },
        );
    }

    /// Open Table in a Python analysis: the background program keeps its
    /// tables only as files, so the step's CSV is read into the Guide's
    /// Python session with pandas (in the Console, as run by Sandhill) and
    /// shown in the data explorer once it is there.
    pub fn py_open_table(&self, table: String, file: String) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(session) = self
            .with_quick_untracked(|q| q.loaded_in.clone().filter(|_| q.busy.is_none()))
            .flatten()
        else {
            return;
        };
        let name = table_variable(&table);
        let started = daemon.call_in_order::<RunStarted>(Call::Execute {
            session: session.clone(),
            code: read_table_code(&name, &file),
            cell: None,
            quiet: false,
            by: Some("Sandhill".into()),
            quarto_text: None,
        });
        let wb = self.clone();
        self.task(async move {
            if started.await.is_err() {
                return wb.quick_fail("The table couldn't be read.");
            }
            // Ten seconds at most for pandas to read it.
            for _ in 0..100 {
                let listed = daemon.call::<Variables>(Call::ListVariables {
                    session: session.clone(),
                    path: Vec::new(),
                });
                if listed
                    .await
                    .is_ok_and(|v| v.variables.iter().any(|v| v.name == name))
                {
                    wb.guided_view_table(name);
                    return;
                }
                timer(Duration::from_millis(100)).await;
            }
            wb.quick_fail("The table couldn't be read.");
        });
    }
}

/// A table's name as a Python variable: letters, digits and underscores,
/// not starting with a digit.
pub fn table_variable(table: &str) -> String {
    let mut name: String = table
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    name
}

/// pandas reading `file` (relative to the project, the session's folder)
/// into `name`.
pub fn read_table_code(name: &str, file: &str) -> String {
    let quoted = serde_json::to_string(file).unwrap_or_else(|_| format!("{file:?}"));
    format!("{name} = __import__(\"pandas\").read_csv({quoted})")
}
