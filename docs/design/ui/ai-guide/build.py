"""Drawings for docs/design/ai-guide-plan.md (the AI and the Guide together).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  quarter pixels to the point, so the page for Juanjose stays under Ghostex's
  size limit), made by a headless Chromium named in the CHROME environment
  variable (started with a fresh profile folder under PROFILES, a mock
  keychain and the basic password store).

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build.py

The window, the Guide and the AI tab are drawn as the built ones are in
docs/design/ui/guide-side-columns/drawings.html and
docs/design/ui/western-qpcr/build.py (app/src/look.rs at Interface size 14,
Glass off, with the look changes of 2026-12-08 and the conversation's cards
on the floating surface, 2026-12-13); the Quarto page as in
docs/design/ui/quarto-page/quarto-page.html. The message box is the built
one (chips, the text, then +, the mode, Console, the context ring, the model
and send). Every word inside a mockup is one Sandhill would show. The data is
made up, on a human study: LNCaP cells given Vehicle or R1881 (an androgen),
three samples each, one of each prepared on each of three days.

What is new here, and so not in the app yet: the Ask AI entries, the Guide
chip, the suggestion card, the run card, the history lines, the "From the
Guide" chunk and Add to Report.
"""
import math
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')

src = open(os.path.join(UI, 'guide-side-columns', 'drawings.html'), encoding='utf-8').read()
BASE_CSS = src[src.find('<style>') + 7: src.find('</style>')]
BASE_CSS = BASE_CSS[:BASE_CSS.find('/* Option 1')]
SYMS = dict(re.findall(r'<symbol id="i-([^"]+)"(.*?</symbol>)', src, flags=re.S))


def icon_file(folder, name):
    s = open(os.path.join(UI, 'icons', folder, name + '.svg'), encoding='utf-8').read()
    inner = s[s.find('>') + 1: s.rfind('</svg>')]
    return ' viewBox="0 0 16 16">' + inner + '</symbol>'


for n in ['close', 'check', 'sparkle.ai', 'edit.copy', 'edit.undo', 'refresh', 'run', 'doc.save', 'editor.wrap', 'more', 'outline',
          'chevron.down', 'chevron.right', 'history', 'edit.compose']:
    SYMS.setdefault(n, icon_file('system', n))
SYMS['codex'] = icon_file('agents', 'codex')
SYMS['quarto-dark'] = icon_file('bio', 'quarto')
SYMS['quarto-light'] = icon_file('bio', 'quarto.light').replace('file-quarto-cut', 'file-quarto-cut-l')


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


QMD = f'<span class="twin">{ic("quarto-dark", "dk")}{ic("quarto-light", "lt")}</span>'

