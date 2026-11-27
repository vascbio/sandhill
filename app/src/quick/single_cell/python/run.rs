//! The Python steps on the workbench: finding and starting the Python a
//! Python analysis runs in (the pinned sandhill-omicverse, else the
//! person's own OmicVerse), following what a running step prints,
//! Change… and the runs. Nothing here holds the session across an await.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, Event, GuidedPythonReadiness, GuidedStepId, QuickRequest, SC_PYTHON_CLUSTERED,
    SC_PYTHON_FILTERED, SC_PYTHON_NORMALISED, ScPythonQualityMode,
};

use super::{
    PyCutoffFields, PyForm, PythonUse, STARTING, block, choose, is_python, last_clustering,
    last_cutoffs, last_normalisation, probe_order, progress_line, settles,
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
            let ask = |kernel: Option<String>| {
                daemon.call::<GuidedPythonReadiness>(Call::GuidedPythonReadiness {
                    kernel,
                    project: Some(project.clone()),
                })
            };
            let mut failed = None;
            let pin = match ask(None).await {
                Ok(answer) => Some(answer),
                Err(err) => {
                    failed = Some(format!("{err:#}"));
                    None
                }
            };
            // Each Python is asked about until the version Sandhill tested
            // turns up: nothing after it can do better.
            let mut probed = Vec::new();
            if pin.as_ref().is_none_or(|p| p.pinned.kernel.is_none()) {
                for kernel in &order {
                    match ask(Some(kernel.clone())).await {
                        Ok(answer) => {
                            let best = settles(&answer);
                            probed.push((kernel.clone(), answer));
                            if best {
                                break;
                            }
                        }
                        Err(err) => failed = Some(format!("{err:#}")),
                    }
                }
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
        // No tables are read into Python: the steps read their own files.
        let mut blocked = false;
        self.update_quick(|q| {
            q.loaded_in = Some(session.clone());
            if q.busy.as_deref() == Some(STARTING) {
                q.busy = None;
            }
            blocked = block(&q.python, GuidedStepId::Samples, true).is_some();
        });
        // A Python known to lack what reading needs isn't asked to read.
        if loaded_in.as_deref() != Some(&session) && !blocked {
            self.sc_maybe_read();
        }
    }

    /// Opening a step that can't run in the chosen Python asks again, so
    /// a package installed or sandhill-omicverse made since is found.
    pub fn py_recheck(&self, id: GuidedStepId) {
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
    /// it runs (R keeps its fixed lines).
    pub fn guided_progress(&self, event: &Event) {
        if event.msg_type != "stream" || event.content["name"] != "stdout" {
            return;
        }
        let Some(text) = event.content["text"].as_str() else {
            return;
        };
        let follows = self
            .with_quick_untracked(|q| {
                q.busy.is_some()
                    && q.loaded_in.as_deref() == Some(event.session.as_str())
                    && q.analysis.as_ref().is_some_and(is_python)
            })
            .unwrap_or(false);
        if follows && let Some(line) = progress_line(text) {
            self.update_quick(|q| q.progress = Some(line));
        }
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
    fn py_blocked(&self, id: GuidedStepId) -> bool {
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
}
