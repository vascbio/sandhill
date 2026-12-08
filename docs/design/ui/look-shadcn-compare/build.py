"""Drawings for docs/design/done/look-shadcn-compare-plan.md.

Writes, beside this file, from one set of mockups:

- drawings.html: every drawing, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- look-shadcn-compare-page.html: the Live page for Juanjose, in Chinese;
- with --png, <id>-light.png and <id>-dark.png for each drawing, made by a
  headless Chromium named in the CHROME environment variable (started with
  a fresh profile folder from PROFILES, a mock keychain and basic password
  store).

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build.py

The mockups are drawn from app/src/look.rs at Interface size 14 with Glass
off; the dark colours of the editor (#1E1E1E), the side column (#383838),
Welcome's plain button (#262626) and the accent (#8DACD5), and their light
twins, were measured in docs/design/ui/guide-side-columns/today-*.png.
Every word inside a mockup is one Sandhill shows; the data is made up.
"""

import html
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ICONS = os.path.join(HERE, "..", "icons", "system")

# ---- Icons: Sandhill's own art, read from docs/design/ui/icons/system ----

ICON_NAMES = [
    "folder", "welcome", "device.mac", "check", "settings", "close",
    "theme.dark", "chevron.right", "menu", "chat", "viewer", "help",
    "edit.compose", "history", "data.import", "refresh", "outline",
    "git.branch", "package", "step.done", "layout.right", "search",
]


def symbols():
    out = []
    for name in ICON_NAMES:
        svg = open(os.path.join(ICONS, name + ".svg"), encoding="utf-8").read()
        svg = re.sub(r"<!--.*?-->", "", svg, flags=re.S)
        inner = re.search(r"<g[^>]*>(.*)</g>", svg, flags=re.S).group(1).strip()
        out.append(
            f'<symbol id="i-{name}" viewBox="0 0 24 24"><g fill="none" stroke="currentColor" '
            f'stroke-linecap="round" stroke-linejoin="round">{inner}</g></symbol>'
        )
    return '<svg width="0" height="0" style="position:absolute" aria-hidden="true">' + "".join(out) + "</svg>"


def ic(name, cls=""):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


def e(s):
    return html.escape(s, quote=False)


# ---- Sandhill's look (app/src/look.rs, Interface size 14, Glass off) ----

