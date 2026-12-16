# DesignMe Studio and Sandhill's AI pane

2026-12-16 · Design study. Drawn against local main
`6f623eba`. Each drawing uses the same made-up conversation about
checking sample groups. The current pane was captured in an isolated
Sandhill test window, with glass off and a local Codex stand-in that
emits messages and tool events. The stand-in reads no data, runs no tools
and uses no account. Account usage now appears in the title bar above
the AI pane. The context meter still belongs in the message box when
there is a report.

## Studio's values

The library offers Studio alongside Blueprint and Soft on its component
pages. The source below is from DesignMe commit
`4af23ba27e97c8df09dd8acde2e8dd5f71e11771`. The values are CSS pixels from
the web library. Sandhill's existing controls and text scale in points.

| Role | Studio values | Source |
| --- | --- | --- |
| Page, card, raised surface and strip | Light `#f7f7f7`, `#fff`, `#fff`, `#fafafa`. Dark `#0a0a0a`, `#141414`, `#1c1c1c`, `#181818`. | [Studio light palette][studio-light], [Studio dark palette][studio-dark] |
| Text, muted text and line | Light `#0a0a0a`, `#6b6b6b`, `#e5e5e5`. Dark `#f5f5f5`, `#bdbdbd`, `#2a2a2a`. The card has a fine edge and a short shadow. | [Light and dark surface values][studio-light], [dark overrides][studio-dark] |
| Primary control and colour with meaning | The ink button goes from `#2a2a2a` to `#0a0a0a` in light and from `#fff` to `#e0e0e0` in dark. The light accent stays blue (`#116ff8`). In dark it becomes `#f5f5f5`, including links and the first chart series. Status, agent and other chart colours keep their hues. | [Shared accent and status values][shared-colour], [ink button and dark accent][studio-dark], [light ink button][studio-light] |
| Corners | Controls and tags use a `999px` pill, circular icon buttons use 50%. Cards, popovers and Composer's shell are 22px. The generic multiline field is 16px and a single-line field is 10px. Composer's ink Send is a 28px square with 6px corners. | [Studio radius overrides][studio-radius], [icon-button primitive][icons], [Composer Studio overrides][composer-studio] |
| Type | Inter and JetBrains Mono are first in the interface and fixed-width font stacks. Live answer body is 14px with 1.65 line height. Composer text is 14px with 1.5 line height and its toolbar labels are 13px. Code viewer uses 12px monospace with 1.8 line height. | [Shared type stacks][shared-scale], [Live answer CSS][live-css], [Composer CSS][composer-css], [Code viewer CSS][code-css] |
| Spacing and control heights | The scale is 4, 8, 12, 16, 20, 24, 32px. Composer uses 16px side padding, a 4px toolbar gap and 28px controls in Studio (32px in the base component). The status pill is 36px with a 28px action. Strip rows are 28px with 16px above and below. | [Shared spacing scale][shared-scale], [Composer CSS][composer-css], [Composer Studio overrides][composer-studio], [Status pill CSS][status-css], [Studio strips][studio-radius] |

## Same jobs, side by side

[Light Sandhill pane](ui/ai-pane-studio/current-light.png) ·
[Dark Sandhill pane](ui/ai-pane-studio/current-dark.png) ·
[Light model and effort picker](ui/ai-pane-studio/picker-light.png) ·
[Dark model and effort picker](ui/ai-pane-studio/picker-dark.png).

| Job | Sandhill today | DesignMe Studio |
| --- | --- | --- |
| Compose a message | The editor has chips, an expanding text area, a compact row for permissions, context and the combined model/effort picker, and a circular Send or Stop. Its shell uses Sandhill's 12-point radius and more compact padding. | [Composer][composer] has a 22px round shell and wider padding. Attachment, context and mode are in a slim pill toolbar. Its voice control and modes belong to that demo. |
| Read a reply | The user's message has its own tint. The answer reads on the pane, with actions under it, then the next user message starts its own turn. | [Live answer][live] also lets the answer read directly on its background. Its leading status line and short tool list make the order of work legible. The citations in the demo belong to its example. |
| Follow work and find failures | Working for … heads a short list of steps with faint grey finished ticks, an active mark and distinct red failures. The completed turn folds under Worked for …. | [Live answer][live] uses a thin rail for its tool list. [Agent run timeline][timeline] uses duration bars by operation type and suits a wider trace. [Tool call][tool] can disclose input and output. A cyan running mark and grey finished ticks remain easier to scan in a narrow pane with many successful steps. |
| See a run state and stop | The conversation's status and the current turn's working time stay visible. Stop takes Send's place at the bottom right. | [Status pill][status] gives the current state a self-contained 36px pill with a short action. The illustrated primary action is Review. Sandhill can borrow the shape while keeping Stop in the composer. |
| Read and reuse code | Code has the editor's colours, a language label, Copy and its action menu appear on hover. | [Code viewer][code] puts changed files and Copy in a card header above syntax-coloured code. Its file tabs and line-change tools serve a review task. In a chat reply, raising Sandhill's existing language and Copy row is enough to borrow the treatment. |
| Choose the model and effort | One combined trigger opens agent tabs and a row of effort choices for each model. The active family and level use colour and the selected level's position. | [Model picker][model] also names the model and its effort in a single pill. It uses per-model speed, quality and cost meters and a separate effort rail. Sandhill has real effort values from each agent and keeps its own picker. |

