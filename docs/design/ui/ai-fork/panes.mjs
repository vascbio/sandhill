// Draws the pictures of docs/design/ai-fork-plan.md: Sandhill's AI pane as it
// is since Liquid Glass (2026-12-31), as web pages, each pictured by a
// headless browser at twice its size. Sizes and colours are app/src/look.rs's
// at the default Interface size, 14. Nothing here is the app.
//
//   node docs/design/ui/ai-fork/panes.mjs <folder for the pictures> [scene …]
//
// Each scene is drawn at the right column's width in a 1,470-point window
// (484) and near its narrowest (250; it can be 240), in Light and in Dark.

import { execFile } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { promisify } from "node:util";

const here = dirname(fileURLToPath(import.meta.url));
const icons = join(here, "..", "icons");
const WIDTHS = { wide: 484, narrow: 250 };
const THEMES = ["light", "dark"];

// ---- Icons -----------------------------------------------------------------

const art = new Map();
function svg(name) {
  if (!art.has(name)) {
    const file =
      name === "split"
        ? join(here, "split.svg")
        : name.startsWith("agent:")
          ? join(icons, "agents", `${name.slice(6)}.svg`)
          : name === "lang:r"
            ? join(icons, "lang", "r.svg")
            : join(icons, "system", `${name}.svg`);
    art.set(name, readFileSync(file, "utf8").replace(/<\?xml[^>]*>/, "").trim());
  }
  return art.get(name);
}
const icon = (name, size = 14, color = "var(--muted)") =>
  `<i class="ic" style="width:${size}px;height:${size}px;color:${color}">${svg(name)}</i>`;
/** An icon button; `tip` is its tooltip with the pointer on it ("" for the pointer alone). */
const button = (name, { on = false, over = false, color, tip } = {}) =>
  `<span class="ib${on ? " on" : ""}${over || tip !== undefined ? " over" : ""}">${icon(name, 14, color ?? (on ? "var(--text)" : "var(--muted)"))}${pointed(tip)}</span>`;
const pointed = (tip) =>
  tip === undefined
    ? ""
    : `<svg class="ptr" width="15" height="21" viewBox="0 0 17 24"><path d="M1.2 1.2v17.4l4.2-3.9 2.6 6.1 3-1.3-2.6-5.9h5.7z" fill="#000" stroke="#fff" stroke-width="1.4" stroke-linejoin="round"/></svg>${tip && `<span class="tip">${tip}</span>`}`;

// ---- The look ----------------------------------------------------------------

