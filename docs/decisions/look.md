# Look

Settled decisions about how Sandhill looks. Moved here unchanged from
`CLAUDE.md` on 2026-11-15; where an older plan differs, this wins.

## The Mac app
- Mac app: nsh (Native Shell; Rust, drawn with the Mac's own views, in
  `app/`) since 2026-11-26 (Juanjose, 2026-11-24;
  `docs/design/done/nsh-rewrite-plan.md`), Sandhill.app with bundle id
  `dev.sandhill.ide`; its program is `sandhill`. Before it, GPUI
  (2026-11-02 to 2026-11-26) and the Tauri 2 app; both are in the git
  history. macOS 14 or later; nothing is offered for macOS 12 and 13.
- Move to nsh (Juanjose, 2026-11-26): the straight port became Sandhill.
  Changes to the look follow as separate steps.

## Liquid Glass
- Sandhill is on Liquid Glass, Apple's own (Juanjose, 2026-12-31, Q1727: the
  whole of it, in Sandhill's colours; Q1728–Q1730;
  `docs/design/liquid-glass-plan.md`): the columns and the title bar, what
  floats on them, and Welcome. Where it differs from the sections below it
  wins; without it they hold as they stand: on macOS 14 and 15, which have
  no Liquid Glass, and with General's Glass off, when everything is solid.
  Corners, sizes, fonts, icons, the accent, the tabs' shape and the raised
  plate of a picked one stay the same everywhere.
- `app/src/look/liquid.rs` holds every tint and is the one place that draws
  glass. No glass lies on glass, but for Send on the message box: a picked
  tab, a field, a switch or a code block on glass is a see-through wash.
- The columns (replacing 2026-11-05, 2026-11-29 and 2026-12-01 below there):
  one sheet of glass under the left column in the sidebar's colours, and one
  under the middle and the right columns in the middle's, so the right
  column looks like the middle's and a thin line stands between the two
  (Q1729, replacing 2026-12-19 and Q1546). They reach up behind the title
  bar, which has no ground of its own ("Match what's below" stays).
- Content slides under the bars (replacing question 380's "never over it"
  there): the notebook, the side panes' lists, Help, the Console and the
  conversation pass under what floats over them, blurred and fading out,
  and what is brought into view stops clear of it. A page, a diff, the
  Terminal and the jobs' log begin under their bars as before.