[See the visual comparison](ui/ai-pane-studio/comparison.md) for native
crops placed beside Studio's published previews and linked source demos.

## Three ways to change it

| Choice | Light | Dark |
| --- | --- | --- |
| A · Round the message box | [Drawing](ui/ai-pane-studio/a-light.png) | [Drawing](ui/ai-pane-studio/a-dark.png) |
| B · Studio across the pane | [Drawing](ui/ai-pane-studio/b-light.png) | [Drawing](ui/ai-pane-studio/b-dark.png) |
| C · Round composer, clearer work | [Drawing](ui/ai-pane-studio/c-light.png) | [Drawing](ui/ai-pane-studio/c-dark.png) |

**A · Round the message box.** Give the shell a 16-point radius and use
capsules and circles in its toolbar. The shell stays multiline with the
existing padding and height limits. Send and Stop already have their
round shape. The conversation, code and work list keep their present
forms. Record an AI composer exception to [Look][look]'s standard
12-point shell. [Agents][agents]' message box order, 20-point alignment,
picker and faint grey ticks still apply.

**B · Studio across the pane.** Use Studio's neutral page, card and ink
surfaces inside the AI pane, with a stronger distinction between the
user's cards, the open reply and a grouped work card. Show the running
label as a capsule and add a narrow heading strip to code. Use Studio's
type proportions, with the central Settings text-size controls retained.
This would make exceptions to [Look][look]'s glass, crane accent
(including focus and links), popup corners, separator and type roles for
the AI pane. It also changes the appearance of the plain work rows and
the faint-grey completed ticks in [Agents][agents]. This drawing borrows
Studio's green finished tick, leaving errors red and model identity
coloured. It keeps the actual model/effort matrix, time, fold, Stop and
code actions. Animated status and pressed scaling are outside the
proposal.

**C · Round composer, clearer work (recommended).** Give the 16-point
composer a quiet neutral edge with a little more room around the text
and pill row. A fine rail ties the tools to Working for … or Worked for
… in place. The answer and code retain Sandhill's typography and syntax
colours. Send keeps Sandhill's accent. Stop keeps its current ink fill,
and every finished tick remains grey. Record the local composer shell
and inset in [Look][look], and the work-list rail in [Agents][agents]. The 20-point
column insets, existing work status and click targets, time labels,
popup contents, model family colours, keyboard focus and typography
still apply.

The drawings offer the same actions as the test pane. Its open model and
effort menu is pictured separately. Send and Stop remain one control in
the same place. After Juanjose chooses, check that the box still grows,
its narrow model label fits, its keyboard ring stays visible and a red
failure stands out among many finished steps. Check both appearances
and the existing behaviour of opening a tool step and stopping a turn.

## Juanjose's choice · 2026-12-16

Juanjose picked C. The message box has 16-point rounded corners and a
little more room around the text and controls. A fine neutral line
joins the open tool rows within each turn when it has more than one.
The completed ticks stay faint grey. The conversation continues to use
Sandhill's typography and colours. See the [composer appearance][look]
and [tool step][agents] decisions.

## Licence

Drawing our own treatment from visual ideas needs no notice. Copying
DesignMe code or artwork carries its copyright and MIT permission
notice, following [Sandhill's licence decisions][licences]. The
Studio reference pictures carry the
[upstream MIT notice](ui/ai-pane-studio/studio-reference/LICENSE).
The proposals are original drawings and use no DesignMe component code.

[look]: ../decisions/look.md
[agents]: ../decisions/agents.md
[licences]: ../decisions/licences.md
[composer]: https://designme.dev/components/composer
[live]: https://designme.dev/components/live-answer
[timeline]: https://designme.dev/components/agent-run-timeline
[status]: https://designme.dev/components/status-pill
[model]: https://designme.dev/components/model-picker
[tool]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/tool-call/ToolCall.tsx
[code]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/code-viewer/CodeViewer.tsx
[shared-colour]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/components/assets/core.css#L12-L41
[shared-scale]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/components/assets/core.css#L58-L69
[icons]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/components/assets/core.css#L157-L171
[studio-light]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/components/assets/core.css#L551-L591
[studio-dark]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/components/assets/core.css#L637-L662
[studio-radius]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/components/assets/core.css#L592-L609
[composer-css]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/composer/composer.css#L22-L59
[composer-studio]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/composer/composer.css#L71-L83
[live-css]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/live-answer/live-answer.css#L17-L27
[code-css]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/code-viewer/code-viewer.css#L8-L22
[status-css]: https://github.com/bydesignme/designme-dev/blob/4af23ba27e97c8df09dd8acde2e8dd5f71e11771/packages/react/src/components/status-pill/status-pill.css#L30-L44
