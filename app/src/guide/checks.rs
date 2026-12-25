//! The Guide's commands for the check aid (`src/checks.rs`), each doing
//! what its click does: `guide tab`, `guide layout guided`, `guide step 2`,
//! `guide run`...
//!
//! - `tab`: the Guide tab; `toggle`: the ☰ menu's Close Guide / Show Guide;
//! - `layout guided|full`: the ☰ menu's Guided layout, on or off;
//! - `step N`: a step's line in the rail (from 1);
//! - `run`, `continue`, `change`: the open step's footer buttons (Run,
//!   Continue, and Change… where it shows or hides the choices; in a
//!   Python analysis's Quality check, its cutoffs); `render`: the report
//!   made into HTML with Quarto; `sc-integrate on|off`: Correct for Sample
//!   Differences (Normalise's, in Python); `sc-name CLUSTER NAME`: a
//!   cluster's name typed;
//! - a Python analysis's choices (`quick::single_cell::python`): the Quality
//!   check's Change… with `py-cutoffs fixed|mads` (its pills), `py-counts
//!   N`, `py-genes N`, `py-mito N` (typed), `py-doublets on|off` (Remove
//!   doublets), `py-apply` (Apply Cutoffs) and `py-cancel` (Cancel);
//!   Normalise's `py-variable-genes N` and `py-dims N` (typed); Clusters'
//!   `py-resolution auto|N` (Choose Automatically, or Set It with N typed);
//!   Name the clusters' `py-suggest-scsa` (Suggest Names with SCSA, which
//!   opens the database's review until it is in the analysis),
//!   `py-use-scsa CLUSTER` and `py-use-ai CLUSTER` (each suggestion's Use),
//!   `py-database-cancel` and `py-database-download` (the review's Cancel
//!   and Download);
//! - a Western blot's (`quick::guided::blots`): `continue` as each step's
//!   Continue; `blots-names A\tB…` (Paste the Loading Order…'s names),
//!   `blots-sizes 250,150…` (the marker's sizes), `blots-holds N
//!   sample|marker|empty|not-used`, `blots-confirm` (Confirm the Lanes and
//!   Samples), `blots-picture NAME` (a picture's pill), `blots-click LANE
//!   ROW` (a click on the picture, in its pixels, lanes from 1) and
//!   `blots-lane N` (a lane's column, its profile shown); `blots-divide
//!   total|nothing|NAME` and `blots-show fold|measured` (Normalise's
//!   pills), `blots-change` and `blots-figure-options` (Compare groups'
//!   Change… and the blot figure's Options… dialog), with its
//!   `blots-figure-preview`, `blots-figure-keep`, `blots-figure-cancel` and
//!   `blots-figure-lane N` (a lane's tick, from 1);
//! - ATAC-seq Pathways' Change…: `atac-regions every|promoters` (its
//!   Regions pills);
//! - Compare conditions' Change… (`change` opens and closes it), its
//!   `compare-padj N`, `compare-lfc N`, `compare-min-cells N` (typed) and
//!   `compare-apply` (Apply);
//! - Python's Pathways: `py-method ora|gsea` and `py-library ID` (their
//!   pills), `py-term-padj N`, `py-min-size N`, `py-max-size N` (typed);
//!   `run` is Find Pathways, or Download and Find Pathways, which opens
//!   the download's review; `py-genesets-cancel` and `py-genesets-download`
//!   are the review's Cancel and Download and Find Pathways;
//! - `start-again`: the ☰ menu's Start Again in R… (or Python…) in a
//!   single-cell analysis, which opens its card; `start-again-cancel` and
//!   `start-again-confirm`: the card's Cancel and Start Again in R (which
//!   makes the new analysis, only ever with a test home and a test daemon);
//! - `start-an-analysis`: the single-sample ATAC result's Start an
//!   Analysis… (Welcome on Start an Analysis, on the analysis's device);
//!   `use-server`: the reads' Use a Server… (Welcome with the Connect to
//!   Server card);
//! - `leave SAMPLE REASON`: Leave Out a Sample… with its reason typed;
//! - `figure N`: the open step's figure thumbnail N (from 1), pressed;
//! - `cutoffs PADJ LFC`: Find changed genes' cutoffs saved, as their Save
//!   does;
//! - `scroll Y`: the open step's page scrolled to Y points from its top;
//! - `comparison N`: the open step's Nth comparison (from 1) opened or
//!   folded, as a click on its row (Pathways, Find changed genes);
//! - the FASTQ steps (`quick::guided::reads`): `reads-organism
//!   human|mouse`, `reads-tick N on|off` (from 1; `all` for the header's),
//!   `reads-rename N NAME`, `reads-confirm` (every guess), Count the
//!   reads' `reads-change` (Change… or Hide Choices), `reads-cores N`
//!   (typed), and phase 2 and 3's `reads-organism other|own|SPECIES`
//!   (Other…, Use Your Own Files… or an Ensembl species such as
//!   danio_rerio), `reads-own-name NAME`, `reads-own-choose
//!   genome|transcripts|annotation` (after `pick PATH`), `reads-own-use`
//!   (Use These Files), `reads-own-cancel`, `reads-go-on SAMPLE`,
//!   `reads-dont-count SAMPLE`, `reads-go-on-all`, `reads-open-reads`
//!   (Choose the Files in Your Reads, Change the Organism…),
//!   `reads-smaller` (Use the Smaller Index), `reads-try-again`,
//!   `reads-leave-out` (asks in the row), `reads-leave-out-confirm`,
//!   `reads-ask-cancel`, `reads-clean` (asks in the row),
//!   `reads-clean-confirm`, `reads-clean-cancel`, `reads-send` (Download on
//!   This Mac and Send's review), `reads-send-run` (Download and Send or
//!   Send Files), `reads-send-stop`;
//!   and `reads-cores N`
//!   (typed), `reads-keep on|off`, `reads-apply`, `reads-review` (Set Up
//!   and Count), `reads-allow on|off` (the login node's tick),
//!   `reads-script`, `reads-cancel`, `reads-count` (the review's verb:
//!   installs and downloads, so only in a test home), `reads-stop-ask`,
//!   `reads-stop-cancel`, `reads-stop`, `reads-continue` (Continue
//!   Counting), `reads-log` (Show Log), `reads-reference PATH` (the
//!   reference folder, as Change… chooses it) and `reads-state` (the
//!   count's stage, samples done and the footer's line);
//! - the full pipeline (`quick::guided::reads::pipeline`): `pipeline-way
//!   quick|pipeline` (Use the Quick Count, Use the Full Pipeline…, Also Run
//!   the Full Pipeline… and the pills), `pipeline-change` (Change… or Hide
//!   Choices), `pipeline-cores N` (typed), `pipeline-apply`,
//!   `pipeline-review` (Set Up and Count), `pipeline-files` (Show or Hide
//!   the Files), `pipeline-allow on|off`, `pipeline-cancel`,
//!   `pipeline-count` (the review's verb: only in a test home),
//!   `pipeline-stop-ask`, `pipeline-stop-cancel`, `pipeline-stop`,
//!   `pipeline-continue` (Continue Counting and Try Again), `pipeline-log`,
//!   `pipeline-delete work|alignments` (asks in the row),
//!   `pipeline-delete-confirm`, `pipeline-ask-cancel`, `pipeline-report`
//!   (Read quality's Open the Full Report), `pipeline-send` (a reference
//!   failure's Download on This Mac and Send: its review), `pipeline-send-run`
//!   (Download and Send or Send Files), `pipeline-send-stop` and
//!   `pipeline-state` (the run's stage, samples done, the work folder and the
//!   alignments);
//! - figure options (`quick::guided::figure_options`): `options N`, the
//!   open step's figure N's Options… dialog; `option KEY VALUE`, one option
//!   changed as its control does, drawn by nothing until Preview or Keep
//!   (`scheme sandhill|colour-blind|own`,
//!   `colour higher|lower|unchanged|group-N CODE`, `labelled N`, `text N`,
//!   `dots by_average|small|medium|large`, `genes TEXT`, `fold N`,
//!   `significance N`, `up TEXT`, `down TEXT`, `title TEXT`, `terms N`,
//!   `wrap N`, `genes-shown N`, `gene-names shown|hidden`, `sample-names
//!   shown|hidden`, `colour-by FACTOR|grouping`, `shape-by FACTOR|none`,
//!   `same on|off`, `other higher|lower|unchanged|group-N`);
//!   `options-preview`, `options-keep`, `options-cancel`, `options-reset`
//!   (the dialog's buttons); `options-state` logs the dialog;
//! - the AI and the Guide (`quick::guided::ai`): `ask step`, `ask figure N`
//!   and `ask check N` (from 1, the open step's warnings): Ask AI on the
//!   step's title line, under a figure or at the end of a warning;
//!   `suggestion apply N` and `suggestion dismiss N`: the buttons of the
//!   open step's waiting card N (from 1, newest first); `suggestions`
//!   logs every suggestion the analysis keeps and its state;
//! - `state`: logs the Guide's state: shown or not, the layout, the steps
//!   and their status, the open step and the footer's problem; in a Python
//!   analysis also the Python it uses (kernel, OmicVerse's version and
//!   compatibility) and the footer's line;
//! - a run of several experiments' Experiments step
//!   (`quick::guided::reads::experiments`): `experiments make` (Make the
//!   Analyses, every one left), `experiments move SAMPLE [TO]` (Move to…;
//!   no TO: Not in an Experiment), `experiments rename FROM => TO`
//!   (Rename…), `experiments state` (logs the step's experiments, their
//!   samples and analyses, and its lines), `experiments similarity`
//!   (the figure), and `experiments into NAME`, `experiments choose N`,
//!   `experiments confirm`, `experiments cancel` (the plan handoff);
//! - a step stopped on "Missing R packages" (`missing_packages`):
//!   `install-packages` (Install beside the line), `install-review` (the
//!   review's Install), `install-done` (Done) and `install-state` (logs
//!   where the install is; at the review, its folder and sources).

use sandhill_proto::{GuidedStepId, ScPythonQualityMode};

use crate::quick::guided::{finished, open_step};
use crate::quick::single_cell::python as py;
use crate::workbench::Workbench;

