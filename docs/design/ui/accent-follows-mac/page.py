import html, pathlib, sys
OUT = pathlib.Path(sys.argv[1])

def lum(h):
    c = [((h >> s) & 255) / 255 for s in (16, 8, 0)]
    c = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
def cr(a, b):
    la, lb = sorted([lum(a), lum(b)], reverse=True)
    return (la + 0.05) / (lb + 0.05)
def over_black(h, a):
    r, g, b = [((h >> s) & 255) for s in (16, 8, 0)]
    f = lambda v: round(v * (1 - a))
    return (f(r) << 16) | (f(g) << 8) | f(b)
WHITE, INK = 0xFFFFFF, 0x171717
def readable(h):
    w = cr(WHITE, h)
    if w >= 4.5 or w < 3.0:
        return h
    for step in range(1, 101):
        d = over_black(h, step / 200)
        if cr(WHITE, d) >= 4.5:
            return d
    return 0
def words(h):
    return WHITE if cr(WHITE, h) >= 4.5 else INK
PAGE = {"light": 0xFFFFFF, "dark": 0x1E1E1E}

# name, label, file stem, light, dark, note
COLOURS = [
    ("ink", "墨黑（现在）", "ink", 0x171717, 0xFFFFFF, "Mac 不给颜色时；也是今天的样子"),
    ("multicolor", "多色", "blue", 0x007AFF, 0x007AFF, "Mac 给的和蓝色一模一样"),
    ("blue", "蓝", "blue", 0x007AFF, 0x007AFF, ""),
    ("purple", "紫", "purple", 0x953D96, 0xA550A7, ""),
    ("pink", "粉", "pink", 0xF74F9E, 0xF74F9E, ""),
    ("red", "红", "red", 0xE0383E, 0xFF5257, ""),
    ("orange", "橙", "orange", 0xF7821B, 0xF7821B, ""),
    ("yellow", "黄", "yellow", 0xFFC726, 0xFFC600, ""),
    ("green", "绿", "green", 0x62BA46, 0x62BA46, ""),
    ("graphite", "石墨灰", "graphite", 0x989898, 0x8C8C8C, ""),
    ("navy", "海军蓝", "navy", 0x142844, 0x8DACD5, "Sandhill 图标的颜色，Q1536 的一个选项"),
]
# The test's table (look::button_tests::words_read_on_every_mac_theme_colour).
TEST = {("blue", "light"): 0x0072EE, ("pink", "light"): 0xCC4182, ("red", "light"): 0xDC373D,
        ("red", "dark"): 0xD24448, ("graphite", "dark"): 0x767676, ("purple", "dark"): 0xA550A7}
def drawn(name, look, mac):
    if name in ("ink", "navy"):
        return mac
    return readable(mac)
for (name, look), want in TEST.items():
    mac = [c for c in COLOURS if c[0] == name][0][3 if look == "light" else 4]
    got = drawn(name, look, mac)
    assert got == want, (name, look, hex(got), hex(want))

def hx(h): return f"#{h:06X}"
def swatch(h): return f'<span class="sw" style="background:{hx(h)}"></span>'
def zh_words(h): return "白字" if h == WHITE else "深色字"

def caption(c, look):
    name, label, _, l, d, note = c
    mac = l if look == "light" else d
    dr = drawn(name, look, mac)
    w = words(dr)
    if name == "ink":
        s = f"{label}：{hx(dr)}，{zh_words(w)} {cr(w, dr):.2f}:1。Mac 不给颜色时就是这样。"
    elif name == "navy":
        s = f"{label}（{note}）：{hx(dr)}，{zh_words(w)} {cr(w, dr):.2f}:1。"
    elif dr != mac:
        s = f"{label}：Mac 给 {hx(mac)}，Sandhill 画成 {hx(dr)}（白字要到 4.5:1），白字 {cr(w, dr):.2f}:1。"
    else:
        s = f"{label}：Mac 给 {hx(mac)}，原样画，{zh_words(w)} {cr(w, dr):.2f}:1。"
    if name == "multicolor":
        s += " 多色时 Mac 给的和蓝色一样，所以截图就是蓝色那张。"
    return s