CSS = BASE_CSS + r'''
  /* ---- The look changes of 2026-12-08 (look.rs: LINE_A, HAIRLINE, PLAIN_FILL, float) ---- */
  .sh { --hair: rgba(84,84,84,.6); --btn: #3A3A3A; --float: #2C2C2C; --ink3: rgba(250,250,250,.03); --tint: rgba(141,172,213,.20);
    --sel: rgba(141,172,213,.38); --chunk: #262626; --add: #4ADE80; --del: #F87171; --waitc: #F59E0B;
    --k: #fc5fa3; --st: #fc6a5d; --nu: #d0bf69; --cm: #6c7986; --fn: #67b7a4; --op: #dddddf; --hd: #ffffff; --mkc: #92a1b1; --ar: #41a1c0; }
  [data-gx-theme=light] .sh { --hair: rgba(60,60,60,.29); --btn: #F5F5F5; --float: #FFFFFF; --ink3: rgba(10,10,10,.03); --tint: rgba(20,40,68,.10);
    --sel: rgba(20,40,68,.20); --chunk: #F5F5F5; --add: #16A34A; --del: #DC2626; --waitc: #F59E0B;
    --k: #9b2393; --st: #c41a16; --nu: #1c00cf; --cm: #5d6c79; --fn: #326d74; --op: #262626; --hd: #000000; --mkc: #4a5560; --ar: #0f68a0; }
  .btn { border: .5px solid var(--hair); gap: 4px; }
  .btn.pri { border-color: var(--acc); }
  .btn.c25 { height: 25px; padding: 0 12px; }
  .btn svg.ic { width: 12px; height: 12px; color: var(--mu); }
  .ttab .x { color: var(--mu); margin-left: 2px; }
  .ring.faint { opacity: .5; }
  .twin { display: inline-flex; } .twin .lt { display: none !important; }
  [data-gx-theme=light] .twin .dk { display: none !important; } [data-gx-theme=light] .twin .lt { display: block !important; }
  .cbox { border: .5px solid var(--hair); }
  .tile { border: .5px solid var(--hair); }
  .fr { border: .5px solid var(--hair); background: #fff; }

  /* ---- The Guide's step with its 30% notes column (guide-side-columns, as built) ---- */
  .step { display: flex; gap: 12px; align-items: flex-start; }
  .step > .main { flex: 1 1 0; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .step > .notes { flex: none; width: 241px; padding-top: 2px; }
  .gtrow { display: flex; align-items: center; gap: 8px; }
  .ck.one { align-items: center; }
  .ck.one > span.t { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; flex: 1 1 auto; }
  .ck.one > span:first-child { margin-top: 0; }
  .mini { border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; font-variant-numeric: tabular-nums; }
  .mini .tr { height: 22px; display: flex; align-items: center; padding: 0 8px; white-space: nowrap; }
  .mini .tr.h { color: var(--mu); background: var(--ink6); }
  .mini .tr + .tr { border-top: 1px solid var(--line); }
  .mini .tr > span { flex: none; overflow: hidden; text-overflow: ellipsis; }
  .mini .tr > span.r { text-align: right; }
  .mini i.g { font-style: italic; }
  .tri { display: inline-block; width: 0; height: 0; border-left: 4.5px solid transparent; border-right: 4.5px solid transparent; vertical-align: 1px; margin-right: 6px; }
  .tri.up { border-bottom: 7px solid #E41A1C; } .tri.down { border-top: 7px solid #1F78B4; }
  .sigrow { display: flex; align-items: center; gap: 8px; }

  /* ---- New: Ask AI (the sparkle.ai icon, as on a notebook cell's toolbar) ---- */
  .aib { width: 19px; height: 19px; border-radius: 6px; display: inline-flex; align-items: center; justify-content: center; color: var(--mu); flex: none; }
  .aib svg.ic { width: 12px; height: 12px; }
  .aib.hov { background: var(--ink8); color: var(--text); }
  .cname { position: relative; }
  .tip { position: absolute; z-index: 4; top: 23px; left: 50%; margin-left: 8px; height: 22px; padding: 0 8px; display: flex; align-items: center; border-radius: 6px; white-space: nowrap;
    background: var(--float); border: .5px solid var(--hair); box-shadow: 0 4px 14px rgba(0,0,0,.18); font-size: 12px; color: var(--text); }
  .srow .sg { display: flex; align-items: center; gap: 4px; color: var(--text); }
  .srow .sg svg.ic { width: 12px; height: 12px; color: var(--mu); }

  /* ---- New: the card at the top of a step, and the same card in the conversation.
     The floating surface: white or #2C2C2C, a hairline edge, 12 corners, one soft shadow. ---- */
  .gcard { background: var(--float); border: .5px solid var(--hair); border-radius: 12px; box-shadow: 0 6px 18px rgba(0,0,0,.13), 0 1px 3px rgba(0,0,0,.10);
    padding: 12px; display: flex; flex-direction: column; gap: 8px; font-size: 13px; line-height: 18px; color: var(--text); }
  .gcard .hd { display: flex; align-items: center; gap: 6px; }
  .gcard .hd .when { color: var(--mu); font-size: 12px; }
  .gcard .ttl { font-weight: 600; }
  .gcard .why { color: var(--gmu); font-size: 12px; line-height: 16px; }
  .chg { display: grid; grid-template-columns: max-content 1fr; gap: 3px 14px; padding: 7px 10px; border-radius: 6px; background: var(--ink6); font-size: 12px; line-height: 16px; }
  .chg .l { color: var(--gmu); }
  .chg .old { color: var(--mu); } .chg .arr { color: var(--mu); padding: 0 4px; }
  .gcard .cost { color: var(--gmu); font-size: 12px; line-height: 16px; }
  .gcard .acts { display: flex; gap: 8px; align-items: center; margin-top: 2px; }
  .gcard .lnk { color: var(--acc); font-size: 13px; }
  .hist { display: flex; flex-direction: column; gap: 2px; margin-top: 8px; }
  .hist .hl { color: var(--gmu); }
  .hist .hl b { color: var(--text); font-weight: 400; }
  .hist .lnk { color: var(--acc); }

  /* ---- The conversation, as built (app/src/agents/view.rs) ---- */
  .convo { gap: 10px; }
  .convo p { line-height: 20px; }
  .convo p i { font-style: italic; }
  .me { display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .wk { gap: 4px; font-size: 13px; }
  .stp { display: flex; align-items: center; gap: 8px; font-size: 13px; line-height: 18px; padding-left: 2px; }
  .stp svg.ic { color: var(--mu); }
  .stp .d { color: var(--mu); }
  .waitl { display: flex; align-items: center; gap: 8px; font-size: 13px; padding-left: 4px; }
  .waitl i { width: 7px; height: 7px; border-radius: 50%; background: var(--waitc); display: block; }
  .note { display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 10px; border-radius: 12px; background: var(--float); border: .5px solid var(--hair); font-size: 13px; }
  .note svg.ic { color: var(--mu); }
  .tfoot { display: flex; align-items: center; gap: 8px; color: var(--mu); font-size: 12px; }
  .nxs { display: flex; flex-wrap: wrap; gap: 6px; }
  .nx { height: 22px; padding: 0 9px; border-radius: 6px; background: var(--cap); color: var(--gmu); font-size: 13px; display: inline-flex; align-items: center; white-space: nowrap; }
  .newc { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; text-align: center; padding: 0 28px; }
  .newc svg.big { width: 28px; height: 28px; }
  .newc .nm { font-size: 17px; font-weight: 600; line-height: 22px; }
  .newc .sub { font-size: 12px; color: var(--mu); }
  .newc .notice { font-size: 12px; line-height: 16px; color: var(--mu); margin-top: 14px; max-width: 340px; }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; padding: 8px 8px 0; }
  .chip { height: 20px; padding: 0 4px 0 6px; border-radius: 6px; background: var(--cap); display: inline-flex; align-items: center; gap: 4px; font-size: 12px; white-space: nowrap; }
  .chip svg.ic { width: 12px; height: 12px; color: var(--mu); }
  .chip .x svg.ic { width: 10px; height: 10px; }
  .me .chip { background: var(--ink8); padding-right: 6px; }
  .ct { min-height: 0; padding: 8px 10px 0; }
  .ct.typed { color: var(--text); line-height: 20px; }
  .ct .selx { background: var(--sel); box-decoration-break: clone; -webkit-box-decoration-break: clone; padding: 1px 0; }
  .hint { padding: 2px 10px 0; font-size: 12px; color: var(--fa); }
  .ca { padding: 6px 4px 4px; }
  .pl.model { background: none; padding: 0 4px; font-size: 13px; }
  .pl.model b { font-weight: 600; }
  .pl.model .lv { color: var(--mu); }
  .pl.model svg.ic { width: 14px; height: 14px; color: var(--text); }
  .pl.model svg.ic.s12 { width: 12px; height: 12px; color: var(--mu); }
  .send.on { background: var(--acc); color: var(--onacc); }
  .use { display: flex; align-items: center; gap: 8px; padding: 0 16px 8px; font-size: 12px; color: var(--mu); white-space: nowrap; }
  .use .ub { width: 36px; height: 4px; border-radius: 2px; background: var(--ink8); display: block; overflow: hidden; }
  .use .ub i { display: block; height: 100%; width: 69%; background: var(--mu); border-radius: 2px; }

  /* ---- The Quarto page (docs/design/ui/quarto-page): the editor's bar, the text, a chunk, its output box ---- */
  .qp { flex: 1; min-height: 0; display: flex; flex-direction: column; overflow: hidden; }
  .qbar { height: 34px; flex: none; display: flex; align-items: center; justify-content: flex-end; gap: 4px; padding: 0 8px; border-bottom: 1px solid var(--line); }
  .qbar .crumb { margin-right: auto; padding-left: 4px; font-size: 12px; color: var(--mu); display: flex; align-items: center; gap: 4px; white-space: nowrap; }
  .qbar .crumb b { color: var(--text); font-weight: 400; }
  .bb { display: inline-flex; align-items: center; gap: 4px; height: 23px; padding: 0 8px; border-radius: 6px; font-size: 13px; white-space: nowrap; flex: none; }
  .bb.off { color: var(--mu); }
  .kcap { display: inline-flex; align-items: center; gap: 4px; height: 19px; padding: 0 8px 0 6px; border-radius: 999px; background: var(--cap); font-size: 13px; white-space: nowrap; flex: none; }
  .kcap .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--ok); }
  .len { font-size: 12px; color: var(--mu); padding: 0 4px; white-space: nowrap; }
  .vd { width: 1px; height: 16px; background: var(--line); margin: 0 3px; }
  .ib.s23 { width: 23px; height: 23px; }
  .ib.on { background: var(--ink8); color: var(--text); }
  .stale { height: 28px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-bottom: 1px solid var(--line); font-size: 12px; white-space: nowrap; }
  .ed { padding: 6px 0 12px; font: 14px/20px ui-monospace, "SF Mono", SFMono-Regular, Menlo, Consolas, monospace; }
  .ed .r { display: flex; min-height: 20px; }
  .ed .ln { flex: none; width: 52px; padding-right: 12px; text-align: right; color: var(--mu); opacity: .75; }
  .ed .t { flex: 1; min-width: 0; padding-left: 6px; white-space: pre; overflow: hidden; }
  .ed .r.c .t { background: var(--chunk); }
  .ed .k { color: var(--k); } .ed .st { color: var(--st); } .ed .nu { color: var(--nu); } .ed .cm { color: var(--cm); }
  .ed .fn { color: var(--fn); } .ed .op { color: var(--op); } .ed .hd { color: var(--hd); font-weight: 700; } .ed .mk { color: var(--mkc); } .ed .ar { color: var(--ar); }
  .ob { margin: 0 8px 2px 60px; border: 1px solid var(--line); border-top: 0; border-radius: 0 0 12px 12px;
    font: 14px/1.3 -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif; }
  .rl { display: flex; align-items: center; gap: 4px 10px; min-height: 26px; padding: 4px 6px 2px 8px; color: var(--fa);
    font: 12px/1 ui-monospace, "SF Mono", SFMono-Regular, Menlo, Consolas, monospace; white-space: nowrap; }
  .rl .from { font: 12px/1 -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; color: var(--mu); margin-left: auto; display: flex; align-items: center; gap: 4px; }
  .oc { padding: 2px 12px 8px; display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .oc .plot { border-radius: 4px; overflow: hidden; display: block; background: #fff; }
  .oc .under { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--mu); }
  .abox { margin: 2px 8px 0 60px; border: .5px solid var(--hair); border-radius: 6px; overflow: hidden;
    font: 13px/1.3 -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; }
  .abox .ah { display: flex; align-items: center; gap: 8px; height: 27px; padding: 0 6px 0 8px; background: var(--chunk); }
  .abox .ah svg.ic { color: var(--mu); width: 12px; height: 12px; }
  .abox .plus { color: var(--add); } .abox .minus { color: var(--del); }

  /* A piece of the window alone (the close-ups) */
  .piece { border-radius: 12px; overflow: hidden; position: relative; display: flex; flex-direction: column; background: var(--mid); }
  .piece::after { content: ''; position: absolute; inset: 0; border-radius: 12px; box-shadow: inset 0 0 0 1px var(--wedge); pointer-events: none; z-index: 5; }
  .piece.sidebg { background: var(--side); }
'''

