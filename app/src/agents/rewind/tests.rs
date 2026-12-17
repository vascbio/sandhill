use std::cell::RefCell;

use serde_json::json;

use super::*;

/// Claude Code 2.1.351's own screens, read by Sandhill in the trial
/// (`docs/design/ui/agent-stop-edit/rewind/`).
const IDLE: &str = include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/idle.txt");
const TYPED: &str = include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/typed.txt");
const LIST: &str = include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/list.txt");
const UP_ONE: &str = include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/up.txt");
const CONFIRM: &str = include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/confirm.txt");
const CONFIRM_CODE: &str =
    include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/confirm-code.txt");
const RESTORED: &str =
    include_str!("../../../../docs/design/ui/agent-stop-edit/rewind/restored.txt");

const LAST: &str = "Run the shell command sleep 60, then say done.";
const EDITED: &str = "Use your Edit tool to add the line '- BRCA1' right after the line '- EGFR' in notes.txt. Then run the shell command: sleep 60. Then tell me you are done.";
const LONG: &str = "Do exactly these three things, then reply with one word: done. 1) Use your Write tool to create made.txt containing the line: hello. 2) Use your Edit tool to change the line '- TP53' to '- TP53 (tumour suppressor)' in notes.txt. 3) Run this shell command: printf '%s\\n' '- MYC' >> notes.txt";

#[test]
fn the_real_screens_read_as_claude_code_drew_them() {
    assert!(ready(IDLE));
    assert_eq!(input_box(IDLE).as_deref(), Some(""));
    assert_eq!(input_box(TYPED).as_deref(), Some("/rewind"));
    assert!(!listing(TYPED));

    assert!(listing(LIST) && !ready(LIST) && !confirming(LIST));
    assert_eq!(cursor_row(LIST).as_deref(), Some("(current)"));
    assert!(!begins(LAST, "(current)"));
    assert_eq!(cursor_row(UP_ONE).as_deref(), Some(LAST));

    assert!(confirming(CONFIRM) && !ready(CONFIRM));
    assert_eq!(quoted(CONFIRM).as_deref(), Some(LAST));
    let four: Vec<_> = choices(CONFIRM);
    assert_eq!(four.len(), 4);
    assert_eq!(four[0], (true, "Restore conversation".to_string()));
    assert_eq!(four[3], (false, "Never mind".to_string()));

    // A long message is quoted on three lines, cut short.
    assert!(quoted(CONFIRM_CODE).unwrap().ends_with('…'));
    assert!(begins(LONG, &quoted(CONFIRM_CODE).unwrap()));
    assert!(!begins(
        "Do exactly these two things",
        &quoted(CONFIRM_CODE).unwrap()
    ));
    let six = choices(CONFIRM_CODE);
    assert_eq!(six.len(), 6);
    assert_eq!(six[0], (true, "Restore code and conversation".to_string()));
    assert_eq!(six[1], (false, "Restore conversation".to_string()));

    // After Restore conversation, the message is back in its input line.
    assert!(ready(RESTORED));
    assert_eq!(input_box(RESTORED).as_deref(), Some(EDITED));
    assert!(holds(RESTORED, EDITED));
    assert!(!holds(IDLE, EDITED));

    let busy = IDLE.replace("⏸ manual mode on", "⏸ manual mode on · esc to interrupt");
    assert!(!ready(&busy));
}

#[test]
fn the_steps_follow_the_real_screens() {
    let mut steps = Rewind::new(1, LAST);
    assert_eq!(steps.next(IDLE), Step::Key("/rewind"));
    assert_eq!(steps.next(TYPED), Step::Key("\r"));
    assert_eq!(steps.next(LIST), Step::Key(UP));
    // Not drawn yet: waited for, never pressed again.
    assert_eq!(steps.next(LIST), Step::Wait);
    assert_eq!(steps.next(UP_ONE), Step::Key("\r"));
    assert_eq!(steps.next(CONFIRM), Step::Key("\r"));
    assert_eq!(steps.next(IDLE), Step::Done);
}

