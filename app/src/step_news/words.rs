//! What Recent and a notification say of a step that runs or has ended.
//! Outside the project nobody has its page, so every word here follows from
//! what the background program says the run left ([`StepRunLeft`]).

use sandhill_daemon::quick::step_kept;
use sandhill_proto::{
    GuideCardWaits, GuidedStepId, StepRunEnded, StepRunHow, StepRunKind, StepRunLeft, StepRunNews,
};

use crate::quick::guided::running::{lower_first, plain};
use crate::units::duration;

/// Recent's words for a run that goes on, before its time: "Checking cell
/// quality".
pub fn going(news: &StepRunNews) -> String {
    match plain(&news.words) {
        "" => news
            .step
            .map_or("A step", |step| step.label_in(news.guide))
            .into(),
        words => words.into(),
    }
}

/// The step in the device menu, beside the R or Python it runs in: "Quality
/// check"; what changes only figures by what it does.
pub fn beside_kernel(news: &StepRunNews) -> String {
    match news.step.filter(|_| news.kind.is_step()) {
        Some(step) => step.label_in(news.guide).into(),
        None => going(news),
    }
}

/// Whether the run gave what it was asked for.
fn well(end: &StepRunEnded) -> bool {
    use StepRunLeft::{Check, Lost, Stale, Tables};
    let less = matches!(end.left, Some(Check | Lost | Stale | Tables));
    end.unwritten.is_none() && end.how == StepRunHow::Finished && !less
}

/// Recent's words for a run that has ended, and whether the waiting mark
/// goes before them: not when it went well, nor when the analyst stopped
/// it.
pub fn ended(news: &StepRunNews, end: &StepRunEnded) -> (String, bool) {
    let stopped = end.how == StepRunHow::Stopped;
    let well = well(end);
    let unwritten = end.unwritten.is_some();
    let some = end.left == Some(StepRunLeft::Tables);
    let words = match (news.kind, news.step) {
        (StepRunKind::Cutoffs, _) => match () {
            () if unwritten => "New cutoffs aren’t saved yet",
            () if well => "New cutoffs applied",
            () if some => "New cutoffs applied, not all figures drawn again",
            () => "New cutoffs weren’t applied",
        }
        .into(),
        (StepRunKind::Figure, _) => match () {
            () if unwritten => "Signal figure isn’t saved yet",
            () if well => "Signal figure saved",
            () => "Signal figure wasn’t saved",
        }
        .into(),
        (StepRunKind::Redraw, _) => match () {
            () if unwritten => "Figures drawn again aren’t saved yet",
            () if well => "Figures drawn again",
            () => "Figures weren’t all drawn again",
        }
        .into(),
        (StepRunKind::Missing, step) => {
            let name = step.map_or("The step", |step| step.label_in(news.guide));
            match () {
                () if unwritten => format!("{name}: figures aren’t saved yet"),
                () if well => format!("{name}: figures drawn"),
                () if some => format!("{name}: figures still to be drawn"),
                () => format!("{name}: figures weren’t saved"),
            }
        }
        (StepRunKind::Step, None | Some(GuidedStepId::Samples)) => match () {
            () if unwritten => "What your samples hold isn’t saved yet",
            () if well => "Your samples were read",
            () => "Your samples weren’t read",
        }
        .into(),
        (StepRunKind::Step, Some(step)) => {
            let name = step.label_in(news.guide);
            match end.left {
                _ if unwritten => format!("{name} isn’t saved yet"),
                Some(StepRunLeft::Tables) => format!("{name}: figures still to be drawn"),
                Some(StepRunLeft::Stale) => format!("{name} finished, but is out of date"),
                Some(StepRunLeft::Lost) => format!("{name} wasn’t saved"),
                Some(StepRunLeft::Earlier) if stopped => {
                    format!("{name} stopped, earlier results kept")
                }
                _ if stopped => format!("{name} stopped"),
                _ if well => format!("{name} finished"),
                _ => format!("{name} didn’t finish"),
            }
        }
    };
    (words, unwritten || !well && (!stopped || some))
}