# ---------------------------------------------------------------- figures (made up; white, as R saves them)

V, R = '#1F77B4', '#FF7F0E'
SAMPLES = ['Vehicle_1', 'Vehicle_2', 'Vehicle_3', 'R1881_1', 'R1881_2', 'R1881_3']
COL = [V, V, V, R, R, R]
LIB = [24.1, 26.4, 22.9, 25.2, 21.0, 23.9]
FT = 'font-family="-apple-system, Helvetica, Arial, sans-serif"'


def svg(inner, w=400, h=300):
    return f'<svg class="fig" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid meet"><rect width="{w}" height="{h}" fill="#fff"/>{inner}</svg>'


def legend(y=288, x=150):
    return (f'<text x="{x - 34}" y="{y}" font-size="10" fill="#333" {FT}>Group</text>'
            f'<circle cx="{x}" cy="{y - 3}" r="4" fill="{V}"/><text x="{x + 7}" y="{y}" font-size="10" fill="#333" {FT}>Vehicle</text>'
            f'<circle cx="{x + 56}" cy="{y - 3}" r="4" fill="{R}"/><text x="{x + 63}" y="{y}" font-size="10" fill="#333" {FT}>R1881</text>')


def frame(x0, y0, x1, y1):
    return f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" fill="none" stroke="#222" stroke-width="1"/>'


def xnames(x0, x1, y):
    out = ''
    step = (x1 - x0) / 6
    for i, s in enumerate(SAMPLES):
        x = x0 + step * (i + .5)
        out += f'<text x="{x:.1f}" y="{y}" font-size="9.5" fill="#333" text-anchor="end" transform="rotate(-40 {x:.1f} {y})" {FT}>{s}</text>'
    return out


def fig_lib():
    x0, y0, x1, y1 = 62, 16, 388, 218
    out = frame(x0, y0, x1, y1)
    step = (x1 - x0) / 6
    for v in (0, 10, 20, 30):
        y = y1 - (y1 - y0) * v / 30
        out += f'<line x1="{x0 - 4}" x2="{x0}" y1="{y}" y2="{y}" stroke="#222"/><text x="{x0 - 8}" y="{y + 3.5}" font-size="10" fill="#333" text-anchor="end" {FT}>{v}</text>'
    for i, v in enumerate(LIB):
        h = (y1 - y0) * v / 30
        out += f'<rect x="{x0 + step * i + 7:.1f}" y="{y1 - h:.1f}" width="{step - 14:.1f}" height="{h:.1f}" fill="{COL[i]}" opacity=".88"/>'
    out += f'<text x="16" y="{(y0 + y1) / 2}" font-size="10" fill="#333" text-anchor="middle" transform="rotate(-90 16 {(y0 + y1) / 2})" {FT}>Reads (millions)</text>'
    return svg(out + xnames(x0, x1, 232) + legend())


def fig_box():
    x0, y0, x1, y1 = 62, 16, 388, 218
    out = frame(x0, y0, x1, y1)
    step = (x1 - x0) / 6
    sc = lambda v: y1 - (y1 - y0) * (v + 1) / 14
    for v in (0, 4, 8, 12):
        out += f'<line x1="{x0 - 4}" x2="{x0}" y1="{sc(v)}" y2="{sc(v)}" stroke="#222"/><text x="{x0 - 8}" y="{sc(v) + 3.5}" font-size="10" fill="#333" text-anchor="end" {FT}>{v}</text>'
    rnd = random.Random(4)
    for i in range(6):
        cx = x0 + step * (i + .5)
        med = 5.9 + rnd.uniform(-.2, .25)
        q1, q3 = med - 2.6, med + 2.5
        out += (f'<line x1="{cx:.1f}" x2="{cx:.1f}" y1="{sc(12.4):.1f}" y2="{sc(-.8):.1f}" stroke="#222"/>'
                f'<rect x="{cx - 13:.1f}" y="{sc(q3):.1f}" width="26" height="{sc(q1) - sc(q3):.1f}" fill="{COL[i]}" fill-opacity=".55" stroke="#222"/>'
                f'<line x1="{cx - 13:.1f}" x2="{cx + 13:.1f}" y1="{sc(med):.1f}" y2="{sc(med):.1f}" stroke="#111" stroke-width="1.6"/>')
    out += f'<text x="16" y="{(y0 + y1) / 2}" font-size="10" fill="#333" text-anchor="middle" transform="rotate(-90 16 {(y0 + y1) / 2})" {FT}>log2 counts per million</text>'
    return svg(out + xnames(x0, x1, 232) + legend())


PCA = [(-11, -1.6), (-8.6, 6.1), (-12.3, -3.4), (12.1, -3.6), (3.8, 7.0), (13.2, -1.7)]


def fig_pca():
    x0, y0, x1, y1 = 62, 16, 388, 236
    out = frame(x0, y0, x1, y1)
    sx = lambda v: x0 + (x1 - x0) * (v + 16) / 32
    sy = lambda v: y1 - (y1 - y0) * (v + 6) / 16
    for v in (-10, 0, 10):
        out += f'<line x1="{sx(v)}" x2="{sx(v)}" y1="{y1}" y2="{y1 + 4}" stroke="#222"/><text x="{sx(v)}" y="{y1 + 15}" font-size="10" fill="#333" text-anchor="middle" {FT}>{v}</text>'
    for v in (-4, 0, 4, 8):
        out += f'<line x1="{x0 - 4}" x2="{x0}" y1="{sy(v)}" y2="{sy(v)}" stroke="#222"/><text x="{x0 - 8}" y="{sy(v) + 3.5}" font-size="10" fill="#333" text-anchor="end" {FT}>{v}</text>'
    below = {'Vehicle_3', 'R1881_1'}
    for (px, py), s, c in zip(PCA, SAMPLES, COL):
        anchor = 'end' if px > 8 else 'start'
        dx = -8 if px > 8 else 8
        dy = 14 if s in below else -7
        out += f'<circle cx="{sx(px):.1f}" cy="{sy(py):.1f}" r="4.5" fill="{c}"/><text x="{sx(px) + dx:.1f}" y="{sy(py) + dy:.1f}" font-size="10" fill="#222" text-anchor="{anchor}" {FT}>{s}</text>'
    out += f'<text x="{(x0 + x1) / 2}" y="268" font-size="10" fill="#333" text-anchor="middle" {FT}>PC1 (71.2%)</text>'
    out += f'<text x="16" y="{(y0 + y1) / 2}" font-size="10" fill="#333" text-anchor="middle" transform="rotate(-90 16 {(y0 + y1) / 2})" {FT}>PC2 (14.1%)</text>'
    return svg(out + legend(290))


def ramp(t):
    # blue (low) to white to red (high)
    lo, mid, hi = (43, 108, 176), (247, 247, 247), (178, 24, 43)
    a, b, u = (lo, mid, t * 2) if t < .5 else (mid, hi, t * 2 - 1)
    return '#%02x%02x%02x' % tuple(round(a[k] + (b[k] - a[k]) * u) for k in range(3))


