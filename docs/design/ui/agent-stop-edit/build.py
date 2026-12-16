"""Drawings for docs/design/agent-stop-edit-plan.md (after Stop, take the
turn back, edit the message and send it again; edit an earlier message).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  quarter pixels to the point), made by a headless Chromium named in the
  CHROME environment variable (a fresh profile folder under PROFILES, a mock
  keychain and the basic password store).

Run it with a plain interpreter: /usr/bin/python3 -I build.py [--png [ids…]]

The AI pane is drawn as now/ shows it (pictures of a test app with a Codex
stand-in on 2026-12-16): the title row, your message in its bubble,
"Stopped after 12s", the reply, the file card with Review, copy, Send to
Message Box and the time, and the message box. The theme's colours and the
icons come from docs/design/ui/ai-guide/build.py. The conversation is about
GEO's GSE52778 (human airway smooth muscle cells); its numbers are the
Guide's own for those eight samples.
"""
import importlib.util
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')

_spec = importlib.util.spec_from_file_location('aiguide_build', os.path.join(UI, 'ai-guide', 'build.py'))
base = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(base)
ic = base.ic
for folder, name in [('agents', 'claude'), ('system', 'stop'), ('system', 'arrow.up'), ('system', 'settings'),
                     ('system', 'terminal'), ('system', 'edit.rename'), ('system', 'git.branch')]:
    base.SYMS.setdefault(name, base.icon_file(folder, name))

PANE_W, PANE_H = 450, 980