const CSS = `
*{box-sizing:border-box;margin:0;padding:0}
html,body{background:transparent}
.light{--bg:#fff;--text:#0a0a0a;--muted:#666;--quiet:#a3a3a3;--mid:#525252;--line:rgba(0,0,0,.10);
 --bubble:#eee;--box:#fff;--edge:rgba(0,0,0,.14);--soft:0 10px 28px rgba(10,10,10,.10);
 --ink:#162941;--onink:#fff;--hover:rgba(10,10,10,.06);--press:rgba(10,10,10,.10);--wash:rgba(10,10,10,.055);
 --raised:#fff;--plate:#fff;--plateshadow:0 0 0 .5px rgba(0,0,0,.10),0 1px 3px rgba(10,10,10,.13);
 --float:#fff;--floatshadow:0 0 0 .5px rgba(0,0,0,.12),0 8px 24px rgba(10,10,10,.14);
 --ok:#22c55e;--err:#ef4444;--warn:#eab308;--sendoff:rgba(10,10,10,.08);--inset:rgba(0,0,0,.04);--code:rgba(10,10,10,.06);
 --faintmap:#bdbdbd}
.dark{--bg:#1e1e1e;--text:#fafafa;--muted:#a3a3a3;--quiet:#737373;--mid:#a3a3a3;--line:rgba(255,255,255,.12);
 --bubble:#323130;--box:#121212;--edge:rgba(255,255,255,.13);--soft:0 10px 28px rgba(0,0,0,.35);
 --ink:#80a4cf;--onink:#0a0a0a;--hover:rgba(250,250,250,.07);--press:rgba(250,250,250,.12);--wash:rgba(250,250,250,.075);
 --raised:#383838;--plate:rgba(255,255,255,.13);--plateshadow:0 0 0 .5px rgba(0,0,0,.35);
 --float:#2c2c2c;--floatshadow:0 0 0 .5px rgba(255,255,255,.16),0 10px 28px rgba(0,0,0,.5);
 --ok:#4ade80;--err:#f87171;--warn:#facc15;--sendoff:rgba(250,250,250,.08);--inset:rgba(0,0,0,.22);--code:rgba(250,250,250,.10);
 --faintmap:#5a5a5a}
.pane{position:relative;display:flex;flex-direction:column;overflow:hidden;background:var(--bg);color:var(--text);
 font:14px/1.35 -apple-system,"SF Pro Text","PingFang SC",sans-serif;-webkit-font-smoothing:antialiased;letter-spacing:-.006em}
.ic{display:inline-flex;flex:none}.ic svg{width:100%;height:100%;display:block}
.ib{display:inline-flex;flex:none;width:23px;height:23px;align-items:center;justify-content:center;border-radius:6px;position:relative}
.ib.over{background:var(--hover)}.ib.on{background:var(--wash)}
.head{display:flex;align-items:center;gap:4px;height:30px;flex:none;padding:0 15.5px 0 20px;margin-top:5px}
.head .t{flex:1;min-width:0;font-size:13px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.head .n{font-size:12px;color:var(--muted);flex:none;margin-right:2px;white-space:nowrap}
.talk{display:flex;flex-direction:column;gap:8px;padding:8px 20px 12px;flex:1;min-height:0}
.u{align-self:flex-end;max-width:85%;padding:8px 14px;border-radius:18px 18px 6px 18px;background:var(--bubble);line-height:21px}
.r{line-height:25.9px}.r p+p{margin-top:10px}
code{font:13px "SF Mono",ui-monospace,Menlo,monospace;background:var(--code);border-radius:4px;padding:1px 3px}
.w{display:flex;align-items:center;gap:8px;height:24px;font-size:13px;color:var(--mid)}
.w .k{display:flex;gap:3px;padding-left:3px}
.a{display:flex;align-items:center;gap:2px;margin-left:-4px;height:23px;position:relative}
.a .time{font-size:12px;color:var(--muted);padding-left:4px;font-variant-numeric:tabular-nums}
.a .word{position:relative;display:inline-flex;align-items:center;gap:4px;height:23px;padding:0 7px 0 5px;border-radius:6px;font-size:12px;color:var(--muted)}
.a .word.over{background:var(--hover);color:var(--text)}
.ptr{position:absolute;z-index:5;right:-6px;top:12px}
.tip{position:absolute;z-index:4;left:50%;bottom:calc(100% + 4px);color:var(--text);padding:4px 8px;border-radius:6px;background:var(--float);box-shadow:var(--floatshadow);font-size:12px;line-height:16px;white-space:nowrap;transform:translateX(-50%)}
.pg{align-self:flex-end;display:flex;align-items:center;gap:2px;font:12px "SF Mono",ui-monospace,monospace;color:var(--muted);height:22px;margin-top:-4px}
.pg .ic{margin:0 4px}.pg .off{opacity:.35}
.from{display:flex;flex-direction:column;gap:3px;border-top:.5px solid var(--line);padding-top:11px;margin-top:4px}
.from .l{display:flex;align-items:center;gap:6px;min-width:0;font-size:12px;color:var(--muted)}
.from .l .x{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.from .l b{font-weight:500;color:var(--text)}
.from .s{font-size:12px;line-height:17px;color:var(--muted);padding-left:20px}
.btn{display:inline-flex;align-items:center;justify-content:center;flex:none;height:21px;padding:0 9px;border-radius:99px;font-size:12px;background:var(--raised);box-shadow:0 0 0 .5px var(--edge);white-space:nowrap}
.btn.card{height:25px;padding:0 12px}.btn.ink{background:var(--ink);color:var(--onink);font-weight:500;box-shadow:none}
.btn.pill{height:30px;padding:0 13px}.btn.ghost{background:none;box-shadow:none;color:var(--mid)}
.q{display:flex;flex-direction:column;gap:6px;padding:8px 9px 9px 10px;border-radius:12px;background:var(--hover)}
.q b{font-weight:600}.q p{font-size:12px;line-height:17px;color:var(--muted)}
.q .bs{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:6px;margin-top:2px}
.box{flex:none;margin:0 20px 8px;border-radius:22px;background:var(--box);box-shadow:0 0 0 .5px var(--edge),var(--soft);display:flex;flex-direction:column;padding-bottom:5px;position:relative}
.box .top{display:flex;align-items:center;gap:6px;height:34px;padding:0 18px 0 17px;font-size:12px;color:var(--quiet)}
.box .top .h{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.box .top .c{display:flex;align-items:center;gap:4px;color:var(--muted);flex:none;white-space:nowrap}
.box .chips{display:flex;flex-wrap:wrap;gap:4px;padding:8px 21px 0}
.chip{display:inline-flex;align-items:center;gap:4px;max-width:100%;height:23px;padding:0 4px 0 8px;border-radius:99px;background:var(--wash);font-size:12px;color:var(--muted);min-width:0}
.chip span{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.chip b{font-weight:400;flex:none}
.box .in{padding:14px 21px 9px;min-height:44px;line-height:21px}
.box .in.hint{color:var(--muted)}
.caret{display:inline-block;width:1.5px;height:17px;background:var(--ink);vertical-align:-3px;margin-right:1px}
.box .row{display:flex;align-items:center;gap:3px;padding:6px 8px 4px 13px;font-size:12px;color:var(--mid)}
.box .row.tight{padding:6px 5px 4px 9px;gap:2px}.box .row.tight .m b{flex:none;overflow:visible}
.box .row .p{padding:0 9px;white-space:nowrap}
.box .row .m{margin-left:auto;display:flex;align-items:center;gap:4px;min-width:0;padding:0 9px;white-space:nowrap}
.box .row .m b{font-weight:600;color:var(--text);overflow:hidden;text-overflow:ellipsis}
.send{width:30px;height:30px;border-radius:99px;display:flex;align-items:center;justify-content:center;flex:none;background:var(--sendoff)}
.send.go{background:var(--ink)}
.hist{padding:2px 12px 12px;display:flex;flex-direction:column}
.hist .f{display:flex;align-items:center;gap:6px;height:25px;padding:0 8px;border-radius:6px;background:var(--wash);color:var(--muted);margin-bottom:4px}
.hist .g{margin:10px 6px 2px;font-size:12px;font-weight:600;color:var(--muted)}
.hr{padding:6px 8px;border-radius:6px;display:flex;flex-direction:column;gap:2px;position:relative}
.hr.open{background:var(--plate);box-shadow:var(--plateshadow)}
.hr .l1,.hr .l2{display:flex;align-items:center;gap:8px;min-width:0}.hr .l2{gap:6px;font-size:12px;color:var(--muted)}
.hr .l1 b{flex:1;min-width:0;font-weight:500;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.hr .l1 span{font-size:12px;color:var(--muted);flex:none}
.hr .l2 .x{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.hr .l2 .e{margin-left:auto;flex:none;display:flex;align-items:center;gap:5px;white-space:nowrap}
.hr.in{margin-left:18px}.hr.in::before{content:"";position:absolute;left:-9px;top:-3px;bottom:50%;width:9px;border:solid var(--line);border-width:0 0 1px 1px;border-bottom-left-radius:5px;border-color:var(--faintmap)}
.dot{width:6px;height:6px;border-radius:9px;background:var(--warn)}
.ctx{width:360px;flex:1;justify-content:flex-end;align-self:flex-end;margin:0 20px 6px;padding:14px;background:var(--float);box-shadow:var(--floatshadow);border-radius:0 0 16px 16px;display:flex;flex-direction:column;gap:8px}
.ctx .b{display:flex;align-items:center;justify-content:center;height:25px;border-radius:99px;font-size:12px;background:var(--raised);box-shadow:0 0 0 .5px var(--edge);flex:none;min-width:0;padding:0 10px}
.ctx .two .b{flex:1}
.ctx .b span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.ctx .b.ink{background:var(--ink);color:var(--onink);box-shadow:none;font-weight:500}
.ctx .two{display:flex;gap:8px}.ctx .h{font-size:12px;font-weight:600;color:var(--muted);}
.ctx .tiles{display:flex;flex-wrap:wrap;row-gap:8px;padding-bottom:14px;border-bottom:.5px solid var(--line);margin-bottom:4px}
.ctx .tiles div{width:33.33%;min-width:70px;font-size:12px;color:var(--muted)}.ctx .tiles b{display:block;font-size:15px;font-weight:600;color:var(--text)}
.ctx p{font-size:12px;line-height:17px;color:var(--muted)}
.ask{padding:13px 14px 14px;border-radius:20px;background:var(--box);box-shadow:0 0 0 .5px var(--edge);display:flex;flex-direction:column;gap:9px}
.ask b{font-weight:600}.ask .cmd{font:13px/19px "SF Mono",ui-monospace,monospace;background:var(--inset);border-radius:8px;padding:9px 12px;overflow-wrap:anywhere}
.ask .bs{display:flex;flex-wrap:wrap;gap:2px;align-items:center}.ask .bs .e{margin-left:auto;display:flex;gap:4px}
.beside{display:flex;flex:1;min-height:0}.beside .talk{min-width:0}
.beside .rail{width:52px;flex:none;border-left:.5px solid var(--line);background:var(--inset)}
.count{display:flex;align-items:center;gap:4px;font-size:12px;color:var(--text);flex:none;padding:0 6px;white-space:nowrap}
`;