CSS = r"""
  /* Dark on .sh; light under the page's light theme. */
  .sh { --mid: #1E1E1E; --side: #383838; --chrome: #171717; --page: #1E1E1E;
    --text: #FAFAFA; --mu: #A3A3A3; --wmu: rgba(250,250,250,.85); --fa: rgba(82,82,82,.9);
    --acc: #8DACD5; --onacc: #142844; --ok: #4ADE80; --danger: #DC2626;
    --line: #262626; --hair: rgba(84,84,84,.6);
    --fl: #1C1C1C; --fedge: rgba(255,255,255,.09);
    --fsh: 0 0 0 .5px rgba(0,0,0,.85), 0 12px 32px rgba(0,0,0,.5);
    --t8: rgba(250,250,250,.08); --t14: rgba(250,250,250,.14);
    --cap: rgba(250,250,250,.075); --capon: rgba(250,250,250,.20);
    --raise: 0 1px 2px rgba(10,10,10,.35);
    --btn: #262626; --track12: rgba(250,250,250,.12);
    --swoff: rgba(38,38,38,.8); --knob: #FAFAFA; --knobon: #142844;
    --ring: rgba(141,172,213,.7);
    --k: #FC5FA3; --s: #FC6A5D; --n: #D0BF69; --fn: #67B7A4; --cm: #6C7986;
    --crop: rgba(255,255,255,.14); --note: #8E8E8E;
    color: var(--text);
    font: 14px/1.35 -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif;
    text-align: left; letter-spacing: 0; -webkit-font-smoothing: antialiased;
    -webkit-text-size-adjust: none; text-size-adjust: none; }
  [data-gx-theme=light] .sh { --mid: #FFFFFF; --side: #F6F6F6; --chrome: #F8F8F8; --page: #FFFFFF;
    --text: #0A0A0A; --mu: #737373; --wmu: #737373; --fa: rgba(163,163,163,.9);
    --acc: #142844; --onacc: #FFFFFF; --ok: #22C55E;
    --line: #E5E5E5; --hair: rgba(60,60,60,.29);
    --fl: #FFFFFF; --fedge: rgba(0,0,0,.08);
    --fsh: 0 0 0 .5px rgba(0,0,0,.05), 0 12px 32px rgba(10,10,10,.14);
    --t8: rgba(10,10,10,.08); --t14: rgba(10,10,10,.14);
    --cap: rgba(10,10,10,.055); --capon: #FFFFFF;
    --raise: 0 0 0 .5px rgba(10,10,10,.06), 0 1px 3px rgba(10,10,10,.10);
    --btn: #F5F5F5; --track12: rgba(10,10,10,.12);
    --swoff: #E5E5E5; --knob: #FFFFFF; --knobon: #FFFFFF;
    --ring: rgba(20,40,68,.5);
    --k: #9B2393; --s: #C41A16; --n: #1C00CF; --fn: #326D74; --cm: #5D6C79;
    --crop: rgba(0,0,0,.12); --note: #8A8A8A; }
  /* Pick 1 (after): the floating surface one step lighter in Dark. */
  .sh.lift { --fl: #2C2C2C; }
  [data-gx-theme=light] .sh.lift { --fl: #FFFFFF; }
  /* Pick 5 (after): half-point, see-through lines. */
  .sh.hair { --line: var(--hair); }

  .sh *, .sh *::before, .sh *::after { box-sizing: border-box; }
  .sh svg.ic { width: 14px; height: 14px; flex: none; display: block; stroke-width: 1.714; }
  .sh svg.ic.s12 { width: 12px; height: 12px; stroke-width: 2; }
  .sh svg.ic.s16 { width: 16px; height: 16px; stroke-width: 1.5; }
  .sh .mu { color: var(--mu); }
  .sh .row { display: flex; align-items: center; }
  .sh .grow { flex: 1 1 auto; min-width: 0; }
  .sh .num { font-variant-numeric: tabular-nums; }
  .sh .cap { font-size: 11px; line-height: 14px; color: var(--note); margin: 0 0 6px; }
  .sh .crop { position: relative; overflow: hidden; border-radius: 8px; box-shadow: 0 0 0 1px var(--crop); }
  .sh .stack { display: flex; flex-direction: column; gap: 14px; }
  .sh .pair { display: flex; gap: 14px; align-items: flex-start; }

  /* The title bar's right end: a round icon button, 25 across, its icon 16. */
  .sh .tb { height: 38px; display: flex; align-items: center; justify-content: flex-end; gap: 2px; padding: 0 6px; }
  .sh .tbtn { width: 25px; height: 25px; border-radius: 50%; display: flex; align-items: center; justify-content: center; color: var(--mu); }
  .sh .tbtn.on { color: var(--text); background: var(--t8); }

  /* The editor. */
  .sh .ed { background: var(--mid); }
  .sh .code { font: 14px/20px ui-monospace, "SF Mono", Menlo, monospace; padding: 4px 0; max-width: 366px; }
  .sh .cl { display: flex; white-space: pre-wrap; overflow-wrap: anywhere; }
  .sh .cl > span:last-child { min-width: 0; }
  .sh .ln { width: 34px; flex: none; text-align: right; padding-right: 12px; color: var(--fa); }
  .sh .k { color: var(--k); } .sh .s { color: var(--s); } .sh .n { color: var(--n); }
  .sh .fn { color: var(--fn); } .sh .cm { color: var(--cm); }

  /* A side column: Finder's opaque sidebar (Glass off). */
  .sh .sd { background: var(--side); }
  .sh .itrack { margin: 4px 6px; height: 26px; border-radius: 99px; background: var(--cap); display: flex; padding: 2px; }
  .sh .itab { flex: 1; display: flex; align-items: center; justify-content: center; border-radius: 99px; color: var(--mu); }
  .sh .itab.on { background: var(--capon); color: var(--text); box-shadow: var(--raise); }
  .sh .phead { height: 30px; padding: 0 12px; display: flex; align-items: center; gap: 6px; }
  .sh .phead .t { flex: 1; font-size: 14px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sh .reply { padding: 4px 12px 0; font-size: 14px; line-height: 21px; }
  .sh .reply p { margin: 0 0 8px; }
  .sh .mbox { margin: 0 6px 6px; min-height: 40px; padding: 10px 12px; border-radius: 12px; background: var(--mid);
    border: 1px solid var(--line); font-size: 14px; }
  .sh .lnk { color: var(--acc); text-decoration: underline; text-underline-offset: 2px; text-decoration-thickness: 1px; }

  /* What floats: one surface, a hairline edge, 12 corners, one soft shadow. */
  .sh .menu { position: absolute; width: 260px; padding: 6px; display: flex; flex-direction: column; gap: 2px;
    background: var(--fl); border: 1px solid var(--fedge); border-radius: 12px; box-shadow: var(--fsh);
    font-size: 13px; line-height: 17px; }
  .sh .menu.inline { position: relative; }
  .sh .mrow { display: flex; align-items: center; gap: 6px; min-height: 24px; padding: 0 6px; border-radius: 6px; }
  .sh .mrow.tint { background: var(--t8); }
  .sh .mrow .lead { width: 14px; flex: none; color: var(--mu); }
  .sh .mrow .lead.on { color: var(--text); }
  .sh .mrow .lbl { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sh .mrow .keys { padding-left: 16px; color: var(--fa); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .sh .mrow .chev { color: var(--mu); }
  .sh .msep { height: 1px; margin: 3px 6px; background: var(--line); }
  .sh.hair .msep { height: .5px; }

  /* A card, on the floating surface: 20 inside. */
  .sh .card { background: var(--fl); border: 1px solid var(--fedge); border-radius: 12px; box-shadow: var(--fsh); padding: 20px; }

  /* Fields: 25 high, 6 inside, corners 6, an edge in the line colour. */
  .sh .field { height: 25px; padding: 0 6px; display: flex; align-items: center; border: 1px solid var(--line);
    border-radius: 6px; font-size: 12px; min-width: 0; }
  .sh.hair .field { border-width: .5px; }
  .sh .field.focus { box-shadow: 0 0 0 3px var(--ring); }
  .sh .caret { display: inline-block; width: 1px; height: 14px; background: var(--text); margin-left: 1px; }
  .sh .trow { min-height: 37px; padding: 0 8px 0 12px; display: flex; align-items: center; gap: 4px; }
  .sh .ibtn { width: 23px; height: 23px; border-radius: 6px; display: flex; align-items: center; justify-content: center; color: var(--mu); flex: none; }
  .sh .vrow { min-height: 27px; padding: 0 12px; display: flex; align-items: center; gap: 8px; }
  .sh .vrow .nm { font-weight: 500; }
  .sh .vrow .ty { font-size: 12px; color: var(--mu); }

  /* The Guide's footer: a band with its message and buttons (Row size, 19). */
  .sh .gfoot { min-height: 44px; padding: 0 12px; display: flex; align-items: center; gap: 8px; background: var(--chrome);
    border-top: 1px solid var(--line); }
  .sh .gfoot .msg { flex: 1; display: flex; align-items: center; gap: 6px; min-width: 0; }
  .sh .gfoot .okc { color: var(--ok); }

  /* Labelled buttons (Kit's, as Sandhill has them). */
  .sh .btn { display: inline-flex; align-items: center; justify-content: center; white-space: nowrap; border-radius: 6px;
    font-size: 13px; line-height: 17px; flex: none; position: relative; }
  .sh .btn.r { height: 19px; padding: 0 8px; }
  .sh .btn.c { height: 25px; padding: 0 12px; }
  .sh .btn.plain { background: var(--btn); border: 1px solid var(--line); color: var(--text); }
  .sh .btn.outline { background: transparent; border: 1px solid var(--line); color: var(--text); }
  .sh .btn.pri { background: var(--acc); color: var(--onacc); }
  .sh .btn.red { background: var(--danger); color: #FFFFFF; }
  .sh .btn.hov8 { background-image: linear-gradient(var(--t8), var(--t8)); }
  .sh .btn.pr14 { background-image: linear-gradient(var(--t14), var(--t14)); }
  .sh .btn.dk8 { background-image: linear-gradient(rgba(0,0,0,.08), rgba(0,0,0,.08)); }
  .sh .btn.dk16 { background-image: linear-gradient(rgba(0,0,0,.16), rgba(0,0,0,.16)); }
  .sh .btn.o90 { opacity: .9; }
  .sh .btn.o80 { opacity: .8; }
  .sh .btn.focus { box-shadow: 0 0 0 3px var(--ring); }

  /* A settings group (Welcome's): a heading, then a box of rows with lines between them. */
  .sh .page { background: var(--page); padding: 12px; }
  .sh .gtitle { padding: 0 12px; font-size: 12px; font-weight: 600; color: var(--wmu); margin-bottom: 6px; }
  .sh .gbox { border: 1px solid var(--line); border-radius: 12px; overflow: hidden; }
  .sh.hair .gbox { border-width: .5px; }
  .sh .srow { display: flex; align-items: center; gap: 12px; min-height: 27px; padding: 8px 12px; }
  .sh .srow + .srow { border-top: 1px solid var(--line); }
  .sh.hair .srow + .srow { border-top-width: .5px; }
  .sh .srow .txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .sh .srow .det { font-size: 12px; color: var(--wmu); }
  .sh .ctrack { display: inline-flex; gap: 1px; height: 23px; padding: 2px; border-radius: 99px; background: var(--cap); flex: none; }
  .sh .ctab { height: 19px; padding: 0 8px; border-radius: 99px; display: flex; align-items: center; font-size: 13px; color: var(--mu); }
  .sh .ctab.on { background: var(--capon); color: var(--text); box-shadow: var(--raise); }

  /* Kit's small switch: 28 x 16, a 12-point knob; pick 6 raises the knob. */
  .sh .sw { width: 28px; height: 16px; border-radius: 8px; padding: 2px; display: flex; flex: none; background: var(--swoff); }
  .sh .sw.on { background: var(--acc); justify-content: flex-end; }
  .sh .sw i { width: 12px; height: 12px; border-radius: 50%; background: var(--knob); display: block; }
  .sh .sw.on i { background: var(--knobon); }
  .sh.raised .sw { background: var(--track12); }
  .sh.raised .sw.on { background: var(--acc); }
  .sh.raised .sw i { box-shadow: var(--raise); }
  .sh .zoom { display: flex; gap: 110px; align-items: center; justify-content: center; height: 76px; }
  .sh .zoom .sw { transform: scale(3); }

  /* The pointer, drawn at its real size over what it points at. */
  .sh .ptr { position: absolute; width: 18px; height: 24px; pointer-events: none; }
"""