SCREENS = [("de", "Explore a Table → Set Up a Comparison：主按钮、选中的选项、单选、勾选框"),
           ("reads", "Bulk RNA-seq 向导 → Your reads（第 2 步正在数 reads）：Continue、勾选框、做完的 ✓ 和正在工作的虚线圈"),
           ("general", "Settings → General：开着的 Glass 开关和 See-through 滑块")]

figs = []
for stem, cap in SCREENS:
    imgs = []
    for c in COLOURS:
        for look in ("light", "dark"):
            shown = "" if (c[0] == "multicolor" and look == "light") else " hidden"
            imgs.append(f'<img src="img/{stem}-{c[2]}-{look}.png" data-c="{c[0]}" data-l="{look}" alt="{html.escape(c[1])}，{"浅色" if look == "light" else "深色"}：{html.escape(cap)}"{shown}>')
    figs.append(f'<figure class="gx-figure shots">\n' + "\n".join(imgs) + f'\n<figcaption>{html.escape(cap)}</figcaption>\n</figure>')

captions = "\n".join(
    f'<p class="cap" data-c="{c[0]}" data-l="{look}"{"" if (c[0] == "multicolor" and look == "light") else " hidden"}>{html.escape(caption(c, look))}</p>'
    for c in COLOURS for look in ("light", "dark"))
buttons = "\n".join(
    f'<button type="button" class="gx-button pick" data-c="{c[0]}" aria-pressed="{"true" if c[0] == "multicolor" else "false"}">{swatch(c[3])}{html.escape(c[1])}</button>'
    for c in COLOURS)

def row_words(c):
    cells = []
    for look in ("light", "dark"):
        mac = c[3] if look == "light" else c[4]
        dr = drawn(c[0], look, mac)
        w = words(dr)
        changed = f"（Mac {hx(mac)}）" if dr != mac else ""
        cells.append(f"<td>{swatch(dr)}{hx(dr)}{changed}<br>{zh_words(w)} {cr(w, dr):.2f}</td>")
    return f"<tr><th>{html.escape(c[1])}</th>{''.join(cells)}</tr>"
words_rows = "\n".join(row_words(c) for c in COLOURS if c[0] != "multicolor")

def row_page(c):
    cells = []
    for look in ("light", "dark"):
        mac = c[3] if look == "light" else c[4]
        dr = drawn(c[0], look, mac)
        if c[0] == "ink":
            ring = 0x71717B if look == "light" else 0x9F9FA9
            v = cr(ring, PAGE[look])
            cells.append(f"<td>{v:.1f}（灰色焦点框，今天的）</td>")
            continue
        v = cr(dr, PAGE[look])
        mark = " ⚠ 不到 3:1" if v < 3 else ""
        cells.append(f"<td>{v:.2f}{mark}</td>")
    return f"<tr><th>{html.escape(c[1])}</th>{''.join(cells)}</tr>"
page_rows = "\n".join(row_page(c) for c in COLOURS if c[0] != "multicolor")

knob = {n: cr(WHITE, readable(l)) for n, _, _, l, _, _ in COLOURS if n in ("orange", "yellow", "green", "graphite")}

TEMPLATE = (pathlib.Path(__file__).parent / "template.html").read_text()
out = (TEMPLATE.replace("@BUTTONS@", buttons).replace("@FIGS@", "\n".join(figs))
       .replace("@CAPTIONS@", captions).replace("@WORDS@", words_rows).replace("@PAGE@", page_rows)
       .replace("@KNOB_ORANGE@", f"{knob['orange']:.2f}").replace("@KNOB_YELLOW@", f"{knob['yellow']:.2f}")
       .replace("@KNOB_GREEN@", f"{knob['green']:.2f}").replace("@KNOB_GRAPHITE@", f"{knob['graphite']:.2f}")
       .replace("@WORK_VS_MAC@", f"{cr(0x22C55E, 0x62BA46):.2f}"))
assert "@" not in out.replace("@media", ""), [l for l in out.splitlines() if "@" in l and "@media" not in l][:3]
OUT.write_text(out)
print("written", OUT, len(out))