def fig_cor():
    x0, y0, s = 104, 14, 36
    out = ''
    for i in range(6):
        for j in range(6):
            d = math.dist(PCA[i], PCA[j])
            r = 1 - d / 27 * .12
            out += f'<rect x="{x0 + j * s}" y="{y0 + i * s}" width="{s}" height="{s}" fill="{ramp((r - .88) / .12)}"/>'
        out += f'<text x="{x0 - 6}" y="{y0 + i * s + s / 2 + 3.5}" font-size="10" fill="#333" text-anchor="end" {FT}>{SAMPLES[i]}</text>'
        x = x0 + i * s + s / 2
        out += f'<text x="{x}" y="{y0 + 6 * s + 12}" font-size="9.5" fill="#333" text-anchor="end" transform="rotate(-40 {x} {y0 + 6 * s + 12})" {FT}>{SAMPLES[i]}</text>'
    for k in range(20):
        out += f'<rect x="346" y="{40 + k * 5}" width="12" height="5" fill="{ramp(1 - k / 19)}"/>'
    out += f'<text x="346" y="32" font-size="10" fill="#333" {FT}>r</text><text x="362" y="46" font-size="10" fill="#333" {FT}>1.00</text><text x="362" y="142" font-size="10" fill="#333" {FT}>0.88</text>'
    return svg(out)


def fig_volcano(seed, up, down):
    x0, y0, x1, y1 = 56, 16, 388, 244
    rnd = random.Random(seed)
    sx = lambda v: x0 + (x1 - x0) * (v + 8) / 16
    sy = lambda v: y1 - (y1 - y0) * v / 60
    out = ''
    for _ in range(620):
        lfc = rnd.gauss(0, 1.1)
        p = min(58, abs(lfc) ** 1.7 * rnd.uniform(.3, 4.2) + rnd.uniform(0, 1))
        sig = p > 1.3 and abs(lfc) > 1
        if sig and ((lfc > 0 and rnd.random() > up) or (lfc < 0 and rnd.random() > down)):
            sig = False
            p = rnd.uniform(0, 1.2)
        c = '#E41A1C' if sig and lfc > 0 else '#1F78B4' if sig else '#9A9A9A'
        out += f'<circle cx="{sx(max(-7.6, min(7.6, lfc * 1.7))):.1f}" cy="{sy(p):.1f}" r="1.7" fill="{c}" fill-opacity=".7"/>'
    for g, lfc, p in (('KLK3', 5.0, 55), ('TMPRSS2', 3.6, 46), ('FKBP5', 4.3, 50), ('NKX3-1', 2.9, 38), ('UGT2B17', -3.4, 31)):
        out += (f'<circle cx="{sx(lfc):.1f}" cy="{sy(p):.1f}" r="2.4" fill="{"#E41A1C" if lfc > 0 else "#1F78B4"}"/>'
                f'<text x="{sx(lfc) + (5 if lfc < 4.4 else -5):.1f}" y="{sy(p) - 4:.1f}" font-size="9.5" font-style="italic" fill="#111" text-anchor="{"start" if lfc < 4.4 else "end"}" {FT}>{g}</text>')
    out += f'<line x1="{sx(-1)}" x2="{sx(-1)}" y1="{y0}" y2="{y1}" stroke="#888" stroke-dasharray="3 3"/><line x1="{sx(1)}" x2="{sx(1)}" y1="{y0}" y2="{y1}" stroke="#888" stroke-dasharray="3 3"/>'
    out += f'<line x1="{x0}" x2="{x1}" y1="{sy(1.3)}" y2="{sy(1.3)}" stroke="#888" stroke-dasharray="3 3"/>' + frame(x0, y0, x1, y1)
    for v in (-6, -3, 0, 3, 6):
        out += f'<text x="{sx(v)}" y="{y1 + 14}" font-size="10" fill="#333" text-anchor="middle" {FT}>{v}</text>'
    for v in (0, 20, 40, 60):
        out += f'<text x="{x0 - 6}" y="{sy(v) + 3.5}" font-size="10" fill="#333" text-anchor="end" {FT}>{v}</text>'
    out += f'<text x="{(x0 + x1) / 2}" y="276" font-size="10" fill="#333" text-anchor="middle" {FT}>log2 fold change (R1881 vs Vehicle)</text>'
    out += f'<text x="14" y="{(y0 + y1) / 2}" font-size="10" fill="#333" text-anchor="middle" transform="rotate(-90 14 {(y0 + y1) / 2})" {FT}>−log10 adjusted p</text>'
    return svg(out)


def fig_ma(seed, up, down):
    x0, y0, x1, y1 = 56, 16, 388, 244
    rnd = random.Random(seed)
    sx = lambda v: x0 + (x1 - x0) * v / 16
    sy = lambda v: y1 - (y1 - y0) * (v + 8) / 16
    out = ''
    for _ in range(620):
        a = min(15.5, max(.4, rnd.gauss(7.5, 3)))
        lfc = rnd.gauss(0, 1.1) * (1.9 - a / 14)
        sig = abs(lfc) > 1.4 and a > 3 and rnd.random() < (up if lfc > 0 else down)
        c = '#E41A1C' if sig and lfc > 0 else '#1F78B4' if sig else '#9A9A9A'
        out += f'<circle cx="{sx(a):.1f}" cy="{sy(max(-7.6, min(7.6, lfc * 1.5))):.1f}" r="1.7" fill="{c}" fill-opacity=".7"/>'
    out += f'<line x1="{x0}" x2="{x1}" y1="{sy(0)}" y2="{sy(0)}" stroke="#444"/>' + frame(x0, y0, x1, y1)
    for v in (0, 4, 8, 12, 16):
        out += f'<text x="{sx(v)}" y="{y1 + 14}" font-size="10" fill="#333" text-anchor="middle" {FT}>{v}</text>'
    for v in (-6, -3, 0, 3, 6):
        out += f'<text x="{x0 - 6}" y="{sy(v) + 3.5}" font-size="10" fill="#333" text-anchor="end" {FT}>{v}</text>'
    out += f'<text x="{(x0 + x1) / 2}" y="276" font-size="10" fill="#333" text-anchor="middle" {FT}>log2 mean of normalized counts</text>'
    out += f'<text x="14" y="{(y0 + y1) / 2}" font-size="10" fill="#333" text-anchor="middle" transform="rotate(-90 14 {(y0 + y1) / 2})" {FT}>log2 fold change</text>'
    return svg(out)


def fig_heat():
    """The notebook's heatmap: 87 genes by six samples, with group and day above."""
    w, h = 520, 186
    x0, y0, cw, rows, rh = 60, 46, 62, 87, 1.3
    rnd = random.Random(11)
    order = [0, 2, 1, 4, 3, 5]  # days 1 and 3 beside each other within a group, day 2 between
    out = ''
    dayc = {0: '#D9D9D9', 1: '#8C8C8C', 2: '#404040'}
    for j, s in enumerate(order):
        x = x0 + j * cw
        out += f'<rect x="{x}" y="{y0 - 22}" width="{cw - 1}" height="8" fill="{COL[s]}"/>'
        out += f'<rect x="{x}" y="{y0 - 12}" width="{cw - 1}" height="8" fill="{dayc[s % 3]}"/>'
        out += f'<text x="{x + cw / 2}" y="{y0 + rows * rh + 14:.0f}" font-size="10" fill="#333" text-anchor="middle" {FT}>{SAMPLES[s]}</text>'
    out += f'<text x="{x0 - 6}" y="{y0 - 15}" font-size="9.5" fill="#333" text-anchor="end" {FT}>group</text><text x="{x0 - 6}" y="{y0 - 5}" font-size="9.5" fill="#333" text-anchor="end" {FT}>day</text>'
    for i in range(rows):
        strength = 1.25 if i < 61 else rnd.uniform(-.5, .4)
        base = rnd.uniform(.7, 1.15) * strength
        for j, s in enumerate(order):
            z = (base if s >= 3 else -base) + rnd.gauss(0, .28)
            if s == 4:
                z *= .62
            out += f'<rect x="{x0 + j * cw}" y="{y0 + i * rh:.1f}" width="{cw - 1}" height="{rh + .2}" fill="{ramp(max(0, min(1, .5 + z / 3.2)))}"/>'
    lx = x0 + 6 * cw + 16
    for k in range(12):
        out += f'<rect x="{lx}" y="{y0 + k * 4}" width="12" height="4" fill="{ramp(1 - k / 11)}"/>'
    out += (f'<text x="{lx + 16}" y="{y0 + 8}" font-size="10" fill="#333" {FT}>1.5</text><text x="{lx + 16}" y="{y0 + 28}" font-size="10" fill="#333" {FT}>0</text>'
            f'<text x="{lx + 16}" y="{y0 + 48}" font-size="10" fill="#333" {FT}>−1.5</text><text x="{lx}" y="{y0 - 6}" font-size="10" fill="#333" {FT}>z-score</text>')
    out += (f'<rect x="{lx}" y="{y0 + 58}" width="9" height="9" fill="{V}"/><text x="{lx + 13}" y="{y0 + 66}" font-size="10" fill="#333" {FT}>Vehicle</text>'
            f'<rect x="{lx}" y="{y0 + 70}" width="9" height="9" fill="{R}"/><text x="{lx + 13}" y="{y0 + 78}" font-size="10" fill="#333" {FT}>R1881</text>')
    for k, lab in enumerate(('day 1', 'day 2', 'day 3')):
        out += f'<rect x="{lx}" y="{y0 + 88 + k * 12}" width="9" height="9" fill="{dayc[k]}"/><text x="{lx + 13}" y="{y0 + 96 + k * 12}" font-size="10" fill="#333" {FT}>{lab}</text>'
    return (f'<svg class="plot" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#fff"/>'
            f'<text x="{x0}" y="14" font-size="11" fill="#111" {FT}>Hallmark androgen response: 87 genes</text>{out}</svg>')