// ---- Parts -------------------------------------------------------------------

const head = (title, { history = false, spinner = false, versions = "" } = {}) =>
  `<div class="head"><span class="t">${title}</span>${versions}${spinner ? icon("step.running", 12, "var(--ok)") : ""}${button("add")}${button("history", { on: history })}${button("terminal")}${button("settings")}</div>`;
const versionsMap = () => {
  const [x1, x2, y] = [17, 35, (row) => 16 + 26 * row];
  const dot = (x, row, filled, color) => `<circle cx="${x}" cy="${y(row)}" r="3.4" fill="${filled ? color : "var(--bg)"}" stroke="${color}" stroke-width="1.6"/>`;
  return `<svg class="map" width="52" height="${y(3) + 16}" fill="none" stroke-width="1.6"><path d="M${x1} ${y(1)}V${y(3)}" stroke="var(--faintmap)"/><path d="M${x1} ${y(0)}V${y(1)}C${x1} ${y(1.6)} ${x2} ${y(1.4)} ${x2} ${y(2)}V${y(3)}" stroke="var(--text)"/>${dot(x1, 2, false, "var(--faintmap)")}${dot(x1, 3, true, "var(--faintmap)")}${dot(x1, 0, false, "var(--text)")}${dot(x1, 1, true, "var(--text)")}${dot(x2, 2, false, "var(--text)")}${dot(x2, 3, true, "var(--text)")}</svg>`;
};
const you = (words) => `<div class="u">${words}</div>`;
const says = (...lines) => `<div class="r">${lines.map((l) => `<p>${l}</p>`).join("")}</div>`;
const KIND = { read: ["doc.log", "#7c3aed", "#c4b5fd"], run: ["terminal", "#059669", "#6ee7b7"], edit: ["edit.compose", "#ea580c", "#fdba74"] };
const worked = (words, kinds, theme) =>
  `<div class="w"><span class="k">${kinds
    .map((k) => icon(KIND[k][0], 12, KIND[k][theme === "dark" ? 2 : 1]))
    .join("")}</span>${words}${icon("chevron.right", 12)}</div>`;
