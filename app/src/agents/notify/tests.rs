//! The notifications' decision (Juanjose, 2026-12-13, Q1305–Q1307): when a
//! wait or a turn's end notifies, once, and never while it is seen.

use proptest::prelude::*;

use super::*;
use crate::agents::chat::{TurnState, WorkState};

const PREFIX: &str = "agent:local:";
/// When the window began following its conversations.
const SINCE: i64 = 1_000_000;

fn moment(now_ms: i64) -> Moment<'static> {
    Moment {
        since_ms: SINCE,
        now_ms,
        prefix: PREFIX,
        place: "pbmc3k",
    }
}

fn ask(id: &str, at_ms: i64) -> Asked {
    Asked {
        id: id.into(),
        words: "Asks to run a command".into(),
        at_ms: Some(at_ms),
    }
}

fn turn(id: &str, state: WorkState, took_ms: i64, said: bool) -> Option<TurnState> {
    Some(TurnState {
        turn: id.into(),
        state,
        start_ms: Some(SINCE + 1_000),
        end_ms: state.ended().then_some(SINCE + 1_000 + took_ms),
        said,
    })
}

fn glance(asks: Vec<Asked>, turn: Option<TurnState>) -> Glance {
    Glance {
        id: "t1".into(),
        name: "Find the outliers".into(),
        agent: "Codex".into(),
        asks,
        turn,
    }
}

fn unseen(_: &str) -> bool {
    false
}

fn seen(_: &str) -> bool {
    true
}

fn shows(acts: &[Act]) -> Vec<(String, String)> {
    acts.iter()
        .filter_map(|act| match act {
            Act::Show { title, body, .. } => Some((title.clone(), body.clone())),
            Act::Close(_) => None,
        })
        .collect()
}

#[test]
fn a_question_notifies_once_and_goes_when_answered() {
    let mut memory = Memory::default();
    let waiting = glance(
        vec![ask("q1", SINCE + 500)],
        turn("u1", WorkState::Waiting, 0, false),
    );
    let (acts, _) = decide(
        &mut memory,
        std::slice::from_ref(&waiting),
        &unseen,
        &moment(SINCE + 600),
    );
    assert_eq!(
        acts,
        vec![Act::Show {
            id: "agent:local:t1:ask:q1".into(),
            conversation: "t1".into(),
            title: "Find the outliers".into(),
            body: "Codex asks to run a command\npbmc3k".into(),
        }]
    );
    // Still waiting: nothing again.
    let (acts, _) = decide(&mut memory, &[waiting], &unseen, &moment(SINCE + 900));
    assert!(acts.is_empty());
    // Answered: its notification goes, once.
    let answered = glance(vec![], turn("u1", WorkState::Working, 0, false));
    let (acts, _) = decide(
        &mut memory,
        std::slice::from_ref(&answered),
        &unseen,
        &moment(SINCE + 1_200),
    );
    assert_eq!(acts, vec![Act::Close("agent:local:t1:ask:q1".into())]);
    let (acts, _) = decide(&mut memory, &[answered], &unseen, &moment(SINCE + 1_500));
    assert!(acts.is_empty());
}

#[test]
fn a_question_asked_before_the_window_opened_is_not_news() {
    let mut memory = Memory::default();
    let old = glance(vec![ask("q1", SINCE - 60_000)], None);
    let (acts, _) = decide(&mut memory, &[old], &unseen, &moment(SINCE + 600));
    assert!(acts.is_empty());
    // Nor is its answer: nothing showed.
    let (acts, _) = decide(
        &mut memory,
        &[glance(vec![], None)],
        &unseen,
        &moment(SINCE + 900),
    );
    assert!(acts.is_empty());
}

