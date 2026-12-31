# Buttons on notifications: the choices

2026-12-31. **Nothing is built.** Juanjose picked "buttons on notifications" on
the page for the move to nsh 0.12.0 (Q1717), where it said that they are
designed first, and on their own. This is that design. It waits for Juanjose's
choice.

That page said "one press less" of an Open button. That was wrong: a press on
the notification does the same already. With what is below, buttons bring less
than it promised, so no buttons is the recommendation now.

## What there is today

A press on a notification opens what it is about, all but the last:

| Notification | A press opens |
| --- | --- |
| An agent asks for approval, or has a question | The project, the AI tab, the conversation with its question |
| An agent's turn of a minute or more ended | The same conversation |
| A Guide's step of a minute or more ended | The project, on that step |
| An agent's card waits in a project that is closed | The project |
| Counting reads, or the full pipeline, is ready or stopped | Nothing: Sandhill comes to the front as it was |

## What nsh and the Mac allow

- nsh 0.12.0 can put buttons on a notification (`Notification::action`), and
  says which one was pressed.
- **Every button brings Sandhill to the front.** nsh sets this for all of them
  (`UNNotificationActionOptionForeground` in `nsh-platform-apple`). An answer
  given without leaving the app you are in would need a changed copy of a third
  nsh crate. Not worth it for this.
- **A button shows once the pointer is on the notification.** One shows as
  itself. Several are gathered under Options, which takes a press of its own
  ([Apple's guide](https://support.apple.com/guide/mac-help/mh40609), for macOS
  27). It wasn't tried with Sandhill, since a test never posts a real
  notification.

## What is settled and stays

- When something notifies, once each, and only while it isn't on screen
  (`docs/decisions/agents.md`, Q1305 to Q1307).
- The tools that Sandhill gives an agent start nothing without Run
  (`docs/decisions/agents.md`), and a card's answer is given only in its project
  (`docs/decisions/window.md`).

## The choices

Whichever is picked, the notification that opens nothing today, about reads,
gets its place: its project, on the step that ran it. Its notices name their
project already.

**A. No buttons** (recommended). Every notification then opens what it is about,
with one press anywhere on it. A button would say what the press does, and only
to a pointer that is there already.

**B. Open on each notification.** One button, the same everywhere, which does
what a press on the notification does. It tells whoever holds the pointer there
that the notification leads somewhere. Small: a label in `Act::Show`.

**C. Open, and a question's own choices.** As B. When an agent asks one question
with two or three short choices, the notification shows the question, and
Options holds the choices. A press on one sends that answer and shows the
conversation. Two presses (Options, the choice) in place of three (the
notification, the choice, Answer). The words of the question can then be read by
whoever sees the screen, as with a message. Medium: the answer goes the way that
the conversation's own Answer goes, and a question answered meanwhile does
nothing.

**D. Also Allow and Don't Allow for a command.** Not recommended. A notification
has room for the start of a command, not for all of it, and what you approve
should be in front of you. For a Guide's card it also goes against what is
settled above.

## If B or C is picked

- The label is "Open" for all. Nothing changes in when they show, their words or
  the switch in General.
- Small tests: which buttons each notification gets, that a press on Open and
  one on the notification do the same, and for C that an answer goes once and
  only to the question it was for.
- In a window, only a person can press a real notification: Juanjose tries one
  of each before the merge.