#[test]
fn a_menu_left_open_is_backed_out_one_escape_at_a_time() {
    let mut steps = Rewind::new(1, "Another message altogether");
    assert_eq!(steps.next(IDLE), Step::Key("/rewind"));
    assert_eq!(steps.next(TYPED), Step::Key("\r"));
    assert_eq!(steps.next(LIST), Step::Key(UP));
    let mut step = Step::Wait;
    while step == Step::Wait {
        step = steps.next(UP_ONE);
    }
    assert_eq!(step, Step::Fail(Why::Unexpected));
    assert_eq!(steps.back_out(UP_ONE), Some(ESCAPE));
    assert_eq!(steps.back_out(CONFIRM), Some(ESCAPE));
    assert_eq!(steps.back_out(IDLE), None);
}

/// A small Claude Code: its messages, its input line, and the rewind menu
/// drawn as 2.1.351 draws them.
#[derive(Clone, Debug, Default)]
struct State {
    messages: Vec<String>,
    input: String,
    /// The list's cursor (`messages.len()` is "(current)").
    list: Option<usize>,
    /// The confirmation: its message and the chosen line.
    confirm: Option<(usize, usize)>,
    code_changed: bool,
    auto_offer: bool,
    /// The confirmation quotes another message than the list shows.
    odd: bool,
    escapes_at_prompt: u32,
    chose: Vec<String>,
}

struct Fake {
    state: RefCell<State>,
    keys: RefCell<Vec<String>>,
}

const RULE: &str = "────────────────────────────────────────────────────────────────────────────────────────────────────";

impl State {
    fn labels(&self) -> Vec<&'static str> {
        if self.code_changed {
            vec![
                "Restore code and conversation",
                "Restore conversation",
                "Restore code",
                "Summarize from here",
                "Summarize up to here",
                "Never mind",
            ]
        } else {
            vec![
                "Restore conversation",
                "Summarize from here",
                "Summarize up to here",
                "Never mind",
            ]
        }
    }

    fn draw(&self) -> String {
        let mark = |on: bool| if on { "  ❯ " } else { "    " };
        if let Some(cursor) = self.list {
            let mut s = String::from(
                "  Rewind\n\n  Restore the code and/or conversation to the point before…\n\n",
            );
            for (i, m) in self.messages.iter().enumerate() {
                let shown: String = m.chars().take(90).collect();
                let cut = if m.chars().count() > 90 { " …" } else { "" };
                s += &format!("{}{shown}{cut}\n    No code changes\n\n", mark(i == cursor));
            }
            s += &format!(
                "{}(current)\n\n  ↑/↓ to navigate · enter to continue · esc to cancel\n",
                mark(cursor == self.messages.len())
            );
            return s;
        }
        if let Some((at, chosen)) = self.confirm {
            let text = if self.odd {
                "Something else entirely"
            } else {
                &self.messages[at]
            };
            let mut s = String::from(
                "  Rewind\n\n  Restore to the point before you sent this message:\n\n",
            );
            let chars: Vec<char> = text.chars().collect();
            for (i, row) in chars.chunks(90).take(3).enumerate() {
                let row: String = row.iter().collect();
                let cut = if i == 2 && chars.len() > 270 {
                    "…"
                } else {
                    ""
                };
                s += &format!("  │ {row}{cut}\n");
            }
            s += "  │ (1m ago)\n\n  The conversation goes back to before this message.\n\n";
            for (i, label) in self.labels().iter().enumerate() {
                s += &format!("{}{}. {label}\n", mark(i == chosen), i + 1);
            }
            s += "\n  enter to confirm · esc to go back\n";
            return s;
        }
        if self.auto_offer {
            return "  Make auto mode your default permission mode?\n  ❯ 1. Yes\n    2. No\n"
                .into();
        }
        let mut s = String::new();
        for m in &self.messages {
            s += &format!("❯ {m}\n\n⏺ Done.\n\n");
        }
        s += RULE;
        s += "\n";
        let chars: Vec<char> = self.input.chars().collect();
        if chars.is_empty() {
            s += "❯ \n";
        }
        for (i, row) in chars.chunks(96).enumerate() {
            let row: String = row.iter().collect();
            s += &format!("{}{row}\n", if i == 0 { "❯ " } else { "  " });
        }
        s += RULE;
        s += "\n  ⏸ manual mode on\n";
        s
    }

    fn press(&mut self, key: &str) {
        if let Some(cursor) = self.list {
            match key {
                UP => self.list = Some(cursor.saturating_sub(1)),
                DOWN => self.list = Some((cursor + 1).min(self.messages.len())),
                ESCAPE => self.list = None,
                ENTER if cursor < self.messages.len() => {
                    self.list = None;
                    self.confirm = Some((cursor, 0));
                }
                ENTER => self.list = None,
                _ => {}
            }
            return;
        }
        if let Some((at, chosen)) = self.confirm {
            let count = self.labels().len();
            match key {
                UP => self.confirm = Some((at, chosen.saturating_sub(1))),
                DOWN => self.confirm = Some((at, (chosen + 1).min(count - 1))),
                ESCAPE => {
                    self.confirm = None;
                    self.list = Some(at);
                }
                ENTER => {
                    let label = self.labels()[chosen];
                    self.chose.push(label.into());
                    self.confirm = None;
                    if label == "Restore conversation" {
                        self.input = self.messages[at].clone();
                        self.messages.truncate(at);
                    }
                }
                _ => {}
            }
            return;
        }
        if self.auto_offer {
            if key == ESCAPE {
                self.auto_offer = false;
            }
            return;
        }
        match key {
            ENTER if self.input == "/rewind" => {
                self.input.clear();
                self.list = Some(self.messages.len());
            }
            ENTER => self.messages.push(std::mem::take(&mut self.input)),
            ESCAPE => self.escapes_at_prompt += 1,
            CLEAR_ROW => {
                let n = self.input.chars().count();
                let keep = if n > 96 { (n - 1) / 96 * 96 } else { 0 };
                self.input = self.input.chars().take(keep).collect();
            }
            _ if key.chars().all(|c| c == '\x7f') => {
                for _ in key.chars() {
                    self.input.pop();
                }
            }
            typed => self.input.push_str(typed),
        }
    }
}