#[test]
fn nothing_notifies_while_its_conversation_is_seen() {
    let mut memory = Memory::default();
    let waiting = glance(
        vec![ask("q1", SINCE + 500)],
        turn("u1", WorkState::Waiting, 0, false),
    );
    let (acts, _) = decide(
        &mut memory,
        std::slice::from_ref(&waiting),
        &seen,
        &moment(SINCE + 600),
    );
    assert!(acts.is_empty());
    // Seen when it began: looking away later doesn't bring it.
    let (acts, _) = decide(&mut memory, &[waiting], &unseen, &moment(SINCE + 900));
    assert!(acts.is_empty());
    let done = glance(vec![], turn("u1", WorkState::Done, 90_000, true));
    let (acts, _) = decide(&mut memory, &[done], &seen, &moment(SINCE + 92_000));
    assert!(acts.is_empty());
}

#[test]
fn a_turn_of_a_minute_or_more_notifies_as_it_ends() {
    let mut memory = Memory::default();
    let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
    let (acts, _) = decide(&mut memory, &[going], &unseen, &moment(SINCE + 2_000));
    assert!(acts.is_empty());
    let done = glance(vec![], turn("u1", WorkState::Done, 75_000, true));
    let (acts, _) = decide(
        &mut memory,
        std::slice::from_ref(&done),
        &unseen,
        &moment(SINCE + 77_000),
    );
    assert_eq!(
        acts,
        vec![Act::Show {
            id: "agent:local:t1:turn:u1".into(),
            conversation: "t1".into(),
            title: "Find the outliers".into(),
            body: "Codex worked for 1m 15s\npbmc3k".into(),
        }]
    );
    // Once.
    let (acts, _) = decide(&mut memory, &[done], &unseen, &moment(SINCE + 80_000));
    assert!(acts.is_empty());
}

#[test]
fn a_short_turn_does_not_notify() {
    let mut memory = Memory::default();
    let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
    decide(&mut memory, &[going], &unseen, &moment(SINCE + 2_000));
    let done = glance(vec![], turn("u1", WorkState::Done, 59_400, true));
    let (acts, _) = decide(&mut memory, &[done], &unseen, &moment(SINCE + 61_000));
    assert!(acts.is_empty());
}

#[test]
fn history_read_back_never_notifies() {
    // A project opened: its conversations' past turns come back ended,
    // never seen going in this run.
    let mut memory = Memory::default();
    let past = glance(vec![], turn("u1", WorkState::Failed, 600_000, true));
    let (acts, wake) = decide(&mut memory, &[past], &unseen, &moment(SINCE + 2_000));
    assert!(acts.is_empty());
    assert_eq!(wake, None);
}

#[test]
fn a_turn_that_ends_without_saying_how_waits_a_moment() {
    // Codex is idle a moment before it says how the turn ended: the turn
    // reads Stopped until then.
    let mut memory = Memory::default();
    let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
    decide(&mut memory, &[going], &unseen, &moment(SINCE + 2_000));
    let idle = glance(vec![], turn("u1", WorkState::Stopped, 120_000, false));
    let now = SINCE + 121_500;
    let (acts, wake) = decide(&mut memory, &[idle], &unseen, &moment(now));
    assert!(acts.is_empty());
    assert_eq!(wake, Some(now + GRACE_MS));
    // Then it says it completed.
    let done = glance(vec![], turn("u1", WorkState::Done, 120_000, true));
    let (acts, wake) = decide(&mut memory, &[done], &unseen, &moment(now + 300));
    assert_eq!(
        shows(&acts),
        vec![(
            "Find the outliers".into(),
            "Codex worked for 2m 00s\npbmc3k".into()
        )]
    );
    assert_eq!(wake, None);
}

#[test]
fn a_turn_that_never_says_reads_stopped_after_the_moment() {
    // Claude Code's turn stopped by the user ends without its Stop.
    let mut memory = Memory::default();
    let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
    decide(&mut memory, &[going], &unseen, &moment(SINCE + 2_000));
    let idle = glance(vec![], turn("u1", WorkState::Stopped, 100_000, false));
    let now = SINCE + 101_500;
    decide(
        &mut memory,
        std::slice::from_ref(&idle),
        &unseen,
        &moment(now),
    );
    let (acts, wake) = decide(&mut memory, &[idle], &unseen, &moment(now + GRACE_MS));
    assert_eq!(
        shows(&acts),
        vec![(
            "Find the outliers".into(),
            "Stopped after 1m 40s\npbmc3k".into()
        )]
    );
    assert_eq!(wake, None);
}