# ---------------------------------------------------------------- the window

W, H, SIDE_W = 1512, 945, 454
PROJECT = 'LNCaP R1881'
CODEX = ic('codex')
ASK = ic('sparkle.ai')


def titlebar(tabs):
    mid_w = W - SIDE_W
    t = ''.join(f'<span class="ttab{" on" if on else ""}">{icon}<span>{name}</span>{ic("close", "s12 x") if x else ""}</span>' for (icon, name, on, x) in tabs)
    return f'''<div class="tb">
  <div class="tbbg"><i class="md" style="width:{mid_w}px"></i><i class="sd" style="width:{SIDE_W}px"></i></div>
  <div class="lights"><i></i><i></i><i></i></div>
  <span class="tbtn" style="left:78px">{ic('layout.left', 'l16')}</span>
  <div class="tbrow" style="left:112px"><span class="cap proj">{ic('folder')}<b>{PROJECT}</b></span>{t}<span class="tplus">{ic('add', 'l12')}</span></div>
  <div class="tbright"><span class="tbtn2">{ic('layout.bottom', 'l16')}</span><span class="tbtn2">{ic('layout.right', 'l16')}</span><span class="tgap"></span><span class="tbtn2">{ic('search', 'l16')}</span><span class="tbtn2">{ic('menu', 'l16')}</span></div>
</div><div class="tbline"></div>'''


CONSOLE = f'''<div class="con"><div class="chead"><span class="ctrk"><span class="on">Console</span><span>Terminal</span><span>Jobs</span></span><span class="grow"></span><span class="kp"><span class="rdot"></span>R 4.5</span><span class="ib">{ic('pane.fold')}</span></div>
  <div class="cin"><span class="pr">&gt;</span><span class="caret"></span></div></div>'''
TABS_GUIDE = [(ic('skill'), 'Guide', True, False)]
TABS_NOTEBOOK = [(ic('skill'), 'Guide', False, False), (QMD, 'androgen-genes.qmd', True, True)]


def window(wid, body, side, tabs=TABS_GUIDE):
    return (f'<div class="sh win" id="{wid}-win" style="width:{W}px;height:{H}px">{titlebar(tabs)}'
            f'<div class="cols" style="height:{H - 39}px"><div class="mid" style="width:{W - SIDE_W}px">{body}{CONSOLE}</div>{side}</div></div>')


def piece(inner, w, h, cls=''):
    return f'<div class="sh piece {cls}" style="width:{w}px;height:{h}px">{inner}</div>'


def btn(label, cls='', icon=''):
    return f'<span class="btn {cls}">{icon}{label}</span>'


def aib(hov=False):
    return f'<span class="aib{" hov" if hov else ""}">{ASK}</span>'


# ---------------------------------------------------------------- the Guide

RAIL = [('skip', '1 Experiment design', 'Skipped: started from a count table'),
        ('ok', '2 Your samples', '6 samples · 2 conditions'),
        ('warn', '3 Quality check', '1 warning: R1881_2 sits apart'),
        ('ok', '4 Find changed genes', '742 up · 542 down'),
        ('ok', '5 Pathways', '38 up · 21 down'),
        ('', '6 Report', 'figures, tables and methods in one document')]


def rail(rows, on, extra=None):
    out = ''
    for i, (st, nm, su) in enumerate(rows):
        if st == 'skip':
            mk = '<span class="mk"><i class="ring faint"></i></span>'
        elif st == 'ok':
            mk = f'<span class="mk ok">{ic("step.done")}</span>'
        elif st == 'warn':
            mk = f'<span class="mk warn">{ic("warning")}</span>'
        elif st == 'old':
            mk = f'<span class="mk mu">{ic("refresh")}</span>'
        else:
            mk = '<span class="mk"><i class="ring"></i></span>'
        more = extra.get(i, '') if extra else ''
        out += (f'<div class="srow{" on" if i == on else ""}{" skip" if st == "skip" else ""}">{mk}<span class="tx"><span class="nm">{nm}</span>'
                f'<span class="su">{su}</span>{more}</span></div>')
    return out


def gmain(main, notes, foot):
    return f'''<div class="gmain"><div class="gscroll"><div class="gin"><div class="step"><div class="main">{main}</div><div class="notes">{notes}</div></div></div></div>
    <div class="gfoot">{foot}</div></div>'''


def guide(rail_html, gm):
    return f'''<div class="guide">
  <div class="ghead"><span class="facts">Bulk RNA-seq · human · 6 samples · on This Mac</span><span class="grow"></span><span class="gchip">{ic('table', 's12 mu')}<span>LNCaP_R1881_counts.tsv</span></span><span class="gchip">{ic('table', 's12 mu')}<span>samples.csv</span></span></div>
  <div class="gbody"><div class="rail" style="width:232px">{rail_html}</div>{gm}</div>
  </div>'''


def cell(fig, name, ask=True, hov=False, tip=''):
    a = aib(hov) if ask else ''
    return (f'<div class="cell" style="width:271px"><div class="fr">{fig}</div><div class="cname"><span>{name}</span>'
            f'<span class="btn">Options…</span>{a}{tip}</div></div>')


def ck(kind, text, ask=False, one=False):
    mark = f'<span class="ok">{ic("step.done", "s12")}</span>' if kind == 'ok' else f'<span class="warn">{ic("warning", "s12")}</span>'
    return f'<div class="ck{" one" if one else ""}">{mark}<span class="t">{text}</span>{aib() if ask else ""}</div>'


def foot_done(run='Run Again'):
    return (f'<span class="msg"><span class="ok">{ic("step.done")}</span><span>Ready to continue</span></span>'
            f'{btn("Change…")}{btn(run)}{btn("Continue", "pri")}')


def title_row(name, ask=True):
    return f'<div class="gtrow"><span class="gtitle">{name}</span><span class="grow"></span>{btn("Ask AI", "", ASK) if ask else ""}</div>'