impl Keys for Fake {
    fn screen(&self) -> String {
        self.state.borrow().draw()
    }
    async fn key(&self, key: &str) -> anyhow::Result<()> {
        self.keys.borrow_mut().push(key.to_string());
        self.state.borrow_mut().press(key);
        Ok(())
    }
    async fn pause(&self, _ms: u64) {}
}

fn fake(messages: &[&str]) -> Fake {
    Fake {
        state: RefCell::new(State {
            messages: messages.iter().map(|m| m.to_string()).collect(),
            ..State::default()
        }),
        keys: RefCell::default(),
    }
}

fn run(fake: &Fake, back: usize, message: &str) -> Result<(), Why> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(rewind(fake, back, message))
}

#[test]
fn the_stopped_turn_is_taken_out_and_its_message_cleared() {
    let claude = fake(&["Say hello", "Tidy the notes", LAST]);
    assert_eq!(run(&claude, 1, LAST), Ok(()));
    let state = claude.state.borrow();
    assert_eq!(state.messages, ["Say hello", "Tidy the notes"]);
    assert_eq!(state.input, "");
    assert_eq!(state.chose, ["Restore conversation"]);
    assert_eq!(
        claude.keys.borrow()[..5],
        ["/rewind", "\r", UP, "\r", "\r"].map(String::from)
    );
}

#[test]
fn an_earlier_message_takes_the_turns_after_it_out() {
    let claude = fake(&["Say hello", "Tidy the notes", LAST]);
    assert_eq!(run(&claude, 2, "Tidy the notes"), Ok(()));
    assert_eq!(claude.state.borrow().messages, ["Say hello"]);
}

#[test]
fn restore_conversation_is_chosen_by_its_words_when_code_changed() {
    let claude = fake(&["Say hello", LONG]);
    claude.state.borrow_mut().code_changed = true;
    assert_eq!(run(&claude, 1, LONG), Ok(()));
    let state = claude.state.borrow();
    assert_eq!(state.chose, ["Restore conversation"]);
    assert_eq!(state.messages, ["Say hello"]);
    // Three rows of message in its input line, each cleared.
    assert_eq!(state.input, "");
}