#[test]
fn a_failed_turn_says_so() {
    let mut memory = Memory::default();
    let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
    decide(&mut memory, &[going], &unseen, &moment(SINCE + 2_000));
    let failed = glance(vec![], turn("u1", WorkState::Failed, 125_000, true));
    let (acts, _) = decide(&mut memory, &[failed], &unseen, &moment(SINCE + 127_000));
    assert_eq!(
        shows(&acts),
        vec![(
            "Find the outliers".into(),
            "Failed after 2m 05s\npbmc3k".into()
        )]
    );
}

#[test]
fn the_words_are_historys_as_a_sentence() {
    use crate::agents::history::asks_sentence;
    assert_eq!(
        asks_sentence("Codex", "Asks to run a command"),
        "Codex asks to run a command"
    );
    assert_eq!(
        asks_sentence("Claude Code", "Has a question"),
        "Claude Code has a question"
    );
    assert_eq!(
        asks_sentence("Codex", "Asks for more access"),
        "Codex asks for more access"
    );
    assert_eq!(
        asks_sentence("Codex", "Waiting"),
        "Codex is waiting for you"
    );
    assert_eq!(place("pbmc3k", sandhill_link::LOCAL), "pbmc3k");
}

/// One moment of a conversation, for the property test.
#[derive(Debug, Clone)]
struct Step {
    asks: Vec<u8>,
    turn: u8,
    state: u8,
    said: bool,
    seen: bool,
}

fn step() -> impl Strategy<Value = Step> {
    (
        proptest::collection::vec(0u8..4, 0..3),
        0u8..3,
        0u8..5,
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(asks, turn, state, said, seen)| Step {
            asks,
            turn,
            state,
            said,
            seen,
        })
}

proptest! {
    /// Whatever order a conversation's states arrive in, a question or a
    /// turn's end shows at most once, nothing shows while the conversation
    /// is seen, and only what shows is taken off, once (CLAUDE.md, property
    /// tests; `docs/design/agent-notifications-plan.md`).
    #[test]
    fn news_shows_once_and_never_while_seen(steps in proptest::collection::vec(step(), 1..40)) {
        let states = [
            WorkState::Working,
            WorkState::Waiting,
            WorkState::Done,
            WorkState::Stopped,
            WorkState::Failed,
        ];
        let mut memory = Memory::default();
        let mut shown: HashSet<String> = HashSet::new();
        let mut showing: HashSet<String> = HashSet::new();
        for (n, s) in steps.iter().enumerate() {
            let now = SINCE + 2_000 + n as i64 * 1_500;
            let mut asks: Vec<Asked> = s
                .asks
                .iter()
                .map(|a| ask(&format!("q{a}"), SINCE + 500))
                .collect();
            asks.sort_by(|a, b| a.id.cmp(&b.id));
            asks.dedup_by(|a, b| a.id == b.id);
            let g = glance(
                asks,
                turn(&format!("u{}", s.turn), states[s.state as usize], 90_000, s.said),
            );
            let looked = |_: &str| s.seen;
            let (acts, _) = decide(&mut memory, &[g], &looked, &moment(now));
            for act in acts {
                match act {
                    Act::Show { id, .. } => {
                        prop_assert!(!s.seen, "{id} showed while seen");
                        prop_assert!(shown.insert(id.clone()), "{id} showed twice");
                        showing.insert(id);
                    }
                    Act::Close(id) => {
                        prop_assert!(showing.remove(&id), "{id} taken off without showing");
                    }
                }
            }
        }
    }
}