- What floats (replacing 2026-11-26's floating surface, Q960's fill and
  2026-12-16's "It stays solid" there): menus, popups, dialogs, cards,
  notices, tooltips, buttons, the title bar's capsules, the tabs' tracks,
  the bars over pictures, the AI's message box and cards and your message,
  in the colours they had.
- The grey words set how deep each tint is: 4.5:1 or more over a white, a
  black and a busy desktop, and on the left column no worse than on
  Finder's sidebar (3:1). In Light the grey of secondary words is a step
  darker on glass, `#666666`, as macOS makes a glass that shows anything of
  a black desktop a light grey there.
- The faintest grey (file sizes, dates, versions, shortcuts, a step not
  started, an icon button that is off) is one colour everywhere. In Dark it
  is white at 40% (`#FAFAFA`), no longer `#525252`: 3:1 on the left column
  over any desktop, where it had 1.3:1, and still a step behind secondary
  words. Being see-through, it rises with what lies under it, so it reads
  on a picked row too. Light keeps its grey, about 2:1 (Juanjose,
  2026-12-31, Q1739). Welcome and Settings have a lighter one of their own.
- A window that isn't in use: macOS takes the tint out of its glass, so the
  colour is laid on it, and every window asks about itself.
- Settings → General, in place of See-through: Left column, and Middle and
  right columns, each a switch and a slider from Solid to Clear; Menus,
  buttons and cards, a slider; and Restore Defaults. All start on, the
  sliders at the middle. A See-through moved before is the left column's
  depth. Welcome's sidebar follows the left column's, its pages the
  middle's.

## Glass, colours and tabs
- Look (Juanjose, 2026-11-05): the window is frosted glass (the system blurs
  what is behind it). Since Juanjose's design for the window (2026-11-28,
  `docs/design/xcode-layout-plan.md`; replacing the panes floating on the
  glass of 2026-11-05, kept on 2026-11-26, and question 321's floating
  sidebar) nothing floats: the project window's columns meet edge to edge,
  with no line between them (Juanjose, 2026-11-29: "remove the grey
  vertical grey lines between column panes"; thin lines until then). They take Finder's backgrounds (Juanjose,
  2026-11-29: "I'd like to have left and right column of sandhill the same
  left background pane settings of finder, and the mid column has the same
  background settings as right column of finder", replacing his note after
  stage 2 of 2026-11-28 that gave them Welcome's look): the left and right
  columns are Finder's sidebar, AppKit's own sidebar material (it blurs
  what is behind the window and follows Light and Dark, whether the window
  is in front, Reduce Transparency and Increase Contrast; how see-through,
  General's See-through, below, from 2026-12-01); the middle (the
  editor and the Console) is Finder's file list,
  `NSColor.controlBackgroundColor` (white in Light, #1E1E1E in Dark). With
  Glass off the side columns are AppKit's opaque sidebar, as Finder shows
  it with Reduce Transparency (#F6F6F6 in Light, #383838 in Dark; #ECECEC
  and #141414 while the window is behind others). The AI pane is no
  exception: everything it shows (a conversation and its title row, a
  new conversation's page, History, the message box) lies on the right
  column's own background, as the left column's parts do, with Glass on
  or off, in Light and Dark, in front and behind (Juanjose, 2026-12-19:
  "右边栏背景和左边栏很不一样，尤其在白色主题的时候和中间栏区分不开，怎么解决？
  希望和左边栏背景差不多，带透明玻璃效果。回到改成kokountUI之前的背景效果也行"
  — the right column's background is very unlike the left's, and in Light
  can't be told apart from the middle; he wants it like the left
  column's, with the see-through glass, or as before KokonutUI). [From
  2026-12-18 to 2026-12-19 it was the one exception (Q1467, after
  KokonutUI's AI parts; `docs/design/ai-pane-kokonut-plan.md`): under the
  column's icon tabs it all sat on a plain page, white in Light and
  #0A0A0A in Dark, with Glass on or off.] What KokonutUI draws a step off
  its page (your bubble, a ghost button pointed at and pressed, the
  steps' thread) is the text colour see-through, exactly KokonutUI's grey
  over its page and the same step off the glass, the opaque sidebar or a
  card, as the left column's rows show hover; the kinds of work's
  circles are cut out of each other, so the gap between them shows the
  column; KokonutUI's cards, trays, popups, greys and the failed
  command's dark panel stay as they are (2026-12-19). The right column on
  the middle's solid surface (white in Light, #1E1E1E in Dark) was drawn
  and tried; he kept the glass (Juanjose, 2026-12-21, Q1546; pictures in
  `docs/design/ui/right-column-solid/`). A web page in the Viewer has
  white under it in Dark, as a browser puts under a page: one that sets
  no background reads (its black text had all but vanished on the dark
  column); one that sets its own shows as it did, painting over the
  white, and one that declares a dark colour scheme gets WebKit's own dark
  canvas, as in a browser; in Light nothing is under a page, the column
  shows through as before (Juanjose, 2026-12-21, "Do it", found while
  the right column was tried on the solid surface; `look::web_page_backing`;
  pictures in `docs/design/ui/viewer-white-page/`). A web page under a
  notebook cell (an htmlwidget, a plotly figure) is the same: white under
  it in Dark, inside the output's rounded frame, its own background
  painting over it, nothing under it in Light (Juanjose, 2026-12-21, "Do
  it"; pictures in `docs/design/ui/cell-white-page/`), and so is one under
  a Quarto chunk (2026-12-25). The title bar matches
  the columns below it, colour only (Juanjose, 2026-11-29: "Match what's
  below"; window.md, Title bar), and the columns stay flat (Juanjose,
  2026-11-29: "Keep them flat"). Welcome keeps its look (on Liquid Glass it has the
  columns' sheets, above; the main
  window's Start page, with its stronger #333333 hairline in Dark, went on
  2026-12-06).
  Pane bars are solid (Juanjose, 2026-11-29, question 380, replacing the
  bars and tool rows floating over their content at 82% opacity of
  2026-11-11): every bar stands above its content, never over it; in the
  middle a bar is its surface, and the side columns' bars have no colour
  of their own, so the sidebar shows, with their lists below them (the
  right column's as the left's, 2026-11-29); the notebook's bar and
  Welcome's title strip are solid too (question 389). Notebook cells hide
  line numbers; scripts and Quarto Source view keep them. [2026-12-04: the Quarto
  Source view is replaced by the Quarto page, which keeps them.]
  Sandhill's theme supplies neutral surfaces, semantic status, chart and
  terminal ANSI colours (the values of Kit's Default Light/Dark, kept
  when the app moved to nsh), except the line colour: lines (groups'
  edges, separators, the floating edge) are half a point and
  see-through, the Mac's own separator (`NSColor.separatorColor` on
  macOS 27: black at 10% in Light, white at 12% in Dark), so they show on
  every surface, as faint as Finder's in Light, and are lighter than the
  surface in Dark (Juanjose, 2026-12-16, A;
  `docs/design/done/look-shadcn-compare-2-plan.md`; they were grey at 29% and
  60%, UIKit's separator, from 2026-12-08, Q964, and Kit's opaque
  #E5E5E5 / #262626 before, a groove in Dark; `look::LINE`,
  `look::HAIRLINE`). The one surface that keeps its Dark colour in Light
  is the panel under a failed command in the AI pane, its last lines on
  #0A0A0A in the Dark theme's text colours in both, as KokonutUI's
  terminal (Juanjose, 2026-12-18, Q1479). Fields' and plain buttons' edges keep the line of
  2026-12-08, grey at 29% and 60%, as a colour of their own, so a field
  still reads as a place to type (`look::CONTROL_EDGE`). [Fields replaced
  on 2026-12-18 (Juanjose, Q1498 B): a text field is KokonutUI's, with
  12-point corners and its light edge, zinc-200 `#E4E4E7` (about 1.3:1
  on white; white at 10% in Dark); focused, the edge darkens (`#9F9FA9`,
  `#52525C` in Dark) with a faint 4-point halo (ink at 5%, white at 5%
  in Dark) in place of the focus ring. Plain buttons keep the control
  edge (Q1491 A).] Every edge of a pane,
  a list's rows, a bar and a box is the line (the Mac's separator) at
  half a point: the 40
  drawn in Kit's old `glass_edge` (#E5E5E5 at 10%, #262626 at 55%,
  unseen in Light and a groove in Dark, 20 of them 1 point wide) took it
  (Juanjose, 2026-12-16, C). Interactive accents use the crane icon's
  navy `#142844`, with a lighter blue counterpart in dark mode (Juanjose, 2026-11-08).
  [Replaced on 2026-12-18 (Juanjose, Q1490 A, `docs/design/kokonut-app-wide-plan.md`, after
  "其它地方的按钮开关等都用KodonutUI风格，不需要用天蓝或者海军蓝颜色" — elsewhere the
  buttons and switches take KokonutUI's style, without sky or navy
  blue): the accent is ink, `#171717` in Light and white in Dark, the
  AI pane's and KokonutUI's main button (Q1469); what is on, ticked,
  picked or selected takes it too (Q1500 A: selection tints keep their
  strengths; Q1501 A: lines, frames, dots and marks), and green stays
  the colour of work only. The crane and the app icon stay navy, the
  brand's art.] [Replaced on 2026-12-20 (Juanjose, Q1535, Q1536,
  `docs/design/ui/accent-follows-mac/`, after "改成跟着这个设置变" — make
  it follow this setting): the accent follows the theme colour of System
  Settings → Appearance, and an open Sandhill changes at once when it is
  changed there. With Multicolor, where the Mac lets each app use its
  own colour, it is the crane's navy, `#142844` in Light and `#8DACD5` in
  Dark (Q1536; the Mac would give an app that names none its blue).
  Where the Mac gives no colour (a test's window), it is the ink of
  Q1490 A. Words and ticks on the accent are white where white reads at
  4.5:1 or more; where white reads at 3:1 to 4.5:1 (blue, pink, red,
  Dark's graphite) the colour is deepened toward black just until it
  does; on a lighter colour (orange, yellow, green, Light's graphite)
  they are the ink, `#171717`; pointed at and pressed, the colour moves
  8% and 16% further from its words. Fills that carry words, a tick or
  a knob keep the colour (the main button, a ticked box, an on switch,
  whose knob is white on the Mac's colours, as the Mac's); marks drawn
  in it on the page (the focus ring, a picked edge, a radio's dot, a
  ring, a bar, a line) are deepened in Light toward black until they
  reach 3:1 against the darkest surface a focus ring shows on, the side
  column's tab strip with Glass off (`#E9E9E9`; orange `#CD6C16`, yellow
  `#A48019`, green `#4F9638`, graphite `#868686`, about 3.65:1 on the
  white page); Dark's colours reach 3:1 on the page as
  they are.
  Selection tints keep their strengths (Q1500 A). Green stays the
  colour of work and does not change: with the theme colour green the
  main button, ticks and the running mark are both green, alike in
  lightness (1.07:1) and told apart by their hue.] Selected text takes the Mac's own highlight colour
  everywhere (System Settings → Appearance), as fields and the editor
  did; replies, rendered documents and Help no longer select in nsh's
  iOS blue (Juanjose, 2026-12-18, Q1502 A).
  Glass can be turned off on Settings → General (Juanjose, 2026-11-16; on by
  default, this Mac's choice): the window is then solid and the
  translucent panes opaque. Sandhill's glass stays as it was at the switch (Juanjose,
  2026-11-24): it matches the previous app over light desktops and is about 10%
  lighter over dark ones, because GPUI blended see-through colours
  differently; it is not darkened to match.
  How see-through the glass is can be set on Settings → General, under
  Glass (Juanjose, 2026-12-01, asked whether the blur or the
  transparency could be adjusted, and answered "Yes, I'd like to have
  it" when told the Mac offers apps no public way to change the blur's
  strength, only how see-through it is, and that this departs from
  matching Finder's sidebar): the See-through slider. Its default, the
  mark in the middle, stays Finder's sidebar, today's glass exactly; the
  slider changes how see-through it is, both ways. Toward Solid,
  AppKit's opaque sidebar (Glass off's) is laid over the material until,
  at the end, the window looks as with Glass off. Toward Clear, the
  sidebar material fades and the window's own colour thins, so
  Sandhill's glass under it (the Mac's blur with its tint taken out,
  `glass.rs`) shows more; at the end the material is gone and the
  window's colour covers three quarters of that blur, so the colours
  behind show more strongly than through Finder's sidebar. It stops
  there: further, the muted text no longer read over a black desktop in
  Light or a white one in Dark (1.3:1 at a third; about 2.5:1 at the
  end, Finder's sidebar about 3:1). The blur's strength stays the Mac's:
  no private AppKit calls. Above the default a window behind others
  shows the glass too, where Finder's sidebar turns opaque grey. It applies wherever Sandhill's glass shows: the main
  window's side columns and title bar and Welcome's sidebar;
  the middle column stays solid, and popups and cards keep their own
  surfaces. It changes as the slider moves, follows Light and Dark, and is
  saved on this Mac as Glass is; with Glass off the slider is faded and
  can't be moved.
  Keep fonts, and the glass's opacity at See-through's default; file/folder icons use their families' colours (Icons,
  below), other icons their source colours. Code syntax keeps
  Xcode's Default colours, and its italic rules while General's italic
  switch is on (off by default; Fonts, below). nsh's controls and
  Sandhill's own share
  the same brand palette; do not tint all surfaces blue or cream.
  Tabs and capsules (Juanjose, 2026-11-14): one shape, fully round. Pane tabs are
  pills `look::tab_h()` high in a `look::tab_track()` track, title-bar
  capsules `look::control_card()` until 2026-11-28 (19, 23 and 25 at the default size;
  Juanjose, 2026-11-26, the Text design); their text is the label size. Tracks and capsules
  are a faint neutral wash with no edge, and only the picked tab is raised
  (white in light mode, text colour at 20% in dark, soft shadow, no edge).
  [Replaced on 2026-12-18 (Juanjose, Q1496 B): the picked tab in every
  strip (the panes', the Console's header and its terminals, the title
  bar's file tabs, the side columns' icon tabs) is KokonutUI's dark
  pill, ink with white words or icon (white with ink in Dark), sliding
  on KokonutUI's spring; each strip draws its labels twice, the pill a
  clip over the second copy, so a label keeps its right colour all
  through the slide.] [Back on 2026-12-19 (Juanjose, Q1496 A), after he
  tried it: "标签改成kokonutUI很奇怪，能否换到之前的风格" (the KokonutUI tabs
  look odd; can they go back to the earlier style). Every strip and every
  tab that raises itself is the raised white plate in its grey track
  again, as above, in Light and Dark, each label drawn once; the plate
  still slides to the picked tab, on KokonutUI's spring (Q1505 A).]
  [The title bar's Guided | Full capsule, since 2026-12-21, is such a
  strip, the one capsule over the right column (Juanjose, Q1542 A;
  `window.md`).]
  [Checked the same day against the app before the restyle (`9ec05056`),
  after he asked "回滚后的标签为什么看起来跟原来的不一样" (why the tabs after
  the change back look different from the original): at rest every strip
  is as it was, pixel for pixel, in Light and Dark with Glass off; with
  Glass on, within 2 of 255 colour levels (what shows through the glass).
  The model popup's agents have no plate again, as then: the picked one is
  named by its words and mark in the text colour (the plate the restyle
  made show there was taken out). Two things still differ, each another
  answer of his: the plate's slide on KokonutUI's spring (Q1505 A) takes
  about twice as long as the soft spring it had (90% of the way in about
  0.17 s where it took 0.09, at rest by about 0.36 s where it was 0.21),
  and a tab's keyboard ring is KokonutUI's grey one (Q1495 A).]
  Since Juanjose's design for the window (2026-11-28) the Console's header
  keeps these text tabs, and the side columns have icon tabs instead.
  The terminals' tabs are the one set outside a track (Juanjose,
  2026-12-14, Q1355, `docs/design/terminal-redesign-plan.md`): from two
  terminals on they stand in the Console's header after the Console,
  Terminal and Jobs track and a capsule divider, the picked one raised
  as any picked tab, so that header can show two raised pills, the
  pane's and the terminal's. Folded for want of room (Q1356) they are
  one capsule on the neutral wash, as a kernel picker.
  They are Xcode's (Juanjose, 2026-11-29: "use xcode's style of tabs in
  left and right columns", from his picture of Xcode 26; they were
  grouped tightly in the middle of the column's top with a raised square
  behind the picked one, 2026-11-28): each column's row is one track, the
  faint neutral wash in a capsule `look::icon_tab_h()` high (26 at the
  default size), across the column inside 6-point side margins; the
  icons share it evenly (but for the picked one since 2026-12-20, below);
  the picked one has a lighter inner capsule
  behind it, raised as the picked tab is (`cap_on`), 2 points inside the
  track, sliding to the next; an icon is muted, in the text colour while
  picked or pointed at, the hover wash as round as the inner capsule (the
  accent is never an icon's colour; his first picture's blue icon isn't
  followed). The same in Light and Dark, with Glass on or off: the track
  is a wash over the column's sidebar. The tooltips, the AI tab's dot (at
  its icon's corner) and a double-click filling the window stay.
  The picked icon tab names its pane after its icon (Juanjose, 2026-12-20:
  "在左右边栏，如果标签被激活，标签显示题目文字", in the side columns the picked
  tab shows its title): the name its tooltip gives (Files, Variables, Git,
  Packages; AI, Viewer, Help), at the label size (`look::label()`),
  `look::icon_gap()` after the icon, in the text colour; the other tabs
  show their icons alone. The picked tab takes the room its icon and name
  need when its even share is less, the others sharing the rest evenly,
  never narrower than `look::icon_tab_w()`; the plate slides to it and
  the tabs' widths change on the same spring, the name opening out from
  the icon and fading in (at once with Reduce Motion). When the column
  can't give it the whole name, the name is cut with "…" while more than
  its first three letters and "…" fit (a name of three letters or fewer
  is never cut); narrower than that the tab shows its icon alone
  (`look::icon_tab_named_w()`). Its tooltip and its name for the screen
  reader stay. The title
  bar's capsules and file tabs are a fifth taller than a control less 2
  points, 28 at the default size (`look::title_capsule()`; 30 from
  Juanjose after stage 2, 2026-11-28, and question 388, until 2026-11-29:
  "Reduce the capsule height by 2px"), growing with the Interface size;
  the title bar's buttons at its right have no capsule around them
  (2026-11-29, `window.md`).
  A selected row in a list (Welcome's sidebar, a guided step) is raised
  the same way, a touch quieter in dark (12%; `look::selected()`, Juanjose,
  2026-11-26, question 7). A page's group of rows (Welcome's lists and
  settings, R and Python's boxes, the agents' pages, Resources, the
  explored table's cards) has one look, `look::group()`: a hairline edge,
  12-point corners and no fill (2026-11-26; some were filled with the
  panel colour or a grey).
  A table's column is as wide as what it holds, at every text size
  (Juanjose, 2026-12-26; at interface size 18 a data frame's 22.8 read
  "22…", and other tables cut theirs the same way). Its heading, its numbers
  and its names (a sample's, a group's, a target's) show whole: they are
  measured in the font and size they are drawn in (`look::columns`), never
  worked out from a count of letters, and a table wider than its place
  scrolls sideways. A column the user dragged keeps that width. Chosen
  while building it: a sentence or a list takes the room that is left, ends
  in "…" where there is none, and shows whole under the pointer. Two tables
  have a most for words, 320 points and more at larger text: the data
  explorer (`editor-and-kernels.md`), and the cells of the grid that Explore
  a Table's numbers are typed into. That grid's column widens as its cell is
  typed in, not at the press that keeps the text, and the box typed in ends
  where the table's view does. The tests
  draw each kind of table at every interface size and fail on any text cut
  (`quick::guided::whole_tables`).
  A Guide's table wider than its page fades out at the edge where more of
  it lies beyond, over 28 points (`look::TABLE_FADE`): at the right until
  it is scrolled to its end, at the left once it is scrolled. One that fits
  has no fade (Juanjose, 2026-12-23). It is nsh's own fade, a mask on what
  is drawn: it takes no click, and any row's tint shows through it in Light
  and Dark. Every Guide's table and plate scrolls in the one scroller that
  has it (`look::wide::sideways`; the page tests fail on another).
  The same holds outside the Guides (Juanjose, 2026-12-23): Welcome's table
  of a GEO study's samples and Explore a Table's Samples scroll in that
  scroller, and Explore a Table's grid, which draws only the cells in view,
  has the same mask from `look::wide::fading`. The grid now keeps to its
  page's width and scrolls sideways inside it (a grid with more groups was
  cut off), and stays where it was scrolled to when the page is made again.
  A click on a cell that can be seen never scrolls its table, up, down or
  sideways, and one on a cell partly hidden moves it by the hidden part
  alone; arrows, Tab and Return bring the next cell in by no more than that
  takes; typing, pasting and undo leave the place alone (Juanjose,
  2026-12-23; the grid and the Signal tab's list brought the row clicked to
  the top). Chosen while building it: a cell clicked under the fade stays
  where it is, and that edge stops fading until the table is scrolled; a
  column the keys bring in stops clear of the fade; with the cell picked
  scrolled out of view, the arrows and ⌘Z go on from it, while ⌘V and
  Delete wait until it shows, so nothing is changed unseen; a cell clicked
  again keeps the keyboard, and a double-click opens its text.
  Chosen while building it: a membrane's picture, with the lanes' numbers
  under it in the same scroller, doesn't fade, as its greys are the result.
  The active project's capsule is not raised; its name is in the text colour,
  others' muted, semibold. Close buttons are one 16px circle with a muted
  (not faint) cross, readable in both themes: on the picked
  tab after its label, on others in the icon's place under the pointer
  (hover cannot change GPUI layout, so hidden buttons reserve no room);
  unsaved tabs keep their dot after the label. The close button on file
  tabs keeps today's behaviour and answers in a 20-point area (Juanjose,
  2026-11-26).
  In Light the picked tab stays the raised white plate, lighter than the
  track as in Dark (Juanjose, 2026-12-20, Q1533 C, Q1534 all: "保持现在的样
  子，先不改了", keep it as it is, no change for now). He had asked why it
  isn't darker in Light, the opposite of Dark, and a darker grey plate was
  drawn over every strip in two kinds, A (the text colour at 20%, no
  shadow, Dark's rule mirrored) and B (12%, the soft shadow), beside
  today's; he kept the white plate. Drawings in
  `docs/design/ui/tabs-light/`.
  Consistency (Juanjose, 2026-11-15; `docs/design/ui-consistency-plan.md`,
  approved, done pane by pane): every pane's bar has the same backdrop
  (none floats since 2026-11-29, question 380), tabs share one padding
  (`look::TAB_PAD`), bar icons sit edge to edge, and kernel pickers are
  round capsules with the neutral wash, no edge. Labels use the label size
  (13 at the default); secondary text and captions the small size (12)
  (Juanjose, 2026-11-26, the Text design); questions about one row are asked
  in that row.

## Popups and dropdowns
- Menu items and dropdown rows use the label size (13 at the default);
  their details, tooltips and notices the small size (12) (Juanjose,
  2026-11-26, the Text design; one 13px size before).
  Every menu, dropdown, popup, card, notice and tooltip Sandhill draws
  uses one floating surface: white in light, one step lighter than the
  panes in dark (`#2C2C2C`, a step lighter than the editor's `#1E1E1E`;
  it was `#1C1C1C`, a shade darker once the columns took Finder's
  colours: Juanjose, 2026-12-08, Q960), a hairline edge, 12-point
  corners (6 for one-line tooltips) and one soft shadow (Juanjose, 2026-11-26;
  `docs/design/look-refresh-plan.md`, the shared rules; `look::menu()`,
  `look::float_surface()`). [Menus and popups replaced on 2026-12-18
  (Juanjose, Q1497 A): every menu, dropdown and popup Sandhill draws
  takes the AI pane's KokonutUI popup (Q1470): 16-point corners, an edge
  at 10%, a soft wide shadow, the rows as before. Cards, dialogs,
  notices and tooltips keep the floating surface.] It stays solid: the Apple theme's
  glass menus and popovers were turned down (Juanjose, 2026-12-16, D;
  `docs/design/done/look-shadcn-compare-2-plan.md`), their muted text failing
  4.5:1 over the blur. The AI conversation's cards (an approval, a
  question, a step's details, Claude's folder trust) take it too: they
  drew on the window's darkest colour, a hole in Dark, until 2026-12-13
  (Juanjose, Q1298). The AI message box has its own 16-point rounded
  corners (`look::AI_COMPOSER_RADIUS`) and a little more room around its
  text and pill row (Juanjose, 2026-12-16, choice C in
  [AI pane Studio](../design/ai-pane-studio-plan.md)). Its neutral edge is
  a field's, the control edge at half a point (Juanjose, 2026-12-16, A
  and C of `docs/design/done/look-shadcn-compare-2-plan.md`), and
  takes the accent while typing. The add-context button, Send and Stop
  are circles. [Replaced in the AI pane on 2026-12-18 (Juanjose,
  Q1466–Q1479, A to every one, `docs/design/ai-pane-kokonut-plan.md`):
  it draws KokonutUI's surfaces (its free AI parts, MIT; nothing of its
  paid Pro set). Its cards (an approval, a question, Claude's plan
  question, the Guide's Run card in the conversation, the notes card,
  the to-do list, an error, Claude's folder trust) are a tray, what lies
  under it darkened 3.5% (the page until 2026-12-19, the column since)
  with 22-point corners, around a raised card, white in
  Light and #171717 in Dark, with 18-point corners, a ring at 6% (8% in
  Dark) and a long soft shadow; a turn's changed files and a step's
  details, opened from its line, are the raised card alone, as drawn
  (Q1470). Its popups (the model popup, the context panel, the mode
  menu, the @, # and / lists) have 16-point corners, an edge at 10% and
  a soft shadow, and Latest is a white pill with a ring. Menus elsewhere
  keep the floating surface. Its message box is KokonutUI's (Q1468): a
  tray with 22-point corners around a raised card with 18, whose ring
  darkens while typing; the @, # and / hint (while the box is empty)
  and the context ring, as "46% of context", stand on the tray's line
  over the card; the pills are words until pointed at, with no wash; +
  is a circle, and Send and Stop are circles in ink (Q1469).] A text
  field's placeholder is the panes' muted
  colour in both appearances (#737373, #A3A3A3), never Welcome's brighter
  muted, which in Dark made it look typed (2026-12-13, Q1298). The model
  popup opens against its model pill. Mode, context, @, # and / popups keep
  the message-box tray as their anchor (Juanjose, 2026-12-20). Menus have
  6 points inside their edge, rows
  24 high at the default size (growing with General's size), 14-point
  muted icons, shortcuts faint at the right, a half-point line between
  groups (1 point until Juanjose, 2026-12-08, Q964) and group names in
  small semibold muted text. A picked item is
  tinted neutrally with its check in the text colour (the model popup
  marks the chosen model with its family's colour alone, filled to its
  level, as the file icons' colours say their family; Juanjose,
  2026-11-27, `agents.md`); the accent is for the one main button, focus
  and links. In the AI pane the one main button is ink, black in Light
  and white in Dark, as KokonutUI's (Juanjose, 2026-12-18, Q1469): Send
  and Stop, Allow once, Answer, Add to Notes, Compact, Review, and Run on
  the Guide's Run card in the conversation; the same card in the Guide
  keeps the accent, and so do focus, links and the rest of Sandhill.
  [Since 2026-12-18 the accent is that ink everywhere (Q1490 A), so the
  Guide's Run card matches the AI pane's; focus is the grey ring
  (Q1495 A), and a link is the text colour, underlined, as rendered
  documents' links were (Q1509 A).] [Since 2026-12-20 the accent, and
  so the AI pane's main button and focus, is the Mac's theme colour
  (Q1535); links stay the text colour.] Menus the Mac draws stay as
  macOS draws them. The Console's, a notebook's and project settings'
  kernel lists are one picker (`panes::kernels::picker`, 2026-11-26):
  groups named with their language's mark ("New R kernel" in the
  Console, under its live sessions), each kernel with its mark, the
  picked one tinted with its check at the right, IRkernel offered below
  for an R without it, and with no kernel "No kernels found" and Open R
  and Python…. Cards and dialogs (quit, save, folder trust, keep,
  project settings, import, IRkernel, Git's rewrite, the daemon log,
  Welcome's dialogs) use the floating surface with 20 inside and 12
  between parts, text at the body size with details small; one that
  stops the window dims what is behind it a little. A question asked in
  a row (Juanjose, 2026-11-15, and the shared rules): the row keeps its
  height and gets the light neutral tint, one short line says what will
  happen, then Cancel and the verb, red only when it removes or stops
  something, and never by the second click of a double click
  (`docs/decisions/window.md`); Escape is Cancel (Jobs, Usage, Kernels' "didn't
  stop", the diff's Throw away and Git's questions put right,
  2026-11-26; Plots' question went with Plots, 2026-12-07, question 847). A
  yes reaches only what was asked about (Juanjose, 2026-12-26): the question
  goes when another one is asked, and Git's Undo, Merge and Rebase when what
  they are about changes, where a yes also reads Git again first. A question
  about throwing changes away says which new files it deletes, by name when
  there is one
  and otherwise how many, a folder's files counted (Juanjose, 2026-12-26):
  “Throw away the changes to 3 files and delete 2 new files?”. A file that
  changes while such a question stands is left alone by the yes: what is
  there is compared with what was asked about just before anything goes, and
  the question is asked again about what is there now, with a line that says
  why (Juanjose, 2026-12-26). A diff that asks isn't drawn again until it is
  answered. Escape is Cancel for every question, in a row or on a
  card, wherever the keyboard is, a text box included (`look::on_escape`;
  Git asked while the commit message kept the keys, 2026-11-26); the
  Files delete and Welcome's sample and Recent deletes took the neutral
  tint. Red buttons (the red verb, Stop, Remove, Uninstall, Force Stop)
  are white on their own deeper red, `#DC2626`, in both appearances,
  about 4.8:1; the error colour of text keeps its colour (Juanjose,
  2026-12-05; white on the error colour was 2.8:1 in Dark and 3.8:1 in
  Light; `look::danger_fill`). One labelled button (Juanjose, 2026-12-08, Q963;
  `look::button_look`): the main window's and Welcome's share Welcome's
  filled plain look (#F5F5F5 / #3A3A3A with its edge; the main window's
  was outlined; Dark's fill was Kit's #262626 until Juanjose lifted it a
  step above the cards' #2C2C2C the same day, Q999, so a plain button
  reads as raised), and every kind answers a press: plain ones the text at
  8% over their fill pointed at and 14% pressed, the main button 90% and
  80%, red ones darkening by black at 8% and 16% so their white label
  keeps 5.6:1 and 6.4:1 (they faded to 90%, 4.3:1 on a white card).
  Nothing shrinks when pressed. [Replaced on 2026-12-18 (Juanjose,
  Q1491 A, Q1492 A): every labelled button is a KokonutUI pill, its
  height still General's. The main button is ink (pointed at `#262626`,
  pressed `#404040`; in Dark white, `#E5E5E5`, `#D4D4D4`) with the AI
  pane's top highlight and contact shadow; the plain button is white
  (white at 6% in Dark) with the control edge and a hair of shadow,
  `#FAFAFA` pointed at and `#F4F4F5` pressed (white at 10% and 14% in
  Dark); the red one is a `#DC2626` pill darkening as before. A press
  changes only the colour, in 0.15 s on KokonutUI's curve; still nothing
  shrinks.] [Continue Without AI on the AI pane's new conversation page is
  words since 2026-12-21, KokonutUI's ghost button, as a card's other
  choices are (Juanjose, Q1538 A; Q1471).] A button that waits for a result shows from the start, greyed
  and taking no presses (`welcome::widgets::enabled`), so the buttons
  don't move when the result comes: the project setup's review shows
  Cancel and a greyed Set Up while it works out the setup (Juanjose,
  2026-12-20). The side panes' text actions (Clear
  Filters, Export, Apply, Source) stay plain text with the hover wash
  (Juanjose, 2026-12-08, Q1000). Popups over the editor float too: the completion list and
  its documentation joined in one box, the hover box, the signature hint,
  and one tooltip (6-point corners) wherever a tooltip shows.
  Clicking the same dropdown trigger again closes it; outside clicks and
  Escape dismiss it.
- In the plot window's save panel, the primary Save button sits at the
  bottom right, with its width set by its label (Juanjose, 2026-12-16,
  option B).
- Card widths (Juanjose, 2026-12-06): question cards are 380 wide
  (`look::CARD_WIDTH`), forms 520 to 560 (`look::CARD_FORM_WIDTH`), the
  folder chooser 720, Claude Code's sign-in beside its steps 940 (its
  first page and Codex's sign-in a form's, its finish a question card's;
  Juanjose, 2026-12-16, Q1420 B; the sign-in card was 650); the daemon log
  card keeps its own style.
- The versions of a conversation (Juanjose, 2026-12-18, Q1510 C,
  `docs/design/ai-branches-plan.md`, after KokonutUI's "AI Conversation
  Branches"): ‹ 1/2 › under the message is small, its count in the code
  font, its arrows faded at either end. The map's lit path, the version
  shown, is ink (black in Light, white in Dark), never KokonutUI's violet,
  since colour is for meaning; the other versions are faint grey. A switch
  slides the changed messages about 14 points with a fade over about 0.2 s
  on the soft spring, once; nothing loops, and Reduce Motion lands at once.

## Icons, crane and fonts
- Icons (Juanjose, 2026-11-06): use Gruvbox Material Icons for files/folders,
  Lucide for controls, and Developer Icons for available integration/runtime
  logos. Controls are drawn as vectors with one line at every size, the
  stem of the interface text rounded to half a point (1 point at
  Interface sizes 12 to 14, 1.5 from 15 to 18; 1.5 and 2 at the card and
  empty sizes), written into each icon for its size (Juanjose, 2026-11-26,
  the icon design; `icons::icon`). Icon sizes are roles that follow the
  Interface size: `look::icon()` the text's size, `icon_small()` 2 under
  (chevrons, close crosses), `icon_large()` 2 over for the title bar's
  buttons, `icon_tick()` 4 under, `icon_card()` 10 over, `icon_empty()`
  22 over; never under 10. Labels sit `look::icon_gap()` from their icon
  (6 at the default). File pictures in tabs and project capsules, and the
  device mark, are the text's size; tree indents are `n + 2` a level, with
  chevrons small and muted in an icon-wide slot. File and folder pictures
  stay pictures (the vector drawing has no masks). One state rule for
  icon buttons (2026-11-26; `look::icon_button`): muted at rest; the text
  colour on an 8% wash when pointed at, 14% when pressed; on (a toggle
  on, its menu open) the text colour on 10%, 14% pointed at; picked (a
  chosen item's check) the text colour alone (the model popup's stars
  went with its favourites, Juanjose, 2026-11-27);
  disabled faint, with no wash and no presses (`look::Off::off_when`; it
  was four opacities, and some still took presses). The accent is never
  an icon's colour (Wrap and the picture's hand tool were accent).
  Two places in the AI pane tint their marks, as KokonutUI's (Juanjose,
  2026-12-18, Q1478): the kinds of work a turn did, small circles each
  over the last before its "Worked for …" (reads violet, runs green, the
  web sky blue, edits orange, each on its own pale wash), and an
  approval card's mark (green for a command); the steps' own marks stay
  grey, so a failed step's red ✕ stands out.
  One icon button: a `tab_track()` square with 6-point corners in bars
  and rows, a `control_card()` circle in the title bar; nothing to press
  under 20. One close button (`look::close_button`) for cards, notices,
  banners, Welcome's rows, the terminals' tabs and the rows of their
  list (2026-12-14, Q1356), the Data Explorer's tabs and
  filter chips: an `n + 2` circle with a small cross, answering in 20
  points. The title bar's file tabs keep their own close (today's 16-point
  circle and behaviour, answering in 20 points like the rest; Juanjose,
  2026-11-26), and the project capsules theirs. Checkbox boxes are the text's size, their tick
  `icon_tick()` [since 2026-12-18 (Juanjose, Q1494 A) KokonutUI's box at
  that size: corners a third of the box, the edge ink at 40%, ink when
  ticked with a white tick uncovered left to right in 0.2 s (0.1 s
  back); one radio for the app, a ring the text's size whose ink dot,
  half as wide, grows in 0.2 s, in place of six drawn apart; the plot
  window's ☑ and ☐ became the checkbox]; Variables' chevrons sit in a leaf-wide slot, so names
  line up. One focus ring shows where the keyboard is (Juanjose,
  2026-12-08, Q961; it was a 2-point solid accent ring on icon buttons
  only, 2026-11-26): 3 points just outside the edge, following its
  corners, the accent at 50% in Light and 70% in Dark (`look::focus_ring`).
  [Replaced on 2026-12-18 (Juanjose, Q1495 A): KokonutUI's ring, 2
  points wide with a 2-point gap, grey: `#71717B` in Light, one shade
  darker than KokonutUI's so it keeps 4.4:1 or more on every surface,
  and `#9F9FA9` in Dark.] [Replaced on 2026-12-20 (Juanjose, Q1535): the
  same ring in the accent drawn as a mark, the Mac's theme colour
  deepened in Light until it reaches 3:1 against the darkest surface it
  shows on (`look::accent_mark`);
  the grey stays where the Mac gives no colour.]
  A field shows it while it edits; a button, a tab, an icon button, a
  switch and a checkbox (Q1001, the same day; a checkbox's on its box)
  when Tab brings the keyboard there, not after a click. The message box,
  the Console's prompt and the editor don't take it. It is the accent's
  only use on icons.
  The pointer stays the Mac's arrow over controls: buttons, tabs, menu
  rows, list rows, checkboxes and switches, which answer it with their
  hover wash; the pointing hand means a link, and shows only on links
  (rendered Markdown, Help, the agents' replies, the Experiment design
  step's sources, the import pane's Insert into Document, the diff's
  Show all lines) and on the few buttons that open a web page
  (quarto.org, the GEO page, Claude's usage settings, a connector's
  terms and sign-in, the Viewer's Open in browser) (Juanjose, 2026-12-08,
  Q962; the hand was on every control, a web page's habit).
  One switch (`welcome::widgets::switch`, Kit's small switch, 28 × 16
  with a 12-point knob, the accent when on, the knob navy on Dark's
  light blue): off, its track is the text colour at 12%, the thin bars'
  track, and its knob takes the raised shadow, so an off switch shows
  its shape in both appearances (Juanjose, 2026-12-08, Q965; the off
  track was #E5E5E5 / #262626 at 80%, 1.07:1 on the dark page). The
  immunofluorescence Guide's own toggle became this switch. The See-through
  slider's rail is the same track (Juanjose, 2026-12-16, B;
  `docs/design/done/look-shadcn-compare-2-plan.md`; it was #E5E5E5 / #262626
  at 80%), so the slider, the off switch and the thin bars draw one
  track. [Replaced on 2026-12-18 (Juanjose, Q1493 A): the same switch is
  ink when on with a white knob (white with a near-black knob in Dark)
  and KokonutUI's grey when off, `#D4D4D8` (`#52525C` in Dark), its knob
  sliding in 0.2 s on KokonutUI's curve; the See-through slider's rail
  is that off track and its knob has an ink edge. The thin bars keep
  their track. The thin bars of counted work are green, the colour of
  work (Q1499 A); amount meters (Storage, usage) are ink.] [Since
  2026-12-20 (Q1535) the on track is the Mac's theme colour with a white
  knob, the slider's knob edge and range and the amount meters the
  accent as a mark; where the Mac gives no colour, as on 2026-12-18.] One icon, one meaning
  (2026-11-26, step 27 of the plan): stop is a filled square; the Data
  Explorer opens a new window with `window.pop-out` and shows columns with
  `column.select`, and its statistics chevron turns down when open;
  Usage is a gauge, the daemon's log a page with lines, shutting down a
  kernel `power`; next and previous match are
  arrows down and up; a result is `step.done` or `step.failed` (`check`
  only for a picked item); this Mac is the monitor on a stand everywhere;
  a favourite's star fills. The project window's icon tabs (Juanjose's
  design, 2026-11-28): Files `folder`, Variables the list (`outline`), Git
  the branch (`git.branch`), Packages the box (`package`), the AI `chat`,
  the Viewer the eye (`viewer`) and Help `help`; Plots had Lucide's chart
  (`chart`) until it went (2026-12-07, question 847), and Kernels the chip
  (`cpu`) until its tab moved to the device menu (2026-11-29). His picture's chip, box and eye stay on those tabs
  (Juanjose after stage 1, question 355), so what else they meant got
  drawings of their own: Manage Resources and Storage a monitor with a
  cog (`resources`), R and Python building blocks (`languages`; both
  were `cpu` and `package` from 2026-11-26), Codex's Read Only mode an
  open book (`read.only`) and the folder chooser's hidden files a folder
  with a dot (`files.hidden`); the crossed-out eye went. The chip also
  stays for CPU in the resource lists (Juanjose, 2026-11-29, question
  381). The old pane-height
  drawings and sidebar toggles are retired. File pictures in tabs and
  project capsules sit `icon_gap()` from their names (step 28). Remove Atom Material entirely. File and folder icons keep Gruvbox's
  shapes; their colour says their family (Juanjose, 2026-11-26): code and
  workflows blue, documents and notebooks lavender, tables green, reads
  and sequences amber, variants and annotations rose, matrices and
  single-cell teal, figures and images pink; settings, archives and
  everything else grey. One chroma (0.10) and lightness within 0.06 of a
  base, designed as a pair for dark and light, at least 4.5:1 on the side
  pane and 3:1 on any row; the colours are in `build.py`, each icon's
  family in `catalog.json`. Icons no longer share the code editor's
  colours (they did from 2026-11-14). Folders share one neutral body; the
  emblem is in the folder's family colour (fastq, bam and qc amber, 10x
  output teal, results green, figures pink, scripts and tests blue,
  notebooks lavender; data, the project and other folders grey; Juanjose,
  2026-11-26, question 18: A; each had its own colour from 2026-11-16).
  QC (qc, quality_control, fastqc, multiqc), FASTQ (fastq, fastqs,
  reads, raw_reads), BAM (bam, bams, alignments, aligned) and 10x Genomics
  output (outs, filtered/raw_feature_bc_matrix, cellranger, spaceranger)
  folders have their own icons. Sandhill draws its own icons for Jupyter
  notebooks, Word, PowerPoint, Quarto and Snakemake files, using no part
  of their owners' logos; Python, R, Git and Markdown keep their marks
  with the credit their owners ask for (Juanjose, 2026-11-26, after reading
  each owner's published rules). Logos are drawn in two shades of their
  family's colour (Python and R blue; R's ring grey); R Markdown has its
  own (a page with Markdown's arrow and a small R). The language marks and
  the agents' marks keep their own colours, except the shell's, which is
  Sandhill's own drawing in place of Bash's logo: a prompt (>_) in the
  document style, in the code family's blue (Juanjose, 2026-11-26). Formats Gruvbox
  has no artwork for are drawn for Sandhill in its document style
  (`vendor/sandhill`, GPL like Sandhill: FASTA, FASTQ, BAM, VCF, GFF, BED,
  h5ad, mtx, HDF5, Parquet, RDS, Nextflow, WDL, CWL, index files, signal
  tracks, phylogenetic trees, Excel; and, without their owners' logos,
  Jupyter notebooks, Quarto, Word, PowerPoint, Snakemake and the
  notebooks folder; and the shell's language mark); one icon covers a family of extensions
  (`catalog.json`). A folder that is one data set (`.zarr`) shows its
  format's file icon. PLINK's binary `.bed` is told from BED intervals by
  the `.bim`/`.fam` beside it (icon) and by its first bytes (opening);
  keep generic artwork
  to the fallback. A project's default icon is the project folder's.
  Device logos (Juanjose, 2026-11-23; `docs/design/device-switch-plan.md`):
  Tux for Linux, credited to Larry Ewing and The GIMP in the notices, and a
  drawn Mac for macOS; never Apple's logo, which Apple's trademark rules
  keep out of other companies' apps.
  A Linux device's version (Juanjose, 2026-12-15): plain text beside the
  device's name, muted and small ("Ubuntu 24.04.1 LTS"), in the device
  menu's list of devices, the title bar's device switch and the ☰ menu's
  device row. It is what the device's daemon reads from its
  `/etc/os-release` (`PRETTY_NAME`, else `NAME` and `VERSION_ID`), reported
  with the system kind it already reports (`linux`); with no such file
  nothing more shows. Tux stays as it is, and no distribution's logo or
  trademark is drawn beyond its plain name. The device menu's header
  already names it first in its grey line, so it isn't shown twice there.
  Short of room the version is cut short before the name: in the device
  switch, which may then be up to 280 points wide rather than 180 (still
  within the room over the left column), and in the ☰ menu's row, where
  it is at most 110 points wide.
  How a control icon is painted (Juanjose, 2026-11-26;
  `docs/design/look-refresh-plan.md`, step 23): `registry.json` says it
  for each, `stroke` (one line width, set once on the icon's group) or
  `fill` (Tux alone), and `build.py` refuses a stroked icon with a width on
  a part, so the app can write one line for every size. The set has the
  plan's new icons (the pane buttons' arrow up to a line, up-and-down arrow
  and box split in two, a down arrow, a gauge, a page with lines, the title
  bar's three layout toggles and their "on" versions, and a filled stop as
  `stop.filled`); the app takes them up, and retires the icons they
  replace, in the plan's later steps. Since Juanjose's design for the
  window (2026-11-28) the app no longer uses the pane buttons' drawings or
  the middle column's toggle, and the Console's toggle joins the family:
  the window in three columns with the Console's place under the middle,
  filled while it shows (`layout.bottom`; question 388). Since
  2026-12-06 the three buttons follow Apple's look instead, one icon each
  whether shown or hidden, and the "on" versions and the middle column's
  icons are gone (`window.md`, Juanjose).
  Vendor pinned sources with upstream licenses and notices. Keep Sandhill's
  crane: navy `#142844` with the palette's teal feather and red crown on
  neutral white `#F5F5F7`, no cream (Juanjose, 2026-11-14). The Dock icon
  follows the theme on macOS 26 and later (Juanjose, 2026-11-14): flat, a white
  tile and navy crane in light, a navy tile and white crane in dark, tinted
  and clear looks drawn by the system with the crane light; older macOS
  keeps the navy `icon.icns`.
  The crane's shape is Juanjose's own V1.2 design (2026-12-03):
  "设计的图标都不行，用这个图标" ("none of the designed icons work; use this icon"), then
  "只换鹤的形状" ("only change the crane's shape"). A crane flying up and to
  the right: two raised wings with feathered tips, the teal feather inside
  the front wing, a long neck and pointed beak, the red crown with a stripe
  and the eye under it, and two trailing legs. Only the shape changed; the
  colours and tiles above stay. The 16 to 32 px drawing follows his small
  mark (`docs/design/ui/brand/README.md`).
  Fonts (Juanjose, 2026-11-18): the interface always uses the system font, and
  is not a choice. Code uses SF Mono, the Mac's own code font, by default;
  Settings → General can pick any installed monospaced font instead, and set
  the code size (10 to 24) and the interface size (12 to 18), both 14 by
  default (Juanjose, 2026-11-26, the Text design of
  `docs/design/look-refresh-plan.md`; 15 before: a 15 saved before this
  change is moved to 14 once, recorded as `fonts.version: 2`, and a 15
  chosen afterwards stays). Text has named roles in `look.rs` (page title
  26, title 17, headings, reading 15 in the editor and 14 in side panes,
  body 14, label 13, small 12, group heading 12, caption 12, badge 10,
  code 14), all moving with the interface size except code, which moves
  with the code size; heights of rows, tabs and buttons move with them
  and are given at size 15, so they are a point shorter at 14 (rows 27,
  strips 28, tabs 19). A row of two small lines, as a job's, is as high as
  they need (`look::row_of_two`, 41; Juanjose, 2026-12-25: its second line
  was cut off). Reading text is spaced 1.5 and, in the editor,
  fills the column up to GitHub's Markdown width (below); interface text
  1.35; code 1.43. Nothing is
  drawn under 10 points. One weight rule: regular for everything read;
  medium for the name that leads a row (a variable, a package, a project,
  a conversation, a branch) and table headers; semibold for titles,
  headings, group headings, single-letter badges and the project
  capsules; bold only for Welcome's page titles. Weight never changes on
  hover or selection, and group headings are never in capitals. The system font and SF Mono are
  reached through AppKit's system-font routes (`system-ui` and
  `ui-monospace`), which bring their optical sizes, Apple's letter spacing
  and every weight (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`).
  Numbers in columns and counters (sizes, times, timers, percentages,
  `+12 −3`, rings, Usage) use fixed-width digits; durations have one
  format ("0.4s", "41s", "1m 56s", "2h 03m") and file sizes one ("214 B",
  "4.1 KB", "18.7 MB") (Juanjose, 2026-11-26). General's code font and code
  size reach the editor, notebook cells, outputs, the Console, the
  Terminal and job logs alike, and follow a change at once (Juanjose,
  2026-11-26; before, the Terminal kept nsh's own font).
  Italic and ligatures (Juanjose, 2026-11-29: "add a switch in setting to
  enable/disable italic font in syntax highligting, as well as a ligature
  switch."): General's Fonts has two switches, "Italic in syntax
  highlighting" and "Ligatures", both off by default (Juanjose,
  2026-11-29: "set both to false for default"; they were on, as code
  looked before, until then): code shows upright, with no ligatures,
  until they are turned on; a settings file without them reads them as
  off. Italic off, syntax colouring draws nothing in italic (argument
  names, R's `library()` and `require()`, Python's import words, Markdown
  emphasis in source) in scripts, notebook cells, the Console and code
  blocks in rendered Markdown, Help and AI replies; the Terminal's italic
  is the program's and stays. Ligatures off, the code font draws `->`,
  `!=`, `|>` and the like as their own characters everywhere it is used,
  the Terminal included (SF Mono has none; fonts such as Maple Mono, Fira
  Code and JetBrains Mono do). Both follow a change at once and are saved
  with the fonts in the settings file.
  Maple Mono NF is no
  longer bundled; anyone who wants it (or another Nerd Font, for terminal
  prompt icons) installs it and picks it.
  Code in documents (Juanjose, 2026-11-25): code spans and blocks are in the
  chosen code font, following the surrounding text, not the code size,
  one point under it, so code looks the same size as the text (Juanjose,
  2026-11-26, the Text design). This applies to rendered Markdown,
  notebook text cells, Help, completion and hover popups, and AI replies.
  Scripts and notebook code cells use General's code size. Documents
  (Juanjose, 2026-11-26): reading text is spaced 1.5; it is the interface
  size in side panes (replies, messages, Help; headings n + 3, n + 1, n
  and n), one point more in the editor (notebook text cells, rendered
  Markdown; headings n + 8, n + 3, n + 1 and n + 1, levels 4 to 6 muted;
  the headings of a Quarto page, shown as typed in the code font, are as
  large, and always a point larger at least than the code size: Q601 B,
  built 2026-12-25),
  and the label size in the completion and hover popups. AI replies are
  spaced 1.85, KokonutUI's 28 points on 15 (Juanjose, 2026-12-18,
  Q1477), at the interface size; messages, Help and the editor keep 1.5. In the editor
  (Juanjose, 2026-11-29, "Fill the column, GitHub's cap"; before, lines
  stopped at about 72 characters, 32 times the size), reading lines fill
  the column at every normal size (about 100 characters in the middle
  column at 1470 points wide) and stop only at GitHub's and VS Code's
  Markdown width: 980 points at the default reading size 15, moving with
  the size (`look::reading_measure`), as when a pane fills the window.
  The Guide's middle column uses the same reading width for explanations,
  run messages, checklists and the sample progress bar (Juanjose,
  2026-12-08, Q1039, “文字跟表格一样宽”). They start at the same left edge
  as the tables and figures.
  Rendered files are "Centred" (Juanjose, 2026-11-29): in a column wider
  than that, the page sits in the middle with equal room on both sides,
  as GitHub and VS Code show Markdown. Notebook text cells take the same
  width but keep to the left, lined up with the code cells around them;
  [replaced for Quarto on 2026-12-04: the Quarto page has no text cells;
  kept for `.ipynb`]
  code cells keep the full width. Help shows its page's title once, above the page.
  Agent marks have no background (Juanjose, 2026-11-12). Claude Code uses
  its logo and Codex uses OpenAI's logo in the text colour. Saved
  conversations from removed agents use a generic mark (Juanjose,
  2026-11-27, [agent removal](agents.md#the-agents)).
- Motion (Juanjose, 2026-11-26, question 5; `look::motion`, one helper):
  small and quick, about 0.2 s on one soft spring with no bounce
  [since 2026-12-18 (Juanjose, Q1505 A) on KokonutUI's timing: small
  controls 0.15–0.3 s on its curve, cubic-bezier(0.23, 1, 0.32, 1), and
  what slides on its springs, none with a visible bounce; and with more
  one-shot motions (Q1504 A): a press's colour in 0.15 s, a switch's
  knob, a box's tick, a radio's dot, a chevron turning as its section
  opens, a thin bar moving, a button's words changing (the new rising
  into place as the old rise out, without KokonutUI's blur; built for the
  save card's Save and the linked file's Save Original, whose words change
  as they save), and a to-do
  ticked off with its disc, its check, one ring bursting out once and a
  line through its words, while the agent works (one already done when
  its card is made stands still)]. One
  raised pill behind a strip's tabs slides to the picked tab (the pane
  strips and the title bar's file tabs; the side columns' inner capsule in
  their track since 2026-11-29, a raised square from 2026-11-28); Sandhill's menus and popups
  open with a short fade and a grow from 96% (the @ and # list, the
  completion list, the signature hint and the hover box, which follow
  typing or the pointer, don't move); cards fade and rise 4 points;
  notices slide up 8 points; a turn's steps and a step's details fold and
  unfold smoothly. In the model popup (Juanjose, 2026-11-27) a pick's
  fill and knob slide on the soft spring, the old fill shrinking back as
  the new one grows from the left; the chosen fill pours in as it opens;
  Older models unfold smoothly; the pill's words fade across and its
  chevron turns up while it is open (the levels' 0.12 s fade across is
  gone). Closing doesn't fade yet (the plan's 0.12 s fade out
  is not built) [since 2026-12-18 (Juanjose, Q1506 A) menus, popups and
  cards fade and shrink to 96% in 0.1 s as they close; built as the fade
  alone, since nsh (0.12.0 still) animates a view that goes by a fade or by a
  shrink to nothing, one or the other]. Numbers don't count up
  (still so, Q1507 A), nothing loops [Juanjose,
  2026-12-13, Q1292–Q1295, `docs/design/static-running-mark-plan.md`:
  until then a working spinner and the metro map's travelling dot did,
  and while either showed the window drew 60 or 30 times a second; one
  loop allowed on 2026-12-18 (Juanjose, Q1508 B): while an agent works, a
  band sweeps across the "Working for …" words every 1.8 s, the letters
  fading under it toward what they lie on (they lighten in Light and dim
  in Dark; a band of the AI page's own colour until 2026-12-19, since
  then the words again in the column's colour, in 14 slices of 5 points,
  so only the letters change and nothing shows on the column's glass),
  chosen knowing that it took Sandhill from 2.3% to about 6% of a
  core and drew the window 60 times a second for the whole turn (the
  band of 2026-12-18; the letters' band costs about a third more while
  it sweeps, measured on debug builds on 2026-12-19: 24% of a core where
  the old band took 20%); it
  stops when the agent stops working, and stands still under Reduce
  Motion and the check aid's still mode],
  menus the Mac draws itself are left alone, and with the Mac's Reduce
  Motion on everything lands at once.
  The running mark (Juanjose, 2026-12-18, with a picture of Count the
  reads: "正在运行的青色半圆改成绿色的空心圆，和上面带钩的已完成图标一样颜色和大小，
  只不过是空心的，另外用虚线画圆" — the running cyan half circle becomes a
  green hollow circle, the same colour and size as the done mark with
  its tick above, only hollow, and drawn with a dashed line; and
  "其它地方用青色的运行图标也都改了" — every other cyan running mark
  changes too): the circle of a done or failed step, hollow and drawn as
  six dashes (`step.running`, drawn for Sandhill in Lucide's stroke, with
  the same line as `step.done`; six so the dashes still show at a status
  dot's 7 points), in the done mark's green (`Palette::running`, which is
  `ok`), at the size of the done mark beside it (`look::icon` in the
  Guide's step list, the AI's steps and the Jobs list, `look::icon_small`
  in tables, rows and footers, 9 points in the Console's prompt mark),
  never moving. From 2026-12-13 (Q1292–Q1294,
  `docs/design/static-running-mark-plan.md`) it was the same circle with
  its left half filled in the cyan busy colour, 12 points across; before
  that the working spinner of 2026-12-07, Q925–Q927, a ring with a quarter
  in the busy colour turning once a second. Running, waiting, done and
  failed stay apart by shape (Q1293): ✓ in green, the dashed hollow circle
  in the same green, ✕ in red, the triangle in yellow, ↻ in grey, an empty
  grey ring, "Waiting" in grey. On a cluster with Slurm only, a step in the
  queue gets a mark of its own, a grey clock (Juanjose, 2026-12-22, Q1649,
  `docs/design/slurm-plan.md`; it takes effect when the cluster work is
  built). In the AI pane (Juanjose, 2026-12-18,
  Q1472, after KokonutUI) a finished step shows its kind's grey mark in
  place of the faint tick (a document for a read, a terminal for a run,
  a globe for the web, a pencil for an edit, a small dot for a thought),
  and the to-do card marks a done item with an ink disc holding a white
  check and one not started with a solid grey ring (Juanjose, 2026-12-18,
  Q1482: drawn dashed after KokonutUI at first, but the running mark is
  dashed too since that morning, so the two stay apart by shape); running
  keeps the running mark, and failed the red ✕. It stands wherever something is working
  now, where the spinner turned and the still busy dot stood before it:
  the Guide's step list and footer, the Console's prompt and its tab, a
  notebook cell's or chunk's run line before "running 12s", the reads
  and images pages' footers and rows, the full pipeline's lines and
  rows, a station's popup, the Pipeline map tab's bar, the Signal tab's
  waits, Copy the Tracks' "Reading what to copy…", the Jobs list,
  Explore a Table's working lines, and the AI conversation's running
  step and the conversation's row while its agent works (Q1298). Since
  2026-12-18 it also stands, at the dot's size, where a cyan status dot
  meant starting, connecting or working (`look::motion::running_dot`; a
  green dot beside it means ready, so it stays hollow): a kernel starting
  (the notebook's kernel chip, the Files tree, the Console's kernel
  capsule), a device connecting (the title bar's device capsule, its
  menu, Welcome's device rows), a session at work (the AI's live session
  chips, the Console's session list), a kernel in use at work (the
  Kernels list, read every 5 seconds) and an agent at work (the dot on
  the AI tab). The words and lines of work take the same green where
  they were cyan: "running 12s" under a cell or chunk and in the
  Console's prompt and tab, a running cell's or chunk's frame, the Jobs
  list's "Running", the device menu's "Connecting", and Git's "…" while
  a pull, push or fetch runs. Cyan (`busy`) is left only where nothing
  runs: Git's changed files, unstaged count and tags, the merge banner's
  wash, and Storage's "in use" share. Its sign of
  life is the time beside it (Q1294): a running time shows from 1 second,
  whatever Reduce Motion says, and counts each second in whole seconds
  ("1.0s", "2.0s" … "9.0s", "10s", so none is skipped); every time on
  screen counts on one clock, which ticks at the wall clock's whole
  seconds while any time shows and not at all while none does, so a page
  with times draws once a second and one without draws nothing. "took
  1m 56s" stays for runs of 3 seconds or more (Q932). The short waits
  that had no time (the Signal tab's tracks and figure, Copy the Tracks'
  reading, Explore a Table's working out again) say how long they have
  waited from 3 seconds.
  The metro map (Juanjose, 2026-12-13, Q1295; it replaces the dot of
  2026-12-09, Q1092, Q1154, that travelled the stretch of line into each
  working station at 30 frames a second): a station working now keeps
  its thicker outline and its green fill and, while the run works, has a
  still ring at 40%, 3 points out and 2 points wide, as a failed one has
  a red ring. Its outline and ring are green and solid (Juanjose,
  2026-12-18: "地铁图里的药丸也不要用青色，青色和整体不搭配" — no cyan for the
  map's pills either, cyan doesn't go with the rest — and "地铁的药丸不用
  虚线" — the map's pills take no dashed line; they were cyan): only the
  round running mark is dashed, and no cyan is left on any map (the quick
  count's, the nf-core run pages', the Pipeline map tab and the station's
  popup). The legend's Running shows the ring, and
  the Pipeline map tab's legend says "the fill is the share of samples
  done; a ring around it". Nothing on the map moves. On a cluster with
  Slurm only, a station whose steps wait in the queue has a grey outline
  and a still grey ring, and the legend names In the queue (Juanjose,
  2026-12-22, Q1649, `docs/design/slurm-plan.md`; it takes effect when the
  cluster work is built). The
  map's line of the run is `look::METRO_LINE`, nf-core's green for STAR
  and Salmon (#2DB572, #34C57E in Dark).
  The notebook's "Opening…" line stands still across the pane's top
  (2026-12-13, as Reduce Motion drew it; a third of the pane slid along
  it before).
  A failsafe (2026-11-26, asked for before Juanjose first sees motion):
  whatever opens faded, small or offset (menus, popups, cards, notices,
  the steps' content) is fully shown, at full size and in place 0.3 s
  after it opens even if its animation never runs, so a menu can fail
  to animate but never stay hidden. The unfolding steps fade in through
  the same helper, not by the platform's fade, which only display frames
  can finish.
- A mouse's wheel (Juanjose, 2026-12-30, Q1717): a notch of an ordinary
  wheel glides, 0.1 to 0.2 s, to where it jumped before, in every window
  (`smooth_wheel` in `app/src/screens.rs`). With Reduce Motion it jumps. Two
  fingers on a trackpad are as they were.