def quality_step(ask=True, hov=False):
    tip = '<span class="tip">Ask AI About This Figure</span>' if hov else ''
    main = f'''{title_row('Quality check', ask)}
      <div class="prose">Before comparing groups, check the samples look as expected: libraries of similar size, and replicates of a group more like each other than like the other groups.</div>
      <div class="tiles"><div class="tile"><b class="warn">1</b><span>Warnings</span></div><div class="tile"><b>6</b><span>Libraries</span></div></div>
      <div class="grid" style="max-width:549px">{cell(fig_lib(), 'Library sizes', ask, hov, tip)}{cell(fig_box(), 'Count distribution', ask)}{cell(fig_pca(), 'PCA', ask)}{cell(fig_cor(), 'Sample correlation', ask)}</div>'''
    notes = f'''<div class="checks"><b>1 warning</b>
      {ck('warn', 'R1881_2 is more like the Vehicle samples than the other R1881 samples.', ask, True)}
      {ck('ok', 'Every library is at least a third of the median library.')}</div>
      <div class="look" style="margin-top:8px"><b>What to look at</b><span>in the PCA, samples of one group should sit together and apart from the other group; in the correlation, a sample that is paler than its group against its own group needs a second look.</span></div>'''
    return gmain(main, notes, foot_done())


CHANGES = [('Batch handling', 'None', 'Batch in the model'), ('Which factor identifies the batches?', 'not set', 'day')]


def chg(rows=CHANGES):
    return '<div class="chg">' + ''.join(f'<span class="l">{l}</span><span><span class="old">{a}</span><span class="arr">→</span>{b}</span>' for l, a, b in rows) + '</div>'


def suggest_card():
    return f'''<div class="gcard"><div class="hd">{CODEX}<b>Codex suggests</b><span class="grow"></span><span class="when">14:21</span></div>
      <div class="ttl">Compare R1881 with Vehicle within each day</div>
      <div class="why">On the PCA the two day-2 samples sit apart from days 1 and 3, and each day has one sample of each group.</div>
      {chg()}
      <div class="cost">This step has run. Apply changes its choices; it, Pathways and the Report will then be out of date. Nothing runs until you press Run Again.</div>
      <div class="acts">{btn('Dismiss', 'c25')}{btn('Apply', 'c25')}</div></div>'''


def run_card(in_chat=False):
    head = ('<div class="ttl">Codex wants to run Find changed genes</div>' if in_chat
            else f'<div class="hd">{CODEX}<b>Codex wants to run this step</b><span class="grow"></span><span class="when">14:31</span></div>')
    link = '<span class="grow"></span><span class="lnk">Show in Guide</span>' if in_chat else ''
    return f'''<div class="gcard">{head}
      {chg()}
      <div class="cost">On This Mac · last time 48s. Pathways and the Report will then be out of date.</div>
      <div class="acts">{btn('Run', 'c25')}{btn('Don’t Run', 'c25')}{link}</div></div>'''


TOP = [('up', 'KLK3', '31.6-fold', '2.1e-56'), ('up', 'FKBP5', '19.8-fold', '4.4e-51'), ('up', 'TMPRSS2', '12.2-fold', '8.9e-47'), ('down', 'UGT2B17', '10.5-fold', '6.0e-32')]
TOP2 = [('up', 'KLK3', '32.4-fold', '7.3e-71'), ('up', 'FKBP5', '20.1-fold', '1.8e-64'), ('up', 'TMPRSS2', '12.5-fold', '5.2e-58'), ('down', 'UGT2B17', '10.9-fold', '3.3e-41')]


def mini(rows):
    cols = [('Change', 80, ''), ('Gene', 110, ''), ('Fold change', 110, 'r'), ('Adjusted p', 110, 'r')]
    out = '<div class="tr h">' + ''.join(f'<span class="{c}" style="width:{w}px">{n}</span>' for n, w, c in cols) + '</div>'
    for ch, g, f, p in rows:
        vals = [f'<i class="tri {ch}"></i>{"Up" if ch == "up" else "Down"}', f'<i class="g">{g}</i>', f, p]
        out += '<div class="tr">' + ''.join(f'<span class="{c}" style="width:{w}px">{v}</span>' for v, (n, w, c) in zip(vals, cols)) + '</div>'
    return f'<div class="mini">{out}</div>'


def changed_step(card='', after=False, ask=True):
    up, down, total = ('918', '693', '1,611') if after else ('742', '542', '1,284')
    seed = 9 if after else 5
    dens = (.86, .8) if after else (.7, .62)
    within = ', within each day' if after else ''
    main = f'''{title_row('Find changed genes', ask)}{card}
      <div class="prose">Compares R1881 vs Vehicle{within}. {total} genes changed (adjusted p below 0.05, more than 2-fold): {up} up, {down} down.</div>
      <div class="tiles"><div class="tile"><b>{up}</b><span>Up</span></div><div class="tile"><b>{down}</b><span>Down</span></div><div class="tile"><b>17,842</b><span>Tested</span></div></div>
      <div class="grid" style="max-width:549px">{cell(fig_volcano(seed, *dens), 'Volcano', ask)}{cell(fig_ma(seed + 1, *dens), 'MA plot', ask)}</div>
      <div class="sigrow"><b>Most changed genes</b><span class="grow"></span><span class="btn">Open the Table</span></div>
      {mini(TOP2 if after else TOP)}'''
    hist = ''
    if after:
        hist = f'''<div class="hist"><b>History</b>
        <span class="hl"><b>Today 14:32</b> · Run for Codex, approved by you · 52s<br>Batch handling: None → Batch in the model (day)</span>
        <span class="hl"><b>Today 11:05</b> · Run by you · 48s</span>
        <span class="lnk">Show All</span></div>'''
    c3 = ck('ok', 'Every day has both groups, so day and group can be told apart.') if after else ''
    notes = f'''<div class="checks">
      {ck('ok', 'The counts are whole numbers.')}
      {ck('ok', 'Each group has 3 samples.')}{c3}</div>
      <div class="look" style="margin-top:8px"><b>What to look at</b><span>in the volcano, the genes far to the left or right and high up changed most; in the MA plot, the cloud should sit on the zero line.</span></div>{hist}'''
    return gmain(main, notes, foot_done())


# ---------------------------------------------------------------- the AI tab

def composer(chips='', text='', code='Console', pct=8, ready=False):
    chip_row = f'<div class="chips">{chips}</div>' if chips else ''
    if text:
        body = f'<div class="ct typed">{text}</div>'
    else:
        body = '<div class="ct">Ask Codex…</div><div class="hint">@ files and variables · # cells · / commands</div>'
    return f'''<div class="cbox">{chip_row}{body}
    <div class="ca"><span class="ib">{ic('add')}</span><span class="pl">Default</span><span class="pl">{code}</span><span class="pl"><i class="cring" style="background:conic-gradient(var(--mu) 0 {pct}%, var(--ink8) {pct}% 100%)"></i>{pct}%</span><span class="grow"></span>
      <span class="pl model">{CODEX}<b>Sol 6.2</b><span class="lv">Medium</span>{ic('chevron.down', 's12')}</span><span class="send{" on" if ready else ""}">{ic('send', 's12')}</span></div></div>
  <div class="use"><span class="ub"><i></i></span>5-hour: 69% left · resets in 2h 29m · checked 11m ago</div>'''


def chip(label, icon='skill', x=True):
    close = f'<span class="x">{ic("close")}</span>' if x else ''
    return f'<span class="chip">{ic(icon)}<span>{label}</span>{close}</span>'


def side(name, convo, comp, w=SIDE_W):
    return f'''<div class="side" style="width:{w}px"><div class="itabs"><div class="trk"><span class="on">{ic('chat', 'l16')}</span><span>{ic('viewer', 'l16')}</span><span>{ic('help', 'l16')}</span></div></div>
  <div class="ph"><span class="pn">{name}</span><span class="ib">{ic('edit.compose')}</span><span class="ib">{ic('history')}</span></div>
  {convo}
  {comp}
</div>'''