/** The row under a reply: Copy, Send to Message Box, Fork as `fork` has it, Ask Again under the latest, the time. */
function under(time, { fork = "icon", again = false, tip, pressed = false } = {}) {
  const split = button("split", { tip, over: pressed });
  const word = `<span class="word${tip === undefined ? "" : " over"}">${icon("split", 14, tip === undefined ? "var(--muted)" : "var(--text)")}Fork${pointed(tip)}</span>`;
  return `<div class="a">${button("edit.copy")}${button("edit.compose")}${{ icon: split, word }[fork] ?? ""}${again ? button("refresh") : ""}<span class="time">${time}</span>${
    fork === "late" ? `<span style="width:4px"></span>${split}` : ""
  }</div>`;
}
/** ‹ 2/2 › under a message that has versions. */
const pager = (i, n) =>
  `<div class="pg"><span class="${i > 1 ? "" : "off"}" style="display:flex;transform:scaleX(-1)">${icon("chevron.right", 12)}</span>${i}/${n}<span class="${i < n ? "" : "off"}" style="display:flex">${icon("chevron.right", 12)}</span></div>`;
const box = ({ agent = "claude", words, hint, chip, percent = 17, w, caret = false } = {}) => {
  const tight = w < 400;
  const model = agent === "claude" ? ["Opus 5.6", "High"] : ["Astra 6.3", "Medium"];
  const r = 5.4;
  const turn = (percent / 100) * 2 * Math.PI * r;
  return `<div class="box"><div class="top"><span class="h">${words ? "" : "@ files and variables · # cells · / commands"}</span>${percent === null ? "" : `<span class="c"><svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke-width="1.56"><circle cx="7" cy="7" r="${r}" stroke="var(--line)"/><circle cx="7" cy="7" r="${r}" stroke="var(--ink)" stroke-dasharray="${turn} 99" transform="rotate(-90 7 7)"/></svg>${percent}% of context</span>`}</div>${
    chip ? `<div class="chips">${chip}</div>` : ""
  }<div class="in${words ? "" : " hint"}">${caret && !words ? '<span class="caret"></span>' : ""}${words ?? hint ?? (agent === "claude" ? "Ask Claude…" : "Ask Codex…")}${
    caret && words ? '<span class="caret" style="margin:0 0 0 1px"></span>' : ""
  }</div><div class="row${tight ? " tight" : ""}">${icon("add", 14)}<span style="width:5px"></span><span class="p">Default</span>${tight ? "" : '<span class="p">Console</span>'}<span class="m">${icon(`agent:${agent}`, 12, "var(--text)")}${
    tight
      ? `<b>${model[0].slice(0, 1)}…</b><svg width="23" height="11" style="margin-left:2px;flex:none">${[3, 5, 7, 9, 11].map((h, i) => `<rect x="${i * 5}" y="${11 - h}" width="3" height="${h}" rx="1" fill="var(${i < 3 ? "--muted" : "--faintmap"})"/>`).join("")}</svg>`
      : `<b>${model[0]}</b>${model[1]}${icon("chevron.down", 12)}`
  }</span><span class="send${words ? " go" : ""}">${icon("arrow.up", 14, words ? "var(--onink)" : "var(--muted)")}</span></div></div>`;
};
/** A chip in the box. When it does not fit, `words` give way and `file` stays. */
const chip = (mark, words, file = "") => `<span class="chip">${icon(mark, 12)}<span>${words}</span>${file && `<b>${file}</b>`}<span class="ib" style="width:19px;height:19px">${icon("close", 12)}</span></span>`;
const pane = (theme, w, inside, min = 0) =>
  `<div class="pane ${theme}" style="width:${w}px;min-height:${min}px">${inside}</div>`;