pub fn run(wb: &Workbench, line: &str) -> Result<Option<String>, String> {
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = arg.trim();
    let open = || {
        wb.with_quick_untracked(|q| q.analysis.as_ref().and_then(|a| open_step(a, q.step_open)))
            .flatten()
            .ok_or("no guided analysis is open")
    };
    if matches!(cmd, "size" | "run")
        && let Some(a) = wb.guided_analysis()
        && a.kind == sandhill_proto::GuidedKind::SampleSize
    {
        return crate::quick::guided::view::sample_size::check(wb, &a.steps[0], cmd, arg);
    }
    if cmd.starts_with("design-") {
        return crate::quick::guided::design::check(wb, cmd, arg);
    }
    match cmd {
        "install-packages" | "install-review" | "install-done" | "install-state" => {
            let said = crate::missing_packages::guide_check(wb, open()?, cmd)?;
            return Ok((!said.is_empty()).then_some(said));
        }
        "options" => {
            let n: usize = arg.parse().map_err(|_| format!("no figure {arg:?}"))?;
            let id = open()?;
            let file = wb
                .guided_analysis()
                .and_then(|a| a.steps.iter().find(|s| s.id == id).cloned())
                .and_then(|s| s.figures.get(n.saturating_sub(1)).map(|f| f.file.clone()))
                .ok_or(format!("no figure {n} in the open step"))?;
            wb.figure_options_open(id, &file);
            return Ok(Some(format!("options: {file}")));
        }
        "option" => {
            let (key, value) = arg.split_once(' ').unwrap_or((arg, ""));
            wb.figure_options_check(key, value.trim())?;
        }
        "options-preview" => wb.figure_options_preview(),
        "options-keep" => wb.figure_options_keep(),
        "options-cancel" => wb.figure_options_cancel(),
        "options-reset" => wb.figure_options_reset(),
        "options-state" => {
            let state = wb
                .guide
                .options
                .with_untracked(|open| {
                    open.as_ref().map(|p| {
                        format!(
                            "options: {} drawn {:?} of {} note {:?} not found {:?} busy {}",
                            p.title(),
                            p.drawn,
                            p.generation,
                            p.note,
                            p.not_found,
                            p.busy()
                        )
                    })
                })
                .unwrap_or_else(|| "options: closed".into());
            return Ok(Some(state));
        }
        "experiments" => return experiments(wb, arg),
        "figure" => {
            let n: usize = arg.parse().map_err(|_| format!("no figure {arg:?}"))?;
            let id = open()?;
            let file = wb
                .guided_analysis()
                .and_then(|a| a.steps.iter().find(|s| s.id == id).cloned())
                .and_then(|s| s.figures.get(n.saturating_sub(1)).map(|f| f.file.clone()))
                .ok_or(format!("no figure {n} in the open step"))?;
            wb.open_guide_figure(id, &file);
            return Ok(Some(format!("figure: {file}")));
        }
        "ask" => {
            use crate::quick::guided::ai::About;
            let id = open()?;
            if !nsh_core::prelude::untracked(|| wb.guide_ai_shown()) {
                return Err("the Guide shows no Ask AI: no agent is signed in, or the right column is hidden".into());
            }
            let step = wb
                .guided_analysis()
                .and_then(|a| a.steps.iter().find(|s| s.id == id).cloned())
                .ok_or("no open step")?;
            let (what, n) = arg.split_once(' ').unwrap_or((arg, "1"));
            let n: usize = n.parse().map_err(|_| format!("no number {n:?}"))?;
            let about = match what {
                "step" => About::Step,
                "figure" => step
                    .figures
                    .get(n.saturating_sub(1))
                    .map(|f| About::Figure {
                        file: f.file.clone(),
                        label: f.label.clone(),
                    })
                    .ok_or(format!("no figure {n} in the open step"))?,
                "check" => step
                    .checks
                    .iter()
                    .filter(|c| c.outcome != sandhill_proto::GuidedOutcome::Pass)
                    .nth(n.saturating_sub(1))
                    .map(|c| About::Check {
                        text: c.text.clone(),
                        outcome: c.outcome,
                    })
                    .ok_or(format!("no warning {n} in the open step"))?,
                other => return Err(format!("ask step, figure N or check N, not {other:?}")),
            };
            wb.guide_ask(id, about);
        }
        "suggestion" => {
            let id = open()?;
            let (what, n) = arg.split_once(' ').unwrap_or((arg, "1"));
            let n: usize = n.parse().map_err(|_| format!("no number {n:?}"))?;
            let waiting = wb.guide.suggestions.with_untracked(|list| {
                crate::quick::guided::ai::waiting(list, id)
                    .get(n.saturating_sub(1))
                    .map(|s| s.id.clone())
            });
            let waiting = waiting.ok_or(format!("no waiting suggestion {n} on the open step"))?;
            match what {
                "apply" => wb.guide_suggestion_apply(&waiting),
                "dismiss" => wb.guide_suggestion_dismiss(&waiting),
                other => return Err(format!("suggestion apply or dismiss, not {other:?}")),
            }
        }
        "suggestions" => {
            let list = wb.guide.suggestions.with_untracked(|list| {
                list.iter()
                    .map(|s| format!("{} {:?} {:?} {:?}", s.id, s.step, s.state, s.title))
                    .collect::<Vec<_>>()
            });
            return Ok(Some(format!("suggestions: {}", list.join(" · "))));
        }
        "tab" => wb.select_guide(),
        "toggle" => wb.toggle_guide_from_menu(),
        "layout" => wb.use_guided_layout(arg == "guided"),
        "step" => {
            let n: usize = arg.parse().map_err(|_| format!("no step {arg:?}"))?;
            let id = wb
                .guided_analysis()
                .and_then(|a| a.steps.get(n.saturating_sub(1)).map(|s| s.id))
                .ok_or(format!("no step {n}"))?;
            wb.guided_open(id);
        }
        "run" if wb.guide_is_python() => match open()? {
            GuidedStepId::Samples => return Err("Your samples has no Run".into()),
            GuidedStepId::Quality => wb.py_run_quality(),
            GuidedStepId::Normalise => wb.py_run_normalise(),
            GuidedStepId::Clusters => wb.py_run_clusters(),
            GuidedStepId::Markers => wb.py_run_markers(),
            GuidedStepId::Names => wb.py_run_names(),
            GuidedStepId::Compare => wb.py_run_compare(),
            GuidedStepId::Pathways => wb.py_pathways_go(),
            GuidedStepId::Report => wb.guided_report(false),
            GuidedStepId::Reads
            | GuidedStepId::CountReads
            | GuidedStepId::FindPeaks
            | GuidedStepId::ReadQuality
            | GuidedStepId::Experiments => {
                return Err("Use the FASTQ daemon requests for this step.".into());
            }
            GuidedStepId::Design => {
                return Err("a Python analysis has no Experiment design step".into());
            }
            GuidedStepId::Images
            | GuidedStepId::Channels
            | GuidedStepId::ImageQuality
            | GuidedStepId::FindCells
            | GuidedStepId::CheckCells
            | GuidedStepId::PositiveCells
            | GuidedStepId::PositiveAreas
            | GuidedStepId::CompareGroups => {
                return Err("Use the image daemon requests for this step.".into());
            }
            GuidedStepId::Changed => {
                return Err("a Python analysis has no Changed genes step".into());
            }
            GuidedStepId::NearbyGenes | GuidedStepId::Motifs => {
                return Err("a Python analysis has no ATAC-seq steps".into());
            }
            GuidedStepId::Plates
            | GuidedStepId::Targets
            | GuidedStepId::WellChecks
            | GuidedStepId::ReferenceGenes => {
                return Err("a Python analysis has no RT-qPCR steps".into());
            }
            GuidedStepId::Blots | GuidedStepId::Lanes | GuidedStepId::Bands => {
                return Err("a Python analysis has no Western blot steps".into());
            }
        },
        "run" => {
            let single_cell = wb
                .guided_analysis()
                .is_some_and(|a| a.kind == sandhill_proto::GuidedKind::SingleCell);
            match (open()?, single_cell) {
                (
                    GuidedStepId::Reads
                    | GuidedStepId::CountReads
                    | GuidedStepId::FindPeaks
                    | GuidedStepId::ReadQuality
                    | GuidedStepId::Experiments,
                    _,
                ) => {
                    return Err("Use the FASTQ daemon requests for this step.".into());
                }
                (
                    GuidedStepId::Images
                    | GuidedStepId::Channels
                    | GuidedStepId::ImageQuality
                    | GuidedStepId::FindCells
                    | GuidedStepId::CheckCells
                    | GuidedStepId::PositiveCells
                    | GuidedStepId::PositiveAreas
                    | GuidedStepId::CompareGroups,
                    _,
                ) => {
                    return Err("Use the image daemon requests for this step.".into());
                }
                (
                    GuidedStepId::Plates
                    | GuidedStepId::Targets
                    | GuidedStepId::WellChecks
                    | GuidedStepId::ReferenceGenes,
                    _,
                ) => {
                    return Err("RT-qPCR's steps have no Run: their own buttons save.".into());
                }
                (GuidedStepId::Blots | GuidedStepId::Lanes | GuidedStepId::Bands, _) => {
                    return Err(
                        "A Western blot's steps have no Run: their own buttons save.".into(),
                    );
                }
                (GuidedStepId::Samples, _) => return Err("Your samples has no Run".into()),
                (GuidedStepId::Design, _) => wb.design_make_sheet(),
                (GuidedStepId::Quality, true) => wb.sc_run_quality(),
                (GuidedStepId::Quality, false) => wb.guided_run_quality(),
                (GuidedStepId::Normalise, _) => {
                    return Err("Normalise is coming in a later phase.".into());
                }
                (GuidedStepId::Changed, _) => wb.guided_run_changed(),
                (GuidedStepId::Pathways, true) => wb.sc_run_pathways(),
                (GuidedStepId::Pathways, false) => wb.guided_run_pathways(),
                (GuidedStepId::Clusters, _) => wb.sc_run_clusters(),
                (GuidedStepId::Markers, _) => wb.sc_run_markers(),
                (GuidedStepId::Names, _) => wb.sc_run_names(),
                (GuidedStepId::Compare, _) => wb.sc_run_compare(),
                (GuidedStepId::NearbyGenes, _) => wb.guided_run_nearby(),
                (GuidedStepId::Motifs, _) => wb.guided_run_motifs(),
                (GuidedStepId::Report, _) => wb.guided_report(false),
            }
        }
        "cutoffs" => {
            let mut numbers = arg.split_whitespace().map(str::parse::<f64>);
            let (Some(Ok(padj)), Some(Ok(lfc))) = (numbers.next(), numbers.next()) else {
                return Err("cutoffs PADJ LFC".into());
            };
            wb.guided_change_cutoffs(sandhill_proto::QuickCutoffs { padj, lfc });
        }
        "render" => wb.guided_report(true),
        "sc-integrate" if wb.guide_is_python() => wb.py_set_integration(arg == "on"),
        "sc-integrate" => wb.sc_set_integration(arg == "on"),
        "py-cutoffs" => {
            let mode = match arg {
                "fixed" => ScPythonQualityMode::Fixed,
                "mads" => ScPythonQualityMode::Mads,
                _ => return Err("py-cutoffs fixed|mads".into()),
            };
            python_cutoffs_open(wb)?;
            wb.py_cutoffs_mode(mode);
        }
        "py-counts" => wb.py_type("counts", arg)?,
        "py-genes" => wb.py_type("genes", arg)?,
        "py-mito" => wb.py_type("mito", arg)?,
        "py-doublets" => {
            python_cutoffs_open(wb)?;
            wb.py_change_cutoffs(|f| f.doublets = arg == "on");
        }
        "py-apply" => {
            python_cutoffs_open(wb)?;
            wb.py_close_cutoffs(true);
        }
        "py-cancel" => {
            python_cutoffs_open(wb)?;
            wb.py_close_cutoffs(false);
        }
        "py-variable-genes" => wb.py_type("variable-genes", arg)?,
        "py-dims" => wb.py_type("dims", arg)?,
        "py-resolution" if arg == "auto" => wb.py_set_automatic(true),
        "py-resolution" => {
            wb.py_set_automatic(false);
            wb.py_type("resolution", arg)?;
        }
        "py-suggest-scsa" => wb.py_suggest_scsa(),
        "py-use-scsa" => wb.py_use_scsa(arg),
        "py-use-ai" => wb.sc_use_suggestion(arg),
        "py-database-cancel" => wb.py_cancel_database(),
        "py-database-download" => wb.py_download_database(),
        "sc-name" => {
            let (cluster, name) = arg.split_once(' ').ok_or("sc-name CLUSTER NAME")?;
            wb.sc_type_name(cluster, name.trim())?;
        }
        "continue"
            if wb
                .guided_analysis()
                .is_some_and(|a| crate::quick::guided::blots::is_blots(&a)) =>
        {
            match open()? {
                GuidedStepId::Blots => wb.blots_continue(),
                GuidedStepId::Lanes => {
                    wb.update_quick(|q| q.step_open = Some(GuidedStepId::Samples))
                }
                GuidedStepId::Samples => wb.blots_save_samples(),
                GuidedStepId::Bands => wb.blots_continue_bands(),
                GuidedStepId::Normalise => wb.blots_normalise(None, None, None, true),
                GuidedStepId::CompareGroups => wb.blots_continue_compare(),
                other => return Err(format!("{} has no Continue here", other.label())),
            }
        }
        "blots-names" => {
            wb.blots_ask(Some(crate::quick::guided::blots::Asking::Paste));
            if let Some((_, field)) = wb.guide.blots.with_untracked(|g| g.asking) {
                field.set(arg.replace("\\t", "\t"));
            }
            wb.blots_answer();
        }
        "blots-sizes" => {
            wb.blots_ask(Some(crate::quick::guided::blots::Asking::Sizes));
            if let Some((_, field)) = wb.guide.blots.with_untracked(|g| g.asking) {
                field.set(arg.to_string());
            }
            wb.blots_answer();
        }
        "blots-holds" => {
            let (n, holds) = arg.split_once(' ').ok_or("blots-holds N HOLDS")?;
            let n: usize = n.parse().map_err(|_| format!("no lane {n:?}"))?;
            let holds = match holds.trim() {
                "sample" => sandhill_proto::BlotLaneHolds::Sample,
                "marker" => sandhill_proto::BlotLaneHolds::Marker,
                "empty" => sandhill_proto::BlotLaneHolds::Empty,
                "not-used" => sandhill_proto::BlotLaneHolds::NotUsed,
                other => return Err(format!("no holds {other:?}")),
            };
            wb.blots_holds(n.saturating_sub(1), holds);
        }
        "blots-confirm" => wb.blots_confirm_lanes(),
        "blots-picture" => {
            let id = wb
                .guide
                .blots
                .with_untracked(|g| {
                    g.blots.as_ref().and_then(|b| {
                        b.pictures
                            .iter()
                            .find(|p| p.protein.as_deref() == Some(arg))
                            .map(|p| p.id.clone())
                    })
                })
                .ok_or(format!("no picture shows {arg:?}"))?;
            wb.blots_show_picture(id);
        }
        "blots-click" => {
            let (lane, row) = arg.split_once(' ').ok_or("blots-click LANE ROW")?;
            let lane: u32 = lane.parse().map_err(|_| format!("no lane {lane:?}"))?;
            let row: f64 = row.trim().parse().map_err(|_| format!("no row {row:?}"))?;
            wb.blots_click(lane.saturating_sub(1), row);
        }
        "blots-lane" => {
            let n: u32 = arg.parse().map_err(|_| format!("no lane {arg:?}"))?;
            wb.blots_select_lane(n.saturating_sub(1));
        }
        // Normalise: `blots-divide total|nothing|NAME`, `blots-show
        // fold|measured`; Compare groups: `blots-change` (Change…),
        // `blots-figure-options` (the blot figure's Options…).
        "blots-divide" => {
            let divide = match arg.trim() {
                "total" => sandhill_proto::BlotDivide::Total,
                "nothing" => sandhill_proto::BlotDivide::Nothing,
                name => sandhill_proto::BlotDivide::Protein(name.to_string()),
            };
            wb.blots_normalise(Some(divide), None, None, false);
        }
        "blots-show" => {
            let show = match arg.trim() {
                "measured" => sandhill_proto::BlotShow::AsMeasured,
                _ => sandhill_proto::BlotShow::FoldOfReference,
            };
            wb.blots_normalise(None, Some(show), None, false);
        }
        "blots-change" => wb.blots_change_open(true),
        "blots-figure-options" => wb.blots_figure_options(true),
        "blots-figure-preview" => wb.blots_figure_preview(),
        // A lane's tick in the dialog, by its number from 1 (the marker's
        // lane counted).
        "blots-figure-lane" => {
            let lane = arg
                .parse::<u32>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .ok_or(format!("no lane {arg:?}"))?;
            wb.blots_figure_option(move |o, g| {
                let Some(b) = g.blots.as_ref() else {
                    return;
                };
                let membrane = o
                    .membrane
                    .or_else(|| b.figure.as_ref().map(|f| f.membrane))
                    .unwrap_or(1);
                let Some(m) = b.membranes.iter().find(|m| m.membrane == membrane) else {
                    return;
                };
                let mut lanes: Vec<u32> = if o.lanes.is_empty() {
                    m.lanes
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.holds == sandhill_proto::BlotLaneHolds::Sample)
                        .map(|(i, _)| i as u32)
                        .collect()
                } else {
                    o.lanes.clone()
                };
                if lanes.contains(&lane) {
                    lanes.retain(|x| *x != lane);
                } else {
                    lanes.push(lane);
                    lanes.sort_unstable();
                }
                o.lanes = lanes;
            });
        }
        "blots-figure-keep" => wb.blots_figure_keep(),
        "blots-figure-cancel" => wb.blots_figure_options(false),
        "blots-save-figure" => wb.blots_save_figure(),
        "continue" => {
            let id = open()?;
            let single_cell = wb
                .guided_analysis()
                .is_some_and(|a| a.kind == sandhill_proto::GuidedKind::SingleCell);
            match id {
                GuidedStepId::Samples if single_cell => wb.sc_continue_samples(),
                GuidedStepId::Samples
                    if wb
                        .guided_analysis()
                        .is_some_and(|a| crate::quick::guided::images::is_images(&a)) =>
                {
                    wb.images_save_samples()
                }
                GuidedStepId::Samples => wb.guided_continue_samples(),
                GuidedStepId::Reads => wb.reads_continue_from_reads(),
                GuidedStepId::Images => wb.images_confirm(Some(GuidedStepId::Channels)),
                GuidedStepId::Channels => wb.images_save_channels(),
                _ => wb.guided_open_next(id),
            }
        }
        cmd if cmd.starts_with("images-") => return images(wb, cmd, arg),
        cmd if cmd.starts_with("reads-") => return reads(wb, cmd, arg),
        cmd if cmd.starts_with("pipeline-") => return pipeline(wb, cmd, arg),
        // A Python analysis's Quality check: Change… shows its cutoffs.
        "change" if wb.guide_is_python() && open()? == GuidedStepId::Quality => {
            if wb
                .guide
                .sc
                .with_untracked(|sc| sc.py.as_ref().is_some_and(|f| f.cutoff_fields.is_some()))
            {
                wb.py_close_cutoffs(false);
            } else {
                wb.py_open_cutoffs();
            }
        }
        // Compare conditions' Change… opens its numbers (both languages).
        "change" if open()? == GuidedStepId::Compare => {
            if wb
                .guide
                .sc
                .with_untracked(|sc| sc.compare.as_ref().is_some_and(|f| f.editor.is_some()))
            {
                wb.sc_close_compare_choices(false);
            } else {
                wb.sc_open_compare_choices();
            }
        }
        // As the footer's Change… does: Find changed genes shows or hides
        // its comparison choices (part 3 of the plan).
        "change" => match open()? {
            sandhill_proto::GuidedStepId::Changed => {
                wb.update_quick(|q| q.show_differential = !q.show_differential)
            }
            id => wb.guided_toggle_choices(id),
        },
        "compare-padj" | "compare-lfc" | "compare-min-cells" => {
            let editor = wb
                .guide
                .sc
                .with_untracked(|sc| sc.compare.as_ref().and_then(|f| f.editor.clone()))
                .ok_or("Compare conditions' Change… isn't open")?;
            let field = match cmd {
                "compare-padj" => editor.padj,
                "compare-lfc" => editor.lfc,
                _ => editor.min_cells,
            };
            field.set(arg.to_string());
        }
        "compare-apply" => wb.sc_close_compare_choices(true),
        "atac-regions" => {
            let promoters_only = match arg {
                "every" => false,
                "promoters" => true,
                _ => return Err("atac-regions every|promoters".into()),
            };
            wb.quick_set_enrichment(|c| c.promoters_only = promoters_only);
        }
        "py-method" => {
            let method = match arg {
                "ora" => sandhill_proto::ScEnrichMethod::Ora,
                "gsea" => sandhill_proto::ScEnrichMethod::Gsea,
                _ => return Err("py-method ora|gsea".into()),
            };
            wb.py_change_pathways(|f| f.method = method);
        }
        "py-library" => {
            let library: sandhill_proto::ScPathwayLibrary =
                serde_json::from_value(serde_json::Value::String(arg.into()))
                    .map_err(|_| format!("no gene set library {arg:?}"))?;
            wb.py_change_pathways(|f| f.library = library);
        }
        "py-term-padj" | "py-min-size" | "py-max-size" => {
            let form = wb
                .guide
                .sc
                .with_untracked(|sc| sc.py_pathways.clone())
                .ok_or("no Python Pathways is open")?;
            let field = match cmd {
                "py-term-padj" => form.term_padj,
                "py-min-size" => form.min_size,
                _ => form.max_size,
            };
            field.set(arg.to_string());
            wb.py_pathways_changed();
        }
        "py-genesets-cancel" => wb.py_cancel_gene_sets(),
        "py-genesets-download" => wb.py_download_gene_sets(),
        "leave" => {
            let (sample, reason) = arg.split_once(' ').ok_or("leave SAMPLE REASON")?;
            wb.guided_leave_out(sample.to_string(), reason.to_string());
        }
        "start-again" => {
            if nsh_core::prelude::untracked(|| wb.start_again_language()).is_none() {
                return Err(
                    "only a single-cell analysis starts again in the other language".into(),
                );
            }
            wb.ask_start_again();
        }
        "start-again-cancel" => wb.cancel_start_again(),
        "start-again-confirm" => wb.start_again(),
        "start-an-analysis" => wb.guide_start_an_analysis(),
        "use-server" => wb.reads_use_server(),
        // Opens or folds the open step's Nth comparison (from 1), as a
        // click on its row does (pathways-plan P2).
        "comparison" => {
            let n: usize = arg
                .parse()
                .map_err(|_| format!("comparison {arg:?}: give its place, from 1"))?;
            let id = open()?;
            let names: Vec<String> = match id {
                GuidedStepId::Pathways => wb
                    .guided_analysis()
                    .and_then(|a| a.steps.iter().find(|s| s.id == id).cloned())
                    .map(|step| {
                        crate::quick::pathways::enrich_runs(&step.requests)
                            .map(|(_, settings)| settings.object.clone())
                            .collect()
                    })
                    .unwrap_or_default(),
                _ => wb
                    .with_quick_untracked(|q| {
                        crate::quick::guided::run::results_of(q)
                            .into_iter()
                            .map(|(table, _)| table.name)
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            let name = names
                .get(n.wrapping_sub(1))
                .ok_or(format!("no comparison {n}"))?;
            let key = crate::quick::guided::view::comparison_key(id, name);
            wb.guide.opened.update(|o| {
                if !o.remove(&key) {
                    o.insert(key);
                }
            });
        }
        "scroll" => {
            let y: f32 = arg.parse().map_err(|_| format!("no offset {arg:?}"))?;
            wb.guide.page.scroll_to(
                nsh_core::prelude::point(nsh_core::prelude::px(0.0), nsh_core::prelude::px(y)),
                false,
            );
        }
        "state" => return Ok(Some(state(wb))),
        other => return Err(format!("unknown Guide command {other:?}")),
    }
    Ok(None)
}

/// What the Guide shows, in one line.
fn state(wb: &Workbench) -> String {
    let shown = nsh_core::prelude::untracked(|| wb.guide_active());
    let visible = wb.guide_tab_visible_untracked();
    let guided = wb.guide.guided.get_untracked();
    let l = wb.layout;
    let panes = format!(
        "files {} agents {} middle {:?}",
        l.show_left.get_untracked(),
        l.show_right.get_untracked(),
        l.middle_vertical.get_untracked()
    );
    let steps = wb
        .with_quick_untracked(|q| {
            q.analysis.as_ref().map(|a| {
                let open = open_step(a, q.step_open);
                a.steps
                    .iter()
                    .map(|s| {
                        format!(
                            "{}{}={:?}{}",
                            if open == Some(s.id) { "*" } else { "" },
                            s.id.label(),
                            s.status,
                            if finished(s.status) && !s.figures.is_empty() {
                                format!("({} figures)", s.figures.len())
                            } else {
                                String::new()
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
        })
        .flatten()
        .unwrap_or_else(|| "no analysis".into());
    let (busy, error, loaded) = wb
        .with_quick_untracked(|q| (q.busy.clone(), q.error.clone(), q.loaded_in.is_some()))
        .unwrap_or_default();
    let again = wb.guide.start_again.get_untracked().map(|a| {
        format!(
            "; start again: {} as {:?}{}{}",
            a.language.label(),
            a.name,
            if a.busy { ", busy" } else { "" },
            a.error
                .map(|e| format!(", error {e:?}"))
                .unwrap_or_default()
        )
    });
    format!(
        "guide: tab {visible}, shown {shown}, guided layout {guided}; {panes}; R {}; busy {busy:?}; error {error:?}; steps: {steps}{}{}{}",
        if loaded { "ready" } else { "not ready" },
        python_state(wb).unwrap_or_default(),
        images_state(wb).unwrap_or_default(),
        again.unwrap_or_default()
    )
}

/// An immunofluorescence analysis's part of `state`: the revision held,
/// whether a save or a job's start is on its way or the record is being
/// read again after one, the job running and the images Guide's error.
fn images_state(wb: &Workbench) -> Option<String> {
    wb.guide.images.with_untracked(|g| {
        let imaging = g.imaging.as_ref()?;
        Some(format!(
            "; images: revision {}, sending {}, reading {}, running {:?}, error {:?}",
            imaging.revision,
            g.sending,
            g.reading,
            g.running.as_ref().map(|r| r.work),
            g.error
        ))
    })
}

/// A Python analysis's part of `state`: the Python the Guide uses (its
/// kernel, OmicVerse's version and compatibility, or why none can run the
/// steps) and the open step's footer line.
fn python_state(wb: &Workbench) -> Option<String> {
    let q = wb.with_quick_untracked(Clone::clone)?;
    let analysis = q.analysis.clone().filter(py::is_python)?;
    let python = match (&q.python.kernel, q.python.selected(), &q.python.unusable) {
        (_, _, Some(reason)) => format!("none: {}", reason.text()),
        (Some(kernel), Some(selected), _) => format!(
            "kernel {kernel}, OmicVerse {}, {:?}{}",
            selected.omicverse_version.as_deref().unwrap_or("unknown"),
            selected.compatibility,
            if q.python.is_pin() { ", pinned" } else { "" }
        ),
        (Some(kernel), None, _) => format!("kernel {kernel}"),
        (None, _, _) => "not chosen yet".into(),
    };
    let open = open_step(&analysis, q.step_open)?;
    let step = analysis.steps.iter().find(|s| s.id == open)?.clone();
    let width = wb.layout.window.get_untracked().0;
    let shown = crate::quick::guided::view::Shown {
        wb: wb.clone(),
        q,
        analysis,
        links: wb.guide.links.get_untracked(),
        sc: wb.guide.sc.get_untracked(),
        editor: nsh_core::prelude::untracked(|| wb.layout.widths(width).1),
    };
    let footer = crate::quick::guided::view::footer_text(&shown, &step);
    Some(format!("; python: {python}; footer: {footer}"))
}

/// The Python Quality check's Change… is open (its commands need it).
fn python_cutoffs_open(wb: &Workbench) -> Result<(), String> {
    wb.guide
        .sc
        .with_untracked(|sc| sc.py.as_ref().is_some_and(|f| f.cutoff_fields.is_some()))
        .then_some(())
        .ok_or_else(|| "the Quality check's Change… isn't open".into())
}

/// The full pipeline's commands, each doing what its click does.
fn pipeline(wb: &Workbench, cmd: &str, arg: &str) -> Result<Option<String>, String> {
    use crate::quick::guided::reads::pipeline::Way;
    use crate::quick::guided::reads::reference_send::{Sender, TransferAction};
    use sandhill_proto::PipelineDeleteKind;
    match cmd {
        "pipeline-way" => wb.reads_set_way(match arg {
            "quick" => Way::Quick,
            "pipeline" => Way::Pipeline,
            _ => return Err("pipeline-way quick|pipeline".into()),
        }),
        "pipeline-change" => wb.pipeline_toggle_choices(),
        "pipeline-cores" => wb.guide.reads_cores.set(arg.to_string()),
        "pipeline-apply" => wb.pipeline_apply_choices(),
        "pipeline-review" => wb.pipeline_review(),
        "pipeline-files" => wb
            .guide
            .reads
            .update(|r| r.pipeline.show_files = !r.pipeline.show_files),
        "pipeline-allow" => {
            let allow = match arg {
                "on" => true,
                "off" => false,
                _ => return Err("pipeline-allow on|off".into()),
            };
            wb.guide
                .reads
                .update(|r| r.pipeline.allow_login_node = allow);
        }
        "pipeline-cancel" => wb.pipeline_cancel_review(),
        "pipeline-count" => {
            let project = wb.project_path().ok_or("no project is open")?;
            crate::checks::may_install(std::path::Path::new(&project))?;
            wb.pipeline_start();
        }
        "pipeline-stop-ask" => wb.guide.reads.update(|r| r.pipeline.stop_asked = true),
        "pipeline-stop-cancel" => wb.guide.reads.update(|r| r.pipeline.stop_asked = false),
        "pipeline-stop" => wb.pipeline_stop(),
        "pipeline-continue" => wb.pipeline_continue(),
        "pipeline-log" => wb.pipeline_show_log(),
        "pipeline-send" => wb.reads_transfer_action(Sender::Pipeline, TransferAction::Open),
        "pipeline-send-run" => wb.reads_transfer_action(Sender::Pipeline, TransferAction::Start),
        "pipeline-send-stop" => wb.reads_transfer_action(Sender::Pipeline, TransferAction::Stop),
        "pipeline-delete" => wb.pipeline_ask_delete(match arg {
            "work" => PipelineDeleteKind::WorkFolder,
            "alignments" => PipelineDeleteKind::Alignments,
            _ => return Err("pipeline-delete work|alignments".into()),
        }),
        "pipeline-delete-confirm" => wb.pipeline_delete(),
        "pipeline-ask-cancel" => wb.pipeline_cancel_ask(),
        "pipeline-report" => {
            let analysis = wb.guided_analysis().ok_or("no guided analysis is open")?;
            let report = analysis
                .steps
                .iter()
                .find(|s| s.id == GuidedStepId::ReadQuality)
                .and_then(|s| s.outputs.iter().find(|f| f.ends_with(".html")).cloned())
                .ok_or("Read quality has no report")?;
            wb.guide_show_html(&report);
        }
        "pipeline-state" => {
            let r = wb.guide.reads.get_untracked();
            let g = &r.pipeline;
            let state = g.state.as_ref().map(|s| {
                format!(
                    "{:?}, {} of {} done, elapsed {}s, can continue {}, counts {:?} in use {}, work {:?}, alignments {:?}, failures {:?}",
                    s.stage,
                    s.completed_samples,
                    s.samples.len(),
                    s.elapsed_seconds,
                    s.can_continue,
                    s.counts,
                    s.counts_in_use,
                    s.work_folder.as_ref().map(|w| (&w.path, w.bytes, w.deleting)),
                    s.alignments.as_ref().map(|a| a.bytes),
                    s.failures.iter().map(|f| f.kind).collect::<Vec<_>>()
                )
            });
            let plan = g.plan.as_ref().map(|p| {
                format!(
                    "review {}, problems {:?}",
                    p.review.is_some(),
                    p.problems
                        .iter()
                        .map(|x| x.text.clone())
                        .collect::<Vec<_>>()
                )
            });
            return Ok(Some(format!(
                "pipeline: way {:?}; state {state:?}; plan {plan:?}; reviewing {}; asking {:?}; freed {:?}; errors {:?} {:?} {:?}",
                r.way, g.reviewing, g.asking, g.freed, g.state_error, g.plan_error, g.action_error
            )));
        }
        other => return Err(format!("unknown Guide command {other:?}")),
    }
    Ok(None)
}

/// The FASTQ steps' commands, each doing what its click does.
fn reads(wb: &Workbench, cmd: &str, arg: &str) -> Result<Option<String>, String> {
    use crate::quick::guided::reads::cells::Fix;
    use crate::quick::guided::reads::reference_send::TransferAction;
    use crate::quick::guided::reads::references::Pick;
    let on = || match arg {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{cmd} on|off")),
    };
    match cmd {
        "reads-organism" => match arg {
            "human" => wb.reads_set_organism(sandhill_proto::ReadsOrganism::Human),
            "mouse" => wb.reads_set_organism(sandhill_proto::ReadsOrganism::Mouse),
            "" => return Err("reads-organism human|mouse|other|own|SPECIES".into()),
            // Other…: Choose a reference.
            "other" => wb.reads_reference_pick(Pick::Open),
            // Other…, then Use Your Own Files….
            "own" => {
                wb.reads_reference_pick(Pick::Open);
                wb.reads_reference_pick(Pick::OwnFiles);
            }
            species => wb.reads_reference_pick(Pick::Published(species.to_string())),
        },
        // FASTQ phase 3: your own reference files (a `pick PATH` first
        // answers the chooser).
        "reads-own-name" => wb.guide.reads_reference_name.set(arg.to_string()),
        "reads-own-choose" => {
            use crate::quick::guided::reads::references::ReferenceFile;
            wb.reads_reference_pick(Pick::File(match arg {
                "genome" => ReferenceFile::Genome,
                "transcripts" => ReferenceFile::Transcripts,
                "annotation" => ReferenceFile::Annotation,
                _ => return Err("reads-own-choose genome|transcripts|annotation".into()),
            }));
        }
        "reads-own-use" => wb.reads_reference_pick(Pick::Apply),
        "reads-own-cancel" => wb.reads_reference_pick(Pick::Cancel),
        // FASTQ phase 2: the quick check's answers, the failures' ways
        // forward, Leave Out a Sample… and Clean Up.
        "reads-go-on" | "reads-dont-count" => {
            if arg.is_empty() {
                return Err(format!("{cmd} SAMPLE"));
            }
            let decision = if cmd == "reads-go-on" {
                sandhill_proto::ReadsCheckDecision::GoOn
            } else {
                sandhill_proto::ReadsCheckDecision::LeaveOut
            };
            wb.reads_fix(Fix::Decide(arg.to_string(), decision));
        }
        "reads-go-on-all" => {
            let names = wb.guide.reads.with_untracked(|r| {
                r.state
                    .as_ref()
                    .map(crate::quick::guided::reads::check::flagged)
                    .unwrap_or_default()
            });
            wb.reads_fix(Fix::GoOnAll(names));
        }
        "reads-open-reads" => wb.reads_fix(Fix::OpenReads),
        "reads-smaller" => wb.reads_fix(Fix::SmallerIndex),
        "reads-try-again" => wb.reads_fix(Fix::TryAgain),
        "reads-leave-out" => wb.reads_fix(Fix::PickLeaveOut),
        "reads-leave-out-confirm" => {
            let sample = wb
                .guide
                .reads
                .with_untracked(|r| r.leave_out_asked.clone())
                .ok_or("Leave Out isn't asked")?;
            wb.reads_fix(Fix::LeaveFailed(sample));
        }
        "reads-ask-cancel" => wb.reads_fix(Fix::CancelAsk),
        "reads-clean" => wb.reads_fix(Fix::AskCleanup),
        "reads-clean-confirm" => wb.reads_fix(Fix::Clean),
        "reads-clean-cancel" => wb.reads_fix(Fix::CancelCleanup),
        "reads-send" => wb.reads_fix(Fix::Transfer(TransferAction::Open)),
        "reads-send-run" => wb.reads_fix(Fix::Transfer(TransferAction::Start)),
        "reads-send-stop" => wb.reads_fix(Fix::Transfer(TransferAction::Stop)),
        "reads-tick" => {
            let (which, state) = arg.split_once(' ').ok_or("reads-tick N|all on|off")?;
            let state = match state {
                "on" => true,
                "off" => false,
                _ => return Err("reads-tick N|all on|off".into()),
            };
            let row = if which == "all" {
                None
            } else {
                Some(
                    which
                        .parse::<usize>()
                        .map_err(|_| format!("no row {which:?}"))?
                        .saturating_sub(1),
                )
            };
            wb.reads_tick(row, state);
        }
        "reads-rename" => {
            let (n, name) = arg.split_once(' ').ok_or("reads-rename N NAME")?;
            let n: usize = n.parse().map_err(|_| format!("no row {n:?}"))?;
            wb.reads_rename_start(n.saturating_sub(1));
            wb.guide.reads_text.set(name.to_string());
            wb.reads_rename_done();
        }
        "reads-confirm" => wb.reads_confirm(None),
        "reads-change" => wb.reads_toggle_choices(),
        "reads-cores" => wb.guide.reads_cores.set(arg.to_string()),
        "reads-keep" => wb.reads_keep_trimmed(on()?),
        "reads-apply" => wb.reads_apply_choices(),
        "reads-review" => wb.reads_review(),
        "reads-allow" => {
            let allow = on()?;
            wb.guide.reads.update(|r| r.allow_login_node = allow);
        }
        "reads-script" => wb.guide.reads.update(|r| r.show_script = !r.show_script),
        "reads-cancel" => wb.reads_cancel_review(),
        "reads-count" => {
            let project = wb.project_path().ok_or("no project is open")?;
            crate::checks::may_install(std::path::Path::new(&project))?;
            wb.reads_start();
        }
        "reads-stop-ask" => wb.guide.reads.update(|r| r.stop_asked = true),
        "reads-stop-cancel" => wb.guide.reads.update(|r| r.stop_asked = false),
        "reads-stop" => wb.reads_stop(),
        "reads-continue" => wb.reads_continue(),
        "reads-log" => wb.reads_show_log(),
        "reads-reference" => {
            let Some(daemon) = wb.daemon() else {
                return Err("not connected".into());
            };
            let set = daemon.call::<sandhill_proto::ReadsReferences>(
                sandhill_proto::Call::SetReadsReferenceFolder {
                    folder: Some(arg.to_string()),
                },
            );
            let again = wb.clone();
            wb.task(async move {
                if set.await.is_ok() {
                    again.reads_plan();
                }
            });
        }
        "reads-state" => {
            let r = wb.guide.reads.get_untracked();
            let state = r.state.as_ref().map(|s| {
                format!(
                    "{:?}, {} of {} done, elapsed {}s, left {:?}, can continue {}, counts {:?}",
                    s.stage,
                    s.completed_samples,
                    s.samples.len(),
                    s.elapsed_seconds,
                    s.estimated_remaining_seconds,
                    s.can_continue,
                    s.counts
                )
            });
            let plan = r.plan.as_ref().map(|p| {
                format!(
                    "review {}, tools {:?}, reference ready {}, index {:?}, problems {:?}",
                    p.review.is_some(),
                    p.tools.state,
                    p.reference.ready,
                    p.reference.reference.index,
                    p.problems
                )
            });
            return Ok(Some(format!(
                "reads: state {state:?}; plan {plan:?}; reviewing {}; sending {}; errors {:?} {:?} {:?} {:?}",
                r.reviewing, r.sending, r.state_error, r.plan_error, r.action_error, r.save_error
            )));
        }
        other => return Err(format!("unknown Guide command {other:?}")),
    }
    Ok(None)
}

/// The immunofluorescence steps' commands (`quick::guided::images`), each
/// doing what its click or typed text does:
/// - Your images: `images-make` (the review's Make sandhill-imaging),
///   `images-command` and `images-all` (Show the Command, Show All),
///   `images-read` (Read Again), `images-confirm` (Confirm the Samples),
///   `images-choice N` (how the fields were chosen, from 0),
///   `images-projection projection|sharpest`, `images-each on|off` (By
///   sample or Each field), `images-rename N NAME`, `images-role N
///   sample|no-primary|isotype|single-stained`, `images-use N on|off`,
///   `images-pixel UM`, `images-delete-ask`, `images-delete-cancel`,
///   `images-delete`, `images-stop-ask`, `images-stop`,
///   `images-without-brightness` (Go On Without Brightness),
///   `images-choose-folder` (Choose the Microscope Files… and Choose
///   Another Folder…; answer its chooser with `pick PATH` first),
///   `images-endings-ask` (Change the Endings…), `images-endings-type
///   TEXT`, `images-endings-cancel`, `images-endings A, B|usual` (Read
///   Again with These Endings, Use the Usual Endings);
/// - Channels: `images-marker N NAME`, `images-use-as N
///   nuclei|edge|marker|none`, `images-colour N #RRGGBB|auto`,
///   `images-channels` (Continue);
/// - Your samples: `images-unit animal|person|experiment`, `images-keep N
///   on|off`, `images-group N|none`, `images-pairs N|none`,
///   `images-factor-add`, `images-factor N NAME`, `images-value ROW COL
///   VALUE` (picked from the cell's dropdown), `images-value-new ROW COL`
///   (its New Value…), `images-samples` (Continue);
/// - Image quality: `images-check` (Check the Images), `images-detail
///   settings|focus|autofluorescence|none`, `images-leave-ask FIELD`,
///   `images-leave FIELD REASON`, `images-restore FIELD`, `images-switch
///   on|off` (Leave Out Objects Bright in Every Channel), `images-same
///   on|off` (I used the same settings for every field);
/// - `images-open FIELD`: a field in the image view; `images-state`: logs
///   the step, the jobs and the record's revision;
/// - phase 2's steps: Channels' `images-measure N whole|nucleus|none`;
///   Find the cells' `images-cell-plan FINDER` (the finder's review,
///   FINDER `instanseg|classical|cellpose`), `images-cell-make FINDER
///   find|trial|nothing` (the review's verb: installs, so only in a test
///   home), `images-find`, `images-trial` (Try on a Few Fields),
///   `images-try-other`, `images-use-finder FINDER`,
///   `images-show-classical on|off`, `images-find-change on|off`
///   (Change…), `images-find-finder FINDER`, `images-find-apply`,
///   `images-find-on cpu|chip` (a graphics-chip failure's buttons),
///   `images-find-again-ask on|off`; Check the cells'
///   `images-check-detail bleed|fixes|none`, `images-fix-remove FIELD
///   CELL`, `images-undo-fix`, `images-undo-ask FIELD INDEX|none` (Undo…
///   in the list), `images-undo-listed FIELD INDEX`, `images-new-patches`,
///   `images-hand on|off`
///   (Count a Few by Hand), `images-hand-mark X Y` (inside the
///   patch, in its pixels), `images-hand-next`,
///   `images-confirm-cells` (Continue); Positive cells' `images-lines`,
///   `images-line CHANNEL VALUE` (typed), `images-show-line N`,
///   `images-names-hidden on|off`, `images-save-lines`,
///   `images-edit-lines on|off` (Change…), `images-double
///   first|second|all`; Compare groups' `images-compare-plan`,
///   `images-tick MEASURE on|off`, `images-anyway-ask MEASURE` (Test
///   Anyway…), `images-anyway MEASURE`, `images-compare-change on|off`
///   (Change…; off is Cancel), `images-draft-compare
///   control|every-pair|pairs`, `images-draft-test kruskal|…|every-field|
///   suggested`, `images-compare-use` (Use This Test),
///   `images-figure-options on|off`, `images-figure-safe A,B,C`,
///   `images-figure-use` (the SuperPlots' Options…), `images-adjust
///   holm|none`, `images-compare`; the
///   Report's `images-report`, `images-report-vessels none|CHANNEL` and
///   `images-make-html`; Positive areas' tissue pass again,
///   `images-tissue`; and the vessel squares: `images-square CHANNEL
///   FIELD X Y [MOVING_ID]` (placed or moved as a click would),
///   `images-square-remove CHANNEL ID`, `images-squares-open CHANNEL`
///   (Place Squares…), `images-vessel-hand CHANNEL|stop` (Count by
///   Hand…), `images-vessel-mark X Y` (source pixels), `images-vessel-undo`
///   and `images-vessel-next` (Next Square, Finish).
fn images(wb: &Workbench, cmd: &str, arg: &str) -> Result<Option<String>, String> {
    use crate::quick::guided::images::{Detail, words};
    use sandhill_proto::{
        FieldChoice, ImageChannelUse, ImageProjection, ImageRole, ImageSampleUnit,
    };
    let (first, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    let index = |s: &str| {
        s.parse::<usize>()
            .map_err(|_| format!("{s:?} isn't a number"))
    };
    let on = |s: &str| match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("on or off, not {s:?}")),
    };
    let optional = |s: &str| {
        if s == "none" {
            Ok(None)
        } else {
            index(s).map(Some)
        }
    };
    let finder = |s: &str| match s {
        "instanseg" => Ok(sandhill_proto::CellFinder::InstanSeg),
        "classical" => Ok(sandhill_proto::CellFinder::Classical),
        "cellpose" => Ok(sandhill_proto::CellFinder::Cellpose),
        _ => Err(format!("instanseg, classical or cellpose, not {s:?}")),
    };
    let g = wb.guide.images;
    // A run pressed while its button waits (a save or a read on its way)
    // says so, as the greyed button would.
    let held = || {
        if g.with_untracked(|g| g.waiting()) {
            Err("refused: a save or a read of the record is on its way".to_string())
        } else {
            Ok(())
        }
    };
    match cmd {
        "images-make" => wb.images_make(),
        "images-command" => g.update(|g| g.show_command = !g.show_command),
        "images-all" => g.update(|g| g.show_all = !g.show_all),
        "images-read" => wb.images_read(),
        "images-confirm" => wb.images_confirm(None),
        "images-choice" => {
            let choice = [
                FieldChoice::RandomOrFixed,
                FieldChoice::ByNuclei,
                FieldChoice::ByStaining,
                FieldChoice::NotRecorded,
            ]
            .get(index(arg)?)
            .copied()
            .ok_or("a choice from 0 to 3")?;
            wb.images_edit(|d| d.field_choice = choice);
        }
        "images-projection" => {
            let projection = match arg {
                "sharpest" => ImageProjection::Sharpest,
                _ => ImageProjection::Projection,
            };
            wb.images_edit(|d| d.projection = projection);
        }
        "images-each" => {
            let each = on(arg)?;
            g.update(|g| {
                if let Some(d) = g.draft.as_mut() {
                    d.each_field = each;
                }
            });
        }
        "images-rename" => {
            let ix = index(first)?;
            g.with_untracked(|g| {
                g.draft
                    .as_ref()
                    .and_then(|d| d.rows.get(ix))
                    .map(|r| r.name.set(rest.to_string()))
            })
            .ok_or(format!("no sample row {ix}"))?;
        }
        "images-role" => {
            let ix = index(first)?;
            let role = match rest {
                "no-primary" => ImageRole::NoPrimary,
                "isotype" => ImageRole::Isotype,
                "single-stained" => ImageRole::SingleStained,
                _ => ImageRole::Sample,
            };
            g.with_untracked(|g| {
                g.draft
                    .as_ref()
                    .and_then(|d| d.rows.get(ix))
                    .map(|r| r.role_now.set(role))
            })
            .ok_or(format!("no sample row {ix}"))?;
        }
        "images-use" => wb.images_use_sample(index(first)?, on(rest)?),
        "images-pixel" => {
            g.with_untracked(|g| g.draft.as_ref().map(|d| d.pixel.set(arg.to_string())));
        }
        "images-delete-ask" => g.update(|g| g.delete_asked = true),
        "images-delete-cancel" => g.update(|g| g.delete_asked = false),
        "images-delete" => wb.images_delete_displays(),
        "images-stop-ask" => g.update(|g| {
            if let Some(r) = g.running.as_mut() {
                r.stop_asked = true;
            }
        }),
        "images-stop" => wb.images_stop(),
        "images-without-brightness" => wb.images_without_brightness(),
        "images-choose-folder" => wb.images_change_folder(),
        "images-endings-ask" => {
            let now = g.with_untracked(|g| {
                g.imaging.as_ref().map_or_else(String::new, |i| {
                    if i.settings.channel_endings.is_empty() {
                        words::endings_list(&words::joined(i)).join(", ")
                    } else {
                        i.settings.channel_endings.join(", ")
                    }
                })
            });
            let field = wb.in_window(|| nsh_core::prelude::signal(now));
            g.update(|g| g.endings = Some(field));
        }
        "images-endings-type" => {
            g.with_untracked(|g| g.endings.map(|e| e.set(arg.to_string())))
                .ok_or("Change the Endings… isn't open")?;
        }
        "images-endings-cancel" => g.update(|g| g.endings = None),
        "images-endings" => wb.images_read_with_endings(if arg == "usual" {
            Vec::new()
        } else {
            words::parse_endings(arg)
        }),
        "images-marker" => {
            let ix = index(first)?;
            g.with_untracked(|g| {
                g.channels
                    .as_ref()
                    .and_then(|rows| rows.get(ix))
                    .map(|r| r.marker.set(rest.to_string()))
            })
            .ok_or(format!("no channel {ix}"))?;
        }
        "images-use-as" => {
            let use_as = match rest {
                "nuclei" => ImageChannelUse::Nuclei,
                "edge" => ImageChannelUse::CellEdge,
                "none" => ImageChannelUse::NotUsed,
                _ => ImageChannelUse::Marker,
            };
            wb.images_edit_channel(index(first)?, |r| r.use_as = use_as);
        }
        "images-colour" => {
            let colour = (rest != "auto").then(|| rest.to_string());
            wb.images_edit_channel(index(first)?, |r| r.colour = colour);
        }
        "images-channels" => wb.images_save_channels(),
        "images-unit" => {
            let unit = match arg {
                "animal" => ImageSampleUnit::Animal,
                "experiment" => ImageSampleUnit::IndependentExperiment,
                _ => ImageSampleUnit::Person,
            };
            wb.images_edit_samples(|d| d.unit = Some(unit));
        }
        "images-keep" => {
            let (ix, keep) = (index(first)?, on(rest)?);
            wb.images_edit_samples(|d| {
                if let Some(r) = d.rows.get_mut(ix) {
                    r.1 = keep;
                }
            });
        }
        "images-group" => {
            let ix = optional(arg)?;
            wb.images_edit_samples(|d| {
                d.group = ix;
                if d.pairs == ix {
                    d.pairs = None;
                }
            });
        }
        "images-pairs" => {
            let ix = optional(arg)?;
            wb.images_edit_samples(|d| {
                d.pairs = ix;
                if d.group == ix {
                    d.group = None;
                }
            });
        }
        "images-factor-add" => wb.images_add_factor(),
        "images-factor" => {
            let ix = index(first)?;
            g.with_untracked(|g| {
                g.samples
                    .as_ref()
                    .and_then(|d| d.factors.get(ix))
                    .map(|f| f.set(rest.to_string()))
            })
            .ok_or(format!("no factor {ix}"))?;
        }
        "images-value" => {
            let mut parts = arg.splitn(3, ' ');
            let row = index(parts.next().unwrap_or_default())?;
            let col = index(parts.next().unwrap_or_default())?;
            let value = parts.next().unwrap_or_default().to_string();
            g.with_untracked(|g| {
                g.samples
                    .as_ref()
                    .and_then(|d| d.rows.get(row))
                    .and_then(|r| r.2.get(col))
                    .is_some()
            })
            .then_some(())
            .ok_or(format!("no value at {row}, {col}"))?;
            wb.images_factor_value(row, col, value);
        }
        "images-value-new" => {
            let row = index(first)?;
            let col = index(rest)?;
            wb.images_factor_typing(Some((row, col)));
        }
        "images-samples" => wb.images_save_samples(),
        "images-check" => wb.images_check(),
        "images-detail" => {
            let detail = match arg {
                "settings" => Some(Detail::Settings),
                "focus" => Some(Detail::Focus),
                "autofluorescence" => Some(Detail::Autofluorescence),
                _ => None,
            };
            g.update(|g| g.detail = detail);
        }
        "images-leave-ask" => wb.images_ask_leave_out(arg.to_string()),
        "images-leave" => wb.images_exclusion(first.to_string(), Some(rest.to_string())),
        "images-restore" => wb.images_exclusion(arg.to_string(), None),
        "images-switch" => {
            let exclude = on(arg)?;
            let confirmed = g.with_untracked(|g| {
                g.settings_confirmed
                    .or(g.imaging.as_ref().map(|i| i.settings.settings_confirmed))
            });
            wb.images_save_quality(confirmed.unwrap_or(false), exclude);
        }
        "images-same" => {
            let same = on(arg)?;
            let exclude = g.with_untracked(|g| {
                g.exclude_autofluorescence.or(g
                    .imaging
                    .as_ref()
                    .map(|i| i.settings.exclude_autofluorescence))
            });
            wb.images_save_quality(same, exclude.unwrap_or(false));
        }
        "images-open" => wb.images_open_field(arg.to_string()),
        // ---- Phase 2: cells and markers ----
        "images-measure" => {
            use sandhill_proto::CellCompartment;
            let choice = match rest {
                "nucleus" => Some(CellCompartment::Nucleus),
                "none" => None,
                _ => Some(CellCompartment::WholeCell),
            };
            wb.images_measure(index(first)?, choice);
        }
        "images-cell-plan" => wb.images_cell_plan(finder(arg)?),
        "images-cell-make" => {
            use crate::quick::guided::images::cells::AfterTools;
            let after = match rest {
                "trial" => AfterTools::Trial,
                "nothing" => AfterTools::Nothing,
                _ => AfterTools::Find,
            };
            wb.images_cell_make(finder(first)?, after);
        }
        "images-find" => {
            held()?;
            wb.images_find(false)
        }
        "images-trial" => {
            held()?;
            wb.images_find(true)
        }
        "images-try-other" => wb.images_try_other_fields(),
        "images-use-finder" => wb.images_use_finder(finder(arg)?),
        "images-show-classical" => wb.images_show_classical(on(arg)?),
        "images-find-change" => wb.images_change_find(on(arg)?),
        "images-find-finder" => wb.images_change_finder(finder(arg)?),
        "images-find-apply" => wb.images_apply_find()?,
        "images-find-on" => wb.images_find_on(match arg {
            "cpu" => sandhill_proto::CellDevice::Cpu,
            _ => sandhill_proto::CellDevice::Default,
        }),
        "images-find-again-ask" => wb.images_find_again_ask(on(arg)?),
        "images-check-detail" => {
            use crate::quick::guided::images::cells::CheckDetail;
            wb.images_check_detail(match arg {
                "bleed" => Some(CheckDetail::Bleed),
                "fixes" => Some(CheckDetail::Fixes),
                _ => None,
            });
        }
        "images-fix-remove" => {
            let cell = rest
                .parse::<u32>()
                .map_err(|_| format!("{rest:?} isn't a cell"))?;
            wb.images_edit_cells(
                first.to_string(),
                vec![sandhill_proto::CellCorrection::Remove { cell }],
            );
        }
        "images-undo-fix" => wb.images_undo_fix(),
        "images-undo-ask" => {
            let asked = (!first.is_empty() && first != "none")
                .then(|| index(rest).map(|i| (first.to_string(), i)))
                .transpose()?;
            g.update(|g| g.cells.undo_asked = asked);
        }
        "images-undo-listed" => wb.images_undo_listed_fix(first.to_string(), index(rest)?),
        "images-new-patches" => wb.images_new_patches(),
        "images-hand" => wb.images_hand_count(on(arg)?),
        "images-hand-mark" => {
            let x = first.parse::<f64>().map_err(|_| "images-hand-mark X Y")?;
            let y = rest.parse::<f64>().map_err(|_| "images-hand-mark X Y")?;
            // X and Y inside the patch shown, in its pixels, as a click.
            let now = g.with_untracked(|g| g.cells.hand.as_ref().map(|h| h.patch));
            let patch = wb
                .guided_analysis()
                .zip(now)
                .and_then(|(a, i)| {
                    crate::quick::guided::images::facts::check(&a)
                        .manual_patches
                        .get(i)
                        .cloned()
                })
                .ok_or("Count a Few by Hand isn't open")?;
            wb.images_hand_mark(f64::from(patch.x) + x, f64::from(patch.y) + y, 6.0);
        }
        "images-hand-next" => wb.images_hand_next(),
        "images-confirm-cells" => wb.images_confirm_cells(),
        "images-lines" => wb.images_lines(),
        "images-line" => {
            use crate::quick::guided::images::cells::LineDraft;
            let channel = first
                .parse::<u32>()
                .map_err(|_| format!("{first:?} isn't a channel"))?;
            let value = rest
                .parse::<f64>()
                .map_err(|_| format!("{rest:?} isn't a value"))?;
            wb.images_set_line(
                channel,
                Some(LineDraft {
                    value,
                    method: sandhill_proto::CellThresholdMethod::Manual,
                }),
            );
        }
        "images-show-line" => wb.images_show_line(index(arg)?),
        "images-names-hidden" => wb.images_groups_hidden(on(arg)?),
        "images-save-lines" => wb.images_save_lines()?,
        "images-edit-lines" => wb.images_edit_lines(on(arg)?),
        "images-double" => {
            use sandhill_proto::DoublePositiveDenominator as D;
            wb.images_double_denominator(match arg {
                "second" => D::Second,
                "all" => D::All,
                _ => D::First,
            });
        }
        "images-compare-plan" => wb.images_compare_plan(),
        "images-tick" => wb.images_tick_measure(first.to_string(), on(rest)?, false),
        "images-anyway-ask" => g.update(|g| g.cells.anyway_asked = Some(arg.to_string())),
        "images-anyway" => wb.images_tick_measure(arg.to_string(), true, true),
        "images-compare-change" => wb.images_compare_change(on(arg)?),
        "images-compare-use" => wb.images_compare_use(),
        "images-figure-options" => {
            let groups = wb
                .guide
                .images
                .with_untracked(|g| {
                    g.imaging
                        .as_ref()
                        .map(crate::quick::guided::images::facts::group_names)
                })
                .unwrap_or_default();
            // The first SuperPlot's Options… (Q1378: a dialog).
            let pressed = on(arg)?
                .then(|| {
                    let analysis = wb.guided_analysis()?;
                    let step = analysis
                        .steps
                        .iter()
                        .find(|s| s.id == GuidedStepId::CompareGroups)?;
                    let f = step.figures.first()?;
                    Some((f.label.clone(), f.file.clone(), step.figures.len()))
                })
                .flatten();
            wb.images_figure_options(pressed, groups)
        }
        "images-figure-safe" => {
            let names: Vec<String> = arg.split(',').map(str::to_string).collect();
            wb.images_figure_draft(move |f| {
                f.colours = names
                    .iter()
                    .zip(
                        ["#E69F00", "#56B4E9", "#009E73", "#F0E442", "#0072B2"]
                            .iter()
                            .cycle(),
                    )
                    .map(|(g, c)| (g.clone(), c.to_string()))
                    .collect();
            })
        }
        "images-figure-use" | "images-figure-keep" => wb.images_figure_use(),
        "images-figure-preview" => wb.images_figure_preview(),
        "images-draft-compare" => wb.images_draft(|d| {
            d.engine.compare = match arg {
                "every-pair" => sandhill_proto::CompareWith::EveryPair,
                "pairs" => sandhill_proto::CompareWith::Pairs,
                _ => sandhill_proto::CompareWith::Control,
            }
        }),
        "images-draft-test" => {
            let test =
                serde_json::from_value::<sandhill_proto::GroupTest>(serde_json::json!(arg)).ok();
            wb.images_draft(|d| {
                d.every_field = arg == "every-field";
                d.engine.test = test;
                d.engine.correction = None;
            })
        }
        "images-adjust" => g.update(|g| {
            g.cells.adjustment = if arg == "none" {
                sandhill_proto::ImageMeasureAdjustment::None
            } else {
                sandhill_proto::ImageMeasureAdjustment::Holm
            }
        }),
        "images-compare" => wb.images_compare(),
        "images-report" => wb.images_report(),
        "images-report-vessels" => {
            let pick = match arg {
                "none" => None,
                c => Some(
                    c.parse::<u32>()
                        .map_err(|_| format!("none or a Channels row, not {c:?}"))?,
                ),
            };
            wb.guide
                .images
                .update(|g| g.areas.report_vessels = Some(pick));
        }
        "images-make-html" => wb.guided_report(true),
        "images-square" => {
            let w: Vec<&str> = arg.split_whitespace().collect();
            let num = |s: &str| {
                s.parse::<f64>()
                    .map_err(|_| format!("{s:?} isn't a number"))
            };
            let [channel, field, x, y, rest @ ..] = w.as_slice() else {
                return Err("CHANNEL FIELD X Y [MOVING_ID]".into());
            };
            let channel = num(channel)? as u32;
            wb.images_place_square(channel, field, [num(x)?, num(y)?], rest.first().copied())?;
        }
        "images-square-remove" => {
            let (channel, id) = arg.split_once(' ').ok_or("CHANNEL ID")?;
            let channel = index(channel)? as u32;
            wb.images_remove_square(channel, id.trim());
        }
        "images-squares-open" => wb.images_place_squares(index(arg)? as u32),
        // `images-square-show CHANNEL N`: a press on square N's row.
        "images-square-show" => {
            let (channel, n) = arg.split_once(' ').ok_or("CHANNEL N")?;
            let analysis = wb.guided_analysis().ok_or("no analysis is open")?;
            let square = crate::quick::guided::images::area_facts::areas(&analysis)
                .squares(index(channel)? as u32)
                .get(index(n.trim())?.saturating_sub(1))
                .cloned()
                .ok_or("no such square")?;
            wb.images_open_square(&square);
        }
        "images-vessel-hand" => wb.images_vessel_hand(match arg {
            "stop" => None,
            c => Some(index(c)? as u32),
        }),
        "images-vessel-mark" => {
            let (x, y) = arg.split_once(' ').ok_or("X Y")?;
            let num = |s: &str| {
                s.trim()
                    .parse::<f64>()
                    .map_err(|_| format!("{s:?} isn't a number"))
            };
            wb.images_vessel_mark(num(x)?, num(y)?, 0.0);
        }
        "images-vessel-undo" => wb.images_vessel_undo(),
        "images-vessel-next" => wb.images_vessel_next(),
        "images-tissue" => wb.images_tissue_maybe(true),
        // ---- Phase 3: areas and vessels, corrections, regions, QuPath ----
        // `images-area-pick ROW area|vessels|both|none [COVERAGE_ROW]`.
        "images-area-pick" => {
            use crate::quick::guided::images::areas::AreaChoice;
            let mut words = arg.split_whitespace();
            let row = index(words.next().unwrap_or(""))?;
            let (area, vessels) = match words.next().unwrap_or("") {
                "area" => (true, false),
                "vessels" => (false, true),
                "both" => (true, true),
                "none" => (false, false),
                other => return Err(format!("area, vessels, both or none, not {other:?}")),
            };
            let coverage = words.next().map(index).transpose()?.map(|c| c as u32);
            wb.images_area_pick(
                row,
                AreaChoice {
                    area,
                    vessels,
                    coverage,
                },
            );
        }
        "images-channels-all" => g.update(|g| g.channels_all = arg == "on"),
        "images-area-lines" => wb.images_area_lines(),
        "images-area-set" => {
            let channel = first
                .parse::<u32>()
                .map_err(|_| format!("{first:?} isn't a channel"))?;
            let value = (rest != "none")
                .then(|| {
                    rest.parse::<f64>()
                        .map_err(|_| format!("{rest:?} isn't a value"))
                })
                .transpose()?;
            wb.images_area_set(channel, value);
        }
        "images-area-show" => wb.images_area_show(index(arg)?),
        "images-area-edit" => wb.images_area_edit(on(arg)?),
        "images-area-measure" => {
            held()?;
            // As Save the Lines: greyed while a job runs or the lines are read.
            if g.with_untracked(|g| g.running.is_some() || g.areas.loading) {
                return Err("refused: a job runs or the lines are being read".into());
            }
            wb.images_area_measure()
        }
        "images-card" => {
            use crate::quick::guided::images::areas::Correction;
            wb.images_area_card(match arg {
                "flat" => Some(Correction::FlatField),
                "bleed" => Some(Correction::Bleed),
                _ => None,
            });
        }
        "images-own-flat" => wb.images_area_own_flat(on(arg)?),
        // `images-calibrate flat|bleed|unmix`: the cards' Correct All
        // Fields, Measure and Correct Bleed-Through.
        "images-calibrate" => {
            use crate::quick::guided::images::view::{Page, corrections};
            let analysis = wb.guided_analysis().ok_or("no analysis is open")?;
            let imaging = analysis.imaging.as_deref().ok_or("no images yet")?;
            let settings = g
                .with_untracked(|g| {
                    let page = Page {
                        analysis: &analysis,
                        imaging,
                        g,
                        device: "",
                        server: false,
                        now_ms: 0,
                        wide: true,
                        html: Default::default(),
                    };
                    corrections::card_settings(&page, arg)
                })
                .ok_or_else(|| format!("flat, bleed or unmix, not {arg:?}"))?;
            wb.images_calibrate(settings);
        }
        "images-stain" => {
            let channel = rest
                .parse::<u32>()
                .map_err(|_| format!("{rest:?} isn't a channel"))?;
            wb.images_area_stain(first.to_string(), channel);
        }
        // `images-region FIELD NAME X0 Y0 X1 Y1`: a rectangle, in the
        // field's pixels; NAME `excluded` excludes it.
        "images-region" => {
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let [field, name, x0, y0, x1, y1] = parts.as_slice() else {
                return Err("images-region FIELD NAME X0 Y0 X1 Y1".into());
            };
            let n = |s: &str| {
                s.parse::<f64>()
                    .map_err(|_| format!("{s:?} isn't a number"))
            };
            let (x0, y0, x1, y1) = (n(x0)?, n(y0)?, n(x1)?, n(y1)?);
            let now = wb
                .guided_analysis()
                .map(|a| crate::quick::guided::images::area_facts::regions(&a))
                .unwrap_or_default();
            let id = format!("r{}", now.len() + 1);
            let exclude = *name == "excluded";
            wb.images_save_regions(crate::images::regions::with_shape(
                now,
                field,
                name,
                exclude,
                vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                id,
            ));
        }
        "images-region-rest" => {
            let now = wb
                .guided_analysis()
                .map(|a| crate::quick::guided::images::area_facts::regions(&a))
                .unwrap_or_default();
            let id = format!("r{}", now.len() + 1);
            wb.images_save_regions(crate::images::regions::with_rest(now, first, rest, id));
        }
        "images-name-region" => wb.images_name_region(arg.to_string()),
        "images-region-pair" => {
            let (pair, state) = arg
                .rsplit_once(' ')
                .ok_or("images-region-pair A|B on|off")?;
            let (a, b) = pair
                .split_once('|')
                .ok_or("images-region-pair A|B on|off")?;
            wb.images_region_pair([a.to_string(), b.to_string()], on(state)?);
        }
        "images-within" => wb.images_within_region(first.to_string(), on(rest)?),
        // `images-qupath-files PATH|PATH`: as if picked in the open panel.
        "images-qupath-files" => {
            wb.images_qupath_take(arg.split('|').map(str::to_string).collect())
        }
        "images-qupath-import" => wb.images_qupath_import(),
        "images-qupath-apply" => wb.images_qupath_apply(on(arg)?),
        "images-qupath-close" => wb.images_qupath_close(),
        "images-qupath-out" => wb.images_qupath_out(on(arg)?),
        // `images-qupath-into PATH`: Into as typed (empty: the usual folder).
        "images-qupath-into" => {
            let into = g
                .with_untracked(|g| g.areas.qupath_out.as_ref().and_then(|o| o.into))
                .ok_or("Save for QuPath isn't open")?;
            into.set(arg.to_string());
        }
        "images-qupath-scope" => {
            use crate::quick::guided::images::areas::QuPathScope;
            wb.images_qupath_scope(match arg {
                "all" => QuPathScope::All,
                "flagged" => QuPathScope::Flagged,
                "this" => QuPathScope::This,
                _ => return Err(format!("all, flagged or this, not {arg:?}")),
            });
        }
        "images-qupath-export" => {
            wb.images_qupath_export(arg.split_whitespace().map(str::to_string).collect())
        }
        "images-addon" => match arg {
            "bio-formats" => wb.images_addon_open(sandhill_proto::ImagingAddon::BioFormats),
            "nvidia" => wb.images_addon_open(sandhill_proto::ImagingAddon::Nvidia),
            _ => wb.images_addon_close(),
        },
        "images-state" => {
            let state = g.with_untracked(|g| {
                format!(
                    "images: revision {:?}, fields {}, aside {}, review {:?}, running {:?}, failed {:?}, error {:?}, sending {}, measure {:?}, area picks {:?}",
                    g.imaging.as_ref().map(|i| i.revision),
                    g.imaging.as_ref().map_or(0, |i| i.fields.len()),
                    g.imaging.as_ref().map_or(0, |i| i.aside.len()),
                    g.review.as_ref().map(|r| r.as_ref().map(|r| r.tools.plan.state).map_err(String::clone)),
                    g.running.as_ref().map(|r| (r.work, r.job.finished)),
                    g.failed,
                    g.error,
                    g.sending,
                    g.cells.measure,
                    g.areas.picks,
                )
            });
            return Ok(Some(state));
        }
        _ => return Err(format!("unknown imaging command {cmd:?}")),
    }
    Ok(None)
}

/// The Experiments step's buttons, as `experiments …` (above).
fn experiments(wb: &Workbench, arg: &str) -> Result<Option<String>, String> {
    let (verb, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    let rest = rest.trim();
    let state = wb
        .guide
        .reads
        .with_untracked(|r| r.experiments.clone())
        .ok_or("the Experiments step isn't read yet")?
        .map_err(|error| format!("the Experiments step: {error}"))?;
    match verb {
        "into" => wb.experiment_plan_open(rest.to_owned()),
        "choose" => wb.experiment_plan_choose(
            rest.parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .ok_or("experiments choose NUMBER")?,
        ),
        "confirm" => wb.experiment_plan_confirm(),
        "cancel" => wb.experiment_plan_close(),
        "similarity" => wb.experiment_similarity_toggle(),
        "make" => {
            let left = crate::quick::guided::reads::experiments::to_make(&state);
            if left.is_empty() {
                return Err("every experiment's analysis is made".into());
            }
            wb.experiments_make(left);
        }
        "move" => {
            let (sample, to) = rest.split_once(' ').unwrap_or((rest, ""));
            let to = to.trim();
            wb.experiments_move(sample.to_owned(), (!to.is_empty()).then(|| to.to_owned()));
        }
        "rename" => {
            let (from, to) = rest
                .split_once("=>")
                .ok_or("experiments rename FROM => TO")?;
            wb.guide.reads_text.set(to.trim().to_owned());
            wb.guide.reads.update(|r| {
                r.renaming_experiment = Some(from.trim().to_owned());
                r.experiment_for = None;
            });
            wb.experiments_named();
        }
        "state" => {
            let (sending, error) = wb
                .guide
                .reads
                .with_untracked(|r| (r.experiments_sending, r.experiments_error.clone()));
            let rows: Vec<String> = state
                .experiments
                .iter()
                .map(|e| {
                    format!(
                        "{} [{}] {}",
                        e.name,
                        e.samples.join(", "),
                        match (&e.analysis, e.analysis_missing) {
                            (Some(folder), false) => format!("made in {folder}"),
                            (Some(_), true) => "deleted".into(),
                            (None, _) => format!("to make as {}", e.folder_name),
                        }
                    )
                })
                .collect();
            return Ok(Some(format!(
                "experiments: {}; outside [{}]; compared {}; unlike [{}]; sending {sending}; error {error:?}",
                rows.join(" | "),
                state.outside.join(", "),
                state.compared,
                state
                    .unlike
                    .iter()
                    .map(|u| format!("{} like {}", u.sample, u.like))
                    .collect::<Vec<_>>()
                    .join(", "),
            )));
        }
        _ => return Err(format!("no experiments command {verb:?}")),
    }
    Ok(None)
}