# The Mac's two pointers, drawn plainly (not Apple's art): the arrow, and
# the pointing hand that means a link.
ARROW = (
    '<svg class="ptr" viewBox="0 0 18 24" style="left:{x}px;top:{y}px">'
    '<path d="M2 1.5v17.2l4.3-4.1 2.9 6.6 2.9-1.3-2.8-6.4h6.1z" fill="#000" stroke="#fff" '
    'stroke-width="1.2" stroke-linejoin="round"/></svg>'
)
HAND = (
    '<svg class="ptr" viewBox="0 0 18 24" style="left:{x}px;top:{y}px">'
    '<path d="M6.6 1.4c.9 0 1.6.7 1.6 1.6v6.2c.3-.3.8-.5 1.3-.5.8 0 1.4.5 1.5 1.2.3-.4.8-.6 1.3-.6.8 0 '
    '1.4.6 1.5 1.3.3-.3.7-.4 1.2-.4.9 0 1.6.7 1.6 1.6v4.6c0 3.3-2.3 5.9-5.6 5.9H9.7c-1.9 0-3.3-.8-4.5-2.3'
    'l-3.4-4.4c-.5-.7-.4-1.6.3-2.1.6-.5 1.5-.4 2 .2L5 14.9V3c0-.9.7-1.6 1.6-1.6z" fill="#fff" '
    'stroke="#000" stroke-width="1.1" stroke-linejoin="round"/>'
    '<path d="M8.2 9.4v4.4M11 10.2v3.6M13.6 11v2.8" stroke="#000" stroke-width="1" stroke-linecap="round"/></svg>'
)

# ---- Captions, in each language ----