const talk = (...parts) => `<div class="talk">${parts.join("")}</div>`;

// ---- The example: GSE52778, human airway smooth muscle cells -------------------

const NAME = "读入 airway 的样本，看看设计";
const LATER = "换成 ~ cell + dex，让每个人和自己比";
const first = (w) =>
  w < 400
    ? says("8 个样本，来自 4 个人，每个人一份加了地塞米松，一份没加。", "每个人自己就能当对照，模型里最好把人也放进去。")
    : says(
        "8 个样本，来自 4 个人（N61311、N052611、N080611、N061011），每个人一份加了地塞米松，一份没加。",
        "每个人自己就能当对照，所以模型里最好把人也放进去。",
      );
const second = says("做好了，结果在 <code>res</code> 里。这个模型没有把人放进去，人和人之间的差别会算成误差。");
const short = says("每个人自己就能当对照，所以模型里最好把人也放进去。");
const changed = says("改好了，<code>fit.R</code> 里的设计换成了 <code>~ cell + dex</code>。");
const ASKED = "先用 ~ dex 做 DESeq2";
const ALPHA = "把 alpha 改成 0.01，再说说用的是哪个设计";

/** The line where a fork begins: which conversation it came from, and what is shared. */
const from = (name = NAME) =>
  `<div class="from"><div class="l">${icon("split", 14)}<span class="x">Forked from <b>${name}</b></span><span class="btn">Open</span></div><div class="s">Files and your R and Python variables are shared: a change in one conversation is a change in both.</div></div>`;

// ---- History -------------------------------------------------------------------

const row = ({ name, when, agent = "claude", about, mark, state = "", open = false, inside = false, versions, waiting = false }) =>
  `<div class="hr${open ? " open" : ""}${inside ? " in" : ""}"><div class="l1"><b>${name}</b><span>${when}</span></div><div class="l2">${icon(`agent:${agent}`, 12, "var(--text)")}${mark ? icon(mark, 12) : ""}<span class="x">${about}</span><span class="e">${waiting ? '<span class="dot"></span>' : ""}${versions ? `<span>${versions} ·</span>` : ""}<span>${state}</span></span></div></div>`;
