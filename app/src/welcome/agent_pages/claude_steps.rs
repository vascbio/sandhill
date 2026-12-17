//! Claude Code's sign-in, step by step, read from its own screen (Juanjose,
//! 2026-12-16, Q1420 B; `docs/design/agents-page-plan.md`): Sandhill's sheet
//! shows Claude Code's screen beside these four steps and marks the one the
//! screen shows, saying what to press there. A screen Sandhill doesn't know,
//! as a newer Claude Code's may be, marks none. Sandhill only reads the
//! screen: it presses nothing and keeps nothing of the sign-in.

/// Each step's name, and what to do while it is the current one.
pub(super) const STEPS: [(&str, &str); 4] = [
    ("Choose a colour", "Any one is fine; Return goes on."),
    (
        "Choose how to sign in",
        "Choose 1, “Claude account with subscription”, then Return.",
    ),
    (
        "Authorize in your browser",
        "Your browser opened claude.ai: press Authorize there, then come back. Didn't open? Click the link in Claude Code's screen.",
    ),
    ("Finish in Claude Code", FINISH),
];

/// What the last step asks. The sign-in finishes at Claude Code's own
/// prompt, after its question about the folder it runs in, which either
/// answer ends (Q1423 B, as before, until his trial of finishing at that
/// question).
const FINISH: &str = "Press Return after “Login successful”. If Claude Code then asks about a folder, either answer is fine; this closes by itself.";

/// The step Claude Code's `screen` shows, from 1; 0 for a screen Sandhill
/// doesn't know. Read from Claude Code 2.1.351's own screens.
pub(super) fn current(screen: &str) -> usize {
    if screen.contains("Login successful")
        || screen.contains("Press Enter to continue")
        || screen.contains("Accessing workspace")
        || crate::agents::composer::trust_question(screen).is_some()
    {
        4
    } else if screen.contains("Opening browser") || screen.contains("Paste code") {
        3
    } else if screen.contains("Select login method") {
        2
    } else if screen.contains("Choose the text style") || screen.contains("Let's get started") {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::current;

    #[test]
    fn reads_each_step_from_claude_codes_own_screens() {
        // Claude Code 2.1.351's first run, as Juanjose's sign-in showed it
        // on 2026-12-16 (the same screens `composer.rs` keeps for its
        // prompt).
        let screens = [
            (
                "Let's get started.\n\nChoose the text style that looks best with your terminal\n❯ 1. Auto (match terminal)\n  2. Dark mode\n  3. Light mode",
                1,
            ),
            (
                "Select login method:\n\n❯ 1. Claude account with subscription · Pro, Max, Team, or Enterprise\n  2. Anthropic Console account · API usage billing\n  3. 3rd-party platform",
                2,
            ),
            (
                "Opening browser to sign in…\n\nPaste code here if prompted >",
                3,
            ),
            ("Login successful. Press Enter to continue…", 4),
            (
                " Accessing workspace:\n ~/trial/home\n Quick safety check: Is this a project you created or one you trust?\n ❯ 1. Yes, I trust this folder\n   2. No, exit\n Enter to confirm · Esc to cancel",
                4,
            ),
        ];
        for (screen, step) in screens {
            assert_eq!(current(screen), step, "{screen}");
        }
    }

    #[test]
    fn marks_no_step_on_a_screen_it_does_not_know() {
        let rule = "─".repeat(60);
        // Claude Code's own prompt, an empty screen, and a screen a newer
        // Claude Code might show.
        for screen in [
            format!(" Claude Code v2.1.351\n\n{rule}\n❯ \n{rule}\n"),
            String::new(),
            "Welcome to the new sign-in. Pick an option below.".to_owned(),
        ] {
            assert_eq!(current(&screen), 0, "{screen}");
        }
    }
}