/// Recent's words for what an agent waits for in a project: "Codex asks to
/// run Quality check". An approved step waits for the project itself.
pub fn waits(card: &GuideCardWaits) -> String {
    let step = card.step.label_in(card.guide);
    if card.approved {
        format!("{step} waits until you open it")
    } else {
        format!("{} asks to run {step}", card.author.agent)
    }
}

/// The notification of an agent's card that no window shows: "PBMC: Codex
/// asks to run quality check".
pub fn asks(card: &GuideCardWaits, project: &str, on: &str, away: bool) -> (String, String) {
    let step = lower_first(card.step.label_in(card.guide));
    let on = if away {
        format!(" on {on}")
    } else {
        String::new()
    };
    (
        format!("{project}: {} asks to run {step}", card.author.agent),
        format!("Open the project{on} to answer. Nothing runs before you press Run."),
    )
}

/// A notification's title and words, for `project` on the device `on`:
/// "PBMC: quality check finished", "Ran on This Mac in 2m 10s." `away`: it
/// is another device than this Mac.
pub fn notification(
    news: &StepRunNews,
    end: &StepRunEnded,
    project: &str,
    on: &str,
    away: bool,
) -> (String, String) {
    let step = news.step.map_or("step", |step| step.label_in(news.guide));
    let name = lower_first(step);
    let took = duration(end.took_ms as i64);
    let title = |what: &str| format!("{project}: {name} {what}");
    let ran = format!("Ran on {on} in {took}.");
    if let Some(why) = &end.unwritten {
        let why = sentence(why);
        return (
            title("isn’t saved yet"),
            format!("{ran} {why} Sandhill tries again when you open the project."),
        );
    }
    match (end.left, &end.why) {
        (Some(StepRunLeft::Check), Some(why)) => {
            return (title("didn’t finish"), format!("{ran} {}", sentence(why)));
        }
        (Some(StepRunLeft::Lost), Some(why)) => {
            return (title("wasn’t saved"), sentence(why));
        }
        (Some(StepRunLeft::Stale), _) => {
            let changed = "Something it was made from changed meanwhile, so it is out of date.";
            return (title("finished"), format!("{ran} {changed}"));
        }
        _ if well(end) => return (title("finished"), ran),
        _ => {}
    }
    let language = news.language.map_or("R", |language| language.label());
    let on = if away {
        format!(" on {on}")
    } else {
        String::new()
    };
    let what = match end.how {
        StepRunHow::Stopped => format!("Stopped{on} after {took}."),
        StepRunHow::KernelEnded => format!("{language} stopped{on} after {took}."),
        // When it was interrupted, nobody knows.
        StepRunHow::Unfinished => format!("{language} was interrupted{on} and left no result."),
        _ if news.session.is_some() => format!("{language} ended{on} with an error after {took}."),
        _ => format!("It ended{on} after {took} without a result."),
    };
    let left = match end.left {
        Some(StepRunLeft::Tables) => {
            let numbers = news
                .step
                .is_some_and(|step| step_kept::figures_only(news.guide, step));
            if numbers {
                "Its numbers are saved, but not all of its figures were drawn."
            } else {
                "Its new tables are saved, but not all of its figures were drawn."
            }
        }
        Some(StepRunLeft::Earlier) if end.how == StepRunHow::Stopped => {
            "The results of the run before it are kept."
        }
        Some(StepRunLeft::Earlier | StepRunLeft::Nothing) => "Nothing already saved was changed.",
        Some(StepRunLeft::OutOfDate) => {
            "Its earlier results count as out of date until it runs again."
        }
        Some(StepRunLeft::Mixed) => {
            "Some of its files may be new and others not, so run it again before using them."
        }
        _ => "",
    };
    let title = if end.how == StepRunHow::Stopped {
        title("stopped")
    } else {
        title("didn’t finish")
    };
    (title, format!("{what} {left}").trim_end().into())
}

/// The background program's words as a sentence in the app's own marks.
fn sentence(words: &str) -> String {
    let words = words.trim().replace('\'', "’");
    if words.is_empty() || words.ends_with(['.', '!', '?']) {
        words
    } else {
        format!("{words}.")
    }
}