const history = (...groups) =>
  `<div class="hist"><div class="f">${icon("search", 14)}<span>Search conversations</span></div>${groups
    .map(([title, ...rows]) => `<div class="g">${title}</div>${rows.join("")}`)
    .join("")}</div>`;
const OTHER = row({ name: "给 report.qmd 写一段方法", when: "11:05", about: "report.qmd", state: "Done", agent: "codex" });

// ---- The scenes ------------------------------------------------------------------

const q1 = (fork) => (t, w) =>
  pane(
    t,
    w,
    talk(
      first(w),
      under("14:32", { fork: fork === "hover" ? "late" : fork, tip: fork === "word" ? "" : "Fork from Here" }),
      you(ASKED),
      worked("Worked for 41s", ["edit", "run"], t),
      second,
      under("14:41", { fork: fork === "hover" ? "none" : fork, again: true }),
    ),
  );

const context = (buttons, note) =>
  `<div class="ctx"><div class="h">This conversation</div><div class="tiles"><div><b>38.4K</b>tokens in</div><div><b>2.1K</b>tokens out</div><div><b>640</b>reasoning</div></div>${buttons}<p>${note}</p></div>`;

const scenes = {
  // What there is already (a version), and what this adds (a fork): in the
  // conversation, and in History. Nothing is asked about these.
  "version-talk": (t, w) =>
    pane(
      t,
      w,
      head(NAME, { versions: w < 400 ? `<span class="count">${icon("git.branch", 12, "var(--text)")}2 versions</span>` : '<span class="n">2 versions</span>' }) +
        `<div class="beside">${talk(short, under("14:32", { fork: "none" }), you(LATER), pager(2, 2), worked("Worked for 12s", ["edit"], t), changed, under("14:52", { fork: "none", again: true }))}${w < 400 ? "" : `<div class="rail">${versionsMap()}</div>`}</div>`,
    ),
  "fork-talk": (t, w) =>
    pane(t, w, head(LATER) + talk(short, under("14:32"), from(), you(LATER), worked("Worked for 12s", ["edit"], t), changed, under("14:52", { again: true }))),
  "version-history": (t, w) =>
    pane(t, w, head("History", { history: true }) + history(["Today", row({ name: NAME, when: "14:52", about: "fit.R", versions: "2 versions", state: "Done", open: true })])),
  "fork-history": (t, w) =>
    pane(
      t,
      w,
      head("History", { history: true }) +
        history([
          "Today",
          row({ name: LATER, when: "14:52", about: `from ${NAME}`, mark: "split", state: "Done", open: true }),
          row({ name: NAME, when: "14:41", about: "fit.R", state: "Done" }),
        ]),
    ),

  // 1. Where the button is.
  "button-a": q1("icon"),
  "button-b": q1("hover"),
  "button-c": q1("word"),

  // 2. What a press does.
  "press-a": (t, w) =>
    pane(t, w, head(`Fork of ${NAME}`) + talk(first(w), under("14:32"), from()) + box({ w, caret: true, percent: null })),
  "press-b": (t, w) =>
    pane(
      t,
      w,
      head(NAME) +
        talk(
          first(w),
          under("14:32", { pressed: true }),
          `<div class="q"><b>Start a new conversation from here?</b><p>This one stays as it is. Files and your R and Python variables are shared: a change in one conversation is a change in both.</p><div class="bs"><span class="btn card">Cancel</span><span class="btn card ink">Fork</span></div></div>`,
          you(ASKED),
        ) +
        box({ w }),
    ),
  "press-c": (t, w) =>
    pane(
      t,
      w,
      head(NAME) +
        talk(
          first(w),
          under("14:32"),
          `<div class="from" style="border:0;padding:0;margin:0"><div class="l">${icon("split", 14)}<span class="x">Forked into a new conversation</span><span class="btn">Open</span></div></div>`,
          you(ASKED),
          worked("Worked for 41s", ["edit", "run"], t),
        ) +
        box({ w }),
    ),

  // 3. Its name and its row in History.
  "name-a": (t, w) =>
    pane(
      t,
      w,
      head("History", { history: true }) +
        history([
          "Today",
          row({ name: `Fork of ${NAME}`, when: "14:58", about: "Nothing sent yet", mark: "split", open: true }),
          row({ name: LATER, when: "14:52", about: `from ${NAME}`, mark: "split", state: "Done" }),
          row({ name: NAME, when: "14:41", about: "fit.R", state: "Working" }),
          OTHER,
        ]),
    ),
  "name-b": (t, w) =>
    pane(
      t,
      w,
      head("History", { history: true }) +
        history([
          "Today",
          row({ name: NAME, when: "14:41", about: "fit.R", state: "Working" }),
          row({ name: "New fork", when: "14:58", about: "Nothing sent yet", open: true, inside: true }),
          row({ name: LATER, when: "14:52", about: "fit.R", state: "Done", inside: true }),
          OTHER,
        ]),
    ),
  "name-c": (t, w) =>
    pane(
      t,
      w,
      head("History", { history: true }) +
        history([
          "Today",
          row({ name: `Fork of ${NAME}`, when: "14:58", about: "fit.R", open: true }),
          row({ name: `Fork of ${NAME}`, when: "14:52", about: "fit.R", state: "Done" }),
          row({ name: NAME, when: "14:41", about: "fit.R", state: "Working" }),
          OTHER,
        ]),
    ),

  // 4. The other conversation changed a file this one worked on.
  "file-a": (t, w) =>
    pane(t, w, head(NAME) + talk(second, under("14:41", { again: true })) + box({ w, words: "画火山图，标出变化最大的基因", caret: true })),
  "file-b": (t, w) =>
    pane(
      t,
      w,
      head(NAME) +
        talk(second, under("14:41", { again: true })) +
        box({
          w,
          words: "画火山图，标出变化最大的基因",
          caret: true,
          chip: chip("split", "Fork changed fit.R"),
        }),
    ),
  "file-c": (t, w) =>
    pane(
      t,
      w,
      head(NAME) +
        talk(
          second,
          under("14:41", { again: true }),
          `<div class="q"><b>fit.R changed since this conversation last worked</b><p>“${LATER}” changed it at 14:52 (+1 −1).</p><div class="bs"><span class="btn card">Cancel</span><span class="btn card ink">Send</span></div></div>`,
        ) +
        box({ w, words: "画火山图，标出变化最大的基因" }),
    ),

  // 6. Asked after the trial: the original changed fit.R with a command, and
  // you go on in the fork.
  "command-a": (t, w) =>
    pane(
      t,
      w,
      head(`Fork of ${NAME}`) +
        talk(second, under("14:41"), from()) +
        box({ w, agent: "codex", words: ALPHA, caret: true, percent: null, chip: chip("split", "Original changed", "fit.R") }),
    ),
  "command-b": (t, w) =>
    pane(t, w, head(`Fork of ${NAME}`) + talk(second, under("14:41"), from()) + box({ w, agent: "codex", words: ALPHA, caret: true, percent: null })),

  // 5. Codex's Continue as new: the lower part of the card the ring opens.
  // The card is 360 wide whatever the column, so it is drawn in the wide one.
  "context-now": (t, w) =>
    pane(
      t,
      w,
      context(
        `<div class="b ink">Compact</div><div class="two"><div class="b"><span>Undo last exchange</span></div><div class="b"><span>Continue as new</span></div></div><div class="b"><span>New conversation with a summary</span></div>`,
        "Undo takes the last message and its reply out of the chat. Continue as new copies this conversation into a new one.",
      ) + box({ w, agent: "codex" }),
    ),
  "context-a": (t, w) =>
    pane(
      t,
      w,
      context(
        `<div class="b ink">Compact</div><div class="b"><span>Undo last exchange</span></div><div class="b"><span>New conversation with a summary</span></div>`,
        "Undo takes the last message and its reply out of the chat.",
      ) + box({ w, agent: "codex" }),
    ),
  "context-b": (t, w) =>
    pane(
      t,
      w,
      context(
        `<div class="b ink">Compact</div><div class="two"><div class="b"><span>Undo last exchange</span></div><div class="b"><span>Fork</span></div></div><div class="b"><span>New conversation with a summary</span></div>`,
        "Undo takes the last message and its reply out of the chat. Fork copies this conversation into a new one.",
      ) + box({ w, agent: "codex" }),
    ),

  // While the conversation works or waits for an approval.
  "waiting": (t, w) =>
    pane(
      t,
      w,
      head(NAME, { spinner: true }) +
        talk(
          first(w),
          under("14:32"),
          you(ASKED),
          worked("Working for 12s", ["edit"], t),
          `<div class="ask"><b>Run this command?</b><div class="cmd"><span style="color:var(--quiet)">$ </span>Rscript fit.R</div><div class="bs"><span class="btn pill ghost">For this chat</span><span class="e"><span class="btn pill ghost">Deny</span><span class="btn pill ink">Allow</span></span></div></div>`,
        ),
    ),
};