WORDS = {
    "en": {
        "over_editor": "Over the editor (the right column hidden)",
        "over_side": "Over the right column (Glass off)",
        "typing": "Typing in a field",
        "tabbed": "Tab has reached Continue",
        "at_button": "Pointing at a button",
        "at_link": "Pointing at a link",
        "rest": "At rest", "pointed": "Pointed at", "pressed": "Pressed",
        "plain": "Plain", "primary": "Main", "red": "Red",
        "group": "A settings group (General)",
        "filter": "A filter in a side column",
        "separator": "A menu's separator",
        "fonts": "General, Fonts",
        "zoom": "Three times as large",
    },
    "zh": {
        "over_editor": "盖在编辑区上（右栏收起时）",
        "over_side": "盖在右栏上（关掉玻璃时）",
        "typing": "在文字框里打字",
        "tabbed": "按 Tab 移到 Continue 上",
        "at_button": "指着按钮",
        "at_link": "指着链接",
        "rest": "平时", "pointed": "鼠标指着", "pressed": "按下",
        "plain": "普通", "primary": "主按钮", "red": "红色",
        "group": "设置里的一组（General）",
        "filter": "侧栏里的筛选框",
        "separator": "菜单里的分隔线",
        "fonts": "General 里的 Fonts",
        "zoom": "放大三倍",
    },
}

# ---- The pieces ----


def main_menu(top, right, tint_row=None, part="all"):
    """The ☰ menu (window.rs): 260 wide, under the menu button."""
    rows = [
        ("folder", "Open project…", "⌘O", False),
        ("welcome", "Welcome", "", False),
        ("device.mac", "This Mac", ">", False),
        None,
        ("check", "Show editor", "", True),
        ("check", "Show console", "⌘J", True),
        None,
        ("settings", "Project settings…", "", False),
        ("close", "Close project", "", False),
        None,
        ("theme.dark", "Appearance", "System>", False),
    ]
    if part == "end":
        rows = rows[7:]
    out = []
    for i, r in enumerate(rows):
        if r is None:
            out.append('<div class="msep"></div>')
            continue
        icon, label, keys, on = r
        chev = keys.endswith(">")
        keys = keys.rstrip(">")
        tint = " tint" if tint_row == label else ""
        out.append(
            f'<div class="mrow{tint}"><span class="lead{" on" if on else ""}">{ic(icon)}</span>'
            f'<span class="lbl">{e(label)}</span>'
            + (f'<span class="keys">{e(keys)}</span>' if keys else "")
            + (f'<span class="chev">{ic("chevron.right", "s12")}</span>' if chev else "")
            + "</div>"
        )
    style = "" if top is None else f' style="top:{top}px;right:{right}px"'
    cls = "menu" if top is not None else "menu inline"
    return f'<div class="{cls}"{style}>' + "".join(out) + "</div>"


CODE = [
    '<span class="fn">library</span>(DESeq2)',
    'samples <span class="k">&lt;-</span> <span class="fn">read.csv</span>(<span class="s">"samples.csv"</span>)',
    'dds <span class="k">&lt;-</span> <span class="fn">DESeqDataSetFromMatrix</span>(',
    '  counts, samples, <span class="k">~</span> condition)',
    'dds <span class="k">&lt;-</span> <span class="fn">DESeq</span>(dds)',
    'res <span class="k">&lt;-</span> <span class="fn">results</span>(dds)',
    '',
    '<span class="cm"># the androgen response genes</span>',
    'res[<span class="fn">c</span>(<span class="s">"KLK3"</span>, <span class="s">"TMPRSS2"</span>, <span class="s">"FKBP5"</span>), ]',
    '<span class="fn">summary</span>(res)',
    '<span class="fn">plotMA</span>(res, ylim = <span class="fn">c</span>(<span class="k">-</span><span class="n">4</span>, <span class="n">4</span>))',
]


def editor_scene(w, h, menu):
    lines = "".join(
        f'<div class="cl"><span class="ln">{i + 1}</span><span>{c}</span></div>' for i, c in enumerate(CODE)
    )
    return (
        f'<div class="crop ed" style="width:{w}px;height:{h}px">'
        f'<div class="tb"><span class="tbtn">{ic("search", "s16")}</span><span class="tbtn on">{ic("menu", "s16")}</span></div>'
        f'<div class="code">{lines}</div>{menu}</div>'
    )


def side_scene(w, h, menu):
    """The right column with a new conversation: its tabs, nothing yet under the menu, the message box."""
    return (
        f'<div class="crop sd" style="width:{w}px;height:{h}px;display:flex;flex-direction:column">'
        f'<div class="tb"><span class="tbtn">{ic("layout.right", "s16")}</span><span class="tbtn">{ic("search", "s16")}</span>'
        f'<span class="tbtn on">{ic("menu", "s16")}</span></div>'
        f'<div class="itrack"><span class="itab on">{ic("chat", "s16")}</span><span class="itab">{ic("viewer", "s16")}</span>'
        f'<span class="itab">{ic("help", "s16")}</span></div>'
        '<div class="grow"></div><div class="mbox"><span class="mu">Ask Claude…</span></div>'
        f"{menu}</div>"
    )


def d_float(after, w):
    """Pick 1: the ☰ menu over the editor and over the right column."""
    cls = "sh lift" if after else "sh"
    m = lambda: main_menu(37, 6, tint_row="Show console")
    return (
        f'<div class="{cls}"><div class="stack">'
        f'<div><p class="cap">{w["over_editor"]}</p>{editor_scene(640, 290, m())}</div>'
        f'<div><p class="cap">{w["over_side"]}</p>{side_scene(380, 340, m())}</div>'
        "</div></div>"
    )


def variables_pane(field_cls, typed="res", width=300, extra=""):
    return (
        f'<div class="crop sd" style="width:{width}px">'
        f'<div class="itrack"><span class="itab">{ic("folder", "s16")}</span><span class="itab on">{ic("outline", "s16")}</span>'
        f'<span class="itab">{ic("git.branch", "s16")}</span><span class="itab">{ic("package", "s16")}</span></div>'
        f'<div class="trow"><span class="field grow {field_cls}">{e(typed)}<span class="caret"></span></span>'
        f'<span class="ibtn">{ic("data.import")}</span><span class="ibtn">{ic("refresh")}</span></div>'
        '<div class="vrow"><span class="nm">res</span><span class="ty grow">DESeqResults</span><span class="ty num">21,474 × 6</span></div>'
        '<div class="vrow"><span class="nm">res_shrunk</span><span class="ty grow">DESeqResults</span><span class="ty num">21,474 × 5</span></div>'
        f'<div style="height:6px"></div>{extra}</div>'
    )