def me(text, chips=''):
    return f'<div class="me">{chips}<span>{text}</span></div>'


def worked(label, steps=None):
    if not steps:
        return f'<div class="wk">{label}{ic("chevron.right", "s12")}</div>'
    rows = ''.join(f'<div class="stp">{ic("step.done")}<span>{t}</span><span class="d">{d}</span></div>' for t, d in steps)
    return f'<div class="wk">{label}{ic("chevron.down", "s12")}</div>{rows}'


def tfoot(time, chips):
    nx = ''.join(f'<span class="nx">{c}</span>' for c in chips)
    return f'<div class="tfoot">{ic("edit.copy")}{ic("edit.compose")}<span>{time}</span></div><div class="nxs">{nx}</div>'


Q_WARN = 'Is this a problem for my analysis, and what can I do about it?'
ANSWER = f'''<p><b>R1881_2</b> and <b>Vehicle_2</b> were both prepared on day 2 (the <i>day</i> column of samples.csv), and on the PCA both sit high on PC2, apart from days 1 and 3. R1881_2’s library is ordinary: 21.0 million reads, the others 22.9 to 26.4. <i>KLK3</i>, <i>TMPRSS2</i> and <i>FKBP5</i> still rise in it, less than in the other two R1881 samples.</p>
    <p>So this looks more like a difference between days than a failed sample. The counts can’t say why day 2 differs.</p>
    <p>Find changed genes compares the groups only. Every day has one sample of each group, so it can compare R1881 with Vehicle within each day instead. I put that in the Guide as a suggestion; nothing changes until you press Apply there.</p>'''


def convo_new():
    return f'''<div class="newc">{ic('codex', 'big')}<span class="nm">Codex</span><span class="sub">Sol 6.2 · Medium</span>
    <span class="notice">Your messages, and what the AI reads of this analysis (its choices, results, tables and figures), are sent to OpenAI (Codex).</span>
    <span class="btn c25" style="margin-top:6px">Continue Without AI</span></div>'''


def convo_answer():
    return f'''<div class="convo">
    {me(Q_WARN, chip('Quality check · warning', 'warning', False))}
    {worked('Worked for 21s', [('Read the Guide: Quality check', ''), ('Read data/samples.csv', ''), ('Ran R code', '1.2s')])}
    {ANSWER}
    <div class="note">{ASK}<span>Suggested a change to Find changed genes</span><span class="grow"></span>{btn('Show in Guide')}</div>
    {tfoot('14:21', ['What would leaving R1881_2 out cost?', 'Explain PC2'])}
  </div>'''


def convo_approve():
    return f'''<div class="convo">
    <p style="color:var(--mu)">…so it can compare R1881 with Vehicle within each day instead. I put that in the Guide as a suggestion; nothing changes until you press Apply there.</p>
    {tfoot('14:21', [])}
    {me('Add day to the design and run it again', chip('Guide · Find changed genes', 'skill', False))}
    {worked('Waiting for you · 12s', [('Read the Guide: Find changed genes', '')])}
    <div class="waitl"><i></i><span>Waiting for you</span></div>
    {run_card(True)}
  </div>'''


def convo_ran():
    return f'''<div class="convo">
    {me('Add day to the design and run it again', chip('Guide · Find changed genes', 'skill', False))}
    {worked('Worked for 1m 04s', [('Read the Guide: Find changed genes', ''), ('Ran Find changed genes, approved by you', '52s')])}
    <p>Find changed genes ran with day in the model. <b>1,611 genes</b> now change between R1881 and Vehicle (adjusted p below 0.05, more than 2-fold): 918 up and 693 down. Before, it was 1,284.</p>
    <p><i>KLK3</i>, <i>FKBP5</i> and <i>TMPRSS2</i> are still the most changed. The new check passes: every day has both groups, so day and group can be told apart.</p>
    <p>Pathways and the Report are now out of date. Run Pathways again when you are ready.</p>
    {tfoot('14:33', ['Which genes are new?', 'Run Pathways again'])}
  </div>'''


def convo_notebook():
    return f'''<div class="convo">
    {me('Draw a heatmap of the Hallmark androgen response genes across the six samples', chip('Guide · Find changed genes', 'skill', False))}
    {worked('Worked for 38s', [('Read the Guide: Find changed genes', ''), ('Made notebooks/androgen-genes.qmd from Find changed genes', ''), ('Added a cell to androgen-genes.qmd', '+6'), ('Ran the cell', '2.1s')])}
    <p>The Guide has no step for this, so I made a notebook beside it: <b>androgen-genes.qmd</b>. It starts from the normalized counts Find changed genes saved and changes nothing in the Guide.</p>
    <p>87 of the 101 Hallmark androgen response genes are in your table; 61 of them are higher with R1881 on all three days. R1881_2 shows the same genes, more weakly.</p>
    <p>Press Add to Report… under the figure if you want it in the report.</p>
    {tfoot('14:41', ['Label the ten strongest genes', 'Do the same for the down genes'])}
  </div>'''


# ---------------------------------------------------------------- the notebook

def code_line(n, html, chunk=False):
    return f'<div class="r{" c" if chunk else ""}"><span class="ln">{n}</span><span class="t">{html}</span></div>'


def notebook(scroll=0):
    S = lambda s: f'<span class="st">"{s}"</span>'
    F = lambda s: f'<span class="fn">{s}</span>'
    C = lambda s: f'<span class="cm">{s}</span>'
    M = lambda s: f'<span class="mk">{s}</span>'
    arrow = '<span class="op">&lt;-</span>'
    lines1 = [
        (M('---'), False), (f'<span class="ar">title</span><span class="op">:</span> {S("Androgen response genes")}', False), (M('---'), False), ('', False),
        (M('```{r}'), True), (C('#| label: from-the-guide'), True),
        (C('# From the Guide: Find changed genes, run 2026-12-14 14:32'), True),
        (f'norm {arrow} {F("read.csv")}({S("results/counts_deseq2_normalized.csv")}, row.names = <span class="nu">1</span>)', True),
        (f'res {arrow} {F("read.csv")}({S("results/counts_deseq2_R1881_vs_Vehicle.csv")}, row.names = <span class="nu">1</span>)', True),
        (f'samples {arrow} {F("read.csv")}({S("data/samples.csv")})', True),
        (M('```'), True)]
    lines2 = [
        ('', False), (M('```{r}'), True), (C('#| label: androgen-heatmap'), True),
        (f'sets {arrow} msigdbr::{F("msigdbr")}(species = {S("Homo sapiens")}, category = {S("H")})', True),
        (f'genes {arrow} {F("intersect")}(sets$gene_symbol[sets$gs_name == {S("HALLMARK_ANDROGEN_RESPONSE")}], {F("rownames")}(norm))', True),
        (f'z {arrow} {F("t")}({F("scale")}({F("t")}({F("log2")}(norm[genes, ] + <span class="nu">1</span>))))', True),
        (f'pheatmap::{F("pheatmap")}(z, annotation_col = samples[, {F("c")}({S("group")}, {S("day")})], show_rownames = <span class="k">FALSE</span>)', True),
        (M('```'), True)]
    n = 0
    ed = ''
    for html, c in lines1:
        n += 1
        ed += code_line(n, html, c)
    ed += f'''<div class="ob"><div class="rl">{btn('Run', '', ic('run'))}<span>#1</span><span>Output [1]</span><span>0.6s</span>
      <span class="from">{ic('skill', 's12')}From the Guide · Find changed genes, run today 14:32</span></div></div>'''
    for html, c in lines2:
        n += 1
        ed += code_line(n, html, c)
    ed += f'''<div class="abox"><div class="ah">{ASK}<span>Codex changed this cell · <span class="plus">+6</span> <span class="minus">−0</span></span><span class="grow"></span>{btn('Keep', '', ic('check'))}{btn('Undo', '', ic('edit.undo'))}</div></div>
    <div class="ob"><div class="rl">{btn('Run', '', ic('run'))}<span>#2</span><span>Output [2]</span><span>2.1s</span></div>
      <div class="oc">{fig_heat()}<div class="under">{btn('Add to Report…')}<span>Made by AI code</span></div></div></div>'''
    bar = f'''<div class="qbar"><span class="crumb">notebooks{ic('chevron.right', 's12')}<b>androgen-genes.qmd</b></span>
      <span class="bb">{ic('run')}Run All</span><span class="kcap">R 4.5 · Ark<span class="dot"></span>{ic('chevron.down', 's12 mu')}</span><span class="bb off">{ic('doc.save')}Save</span>
      <span class="len">19 ln</span><span class="vd"></span><span class="ib s23">{ic('outline')}</span><span class="ib s23 on">{ic('editor.wrap')}</span><span class="ib s23">{ic('more')}</span></div>'''
    return f'<div class="qp">{bar}<div style="flex:1;min-height:0;overflow:hidden"><div class="ed" style="margin-top:-{scroll}px">{ed}</div></div></div>'