CSS = base.CSS + r'''
  /* ---- The AI pane, as now/ pictures it ---- */
  .pane { width: 450px; display: flex; flex-direction: column; background: #242424; color: var(--text); font-size: 14px; line-height: 20px; overflow: hidden; border-radius: 10px; }
  [data-gx-theme=light] .pane { background: #EEEEEE; }
  .pane .ttl { display: flex; align-items: center; gap: 14px; padding: 10px 20px 10px 20px; border-bottom: 1px solid var(--line); }
  .pane .ttl .nm { flex: 1; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pane .ttl svg.ic { width: 15px; height: 15px; color: var(--mu); }
  .pane .cv { flex: 1; display: flex; flex-direction: column; gap: 12px; padding: 14px 20px; overflow: hidden; }
  .pane .pm { align-self: flex-end; max-width: 86%; display: flex; flex-direction: column; align-items: flex-end; gap: 6px; position: relative; }
  .pane .pm .pb { background: #333333; border-radius: 12px; padding: 8px 12px; white-space: normal; }
  [data-gx-theme=light] .pane .pm .pb { background: #DCDCDC; }
  .pane .pm.gone .pb { opacity: .45; }
  .pane .pm .pe { display: inline-flex; align-items: center; gap: 5px; height: 24px; padding: 0 9px; border-radius: 7px;
    background: var(--btn); border: .5px solid var(--hair); white-space: nowrap; font-size: 13px; }
  .pane .pm .pe svg.ic { width: 12px; height: 12px; }
  .pane .wk { color: var(--mu); display: flex; align-items: center; gap: 4px; font-size: 13px; }
  .pane .wk svg.ic { width: 11px; height: 11px; }
  .pane .rp { line-height: 21px; }
  .pane .rp.cut::after { content: '…'; color: var(--mu); }
  .pane .fc { border: .5px solid var(--hair); border-radius: 12px; }
  .pane .fc .h { display: flex; align-items: center; padding: 6px 8px 6px 12px; color: var(--mu); border-bottom: .5px solid var(--hair); font-size: 13px; }
  .pane .fc .h .grow { flex: 1; }
  .pane .fc .r { display: flex; align-items: center; gap: 8px; padding: 7px 12px; font-size: 13px; }
  .pane .fc .r .grow { flex: 1; }
  .pane .fc .r .a { color: var(--add); } .pane .fc .r .d { color: var(--del); }
  .pane .ft { display: flex; align-items: center; gap: 12px; color: var(--mu); font-size: 13px; }
  .pane .ft svg.ic { width: 14px; height: 14px; }
  .pane .btn { height: 24px; font-size: 13px; }
  .pane .btn.red { background: #DC2626; color: #FFFFFF; border-color: #DC2626; }
  .sh .pane .btn.red { background: #EF4444; border-color: #EF4444; }
  [data-gx-theme=light] .sh .pane .btn.red { background: #DC2626; border-color: #DC2626; }
  .pane .act { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .pane .act .w { color: var(--mu); font-size: 13px; margin-right: 2px; }
  .pane .ask { display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; border-radius: 12px; background: var(--ink6); }
  .pane .ask .q { font-weight: 600; }
  .pane .ask .l { color: var(--mu); font-size: 13px; line-height: 18px; }
  .pane .ask .tk { display: flex; align-items: flex-start; gap: 8px; font-size: 13px; line-height: 18px; }
  .pane .ask .tk i { width: 14px; height: 14px; border-radius: 4px; flex: none; margin-top: 2px; background: var(--acc); color: var(--onacc); display: inline-flex; align-items: center; justify-content: center; }
  .pane .ask .tk i svg.ic { width: 10px; height: 10px; }
  .pane .ask .tk i.off { background: none; border: 1px solid var(--hair); }
  .pane .ask .bs { display: flex; gap: 8px; justify-content: flex-end; }
  .pane .gone-line { display: flex; align-items: center; gap: 8px; color: var(--mu); font-size: 13px; line-height: 18px; }
  .pane .gone-line svg.ic { width: 13px; height: 13px; flex: none; }
  .pane .gone-line .lnk { color: var(--acc); white-space: nowrap; }
  .pane .pmenu { position: absolute; z-index: 5; right: 0; top: calc(100% + 4px); width: 290px; background: var(--float); border: .5px solid var(--hair); border-radius: 10px;
    box-shadow: 0 8px 24px rgba(0,0,0,.22), 0 1px 3px rgba(0,0,0,.12); padding: 5px; display: flex; flex-direction: column; font-size: 13px; line-height: 18px; }
  .pane .pmenu .mi { display: flex; gap: 8px; padding: 5px 8px; border-radius: 6px; align-items: flex-start; }
  .pane .pmenu .mi svg.ic { width: 13px; height: 13px; flex: none; margin-top: 2px; color: var(--mu); }
  .pane .pmenu .mi .t { display: flex; flex-direction: column; }
  .pane .pmenu .mi .t .f { color: var(--mu); font-size: 12px; line-height: 16px; }
  .pane .pmenu .mi.on { background: var(--tint); }
  .pane .pmenu .mi.off { color: var(--fa); }
  .pane .pbox { margin: 0 20px 16px; border: 1px solid var(--hair); border-radius: 14px; padding: 9px 10px 8px 12px; display: flex; flex-direction: column; gap: 6px; }
  .pane .pbox .tx { font-size: 15px; line-height: 21px; }
  .pane .pbox .tx.ph { color: var(--mu); }
  .pane .pbox .tx .caret { display: inline-block; width: 1.5px; height: 17px; background: var(--acc); vertical-align: -3px; margin-left: 1px; }
  .pane .pbox .hint { color: var(--fa); font-size: 13px; border: 0; padding: 0; margin: 0; }
  .pane .pbox .tx { border: 0; padding: 0; margin: 0; }
  .pane .pbox .row { display: flex; align-items: center; gap: 6px; }
  .pane .pbox .row .grow { flex: 1; }
  .pane .pbox .pl { height: 22px; padding: 0 8px; border-radius: 7px; background: var(--ink8); display: inline-flex; align-items: center; gap: 5px; font-size: 13px; color: var(--mu); }
  .pane .pbox .pl b { color: var(--text); font-weight: 600; }
  .pane .pbox .pl svg.ic { width: 13px; height: 13px; color: var(--text); }
  .pane .pbox .sd { width: 26px; height: 26px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; background: var(--ink8); color: var(--mu); }
  .pane .pbox .sd.on { background: var(--acc); color: var(--onacc); }
  .pane .pbox .sd svg.ic { width: 13px; height: 13px; }
  .piece.pp { padding: 0; background: none; }
'''

CODEX_MODEL = ('codex', 'Sol 6.2', 'Medium')
CLAUDE_MODEL = ('claude', 'Opus 5.5', 'High')

T1 = ('Read the airway counts and samples, and tell me the groups',
      'Worked for 9s',
      '8 samples from GSE52778: 4 untreated and 4 with dexamethasone, one of each in every cell line (N61311, N052611, N080611 and N061011).',
      [], '12:41')
T2 = ('Find the genes that change between dexamethasone and untreated, with cell_line in the model',
      'Worked for 41s',
      'DESeq2 with ~ cell_line + treatment: 988 genes change (adjusted p below 0.05, more than 2-fold), 534 higher and 454 lower with dexamethasone.',
      [('analysis.qmd', 6, 0)], '12:44')
