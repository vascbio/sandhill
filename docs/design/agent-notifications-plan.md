# Notifications when an agent waits or finishes

Status: **design only**, written on 2026-12-13 after Juanjose's answer to
Q1302 ("write a plan only for the notifications; build nothing for it").
Nothing is built. Questions Q1305 to Q1307 are open; building waits for
his answers and his approval of this plan.

## Why

An agent often stops to ask: "Codex wants to run a command", "Claude Code
has a question". While Sandhill is in front and the AI tab shows, the
question is in the conversation. When it isn't, the agent waits, often for
a long time, and nothing tells you:

- Sandhill is behind another app, on another desktop, or minimised.
- The right column shows the Viewer or Help: the AI tab's dot says it
  (`docs/decisions/agents.md`, question 356), but only while the window is
  seen.
- Another conversation is open: History shows "Waiting for you", but only
  when History is opened.

The same is true when a long turn ends: you come back to find it ended
twenty minutes ago.

The old agents plan (`docs/design/agents-v2-plan.md`, 2026-10-12) listed
"a macOS notification when done or waiting"; it was never built, and no
later decision dropped it.

## What there is today (read from the code; nothing was run)

- The Guide's counting already shows macOS notifications through nsh's
  notifications (`app/src/quick/guided/reads/banners.rs`): `show_notification`
  with an id, a title and words, and `request_notification_permission`,
  asked once, the first time Count is pressed, never while the check aid
  drives the app.
- The app already follows every conversation of every open project
  window, with its state: History's `history::state` tells Working,
  Waiting ("Asks to run a command", "Has a question"), Done, Stopped and
  Failed (`app/src/agents/history.rs`), from the daemon's own report while
  the agent runs.
- The turn's own words exist: "Worked for 3m 12s", "Stopped after 40s",
  "Failed after 12s" (the story, `app/src/agents/view.rs`).

So no daemon change is needed: the app has the states and the words.

## Proposal

1. **When.** A notification when a conversation starts waiting for you (an
   approval or a question), and when a turn that ran a minute or more ends
   (done, stopped or failed). Short turns don't notify. (Q1305)
2. **Only when you can't see it.** Not while that conversation is on
   screen: the window in front, the AI tab showing, that conversation open.
   Behind another app, minimised, on another tab or another conversation,
   it notifies. (Q1306)
3. **Words.** The title is the conversation's name; the words are History's
   and the story's: "Codex asks to run a command", "Claude Code has a
   question", "Codex worked for 3m 12s", "Stopped after 40s", "Failed after
   12s". The project's name goes under the title, as macOS shows a
   subtitle. A server's conversation names the server, as the full
   pipeline's notification does.
4. **A click** brings that project window to the front, shows the AI tab
   and opens that conversation, with its question in view.
5. **Once.** One notification for each question and each turn's end; a
   question answered in Sandhill takes its notification off Notification
   Centre. Two windows of the same project don't show it twice (the
   banners' `SHOWN` set does the same today).
6. **Asking macOS.** macOS asks once whether Sandhill may show
   notifications: the first time a message is sent to an agent, not at
   launch, and never while the check aid drives the app. If the answer is
   no, Sandhill doesn't ask again or nag.
7. **A switch.** Settings → General gets "Notify when an agent waits or
   finishes", on by default, saved on this Mac. (Q1307)
8. **Only while Sandhill runs.** With Sandhill quit, nothing notifies: the
   daemon on a server can't reach the Mac's Notification Centre, and the
   conversations are there when Sandhill opens again.

## What changes in code, in plain words

- A new `app/src/agents/notify.rs`: follows the conversations' states the
  app already has, compares each with its last, and decides what to say.
  The decision is one function over the old and new states, so it can be
  tested without a window.
- Whether the conversation is seen: from the window (in front, not
  minimised), the right column's picked tab and the open conversation.
- The click: opens the project window, the AI tab and the conversation.
- Settings → General: the switch.
- Tests: example tests for each state change; a property test that a
  question never notifies twice, whatever order the states arrive in, and
  that nothing notifies while the conversation is seen (CLAUDE.md,
  property tests).

## Decisions this would add

A bullet in `docs/decisions/agents.md`, Conversations, once built: when and
how an agent's wait or end notifies, as answered.

## Risks

- Too many notifications: short turns and seen conversations don't
  notify, and the switch turns them off.
- macOS Focus and Do Not Disturb hide them, as they should.
- A question answered on another Mac (the same server conversation) still
  shows here until this app sees the answer; it is taken off then.

## Questions for Juanjose

- **Q1305. Which moments notify?** A. Waiting for you, and the end of a
  turn that ran a minute or more (**recommended**). B. Only waiting for
  you. C. Every wait and every end, however short.
- **Q1306. Only when you can't see the conversation?** A. Yes: not while it
  is on screen (**recommended**). B. Always, even while it is on screen.
- **Q1307. A switch in Settings → General?** A. Yes, on by default
  (**recommended**). B. Yes, off by default. C. No switch: always on.