def guide_footer(cont_cls="", width=410, pointer=""):
    if pointer:
        cont_cls += " o90"
    return (
        f'<div class="crop" style="width:{width}px"><div class="gfoot">'
        f'<span class="msg"><span class="okc">{ic("step.done")}</span><span>Ready to continue</span></span>'
        f'<span class="btn r plain">Change…</span><span class="btn r pri {cont_cls}">Continue</span>'
        f"</div>{pointer}</div>"
    )


def d_focus(after, w):
    """Pick 2: a field while it edits; a button Tab has reached."""
    return (
        '<div class="sh"><div class="stack">'
        f'<div><p class="cap">{w["typing"]}</p>{variables_pane("focus" if after else "")}</div>'
        f'<div><p class="cap">{w["tabbed"]}</p>{guide_footer("focus" if after else "")}</div>'
        "</div></div>"
    )


def d_cursor(after, w):
    """Pick 3: the arrow over a button; the hand stays on links."""
    over_button = (ARROW.format(x=370, y=14) if after else HAND.format(x=365, y=14))
    link = HAND.format(x=170, y=17)
    reply = (
        '<div class="crop sd" style="width:410px;height:48px"><div class="reply" style="padding-top:10px">'
        '<p>Its steps are in <span class="lnk">nf-core/rnaseq\'s documentation</span>.</p></div>'
        f"{link}</div>"
    )
    return (
        '<div class="sh"><div class="stack">'
        f'<div><p class="cap">{w["at_button"]}</p>{guide_footer("", 410, over_button)}</div>'
        f'<div><p class="cap">{w["at_link"]}</p>{reply}</div>'
        "</div></div>"
    )


def d_buttons(after, w):
    """Pick 4: a card's buttons at rest, pointed at and pressed."""
    def cell(kind, label, state):
        if kind == "plain":
            base = "plain" if after else "outline"
            extra = {"rest": "", "pointed": "hov8", "pressed": "pr14" if after else "hov8"}[state]
        elif kind == "primary":
            base = "pri"
            extra = {"rest": "", "pointed": "o90", "pressed": "o80"}[state] if after else ""
        else:
            base = "red"
            if after:
                extra = {"rest": "", "pointed": "dk8", "pressed": "dk16"}[state]
            else:
                extra = {"rest": "", "pointed": "o90", "pressed": "o90"}[state]
        return f'<span class="btn c {base} {extra}">{e(label)}</span>'

    head = "".join(f'<span class="cap" style="width:92px;margin:0">{w[s]}</span>' for s in ("rest", "pointed", "pressed"))
    rows = ""
    for kind, label in (("plain", "Cancel"), ("primary", "Save"), ("red", "Stop")):
        cells = "".join(
            f'<span style="width:92px;display:flex">{cell(kind, label, s)}</span>' for s in ("rest", "pointed", "pressed")
        )
        rows += (
            f'<div class="row" style="gap:12px;height:37px"><span class="cap" style="width:56px;margin:0">{w[kind]}</span>{cells}</div>'
        )
    return (
        '<div class="sh"><div style="padding:6px 0 20px">'
        f'<div class="row" style="gap:12px;margin:0 0 4px 20px"><span style="width:56px"></span>{head}</div>'
        f'<div class="card" style="width:408px;padding:12px 20px">{rows}</div>'
        "</div></div>"
    )


def settings_rows_appearance():
    return (
        '<div class="srow"><span class="txt"><span>Theme</span><span class="det">System follows the Mac\'s light or dark appearance.</span></span>'
        '<span class="ctrack"><span class="ctab on">System</span><span class="ctab">Light</span><span class="ctab">Dark</span></span></div>'
        '<div class="srow"><span class="txt"><span>Glass</span><span class="det">The window shows a blur of what is behind it. Off, it is solid.</span></span>'
        '<span class="sw on"><i></i></span></div>'
    )


def d_lines(after, w):
    """Pick 5: a settings group, a side column's filter and a menu's separator."""
    cls = "sh hair" if after else "sh"
    group = (
        f'<div class="crop page" style="width:410px"><div class="gtitle">Appearance</div>'
        f'<div class="gbox">{settings_rows_appearance()}</div></div>'
    )
    side = (
        '<div class="crop sd" style="width:260px;height:62px;padding-top:12px">'
        f'<div class="trow" style="padding:0 8px 0 12px"><span class="field grow"><span class="mu">Filter variables</span></span>'
        f'<span class="ibtn">{ic("refresh")}</span></div></div>'
    )
    menu = (
        '<div class="crop ed" style="width:284px;height:128px;padding:12px">'
        f'{main_menu(None, 0, part="end")}'
        "</div>"
    )
    return (
        f'<div class="{cls}"><div class="stack">'
        f'<div><p class="cap">{w["group"]}</p>{group}</div>'
        f'<div><p class="cap">{w["filter"]}</p>{side}</div>'
        f'<div><p class="cap">{w["separator"]}</p>{menu}</div>'
        "</div></div>"
    )