T3 = ('Plot the genes that change, with the top 20 labelled',
      'Stopped after 12s',
      'I changed analysis.qmd so the results name the comparison, dexamethasone against untreated. Next I will draw the volcano plot with',
      [('analysis.qmd', 2, 1)], '12:49')


def title(text):
    return (f'<div class="ttl"><span class="nm">{text}</span>{ic("add")}{ic("history")}{ic("terminal")}{ic("settings")}</div>')


def me(text, edit=False, menu='', gone=False):
    eb = f'<span class="pe">{ic("edit.rename")}Edit</span>' if edit else ''
    return f'<div class="pm{" gone" if gone else ""}"><div class="pb">{text}</div>{eb}{menu}</div>'


def files(rows):
    if not rows:
        return ''
    n = len(rows)
    head = f'<div class="h">{n} file{"" if n == 1 else "s"} changed<span class="grow"></span>{base.btn("Review")}</div>'
    body = ''.join(f'<div class="r">{base.QMD}<span>{f}</span><span class="grow"></span><span class="a">+{a}</span>'
                   f'{f"<span class=d>−{d}</span>" if d else ""}</div>' for f, a, d in rows)
    return f'<div class="fc">{head}{body}</div>'


def foot(time):
    return f'<div class="ft">{ic("edit.copy")}{ic("edit.compose")}<span>{time}</span></div>'


def turn(t, edit=False, menu='', stopped_cut=False, extra=''):
    text, worked, reply, changed, time = t
    cut = ' cut' if stopped_cut else ''
    return (f'{me(text, edit, menu)}<div class="wk">{worked}{ic("chevron.right")}</div>'
            f'<div class="rp{cut}">{reply}</div>{files(changed)}{foot(time)}{extra}')


def box(text='', model=CODEX_MODEL, working=False):
    mark, name, level = model
    if text:
        body = f'<div class="tx">{text}<span class="caret"></span></div>'
    else:
        who = 'Codex' if mark == 'codex' else 'Claude'
        body = f'<div class="tx ph">Ask {who}…</div><div class="hint">@ files and variables · # cells · / commands</div>'
    send = (f'<span class="sd on">{ic("stop")}</span>' if working else
            f'<span class="sd{" on" if text else ""}">{ic("arrow.up")}</span>')
    return (f'<div class="pbox">{body}<div class="row">{ic("add")}<span class="pl">Default</span><span class="pl">Console</span>'
            f'<span class="grow"></span><span class="pl">{ic(mark)}<b>{name}</b>{level}{ic("chevron.down")}</span>{send}</div></div>')


def pane(name, convo, box_html):
    return base.piece(f'<div class="pane" style="height:{PANE_H}px">{title(name)}<div class="cv">{convo}</div>{box_html}</div>',
                      PANE_W, PANE_H, 'pp')


def tick(text, on=True):
    return f'<div class="tk"><i class="{"" if on else "off"}">{ic("check") if on else ""}</i><span>{text}</span></div>'


def ask(question, ticks, line, verb):
    tk = ''.join(tick(t, on) for t, on in ticks)
    return (f'<div class="ask"><span class="q">{question}</span>{tk}<span class="l">{line}</span>'
            f'<div class="bs">{base.btn("Cancel")}{base.btn(verb, "red")}</div></div>')


KERNEL = 'Code it ran in your R or Python session stays: its variables, plots and the files that code wrote.'
NAME = 'Find the genes that change between dexamethasone'

# ---------------------------------------------------------------- the drawings


def b_stopped():
    row = (f'<div class="act">{base.btn("Edit and Resend", "", ic("edit.rename"))}{base.btn("Remove")}'
           f'<span class="w">This turn stays until you choose.</span></div>')
    return pane(NAME, turn(T2) + turn(T3, stopped_cut=True, extra=row), box())


def b_ask():
    q = ask('Take this turn out and put your message back in the box?',
            [('Also put back analysis.qmd as it was before (+2 −1)', True)], KERNEL, 'Take Out')
    return pane(NAME, turn(T2) + turn(T3, stopped_cut=True, extra=q), box())


def after(model=CODEX_MODEL, line='Took out the stopped turn and put back analysis.qmd.'):
    gone = f'<div class="gone-line">{ic("edit.undo")}<span>{line}</span></div>'
    return pane(NAME, turn(T1) + turn(T2) + gone, box(T3[0], model))