const wideOnly = (id) => /^(context|version|fork)-/.test(id);

// Scenes compared with each other are drawn equally tall.
const groups = [
  ["version-talk", "fork-talk"],
  ["version-history", "fork-history"],
  ["button-a", "button-b", "button-c"],
  ["press-a", "press-b", "press-c"],
  ["name-a", "name-b", "name-c"],
  ["file-a", "file-b", "file-c"],
  ["command-a", "command-b"],
  ["context-now", "context-a", "context-b"],
  ["waiting"],
];

// ---- Taking the pictures -----------------------------------------------------------

const out = resolve(process.argv[2] ?? join(here, "pictures"));
const only = process.argv.slice(3);
mkdirSync(out, { recursive: true });
const shells = join(homedir(), "Library/Caches/ms-playwright");
const shell = join(
  shells,
  readdirSync(shells).filter((d) => d.startsWith("chromium_headless_shell-")).sort().at(-1),
  "chrome-headless-shell-mac-arm64/chrome-headless-shell",
);
const scratch = mkdtempSync(join(tmpdir(), "ai-fork-"));
const run = promisify(execFile);
/** One run of the browser, with a profile of its own so that several can go at once. */
const chrome = async (profile, ...args) =>
  (
    await run(
      shell,
      // Without the first two, macOS asks for the keychain's password.
      ["--use-mock-keychain", "--password-store=basic", `--user-data-dir=${join(scratch, profile)}`, "--hide-scrollbars", "--default-background-color=00000000", ...args],
      { encoding: "utf8", timeout: 60_000, maxBuffer: 1 << 26 },
    )
  ).stdout;