def d_switch(after, w):
    """Pick 6: the switch's knob with the raised shadow, the off track at 12%."""
    cls = "sh raised" if after else "sh"
    group = (
        '<div class="crop page" style="width:410px"><div class="gtitle">Fonts</div><div class="gbox">'
        '<div class="srow"><span class="txt"><span>Italic in syntax highlighting</span><span class="det">Syntax colours draw '
        "argument names, library() and import in italic. Off, code is never italic.</span></span>"
        '<span class="sw"><i></i></span></div>'
        '<div class="srow"><span class="txt"><span>Ligatures</span><span class="det">Fonts that have them draw -&gt;, != and |&gt; '
        "as one sign; SF Mono has none. Off, each character shows on its own.</span></span>"
        '<span class="sw on"><i></i></span></div></div></div>'
    )
    zoom = (
        '<div class="crop page" style="width:410px"><div class="zoom">'
        '<span class="sw"><i></i></span><span class="sw on"><i></i></span></div></div>'
    )
    return (
        f'<div class="{cls}"><div class="stack">'
        f'<div><p class="cap">{w["fonts"]}</p>{group}</div>'
        f'<div><p class="cap">{w["zoom"]}</p>{zoom}</div>'
        "</div></div>"
    )


# id: (drawing, width, height) at its real size
DRAWINGS = [
    ("float", d_float, 640, 680),
    ("focus", d_focus, 410, 262),
    ("cursor", d_cursor, 410, 174),
    ("buttons", d_buttons, 410, 167),
    ("lines", d_lines, 410, 470),
    ("switch", d_switch, 410, 360),
]

TITLES = {
    "float": "Pick 1: popups in Dark lighter than what they float over",
    "focus": "Pick 2: the ring that shows where the keyboard is",
    "cursor": "Pick 3: the arrow over controls, the hand on links",
    "buttons": "Pick 4: one labelled button that answers a press",
    "lines": "Pick 5: half-point, see-through lines",
    "switch": "Pick 6: an off switch shows its shape",
}


def drawing(name, after, lang):
    fn, w, h = next((d, w, h) for n, d, w, h in DRAWINGS if n == name)
    return f'<div class="mock" style="width:{w}px">{fn(after, WORDS[lang])}</div>'


# ---- drawings.html ----


def write_drawings():
    parts = []
    for name, _, w, h in DRAWINGS:
        for state in ("before", "after"):
            parts.append(
                f'<div class="dwg" id="{name}-{state}"><p>{name}-{state}: {TITLES[name]}, {state} (made-up data)</p>'
                f"{drawing(name, state == 'after', 'en')}</div>"
            )
    doc = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Sandhill beside the Apple theme: drawings</title>
