# The AI usage in the title bar, and the title bar's tabs

Juanjose, 2026-12-16: "将AI面板里输入框下面的AI使用额度美化之后放到右边栏上面的标题工具栏里。
另外中间栏的标题栏如果打开胶囊过多不能超过中间栏和右边栏的分界线，所有胶囊保持在中间栏内。"

Two requests in one message:

- **The tabs** were fixed and built the same day: the title bar's
  projects and tabs end at the line between the middle and right columns,
  and tabs that don't fit fold into one tab with a list, the Terminal's
  rule (Q1356). Before and after pictures in `docs/design/ui/title-tabs/`.
- **The AI usage** (what is left of the AI account's limits, until then a
  line under the AI pane's message box) was designed first: three looks
  drawn in a test app with the tests' stand-in Codex, light and dark, at
  the right column's usual and narrowest widths, with nothing known, a low
  share, the right column hidden and two projects. Drawings and the
  questions page in `docs/design/ui/title-quota/` (`title-bar.html`).

## The looks

- **A. A ring and the share left**: a ring the size of an icon, "69%",
  and when it resets in grey, "2h 40m".
- **B. Two thin bars**: "5h" and "7d", each with its share.
- **C. The agent's mark and words**: "69% left · resets in 2h 40m".

Settled rules they meet: no capsule over the right column (`window.md`,
2026-11-29); the share left, not used; amber under 30% left, red under
10% (`agents.md`). What they change: the usage leaves the line under the
box, which `agents.md` called the only place it shows; A and B draw a
green ring or bar while 30% or more is left, where the line was grey.

## Answers

Juanjose, 2026-12-16, on the page, every first choice:

- **U1. The look:** A, a ring and the share left.
- **U2. With the right column hidden:** it goes with the column.
- **U3. With nothing known:** nothing shows.
- **U4. The line under the box:** it goes; the usage shows only in the
  title bar.
- **U5. In a narrow right column:** the ring and the share, the reset in
  the tooltip.
- **U6. A press:** Settings → Agents → Usage, as the line did.
- **U7. With several projects:** the account the project in front's
  conversation uses.
- **U8. The colour while 30% or more is left:** green, as Usage's rings.
- **B1. Tabs that don't fit:** as built, all folded into one tab naming
  the one in front.

They are written into `docs/decisions/agents.md` (Accounts and quota)
and `window.md` (the title bar).

## As built

Built on 2026-12-16 (`app/src/agents/title_usage.rs`):

- At the start of the title bar's part over the right column, its ring
  in line with the conversation's text (20 points from the line,
  `look::AI_PAD_X`); plain, with the buttons' wash under the pointer and
  their focus ring.
- The share in the text colour, amber or red when low; the reset in grey.
  The tooltip names every limit ("5-hour: 69% left · resets in 2h 40m",
  "Weekly: 88% left"), with a saved check's age.
- The reset shows when the ring, the share and the reset fit before the
  buttons. At the default size they fit even in the narrowest right
  column (240 points); the short form is for less room, such as a larger
  Interface size.
- While the right column fills the window, the usage stands just before
  the bar's buttons; it goes only when the right column does.
- The line under the box is gone; the box keeps the bottom gap it had
  when no usage was known (the AI pane's new look, under way, may change
  that gap).

Tests: `app/tests/title_usage.rs` (nothing before the agent reports;
then the ring, "69%" and "2h 40m" in the title bar, not under the box;
the ring in line with the conversation's title, 20 points from the
line; gone with the right column and back), `agents.rs` (the usage, and
a press opening Usage, with the AI pane filling the window), and
`allowance.rs`'s own (every limit, the closest first). Proof page in
`docs/design/ui/title-quota/built.html`.
