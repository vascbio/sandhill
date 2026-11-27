//! The GEO stages' commands for the check aid (`welcome geo-…`), each doing
//! what a click or a typed line does:
//!
//! - `geo-start`: Start an Analysis → A study in GEO;
//! - `geo-lookup QUERY`: QUERY typed, then Look Up; `geo-part GSE`: a
//!   SuperSeries part's Look Up;
//! - `geo-switch`: the study card's Analyse as single-cell / as bulk;
//! - `geo-language r|python`: a single-cell study's Work in row;
//! - `geo-continue`: the lookup's Continue; `geo-authors`: Choose the
//!   Authors' Files (or Use the Authors' File Instead);
//! - `geo-preview NAME`: an authors' file's Preview; `geo-confirm-guesses`,
//!   `geo-use-ai-all`; `geo-author-continue`;
//! - `geo-keep GSM on|off`: a sample's Keep tick;
//! - `geo-compare LABEL|none|combine`: Compare's menu; `geo-menu`: opens it;
//! - `geo-tick LABEL on|off`: an Also use tick, or a label to combine;
//! - `geo-place`: the samples' Continue; `geo-parent PATH`: the folder it
//!   goes in (as Change… answers); `geo-name NAME`;
//! - `geo-create`, `geo-cancel`, `geo-back`;
//! - `geo-state`: logs the stage, the study and what is chosen.
//!
//! Never Suggest Matches with AI: that sends the labels to an AI service.

use super::super::super::Welcome;
use super::*;

fn on_off(arg: &str) -> Result<(String, bool), String> {
    let (name, state) = arg
        .rsplit_once(' ')
        .ok_or_else(|| format!("expected NAME on|off: {arg:?}"))?;
    Ok((name.to_string(), state == "on"))
}

/// Runs one command; the text it returns follows `did: …` in the log.
pub fn run(w: &Welcome, cmd: &str, arg: &str) -> Result<String, String> {
    let geo = w.geo;
    // Each command is a click elsewhere: an open menu closes.
    if cmd != "geo-menu" {
        geo.menu.set(None);
    }
    match cmd {
        "geo-start" => {
            w.show_page(super::super::super::Page::Analysis);
            start(w);
        }
        "geo-lookup" => {
            geo.query.set(arg.to_string());
            lookup(w, None);
        }
        "geo-part" => lookup(w, Some(arg)),
        "geo-switch" => {
            let single = geo.peek(|d| d.study().is_some_and(|s| shows_single_cell(d, s)));
            switch_kind(w, single);
        }
        "geo-language" => choose_language(
            w,
            match arg {
                "r" => GuidedLanguage::R,
                "python" => GuidedLanguage::Python,
                _ => return Err(format!("no language {arg:?}")),
            },
        ),
        "geo-continue" => continue_to_samples(w),
        "geo-authors" => set_stage(w, Stage::Authors),
        "geo-preview" => authors::preview_named(w, arg)?,
        "geo-confirm-guesses" => authors::confirm_all_now(w, false)?,
        "geo-use-ai-all" => authors::confirm_all_now(w, true)?,
        "geo-author-continue" => authors::continue_now(w),
        "geo-keep" => {
            let (gsm, on) = on_off(arg)?;
            let ix = geo
                .peek(|d| d.sample_rows().position(|s| s.gsm == gsm))
                .ok_or_else(|| format!("no sample {gsm}"))?;
            geo.write(|d| d.keep_sample(ix, on));
        }
        "geo-compare" => match arg {
            "combine" => geo.write(GeoData::start_combining),
            "none" => geo.write(|d| d.choose_group(None)),
            label => geo.write(|d| d.choose_group(Some(label.to_string()))),
        },
        "geo-menu" => geo
            .menu
            .set(Some(GeoMenu::Group(point(px(420.0), px(420.0))))),
        "geo-tick" => {
            let (label, on) = on_off(arg)?;
            geo.write(|d| d.tick_label(&label, on));
        }
        "geo-place" => to_place(w),
        "geo-parent" => {
            let host = geo.peek(|d| d.host.clone());
            set_parent(w, &host, arg.to_string());
        }
        "geo-name" => geo.name.set(arg.to_string()),
        "geo-create" => create(w),
        "geo-cancel" => cancel(w),
        "geo-back" => {
            let to = match geo.peek(|d| d.stage) {
                Stage::Authors | Stage::Samples => Stage::Lookup,
                Stage::AuthorPreview => Stage::Authors,
                Stage::Place => Stage::Samples,
                Stage::Lookup | Stage::Off => Stage::Off,
            };
            back(w, to);
        }
        "geo-state" => {
            return Ok(geo.peek(|d| {
                let study = d.study().map_or("none".to_string(), |s| {
                    format!("{} ({} samples)", s.accession, s.samples.len())
                });
                let names = d.names();
                let compare = d
                    .compared_factor(&names)
                    .map(|f| format!("{} {:?}", f.name, f.levels));
                let job = d.job.as_ref().map(|j| {
                    format!(
                        "{} {:?}",
                        if j.kind == JobKind::Create {
                            "create"
                        } else {
                            "preview"
                        },
                        j.progress.map(|p| p.stage)
                    )
                });
                format!(
                    ": stage {:?}, host {}, study {study}, language {:?} (made in {:?}), kept {}/{}, \
                     compare {compare:?}, also {:?}, parent {:?}, job {job:?}, problem {:?}{}",
                    d.stage,
                    d.host,
                    d.language,
                    d.language_made(),
                    d.n_kept(),
                    d.kept.len(),
                    {
                        let mut also: Vec<_> = d.also_use.iter().cloned().collect();
                        also.sort();
                        also
                    },
                    d.parent,
                    d.problem,
                    authors::state(d)
                )
            }));
        }
        other => return Err(format!("unknown GEO command {other:?}")),
    }
    Ok(String::new())
}