def a_stopped():
    gone = (f'<div class="gone-line">{ic("stop")}<span>Stopped and taken out: your message is back in the box. '
            f'analysis.qmd keeps its change (+2 −1).</span><span class="lnk">Put It Back</span></div>')
    return pane(NAME, turn(T1) + turn(T2) + gone, box(T3[0]))


def c_hover():
    return pane(NAME, turn(T1) + turn(T2, edit=True) + turn(T3, stopped_cut=True), box())


def c_ask():
    q = ask('Edit this message? It and the turn after it leave the conversation.',
            [('Also put back analysis.qmd as it was before them (2 changes)', True)],
            KERNEL.replace('Code it ran', 'Code they ran'), 'Edit')
    return pane(NAME, turn(T1) + me(T2[0], gone=True) + q + me(T3[0], gone=True), box())


def edit_menu(copy_on, why):
    copy_cls = '' if copy_on else 'off'
    return (f'<div class="pmenu"><div class="mi on">{ic("edit.rename")}<span class="t"><span>Edit Here</span>'
            f'<span class="f">This message and the turns after it leave this conversation.</span></span></div>'
            f'<div class="mi {copy_cls}">{ic("git.branch")}<span class="t"><span>Edit in a Copy</span><span class="f">{why}</span></span></div></div>')


def c_copy_codex():
    menu = edit_menu(True, 'Keeps this conversation as it is and starts a new one from before this message.')
    return pane(NAME, turn(T1) + turn(T2, edit=True, menu=menu) + turn(T3, stopped_cut=True), box())


def c_copy_claude():
    menu = edit_menu(False, 'Claude Code can’t start a copy from an earlier message. Codex can.')
    return pane(NAME, turn(T1) + turn(T2, edit=True, menu=menu) + turn(T3, stopped_cut=True), box(model=CLAUDE_MODEL))


def drawings():
    return [
        ('b-stopped', 'Option B · after Stop: the stopped turn stays, with Edit and Resend', b_stopped(),
         'The turn keeps its words and its file card, as today; under it Edit and Resend and Remove. Nothing changes until one is pressed.'),
        ('b-ask', 'Option B · Edit and Resend asks in the row', b_ask(),
         'Cancel before the red Take Out (CLAUDE.md’s rule for a destructive action on one item; Escape is Cancel). The tick puts back the file the turn changed; the line says what stays.'),
        ('all-after', 'Options A and B · the turn taken out, the message back in the box', after(),
         'The stopped turn is gone from the conversation and from the agent’s memory; one line says so where it was. The message is in the box to edit and send again.'),
        ('a-stopped', 'Option A · Stop takes the turn out at once', a_stopped(),
         'No question: Stop removes the turn and puts the message back. Its file change stays unless Put It Back is pressed.'),
        ('c-hover', 'Edit an earlier message · Edit under the pointer', c_hover(),
         'Your own messages show Edit to their left while the pointer is over them (the reply’s pencil, Send to Message Box, is another thing).'),
        ('c-ask', 'Edit an earlier message · the question in the row', c_ask(),
         'The message and the turn after it fade while it asks; Edit takes them out, puts back the files if ticked, and puts the message in the box.'),
        ('c-copy-codex', 'Edit an earlier message · Edit in a Copy (Codex)', c_copy_codex(),
         'With E3 answered B: Edit Here, or Edit in a Copy, which keeps this conversation and starts a new one from before the message (Codex’s thread/fork with beforeTurnId).'),
        ('c-copy-claude', 'Edit an earlier message · Edit in a Copy where the agent can’t (Claude Code)', c_copy_claude(),
         'Claude Code in its terminal can’t start a copy from an earlier message, so Edit in a Copy is greyed with the reason; Edit Here still works.'),
    ]


def write_drawings():
    syms = '\n'.join(f'<symbol id="i-{k}"{v}' for k, v in base.SYMS.items())
    figs = '\n'.join(base.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Stop, then edit and send again: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for docs/design/agent-stop-edit-plan.md. Not a Live page. Each
     mockup is the AI pane at its real size, Interface size 14: dark on .sh,
     light under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark
     to see one drawing alone (how the PNGs beside it are made). build.py
     makes this file. -->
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
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic',
             '--allow-file-access-from-files']
    for fid, _, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1400,1400', '--virtual-time-budget=3000',
                                  '--dump-dom', f'{url}#{one}'], check=True, capture_output=True, text=True, timeout=120).stdout
            mw, mh = map(int, re.search(r'data-size="(\d+)x(\d+)"', dom).groups())
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            '--virtual-time-budget=3000', f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=120)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only)