#[test]
fn another_message_in_the_menu_backs_out_and_takes_nothing() {
    let claude = fake(&["Say hello", LAST]);
    claude.state.borrow_mut().odd = true;
    assert_eq!(run(&claude, 1, LAST), Err(Why::Unexpected));
    let state = claude.state.borrow();
    assert_eq!(state.messages, ["Say hello", LAST]);
    assert!(state.list.is_none() && state.confirm.is_none());
    assert!(state.chose.is_empty());
    // Backed out with Escapes only while a menu showed.
    assert_eq!(state.escapes_at_prompt, 0);

    // Counted too far up: the row isn't the message.
    let claude = fake(&["Say hello", LAST]);
    assert_eq!(run(&claude, 2, LAST), Err(Why::Unexpected));
    assert_eq!(claude.state.borrow().messages, ["Say hello", LAST]);
    assert_eq!(claude.state.borrow().escapes_at_prompt, 0);
}

#[test]
fn text_in_its_command_line_is_left_as_it_was() {
    let claude = fake(&["Say hello", LAST]);
    claude.state.borrow_mut().input = "half typed".into();
    assert_eq!(run(&claude, 1, LAST), Err(Why::Typed));
    let state = claude.state.borrow();
    assert_eq!(state.input, "half typed");
    assert_eq!(state.messages, ["Say hello", LAST]);
}

#[test]
fn the_auto_mode_offer_is_declined_first() {
    let claude = fake(&["Say hello", LAST]);
    claude.state.borrow_mut().auto_offer = true;
    assert_eq!(run(&claude, 1, LAST), Ok(()));
    assert_eq!(claude.keys.borrow()[0], ESCAPE);
    assert_eq!(claude.state.borrow().messages, ["Say hello"]);
}

fn entries(events: &[serde_json::Value]) -> Vec<Entry> {
    events
        .iter()
        .enumerate()
        .map(|(i, event)| Entry {
            seq: i as u64 + 1,
            event: event.clone(),
        })
        .collect()
}

#[test]
fn what_claude_code_owes_after_it_starts_again() {
    let base = [
        json!({"kind": "prompt", "turn": "t1", "text": "Say hello"}),
        json!({"kind": "stop", "turn": "t1"}),
        json!({"kind": "prompt", "turn": "t2", "text": "Tidy the notes"}),
        json!({"kind": "prompt", "turn": "t3", "text": LAST}),
        json!({"kind": "stop", "turn": "t3", "status": "interrupted"}),
    ];
    assert_eq!(owed(&entries(&base)), None);

    // Remove of the stopped turn, then Edit of the one before: both owed,
    // two messages up, to before the earlier.
    let mut stacked = base.to_vec();
    stacked.push(
        json!({"kind": "revert", "turn": "t3", "turns": ["t3"], "op": "o1", "what": "stopped"}),
    );
    stacked
        .push(json!({"kind": "revert", "turn": "t2", "turns": ["t2"], "op": "o2", "what": "edit"}));
    let owing = owed(&entries(&stacked)).unwrap();
    assert_eq!(owing.turn, "t2");
    assert_eq!(owing.message, "Tidy the notes");
    assert_eq!(owing.back, 2);
    assert_eq!(owing.ops, ["o1", "o2"]);

    // A message sent after a take-out makes Claude Code keep it.
    let mut kept = stacked.clone();
    kept.push(json!({"kind": "prompt", "turn": "t4", "text": "Tidy the notes, briefly"}));
    assert_eq!(owed(&entries(&kept)), None);

    // A take-out given up isn't owed any more.
    let mut given_up = stacked.clone();
    given_up.push(json!({"kind": "returned", "ops": ["o2"]}));
    let owing = owed(&entries(&given_up)).unwrap();
    assert_eq!((owing.turn.as_str(), owing.back), ("t3", 1));
}