const page = (inside) => `<!doctype html><meta charset="utf-8"><style>${CSS}</style><body>${inside}</body>`;
const file = (name, html) => {
  const at = join(scratch, `${name}.html`);
  writeFileSync(at, html);
  return pathToFileURL(at).href;
};

const wanted = Object.keys(scenes).filter((id) => !only.length || only.includes(id));
const heights = {};
{
  // Each scene's own height, in Light (Dark's is the same), read back from the page.
  const all = Object.entries(WIDTHS)
    .flatMap(([size, w]) => Object.keys(scenes).map((id) => `<div data-id="${id}/${size}" style="display:table">${scenes[id]("light", w)}</div>`))
    .join("");
  const dom = await chrome(
    "measure",
    "--dump-dom",
    file("measure", page(`${all}<script>document.title=JSON.stringify(Object.fromEntries([...document.querySelectorAll("[data-id]")].map(d=>[d.dataset.id,Math.ceil(d.firstChild.getBoundingClientRect().height)])))</script>`)),
  );
  Object.assign(heights, JSON.parse(dom.match(/<title>(.*?)<\/title>/)[1]));
}
const pictures = wanted.flatMap((id) => {
  const group = groups.find((g) => g.includes(id));
  return Object.entries(WIDTHS)
    .filter(([size]) => size === "wide" || !wideOnly(id))
    .flatMap(([size, w]) => {
      const h = Math.max(...group.map((g) => heights[`${g}/${size}`]));
      return THEMES.map((theme) => ({ name: `${id}-${size}-${theme}`, w, h, inside: scenes[id](theme, w).replace("min-height:0px", `min-height:${h}px`) }));
    });
});
await Promise.all(
  Array.from({ length: 6 }, async (_, lane) => {
    for (let next = pictures.pop(); next; next = pictures.pop()) {
      const { name, w, h, inside } = next;
      const png = join(scratch, `${name}.png`);
      await chrome(`lane${lane}`, "--force-device-scale-factor=2", `--window-size=${w},${h}`, `--screenshot=${png}`, file(name, page(inside)));
      await run("cwebp", ["-quiet", "-lossless", "-z", "6", png, "-o", join(out, `${name}.webp`)]);
    }
  }),
);
console.log(`${wanted.length} scenes in ${out}\nworking files in ${scratch}`);
