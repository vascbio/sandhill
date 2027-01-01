# Liquid Glass for the whole app, and the three columns

A plan, written on 2026-12-31 and **approved the same day**: choice 3 for
the widths (Q1728), B for the right column (Q1729), and all six steps at once
(Q1730), on the branch `ghostex/liquid-glass-build`, with a question before
the merge. What is built is said in section 5.
Juanjose asked to see everything in Liquid Glass ("全部都改成liquid
glass我看下效果，先不考虑性能"), tried it in a window of its own, and picked
**every part, in Sandhill's own colours** (Q1727): the title bar and tabs,
content sliding under the bars, the left, right and middle columns, popups,
dialogs and buttons, the AI's message box and cards, and Welcome. The same
day Juanjose asked two more things, which this plan holds too: how wide the
three columns should be ("左中右栏宽度怎么分配比较合理？目前比例看起来不太
协调"), and whether the right column looks better in the middle's style
("右栏和中间栏一样的样式会不会好点").

The trial is the branch `ghostex/liquid-glass`. It is only to look at and is
never merged: it holds a second style (nsh's), a panel and switches that the
app doesn't want. What it taught is below. Its pictures and what was seen are
on the Live page "Sandhill 全部换成 Liquid Glass：试样和对比"; the page with
this plan's questions is "Liquid Glass：正式做的计划".

## 1. The columns' widths (a question)

**Today** 2 : 5 : 3 of the window (question 326, 2026-11-28), so all three
grow together. On a 2,560-point window the left column is 512 points, far
more than file names need.

**New:** the left column has a width of its own, 260 points, that a larger
or smaller window doesn't change. The middle and the right share the rest:

| Window | 1. Today, 2 : 5 : 3 | 2. Left 260, the rest 1 : 1 | 3. Left 260, the rest 3 : 2 |
|---|---|---|---|
| 1,470 | 294 / 735 / 441 | 260 / 605 / 605 | 260 / 726 / 484 |
| 1,707 | 341 / 854 / 512 | 260 / 723 / 724 | 260 / 868 / 579 |
| 2,560 | 512 / 1,280 / 768 | 260 / 1,150 / 1,150 | 260 / 1,380 / 920 |

What fits, measured in the trial at today's text sizes (a line of a script
in characters; the AI's text and the widest plot in points):

| Window | 1. Today | 2. 1 : 1 | 3. 3 : 2 |
|---|---|---|---|
| 1,470 | 77 / 401 / 711 | 62 / 565 / 581 | 76 / 444 / 702 |
| 1,707 | 91 / 472 / 720 | 76 / 684 / 699 | 93 / 539 / 720 |
| 2,560 | 141 / 728 / 720 | 125 / 1,110 / 720 | 152 / 880 / 720 |

(A plot is never drawn wider than 720.)

**Recommended: 3.** In a 1,470 window code keeps the room it has today and
the AI gains 43 points; in a full 2,560 window the 252 points the left column
gives up go to both. With 2, a small window shows 62 characters of a line of
code, 15 fewer than today (none of the three quite reaches the usual 80), and
a full window sets the AI's text 1,110 points wide, about 79 Chinese
characters a line, too long to read with ease. The same line is about 52
characters today and 63 with 3, so 3 makes it longer too, by less. A
conversation beside code is read more than it is worked in, so the middle
should be the wider one.

The rules, for 2 and 3 alike:

- **A drag** of the left column's edge is kept in points. The right column
  stays as wide as it was; only the middle gives or takes. A drag of the
  right column's edge is kept as its part of what the left column leaves,
  so it still grows with the window.
- **A hidden column's room goes to the middle**, as settled: with the left
  one hidden, the right one stays as wide as with it shown. So a guided
  analysis, which opens with the left column hidden, has a middle of 986
  points in a 1,470 window with choice 3 (1,029 today, 865 with choice 2).
- **A window too narrow for it:** the narrowest widths stay 180, 360 and
  240. The right column gives way first, down to 240; then the left, down
  to 180; then today's rule holds, where both shrink so that the middle
  keeps 360. With choice 3 the left column keeps its 260 points down to a
  window of 860.
- **One cost in the Guides.** A step's notes stand beside its results from
  a step of 760 points (Q919). The step is the middle, with the left column
  hidden, less 256 for the list of steps and the edges. In a 1,470 window
  with the AI shown it is 773 points today, 730 with choice 3 and 609 with
  choice 2, so there the notes go under the results until the right column
  is dragged 30 points narrower (choice 3) or hidden. From a window of about
  1,520 they stand beside them with choice 3, and from about 1,780 with
  choice 2.

**Widths Juanjose dragged before.** They are saved for each project as
shares of the window (`left_share`, `right_share` in the project's panes,
`app/src/guide/layout.rs`), without the window's size. The record gets a new
version and is changed once, when the project next opens and the window's
size is known:

- A share that is still 0.2 or 0.3 was never dragged: it takes the new
  default. So does one off by less than half a point, as hiding the middle
  column saved a width rounded to a point.
- Any other left share becomes the points it comes to in that window
  (share × width), never under 180. Any other right share becomes the same
  points as a part of what the left column leaves. So the first time a
  project opens, a dragged column is exactly as wide as before, and from
  then on it follows the new rules.
- An older Sandhill reading the new record falls back to 2 : 5 : 3, as the
  new widths have names of their own.

## 2. The right column beside the middle (a question)

Looked at twice before. On 2026-12-19 Juanjose found the right column hard
to tell from the middle in Light and asked for the left column's glass; on
2026-12-21 (Q1546) it was drawn on the middle's solid surface and turned
down. What differs now is that the middle becomes glass as well.

- **A. Like the left column**, as today.
- **B. Like the middle, with a thin line between them**: the app's own line,
  half a point, from the window's top to its foot. The left column alone
  then looks like a sidebar.
- **C. Like the middle, no line.**

**Recommended: B.** Three reasons, seen in the trial's pictures:

- In Light, once the middle is glass too, A brings back what Juanjose
  disliked on 2026-12-19: the two tints are nearly the same (#F6F6F6 and
  white), so the desktop's colours hide the step between them. A line shows
  in Light and in Dark.
- The AI's code, tables and plots stand on the same ground as the editor's.
- In Dark, A keeps a clear step (grey beside near black), so A is not wrong
  there; B is the one that works in both.

Against B: it brings back one of the lines that Juanjose had removed on
2026-11-29, between these two columns only.

In the trial the middle and the right are two sheets of glass, and glass
blurs up to its own edge, so a faint seam shows between them even with C. The
app will lay one sheet under both. The left column's tint in Light is made a
little greyer, so that it stands apart from the middle over a plain desktop.

With B or C the right column follows the middle's switch and slider in
Settings, and its part of the title bar follows too.

## 3. What is built

**One place for glass.** A new module, `app/src/look/liquid.rs`, holds one
table: for each kind of surface (a column, a bar's capsule, a tab track, a
menu, a dialog, a tooltip, a notice, the message box, an AI card, your
message, a small bar over a picture, Welcome) its tint in Light and Dark, its
edge and its shadow. The shared surfaces (`look::pane`, `side_pane`,
`popup_on`, `float_on`, `button_look`, `agents::surfaces`,
`welcome::widgets`) ask the table; no page draws glass of its own. Corners,
sizes, fonts, icons and the accent stay as they are.

**No glass on glass.** A picked tab, a switch, a slider, a field and a code
block that lie on glass are see-through washes. Send is the one exception,
as nsh's guide has it.

**The grey words stay readable.** Glass menus were turned down on
2026-12-16 because their muted text fell below 4.5:1. So the depth is set by
that rule, not by eye: over a white, a black and a busy desktop, in Light
and Dark, muted text keeps 4.5:1 on menus, dialogs, cards, notices and
tooltips, and on the columns it reads no worse than it does today in the
same place. A tint that fails is made deeper, even if less shows through.
Welcome's tint in the trial was too thin for this. It has the project
window's own sheets now: its sidebar is on the left column's and its pages on
the middle's, each following that column's switch and slider. So in Dark its
pages have the middle column's #1E1E1E on glass, where without glass they
stay near black (#0A0A0A).

Measured on macOS 27.3 while building (2026-12-31): in Light a tint deep
enough for the grey words of today (#737373) over a black desktop is white
and nothing else, as macOS brightens what is behind. So in Light the grey of
secondary words is a step darker on Liquid Glass, #666666, and the tints stay
near the trial's: 4.7:1 on the middle column over black. Any tint is white
over a white desktop, so the left column's greyer shade there is laid on
the glass and not mixed into it. The numbers are held by the tests in
`liquid.rs`.

Menus, dialogs, notices, tooltips and cards needed more in Dark than a
deeper tint (measured the same day): macOS makes a dark glass black over a
black desktop, darker than the column under the menu, and a glass under
about 100 points high twice as light as a large one over a white desktop. So
some of the part's own colour is laid on its glass as well. A menu then stays
a step lighter than what is under it (Q960), and grey words keep 4.5:1 over
any desktop and any page. The main and the red buttons lay their colour on
nearly whole: as a tint alone it came out too pale for white words. The
numbers are held by the tests in `liquid/parts.rs`.

**Pictures keep their own ground.** A tissue picture lies on black, the cell
map on white or #1E1E1E and a plot on the ground it was drawn with; seen in
the trial, none of them lets the desktop through, and it stays so, in the
genome browser and the plot window too, as their colours are read against
that ground. Only the panels beside them, code, tables, the Console and the
terminal go on glass.

**Content slides under the bars** in notebooks, the Console, the AI
conversation, Help and the left column's lists: it fades and blurs under the
tabs, with no line. The conversation also passes under the message box, and
fades there. It can't yet in a script, a Quarto document (its page as well
as its source; this plan first said its page could), the terminal, a job's
log and the Viewer, which draw themselves in views of their own; they begin
under their bar, with its line, as today. Everything that scrolls to a place
(find, jump to a line, the caret, an answer's start) counts the bar's
height, so that nothing stops behind it. In a notebook that was a fault of
today's look too: a heading picked in the outline, and a match further up,
stopped behind its strip.

**A window that isn't in use.** macOS takes the tint off glass there, and
words in Dark were lost. The tint is then laid on as a colour. The trial
asked whether the app is in use; the app will ask each window
(`window.rs`'s `in_front`), so the project window no longer goes grey behind
Welcome.

**macOS 14 and 15 have no Liquid Glass** (it came with macOS 26). There
Sandhill stays exactly as it is today, with today's settings. The table is
asked only where the Mac has glass, so no menu is ever left without a
ground. This can be tried here only by telling the app that the Mac has no
glass; there is no older Mac to try it on.

**Settings → General.**

- **Glass** stays. Off, everything is solid, as today with Glass off,
  menus and cards too.
- **See-through** becomes a switch and a slider (Solid to Clear) for each
  column: Left, Middle, Right (Left, and Middle and Right together, with B
  or C above), and one slider for menus, buttons and cards. A Restore
  Defaults puts them back. All columns start on, as picked.
- What was saved is kept: Glass off stays off, and a See-through that was
  moved becomes the side columns' depth.

**Reduce Transparency and Increase Contrast.** macOS makes its own glass
nearly solid with them on. Sandhill's washes over it have to follow. The
trial never saw this, as it needs the Mac's settings changed.

## 4. The decisions it changes

Written into `docs/decisions/` with the build, each with its date; until
then they stand.

- `look.md`, Glass, colours and tabs:
  - 2026-11-05 and 2026-11-29: the side columns as Finder's sidebar
    material, the middle as Finder's file list, become glass in the same
    colours.
  - 2026-11-29, questions 380 and 389: "Pane bars are solid … every bar
    stands above its content, never over it" becomes: bars are glass
    capsules, and content slides under them where it can.
  - 2026-12-01: See-through, "the middle column stays solid, and popups and
    cards keep their own surfaces" and its mark at Finder's sidebar, become
    the settings above.
  - 2026-12-19 and 2026-12-21 (Q1546): the right column like the left, if B
    or C is picked in section 2.
  - 2026-11-29: "Welcome keeps its look" becomes glass.
- `look.md`, Popups and dropdowns: 2026-11-26 (one floating surface),
  2026-12-08 (Q960, #2C2C2C) and 2026-12-16 (D, "It stays solid") become
  glass in those colours; the corners, edges and rows stay, also those of
  2026-12-18 (Q1497, Q1470, Q1468).
- `window.md`:
  - 2026-11-28, question 326: 2 : 5 : 3, if 2 or 3 is picked in section 1;
    also where it says that saved widths start again at 2 : 5 : 3 and that
    a guided analysis has "the usual 2 : 5 : 3".
  - 2026-11-29: "with no line between them", for the middle and the right
    only, if B is picked.
  - 2026-11-29, the title bar "Match what's below" stays: the columns
    themselves reach up behind it.

Everything else stays: the tabs' shape and raised plate, the accent, the
white page under a web page in Dark, the fonts, the icons.

## 5. In what order

On a new branch from main, not from the trial. Each step is a commit that
works by itself.

1. **The columns' widths**, with the old widths carried over. It has nothing
   to do with glass and can go to main first, on its own. Built 2026-12-31.
2. **The ground:** the table, macOS 14 and 15, Glass off, a window not in
   use, the settings; the three columns and the title bar. Built 2026-12-31.
3. **What floats:** menus, popups, dialogs, buttons, tooltips, notices, the
   AI's message box and cards. Built 2026-12-31.
4. **Content under the bars**, and everything that scrolls to a place.
   Built 2026-12-31.
5. **Welcome.** Built 2026-12-31.
6. **A look at it all together** in real windows, the measurements below,
   the decisions written down, then the full tests and the merge question.
   Done 2026-12-31, but for what section 7 says was not looked at.

## 6. How it is checked

- **Small tests:** the widths for windows of 720 to 2,560 points, hidden
  columns and old records (a property test: the three always fill the
  window, and none is under its narrowest while there is room); the table
  (every surface has a ground without glass, and no tint is deeper or
  thinner than its bounds); the settings carried over.
- **Changed tests:** those that hold today's look, such as the floating
  surface's colour in `look.rs`, 2 : 5 : 3 in `layout.rs`, and
  `theme_colour`, `tabs_back` and `viewer_page_backing`, which start with
  Glass on or off.
- **Big tests:** one that find, jump to a line and the caret never stop
  behind a bar, added to one that already opens a notebook.
- **Real windows**, as a test draws no glass: every surface over the three
  desktops, in Light and Dark, in use and not, and the contrast measured in
  those pictures.
- **Speed:** scrolling a notebook, the Console and a table, as frames that
  reach the screen, and the window server's share of the processor.
- **By Juanjose at the end:** Reduce Transparency turned on for a minute, as
  only Juanjose changes this Mac's settings.

## 7. What it costs

- **Power.** Measured on 2026-12-31 on a 60 Hz screen, in front of a busy
  desktop, while the conversation, a notebook, the Console and a table
  scrolled (the trial had 75–84%):

  | | Frames a second | The window server's share of a core |
  | --- | --- | --- |
  | Today's look | 60 | 28–37% |
  | Liquid Glass | 60 | 52–67% |
  | ... with the middle and right columns' glass off | 60 (55 once) | 48–56% |
  | General's Glass off, old look or new | 60 | 37–49% |

  At rest it is 4 to 6 points more than today's. Sandhill's own share is the
  same. Only the processor was measured, not the graphics card or the
  battery, which may feel the scrolling. The switch for the middle and right
  columns saves little, not most of it as this plan said before. Glass off
  comes back to what Glass off costs today, which is above today's look with
  its glass, but for a table. Without the old blur under the sheets, or the
  blur where content slides under a bar, the share stayed the same, so both
  stay. nsh's guide saw about 55 frames a second on a 120 Hz screen with
  glass as large as a column. No such screen was tried.
- **Grey words**, measured in pictures of the real window over a white and a
  black desktop, Light and Dark: 4.5:1 or more in the middle and right
  columns, the Console, menus, the AI's cards and message box, notices, code
  and your message. In the left column 3.8:1 at the least in Light and 4.4:1
  in Dark (Finder's sidebar: 3:1).
- **Not looked at:** Reduce Transparency, which only Juanjose turns on; a
  120 Hz screen; a real Mac with macOS 14 or 15 (there the app was only told
  that it has no Liquid Glass).
- **Colours behind the words.** With the middle column on glass the desktop
  shows faintly behind code and tables all day. nsh's guide advises solid
  grounds for reading and editing. Its switch turns it off.
- **Two looks to keep.** Today's look stays in the code for macOS 14 and 15
  and for Glass off.
- **The faintest grey** (file sizes, dates, shortcuts) is hard to read in
  Dark over a busy desktop, as it is today; this plan doesn't change that
  colour. [Made brighter the same day: Q1739, `docs/decisions/look.md`.]

## 8. Questions

They are on the Live page:

1. **Q1728.** The columns' widths: today, 1 : 1 or 3 : 2 (recommended).
2. **Q1729.** The right column: like the left, like the middle with a line
   (recommended), or like the middle.
3. **Q1730.** Build it as written here?

## 9. Not part of it

The right-click menus, which macOS draws; glass under scripts', the
terminal's and the Viewer's bars; the Ubuntu app; a new faint grey.