# ---------------------------------------------------------------- the drawings

def figure(fid, title, inner, caption):
    return f'<figure class="drawing" id="{fid}"><h2>{title}</h2>{inner}<figcaption>{caption}</figcaption></figure>'


def drawings():
    r_q = rail(RAIL, 2)
    r_q_sug = rail(RAIL, 2, {3: f'<span class="sg">{ASK}1 suggestion</span>'})
    r_c = rail(RAIL, 3, {3: f'<span class="sg">{ASK}1 suggestion</span>'})
    r_run = rail(RAIL, 3, {3: f'<span class="sg">{CODEX}Codex asks to run it</span>'})
    rail_after = list(RAIL)
    rail_after[3] = ('ok', '4 Find changed genes', '918 up · 693 down')
    rail_after[4] = ('old', '5 Pathways', 'Out of date: run it again')
    r_after = rail(rail_after, 3)
    warn_chip = chip('Quality check · warning', 'warning')
    guide_chip_q = chip('Guide · Quality check')
    guide_chip_c = chip('Guide · Find changed genes')
    sel = f'<span class="selx">{Q_WARN}</span>'

    side_ask = side('New conversation', convo_new(), composer(warn_chip, sel, ready=True, pct=0))
    side_answer = side('R1881_2 sits apart', convo_answer(), composer(guide_chip_q))
    side_card = side('R1881_2 sits apart', convo_answer(), composer(guide_chip_c))
    side_approve = side('R1881_2 sits apart', convo_approve(), composer(guide_chip_c, pct=11))
    side_ran = side('R1881_2 sits apart', convo_ran(), composer(guide_chip_c, pct=14))
    side_nb = side('R1881_2 sits apart', convo_notebook(), composer(guide_chip_c, code='Code File', pct=19))

    out = [
        ('ask', 'A step with Ask AI: the box is filled, nothing is sent',
         window('ask', guide(r_q, quality_step(hov=True)), side_ask),
         'New: Ask AI at the end of the step’s title line, the sparkle beside each figure’s Options… and at the end of each warning. He pressed the one on the warning: the AI tab comes forward with the chip and a ready question, selected. The notice has its new words.'),
        ('answer', 'The AI answers about that step, from its results',
         window('answer', guide(r_q_sug, quality_step()), side_answer),
         'The agent read the step through guide_state ("Read the Guide: Quality check") and answers with the step’s own numbers. Its suggestion is one line in the conversation and "1 suggestion" on the step in the list; the Guide did not move.'),
        ('card', 'The suggestion card in the Guide',
         window('card', guide(r_c, changed_step(suggest_card())), side_card),
         'The card stands at the top of the step it is for. Apply changes the choices only; Run Again stays his.'),
        ('approve', 'B: the agent asks to run a step',
         window('approve', guide(r_run, changed_step(run_card())), side_approve),
         'The same card in the conversation and in the Guide; either answers it. Nothing runs before Run.'),
        ('ran', 'B: after the run, with its history',
         window('ran', guide(r_after, changed_step(after=True)), side_ran),
         'The step ran as his own Run would. History says who asked and what changed; Pathways is out of date.'),
        ('notebook', 'B: the notebook beside the Guide',
         window('notebook', notebook(), side_nb, TABS_NOTEBOOK),
         'A Quarto document in notebooks/, in a tab beside the Guide. Its first chunk is Sandhill’s and loads the Guide’s saved results; the agent’s chunk has Keep and Undo; Add to Report is his click.'),
        # Close-ups at real size, for the page
        ('ask-step', 'Close-up: Ask AI on a step, a figure and a warning',
         piece(f'<div class="guide" style="height:100%">{quality_step(hov=True)}</div>', 826, 470),
         'The top of the open step, at real size.'),
        ('ask-box', 'Close-up: the message box after Ask AI on the warning',
         piece(side_ask, SIDE_W, 500, 'sidebg'),
         'The AI tab, at real size.'),
        ('answer-chat', 'Close-up: the answer',
         piece(side_answer, SIDE_W, 760, 'sidebg'),
         'The AI tab, at real size.'),
        ('card-step', 'Close-up: the suggestion card',
         piece(f'<div class="guide" style="height:100%">{changed_step(suggest_card())}</div>', 826, 470),
         'The top of the step, at real size.'),
        ('approve-chat', 'Close-up: the run card in the conversation',
         piece(side_approve, SIDE_W, 640, 'sidebg'),
         'The AI tab, at real size.'),
        ('approve-step', 'Close-up: the run card in the Guide',
         piece(f'<div class="guide" style="height:100%">{changed_step(run_card())}</div>', 826, 400),
         'The top of the step, at real size.'),
        ('ran-step', 'Close-up: the step after the run, with History',
         piece(f'<div class="guide" style="height:100%">{changed_step(after=True)}</div>', 826, 560),
         'The step, at real size.'),
        ('notebook-page', 'Close-up: the notebook',
         piece(notebook(), W - SIDE_W, 730),
         'The notebook, at real size.'),
    ]
    return out


def write_drawings():
    syms = '\n'.join(f'<symbol id="i-{k}"{v}' for k, v in SYMS.items())
    figs = '\n'.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>The AI and the Guide together: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for docs/design/ai-guide-plan.md. Not a Live page. Each mockup
     is at its real size, Interface size 14, Glass off: dark on .sh, light
     under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see
     one drawing alone (how the PNGs beside it are made). The data is made
     up, on a human study; build.py makes this file. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
{syms}
</svg>
{figs}
<script>
(function () {{
  var m = /^#(.+)-(light|dark)$/.exec(location.hash);
  var theme = m ? m[2] : (/light/.test(location.hash) ? 'light' : 'dark');
  if (theme === 'light') document.documentElement.setAttribute('data-gx-theme', 'light');
  if (m) {{
    document.body.classList.add('solo');
    document.querySelectorAll('figure.drawing').forEach(function (f) {{ if (f.id !== m[1]) f.remove(); }});
    var f = document.querySelector('figure.drawing');
    if (f) {{
      f.style.width = 'max-content';
      document.body.setAttribute('data-size', Math.ceil(f.getBoundingClientRect().width) + 'x' + Math.ceil(f.getBoundingClientRect().height));
    }}
  }}
}})();
</script>
</body>
</html>
'''
    out = os.path.join(HERE, 'drawings.html')
    open(out, 'w', encoding='utf-8').write(doc)
    print('wrote', out, len(doc))


def write_pngs(only=None):
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'drawings.html')
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic']
    for fid, _, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1600,1200', '--virtual-time-budget=2000',
                                  '--dump-dom', f'{url}#{one}'], check=True, capture_output=True, text=True, timeout=90).stdout
            mw, mh = map(int, re.search(r'data-size="(\d+)x(\d+)"', dom).groups())
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only)