<!-- The drawings of docs/design/done/look-shadcn-compare-plan.md, made by build.py
     from the same mockups as the Live page beside it. Each is at its real
     size, Interface size 14, Glass off: dark on .sh, light under
     [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see one
     drawing alone (how the PNGs beside it are made). Made-up data. -->
<style>
  html, body {{ margin: 0; }}
  body {{ padding: 16px; font: 13px -apple-system, sans-serif; background: #0F0F0F; color: #999; }}
  [data-gx-theme=light] body {{ background: #ECECEC; }}
  .dwg {{ margin: 0 0 40px; }}
  .dwg > p {{ margin: 0 0 8px; }}
  .one .dwg {{ display: none; margin: 0; }}
  .one .dwg.shown {{ display: block; }}
  .one .dwg > p {{ display: none; }}
{CSS}
</style>
</head>
<body>
{symbols()}
{"".join(parts)}
<script>
  var m = /^#(.+)-(light|dark)$/.exec(location.hash);
  if (m) {{
    if (m[2] === 'light') document.documentElement.setAttribute('data-gx-theme', 'light');
    document.body.classList.add('one');
    var el = document.getElementById(m[1]);
    if (el) {{
      el.classList.add('shown');
      var r = el.querySelector('.mock').getBoundingClientRect();
      document.body.setAttribute('data-size', Math.ceil(r.width) + 'x' + Math.ceil(r.height));
    }}
  }}
</script>
</body>
</html>
"""
    open(os.path.join(HERE, "drawings.html"), "w", encoding="utf-8").write(doc)


# ---- The Live page, in Chinese ----

PICKS = [
    {
        "name": "float", "tag": "Q960",
        "h": "1. 暗色下，弹出菜单比下面的面板还暗",
        "why": "暗色模式里，所有菜单、弹出框、卡片和提示都是 #1C1C1C。11 月 29 日中间一栏换成 Finder 的颜色以后，编辑区是 #1E1E1E，右栏（关掉玻璃时）是 #383838（从 12 月 7 日的真实截图里量的），所以菜单比两边都暗，看起来像一个洞。11 月 26 日问题 8 已经定过“浮起来的东西比面板亮一级”，后来面板变了，这条又不成立了。",
        "change": "暗色下的浮层改成 <b>#2C2C2C</b>（Apple 主题的弹出框颜色 #2C2C2E，去掉一点点蓝）。亮色不变，还是白色。边线、圆角、阴影都不变。",
        "facts": [("比编辑区", "亮一级"), ("灰字对比", "5.5:1"), ("亮色", "不变")],
        "note": "盖在关掉玻璃的侧栏上时，菜单仍然暗一点点，靠边线和阴影分开，和 Mac 自己的菜单一样。快捷键（⌘O 这种淡字）会再淡一点（2.0:1 变 1.7:1）；如果看不清，可以换成灰字的颜色。",
        "against": "改的是 look.md 里写的数字 #1C1C1C；那条规矩本身（“暗色下比面板亮一级”）保留，而且重新成立。",
        "q": "第 1 项：暗色下的弹出层改成比编辑区亮一级（#2C2C2C）？",
    },
    {
        "name": "focus", "tag": "Q961",
        "h": "2. 看得出键盘在哪儿",
        "why": "在文字框里打字时，除了闪烁的光标什么都不显示：nsh 把 Mac 自带的聚焦框关掉了，Sandhill 自己也没画。按 Tab 走到带字的按钮上，也看不出来。现在只有图标按钮会显示一圈 2 点粗的深蓝线。",
        "change": "凡是键盘所在的地方，都画同一个框，照 Mac 的样子：<b>3 点宽，紧贴在边外，跟着圆角走，用主题色：亮色 50%、暗色 70%</b>（在所有底色上都不低于 3:1）。文字框在打字时显示；按钮、标签和图标按钮在用 Tab 走到时显示，鼠标点击时不显示。发消息的框、Console 和代码编辑器不加，那里本来就一直在打字。",
        "facts": [("宽度", "3 点"), ("对比", "≥ 3:1"), ("只改样式", "不用补丁")],
        "note": "图标按钮现在那圈 2 点的实线，也换成这一种，全 App 只有一种聚焦框。",
        "against": "没有和已定的规矩冲突：look.md 只说键盘走到的按钮“显示主题色的框”，文字框是新加的。",
        "q": "第 2 项：文字框和按钮显示键盘所在的那一圈框？",
    },
    {
        "name": "cursor", "tag": "Q962",
        "h": "3. 指着按钮是箭头，只有链接才是小手",
        "why": "现在指着任何按钮、标签、菜单行、列表行、勾选框和开关，鼠标都会变成小手（代码里 144 处，67 个文件）。这是网页的习惯：Finder、Mail、Xcode、系统设置指着按钮都还是箭头，小手只表示“这是链接”。",
        "change": "按钮、标签、菜单等控件上保持<b>箭头</b>；<b>小手只留给链接</b>（Markdown、Help、AI 回复里的链接，以及少数打开网页的地方）。按钮被指着时照样有那层浅灰，能看出可以点。",
        "facts": [("要改的地方", "144 处"), ("链接", "照旧是小手")],
        "note": "",
        "against": "没有冲突：已定的规矩里没有提到鼠标形状（只有图片窗口用普通箭头，这项和它一致）。",
        "q": "第 3 项：控件上用箭头，只有链接用小手？",
    },
    {
        "name": "buttons", "tag": "Q963",
        "h": "4. 一种带字的按钮，按下去有反应",
        "why": "现在有两种普通按钮：主窗口里的（卡片、提示、行内提问）只有一圈边、没有底色；Welcome 和 Guide 里的有浅灰底和边。主窗口的按钮和红色按钮按下去什么变化都没有；Welcome 的变淡到 80%。",
        "change": "到处都用 Welcome 那种有底色的普通按钮（#F5F5F5 / #262626 加边）。鼠标指着：加 8% 的灰。<b>按下：普通按钮加 14% 的灰（和图标按钮按下一样）；主按钮从 90% 变成 80%（和 Welcome 现在一样）；红色按钮变深，指着加 8% 的黑、按下加 16% 的黑</b>，这样白字一直有 5.6:1 以上（现在红按钮指着时淡到 90%，白字只剩 4.3:1，低于 look.md 定的 4.5:1）。按钮不缩小：Apple 主题里缩到 97% 来自它的基础主题和 iPhone 那一边，Mac 自己的按钮按下是变暗，大小不变。",
        "facts": [("按钮样子", "一种"), ("按下", "有反应"), ("红按钮白字", "≥ 5.6:1")],
        "note": "",
        "against": "和 consistency.html 里“普通按钮只有一圈边”那句冲突。CLAUDE.md 里“用 Sandhill 的 Button”那条不变：两个按钮函数还在，只是长得一样。",
        "q": "第 4 项：带字的按钮统一成有底色的样子，按下有反应？",
    },
    {
        "name": "lines", "tag": "Q964",
        "h": "5. 半点粗、半透明的细线",
        "why": "现在的线是 1 点粗、不透明：亮色 #E5E5E5，在白底上只有 1.26:1；暗色 #262626，在编辑区上几乎看不见（1.10:1），在侧栏（#383838）上反而比底色暗，像刻进去的一道沟。",
        "change": "线改成<b>半点粗</b>（Retina 屏上正好一个像素）而且<b>半透明</b>：亮色是 29% 的灰，暗色是 60% 的灰（Apple 主题的分隔线去掉一点蓝）。结果：白底上 #C6C6C6（1.7:1），暗色编辑区上 #3E3E3E（1.6:1），侧栏上 #494949（1.3:1）。暗色下线永远比底色亮，不再像沟。设置分组的边、菜单分隔线、文字框和按钮的边、浮层的边都用它。",
        "facts": [("粗细", "0.5 点"), ("暗色", "不再像沟"), ("要改的地方", "约 110 处")],
        "note": "",
        "against": "和 look.md 的两句冲突：菜单里“组之间一条 1 点的线”会变成半点；“中性颜色用 Kit 的默认值”那句里，线不再是 Kit 的颜色。",
        "q": "第 5 项：线改成半点粗、半透明？",
    },
    {
        "name": "switch", "tag": "Q965",
        "h": "6. 关着的开关看得出形状",
        "why": "暗色下，关着的开关的槽（#262626，80%）和页面几乎一样（1.07:1），只剩一个白点；亮色下，白色圆钮放在关着的浅灰槽（#E5E5E5）上只有 1.26:1，圆钮几乎看不见。另外，免疫荧光 Guide 自己画了第二种开关（26 × 15，圆钮在暗色下也是白的）。",
        "change": "关着的槽改成 12% 的灰（和细进度条的槽一样：暗色页面上是 #383838，1.4:1）；圆钮加上和选中标签、See-through 滑块圆钮一样的那层浅影子。大小和颜色不变，暗色下打开时的深蓝圆钮也不变（暗色的主题色是浅蓝，白钮在上面只有 2.3:1，深蓝钮是 6.4:1）。免疫荧光 Guide 的开关也换成这一种。",
        "facts": [("暗色", "槽看得见"), ("两种开关", "变成一种"), ("大小", "不变")],
        "note": "",
        "against": "没有冲突：开关是从 Kit 搬过来的小开关，没有定过样子。",
        "q": "第 6 项：关着的开关加深槽、圆钮加浅影子？",
    },
]


def chips(facts):
    return '<div class="gx-chips">' + "".join(f'<span class="gx-chip">{k} <b>{v}</b></span>' for k, v in facts) + "</div>"


def write_page():
    sections = []
    for p in PICKS:
        note = f'<p class="why">{p["note"]}</p>' if p["note"] else ""
        sections.append(f"""
  <h2>{p["h"]}</h2>
  <p class="why"><b>现在：</b>{p["why"]}</p>
  <p class="why"><b>改成：</b>{p["change"]}</p>
  {chips(p["facts"])}
  <gx-wide{"" if p["name"] == "float" else ' size="full"'}><div class="gx-grid" style="--gx-grid-min:{760 if p["name"] == "float" else 440}px">
    <div class="gx-card" data-question="{p["tag"]}" data-choice="skip"><h3>现在</h3><div class="gx-frame">{drawing(p["name"], False, "zh")}</div></div>
    <div class="gx-card" data-question="{p["tag"]}" data-choice="adopt"><h3>改后</h3><div class="gx-frame">{drawing(p["name"], True, "zh")}</div></div>
  </div></gx-wide>
  {note}
  <gx-question tag="{p["tag"]}" title="{p["q"]}">
    <p>{p["against"]}</p>
    <gx-choice value="skip">不采用：保持现在</gx-choice>
    <gx-choice value="adopt" recommended>采用：改成“改后”</gx-choice>
  </gx-question>""")
    page = f"""<!doctype html>
<html lang="zh">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>Sandhill 外观：从 Apple 主题里挑的 6 处改动</title>
<!-- Made by build.py beside this file, from the same mockups as
     drawings.html. The plan: docs/design/done/look-shadcn-compare-plan.md. -->
<style>
  .why {{ margin: 6px 0; font-size: 14px; line-height: 1.6; }}
  .mock {{ margin: 0; }}
  .gx-card h3 {{ margin: 0 0 8px; }}
{CSS}
</style>
</head>
<body>
{symbols()}
<gx-questions submit="发给 Claude">
  <header>
    <span class="gx-eyebrow">Sandhill · 外观对照 · 只是设计稿</span>
    <h1>从 shadcn-nsh 的 Apple 主题里挑出的 6 处改动</h1>
    <p class="gx-lede">shadcn-nsh 的控件是给 nsh 的 JavaScript 用的，Sandhill 用不了；能借的是它 Apple 主题里的数字和做法。我逐项对比了圆角、细线、标签、按钮、文字框、菜单、开关、滑块、动画和疏密，下面是看得出差别、值得改的 6 处，按好处从大到小排。每项都是“现在”和“改后”，亮色暗色用右上角的开关切换。</p>
    {chips([("改动", "6 处"), ("代码改动", "无"), ("和已定规矩冲突", "3 处")])}
  </header>
  <div class="gx-callout"><b>不改的地方：</b>圆角（6 和 12 已经和它一样）、标签的轨道（只差几级灰）、按钮大小和指着时的灰度、动画（你定的是快、小、不弹；它的弹簧更慢还会弹一下）、进度条和转圈（昨天刚定）、字号、疏密、菜单做成毛玻璃（它自己也把菜单做到 88% 不透明，几乎看不出来）。理由都写在计划里：docs/design/done/look-shadcn-compare-plan.md。画的“现在”都是照 look.rs 的数值画的，不是截图：这次只做设计，没有编译测试用的 Sandhill，而且屏幕锁着。</div>
{"".join(sections)}
  <h2>这一组</h2>
  <p class="why">上面选了“采用”的几项，按 1 到 6 的顺序一项一步做：每步单独提交，亮色暗色都用检查工具截图看过，同时把 look.md 里对应的那几句改掉。</p>
  <gx-question tag="Q966" title="批准上面选“采用”的几项，按顺序做？">
    <gx-choice value="approve" recommended>批准，按 1 到 6 的顺序做<small>每项一步，单独提交</small></gx-choice>
    <gx-choice value="wait">先不做<small>只留下这份对照</small></gx-choice>
  </gx-question>
</gx-questions>
</body>
</html>
"""
    open(os.path.join(HERE, "look-shadcn-compare-page.html"), "w", encoding="utf-8").write(page)


# ---- PNGs ----


def write_pngs():
    chrome = os.environ.get("CHROME")
    profiles = os.environ.get("PROFILES")
    if not chrome or not profiles:
        sys.exit("--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)")
    url = "file://" + os.path.join(HERE, "drawings.html")
    flags = ["--headless", "--disable-gpu", "--hide-scrollbars", "--use-mock-keychain", "--password-store=basic"]
    for name, _, w, h in DRAWINGS:
        for state in ("before", "after"):
            for theme in ("light", "dark"):
                one = f"{name}-{state}-{theme}"
                profile = os.path.join(profiles, one)
                os.makedirs(profile)
                dom = subprocess.run(
                    [chrome, *flags, f"--user-data-dir={profile}-size", f"--window-size={w + 32},{h + 32}",
                     "--dump-dom", f"{url}#{one}"],
                    check=True, capture_output=True, text=True, timeout=60,
                ).stdout
                mw, mh = map(int, re.search(r'data-size="(\d+)x(\d+)"', dom).groups())
                out = os.path.join(HERE, f"{one}.png")
                subprocess.run(
                    [chrome, *flags, f"--user-data-dir={profile}", "--force-device-scale-factor=2",
                     f"--window-size={mw + 32},{mh + 32}", f"--screenshot={out}", f"{url}#{one}"],
                    check=True, capture_output=True, timeout=60,
                )
                print(out, f"{mw}x{mh}")


if __name__ == "__main__":
    write_drawings()
    write_page()
    if "--png" in sys.argv:
        write_pngs()
