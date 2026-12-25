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

/// What one conversation is told as it goes on, `at` ms after the window
/// opened.
#[derive(Default)]
struct Followed(Memory);

impl Followed {
    fn now(&mut self, at: i64, conversation: &Glance, seen: bool) -> (Vec<Act>, Option<i64>) {
        decide(
            &mut self.0,
            std::slice::from_ref(conversation),
            &|_: &str| seen,
            &moment(SINCE + at),
        )
    }
}

/// `news` (a question or a turn) showing, with what it says.
fn showing(news: &str, says: &str) -> Vec<Act> {
    vec![Act::Show {
        id: format!("agent:local:t1:{news}"),
        title: "Find the outliers".into(),
        body: format!("{says}\npbmc3k"),
    }]
}

#[test]
fn a_question_notifies_once_and_goes_when_answered() {
    let mut followed = Followed::default();
    let waiting = glance(
        vec![ask("q1", SINCE + 500)],
        turn("u1", WorkState::Waiting, 0, false),
    );
    let asks = showing("ask:q1", "Codex asks to run a command");
    assert_eq!(followed.now(600, &waiting, false).0, asks);
    // Still waiting: nothing again.
    assert_eq!(followed.now(900, &waiting, false).0, []);
    // Answered: its notification goes, once.
    let answered = glance(vec![], turn("u1", WorkState::Working, 0, false));
    assert_eq!(
        followed.now(1_200, &answered, false).0,
        [Act::Close("agent:local:t1:ask:q1".into())]
    );
    assert_eq!(followed.now(1_500, &answered, false).0, []);
}

#[test]
fn a_question_asked_before_the_window_opened_is_not_news() {
    let mut followed = Followed::default();
    let old = glance(vec![ask("q1", SINCE - 60_000)], None);
    assert_eq!(followed.now(600, &old, false).0, []);
    // Nor is its answer: nothing showed.
    assert_eq!(followed.now(900, &glance(vec![], None), false).0, []);
}

#[test]
fn nothing_notifies_while_its_conversation_is_seen() {
    let mut followed = Followed::default();
    let waiting = glance(
        vec![ask("q1", SINCE + 500)],
        turn("u1", WorkState::Waiting, 0, false),
    );
    assert_eq!(followed.now(600, &waiting, true).0, []);
    // Seen when it began: looking away later doesn't bring it.
    assert_eq!(followed.now(900, &waiting, false).0, []);
    let done = glance(vec![], turn("u1", WorkState::Done, 90_000, true));
    assert_eq!(followed.now(92_000, &done, true).0, []);
}

#[test]
fn a_turn_of_a_minute_or_more_notifies_as_it_ends() {
    for (state, took, says) in [
        (WorkState::Done, 75_000, Some("Codex worked for 1m 15s")),
        (WorkState::Done, 59_400, None),
        (WorkState::Failed, 125_000, Some("Failed after 2m 05s")),
    ] {
        let mut followed = Followed::default();
        let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
        assert_eq!(followed.now(2_000, &going, false).0, [], "{says:?}: going");
        let ended = glance(vec![], turn("u1", state, took, true));
        let want = says.map_or(Vec::new(), |says| showing("turn:u1", says));
        assert_eq!(followed.now(took + 2_000, &ended, false).0, want);
        // Once.
        assert_eq!(followed.now(took + 5_000, &ended, false).0, [], "{says:?}");
    }
}

#[test]
fn history_read_back_never_notifies() {
    // A project opened: its conversations' past turns come back ended,
    // never seen going in this run.
    let past = glance(vec![], turn("u1", WorkState::Failed, 600_000, true));
    let told = Followed::default().now(2_000, &past, false);
    assert_eq!(told, (vec![], None));
}

#[test]
fn a_turn_that_ends_without_saying_how_waits_a_moment() {
    // Codex is idle a moment before it says how the turn ended: the turn
    // reads Stopped until then. Claude Code's turn stopped by the user ends
    // without its Stop, so it never says.
    let idle = glance(vec![], turn("u1", WorkState::Stopped, 120_000, false));
    let done = glance(vec![], turn("u1", WorkState::Done, 120_000, true));
    for (then, later, says) in [
        (&done, 300, "Codex worked for 2m 00s"),
        (&idle, GRACE_MS, "Stopped after 2m 00s"),
    ] {
        let mut followed = Followed::default();
        let going = glance(vec![], turn("u1", WorkState::Working, 0, false));
        followed.now(2_000, &going, false);
        let waits = Some(SINCE + 121_500 + GRACE_MS);
        assert_eq!(followed.now(121_500, &idle, false), (vec![], waits));
        let told = followed.now(121_500 + later, then, false);
        assert_eq!(told, (showing("turn:u1", says), None));
    }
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
