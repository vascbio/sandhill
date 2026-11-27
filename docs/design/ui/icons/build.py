#!/usr/bin/env python3
"""Build Sandhill's shared icons from pinned, vendored upstream SVGs.

Run from any directory: python3 docs/design/ui/icons/build.py
No network, npm package, JetBrains plugin or font is needed. Edit catalog.json
for labels/lookup rules and *-sources.json for artwork selection. Original
SVGs and licenses live under vendor/. The crane/app icon is separate.
registry.json says how each control icon is painted (`paint`), and the build
fails on a stroked icon with more than one line width.
"""
import copy
import html
import json
import re
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOCKUP = HERE.parent / "sandhill-layout.html"
NS = "http://www.w3.org/2000/svg"
ET.register_namespace("", NS)

# File and folder colours (Juanjose, 2026-11-26; docs/design/look-refresh-plan.md,
# "File and folder colours"): every file and folder icon belongs to one
# family, and each family has one colour, designed as a pair for the dark
# and the light theme (dark, light). One OKLCH chroma (0.10) and a
# lightness within 0.06 of one base (0.78 dark, 0.50 light); the grey,
# `neutral`, is for settings, archives and anything else. Each icon's
# family is in catalog.json. Vendored originals are untouched.
FAMILIES = {
    "code": ("#81cffc", "#06658e"),       # code and workflows
    "documents": ("#aaa0e6", "#746aab"),  # documents and notebooks
    "tables": ("#a8db9d", "#37652d"),
    "reads": ("#d3aa64", "#8d671d"),      # reads and sequences
    "features": ("#e3928b", "#a75c56"),   # variants and annotations
    "matrices": ("#5fc6b3", "#008171"),   # matrices and single-cell
    "figures": ("#f0abd9", "#82456f"),    # figures and images
    "neutral": ("#a4a4a4", "#525252"),    # settings, archives and other
}
# Every folder has one quiet body; its emblem takes its family's colour
# (Juanjose, 2026-11-26, question 18: A).
FOLDER_BODY = ("#494d54", "#d6dbe3")
# A source colour below this OKLCH chroma is a grey: it becomes the grey.
GREYISH = 0.035
# A second colour in an icon is a shade of its family: at most this much
# lighter or darker (the source map gives each shade's offset).
MOST_SHADE = 0.08

# The surfaces the colours must read on (the plan's checks): the side
# pane, sampled from the real window, and the glass over a black or a white
# desktop (from look.rs's wall and glass opacities), each also hovered
# (ink 7%) and, in dark, selected (raised, ink 20%); in light a selected
# row is white.
SIDE_PANE = ("#181818", "#f9f9f9")
GLASS = (("#0c0c0c", "#181818", "#2a2a2a"), ("#dddddd", "#f9f9f9", "#fcfcfc"))
PANE_CONTRAST = 4.5
SURFACE_CONTRAST = 3.0
EMBLEM_CONTRAST = 3.0
# Families must stay apart for colour-blind readers (OKLab distance x 100,
# simulated at full strength, Machado, Oliveira and Fernandes, 2009, in
# linear RGB); the grey, not a family, has its own floor against them.
FAMILY_DISTANCE = 4.5
GREY_DISTANCE = 3.0
VISION = {
    "protan": ((0.152286, 1.052583, -0.204868), (0.114503, 0.786281, 0.099216),
               (-0.003882, -0.048116, 1.051998)),
    "deutan": ((0.367322, 0.860646, -0.227968), (0.280085, 0.672501, 0.047413),
               (-0.011820, 0.042940, 0.968881)),
    "tritan": ((1.255528, -0.076749, -0.178779), (-0.078411, 0.930809, 0.147602),
               (0.004733, 0.691367, 0.303900)),
}

REPAINTED = ("gruvbox", "sandhill")


def _linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def _gamma(c):
    c = min(max(c, 0.0), 1.0)
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


def _rgb(hex_color):
    h = hex_color.lstrip("#")
    if len(h) == 3:
        h = "".join(c * 2 for c in h)
    return [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]


def luminance(hex_color):
    r, g, b = (_linear(c) for c in _rgb(hex_color))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def _to_oklch(hex_color):
    r, g, b = (_linear(c) for c in _rgb(hex_color))
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    L = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
    a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    return L, (a * a + bb * bb) ** 0.5, __import__("math").atan2(bb, a)


def _from_oklch(L, C, H):
    import math
    a, b = C * math.cos(H), C * math.sin(H)
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    rgb = (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
           -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
           -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)
    if any(c < -1e-4 or c > 1 + 1e-4 for c in rgb):
        return None
    return "#" + "".join(f"{round(_gamma(c) * 255):02x}" for c in rgb)


def _hex(rgb):
    return "#" + "".join(f"{round(max(0.0, min(1.0, c)) * 255):02x}" for c in rgb)


def blend(base, ink, alpha):
    """`ink` over `base` at `alpha` (sRGB, as a wash is drawn)."""
    b, i = _rgb(base), _rgb(ink)
    return _hex([b[k] * (1 - alpha) + i[k] * alpha for k in range(3)])


def seen(hex_color, vision):
    """`hex_color` as seen with a colour-vision difference (VISION)."""
    if vision is None:
        return hex_color
    m = VISION[vision]
    v = [_linear(c) for c in _rgb(hex_color)]
    return _hex([_gamma(max(0.0, min(1.0, sum(m[i][j] * v[j] for j in range(3)))))
                 for i in range(3)])


def oklab_distance(a, b):
    """OKLab distance x 100 (about 2 is just noticeable on large swatches)."""
    import math
    def lab(c):
        L, C, H = _to_oklch(c)
        return (L, C * math.cos(H), C * math.sin(H))
    return 100 * math.dist(lab(a), lab(b))


def surfaces(dark):
    """Every surface a file icon may sit on, in the theme (see GLASS)."""
    out = []
    for glass in GLASS[0 if dark else 1]:
        out.append(glass)
        if dark:
            out += [blend(glass, "#ffffff", 0.07), blend(glass, "#ffffff", 0.20)]
        else:
            out.append(blend(glass, "#0a0a0a", 0.07))
    if not dark:
        out.append("#ffffff")
    return out


def check_families():
    """The checks that fail the build (the plan's "Checks"): each colour
    reads on the side pane and on every surface; families stay apart with
    every colour vision; the grey stays apart from every family; a folder's
    emblem reads on its body. Numbers are compared as the plan states them,
    to one decimal."""
    def one(x):
        return round(x + 1e-9, 1)
    for t, dark in ((0, True), (1, False)):
        theme = "dark" if dark else "light"
        for name, pair in FAMILIES.items():
            colour = pair[t]
            if one(contrast(colour, SIDE_PANE[t])) < PANE_CONTRAST:
                raise ValueError(f"{name} ({theme}) is under {PANE_CONTRAST}:1 on the side pane")
            worst = min(contrast(colour, s) for s in surfaces(dark))
            if one(worst) < SURFACE_CONTRAST:
                raise ValueError(f"{name} ({theme}) is {worst:.2f}:1 on its worst surface")
            if one(contrast(colour, FOLDER_BODY[t])) < EMBLEM_CONTRAST:
                raise ValueError(f"{name} ({theme}) is under {EMBLEM_CONTRAST}:1 as a folder emblem")
        families = [n for n in FAMILIES if n != "neutral"]
        for vision in (None, *VISION):
            for i, a in enumerate(families):
                for b in families[i + 1:]:
                    d = oklab_distance(seen(FAMILIES[a][t], vision), seen(FAMILIES[b][t], vision))
                    if one(d) < FAMILY_DISTANCE:
                        raise ValueError(f"{a} and {b} ({theme}, {vision or 'normal'}) are {d:.1f} apart")
                d = oklab_distance(seen(FAMILIES["neutral"][t], vision), seen(FAMILIES[a][t], vision))
                if one(d) < GREY_DISTANCE:
                    raise ValueError(f"the grey and {a} ({theme}, {vision or 'normal'}) are {d:.1f} apart")


def shade(hex_color, by):
    """`hex_color` with its OKLCH lightness moved `by`, chroma trimmed to fit."""
    L, C, H = _to_oklch(hex_color)
    chroma = C
    while chroma >= 0:
        found = _from_oklch(max(0.0, min(1.0, L + by)), chroma, H)
        if found:
            return found
        chroma -= 0.005
    return "#000000"


def painted(svg):
    """The elements whose own paints are drawn (not a mask's or a clip
    path's insides), in document order."""
    skip = {f"{{{NS}}}mask", f"{{{NS}}}clipPath"}
    def walk(node):
        if node.tag in skip:
            return
        yield node
        for child in node:
            yield from walk(child)
    return list(walk(svg))


def repaint(nodes, convert):
    """Passes every hex colour of `nodes` through `convert`."""
    paint = re.compile(r"#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b")
    for node in nodes:
        for attr in ("fill", "stroke", "stop-color", "style"):
            value = node.get(attr)
            if value:
                node.set(attr, paint.sub(lambda m: convert(m.group(0)), value))


def _full(hex_color):
    color = hex_color.lower()
    return "#" + "".join(c * 2 for c in color[1:]) if len(color) == 4 else color


def paint_file(svg, ident, family, source, dark):
    """A file icon in its family's colour for the theme: its main colour
    the family's, another colour the shade the source map gives it
    (`shades`: offsets in OKLCH lightness, at most MOST_SHADE apart unless
    the icon is grey), greys the grey. `main` names the main colour when
    an icon has more than one."""
    t = 0 if dark else 1
    colour = FAMILIES[family][t]
    grey = FAMILIES["neutral"][t]
    shades = {_full(c): by for c, by in source.get("shades", {}).items()}
    main = _full(source["main"]) if "main" in source else None
    paints = re.compile(r"#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b")
    found = []
    for node in painted(svg):
        for attr in ("fill", "stroke", "stop-color", "style"):
            found += [_full(c) for c in paints.findall(node.get(attr) or "")]
    chromatic = sorted({c for c in found if _to_oklch(c)[1] >= GREYISH})
    if family != "neutral" and main is None:
        if len(chromatic) > 1 and not set(chromatic[1:]) <= shades.keys() | {chromatic[0]}:
            raise ValueError(f"{ident}: several colours {chromatic}; name its `main` and `shades`")
        main = next((c for c in chromatic if c not in shades), None)
    for c, by in shades.items():
        if family != "neutral" and abs(by) > MOST_SHADE + 1e-9:
            raise ValueError(f"{ident}: shade {c} is {by} from its main colour")

    def convert(c):
        c = _full(c)
        if c in shades:
            return shade(grey if family == "neutral" else colour, shades[c])
        if family == "neutral" or _to_oklch(c)[1] < GREYISH:
            return grey
        if c == main:
            return colour
        raise ValueError(f"{ident}: colour {c} has no shade; give it one in `shades`")
    repaint(painted(svg), convert)


def paint_folder(svg, family, dark):
    """A folder for the theme: the quiet body (`…-folder`), its emblem
    (`…-motive`) in the family's colour."""
    t = 0 if dark else 1
    for node in svg.iter():
        ident = node.get("id") or ""
        if ident.endswith("-folder"):
            node.set("fill", FOLDER_BODY[t])
            node.attrib.pop("style", None)
        elif ident.endswith("-motive"):
            repaint(painted(node), lambda c: FAMILIES[family][t])


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def normalize(path, ident, monochrome, logo, filled=False, recolor=None, strip_style=False,
              view_box=None):
    """Fit original geometry into 16px; UI masks follow the surrounding ink.

    Logos can use a small light backplate for dark artwork. Source maps may
    override individual paint colours without changing vendored originals,
    drop a source's <style> (e.g. prefers-color-scheme rules the app's
    SVG renderer cannot follow), and crop to the mark with their own
    viewBox when the original keeps empty margins. Prefix SVG ids so
    gradients remain local in the mockup.
    """
    source_text = path.read_text()
    root = ET.fromstring(source_text)
    if strip_style:
        for parent in list(root.iter()):
            for child in list(parent):
                if child.tag == f"{{{NS}}}style":
                    parent.remove(child)
    paints = {color.lower(): replacement for color, replacement in (recolor or {}).items()}
    view = view_box or root.get("viewBox")
    if view:
        x, y, width, height = map(float, re.split(r"[\s,]+", view.strip()))
    else:
        x = y = 0
        width = float(root.get("width", "16").removesuffix("px"))
        height = float(root.get("height", "16").removesuffix("px"))
    inset = 2 if logo else 0
    scale = (16 - inset * 2) / max(width, height)
    tx = (16 - width * scale) / 2 - x * scale
    ty = (16 - height * scale) / 2 - y * scale
    prefix = ident.replace(".", "-") + "-"
    ids = {node.get("id") for node in root.iter() if node.get("id")}
    for node in root.iter():
        for key, value in list(node.attrib.items()):
            if key == "id":
                node.set(key, prefix + value)
            else:
                for old in ids:
                    value = value.replace(f"url(#{old})", f"url(#{prefix}{old})")
                    if key.endswith("href") and value == "#" + old:
                        value = "#" + prefix + old
                node.set(key, value)
        if paints:
            for attr in ("fill", "stroke"):
                value = node.get(attr)
                if value is not None:
                    node.set(attr, paints.get(value.strip().lower(), value))
            if "style" in node.attrib:
                node.set("style", re.sub(
                    r"((?:^|;)\s*(?:fill|stroke)\s*:\s*)([^;]+)",
                    lambda match: match[1] + paints.get(match[2].strip().lower(), match[2]),
                    node.attrib["style"], flags=re.I,
                ))
        if monochrome:
            for attr in ("fill", "stroke"):
                value = node.get(attr)
                if value is not None and value not in ("none", "transparent"):
                    node.set(attr, "currentColor")
            # Upstream action icons normally use presentation attributes;
            # handle inline paints too without discarding opacity/geometry.
            if "style" in node.attrib:
                node.set("style", re.sub(
                    r"(fill|stroke)\s*:\s*(?!none\b|transparent\b)[^;]+",
                    r"\1:currentColor", node.attrib["style"],
                ))
    if monochrome and filled:
        root.set("fill", "currentColor")
    attrs = {k: v for k, v in root.attrib.items()
             if k not in ("viewBox", "width", "height", "version", "id")}
    if monochrome:
        attrs.setdefault("fill", "currentColor")
    group = ET.Element(f"{{{NS}}}g", attrs)
    group.set("transform", f"matrix({scale:g} 0 0 {scale:g} {tx:g} {ty:g})")
    group.extend(list(root))
    output = ET.Element(f"{{{NS}}}svg", {"viewBox": "0 0 16 16"})
    for comment in re.findall(r"<!--(.*?)-->", source_text, re.S):
        output.append(ET.Comment(comment))
    if logo:
        ET.SubElement(output, f"{{{NS}}}rect", {
            "x": "1", "y": "1", "width": "14", "height": "14", "rx": "4",
            "fill": "#fff", "stroke": "#808080", "stroke-opacity": ".25",
            "stroke-width": ".6",
        })
    output.append(group)
    return output


def body(svg):
    return "".join(ET.tostring(node, encoding="unicode") for node in svg)


def check_line(ident, svg, paint):
    """How a control icon is painted (Juanjose, 2026-11-26): `stroke`, one line
    width set once on its group, so the app can write the line for each
    size; or `fill`, no line at all (only Tux). Parts may fill (the tag's
    hole, the favourite star, the filled stop) but never set a width."""
    def width(node):
        style = re.search(r"stroke-width\s*:\s*([^;]+)", node.get("style") or "")
        return node.get("stroke-width") or (style and style[1].strip())

    groups = [node for node in svg if node.tag == f"{{{NS}}}g"]
    if len(groups) != 1:
        raise ValueError(f"{ident}: a control icon is one group, not {len(groups)}")
    group = groups[0]
    parts = [node for node in group.iter() if node is not group and width(node)]
    if paint == "stroke":
        if group.get("stroke") != "currentColor" or not width(group):
            raise ValueError(f"{ident}: a stroked icon sets its line on its group")
        if parts:
            raise ValueError(f"{ident}: a line width on a part ({len(parts)}), not only its group")
    elif paint == "fill":
        if width(group) or parts or any(
                node.get("stroke") not in (None, "none") for node in group.iter()):
            raise ValueError(f"{ident}: a filled icon has no line")
    else:
        raise ValueError(f"{ident}: paint is stroke or fill, not {paint!r}")


def preview(reg):
    groups = {}
    for ident, item in reg["icons"].items():
        group = item.get("group", item["kind"])
        groups.setdefault(group, []).append((ident, item))
    order = ["window", "edit", "files", "run", "resources", "plots", "git",
             "agent", "arrows", "file", "folder", "agent_chips", "language"]
    labels = {"window": "Window & toolbar", "edit": "Edit & document",
              "files": "Files & navigation", "run": "Running code",
              "resources": "Resources", "plots": "Plots & help", "git": "Git",
              "agent": "Agent controls", "arrows": "Arrows", "file": "File types",
              "folder": "Folders", "agent_chips": "Integrations",
              "language": "Languages & runtimes"}
    sections = []
    light_sections = []
    for group in order:
        items = groups.get("agent" if group == "agent_chips" else group, [])
        if group in ("agent", "agent_chips"):
            kind = "system" if group == "agent" else "agent"
            items = [(ident, item) for ident, item in items if item["kind"] == kind]
        cells = []
        for ident, item in items:
            svg = (HERE / item["file"]).read_text()
            title = html.escape(item["label"] + " · " + item["source"]["path"], quote=True)
            cells.append(f'<figure title="{title}">{svg}<figcaption>{ident}</figcaption></figure>')
        sections.append(f'<section><h2>{labels[group]}</h2><div class="grid">{"".join(cells)}</div></section>')
        if group in ("file", "folder"):
            light_cells = []
            for ident, item in items:
                svg = (HERE / item.get("light", item["file"])).read_text()
                title = html.escape(item["label"] + " · light theme", quote=True)
                light_cells.append(f'<figure title="{title}">{svg}<figcaption>{ident}</figcaption></figure>')
            light_sections.append((len(sections) - 1,
                f'<section><h2>{labels[group]}</h2><div class="grid">{"".join(light_cells)}</div></section>'))
    run = (HERE / "system/run.svg").read_text()
    states = "".join(f'<button class="st {cls}" {attrs}>{run}<span>{label}</span></button>'
                     for cls, attrs, label in [("", "", "Rest"), ("hover", "", "Hover"),
                                               ("sel", 'aria-pressed="true"', "Selected"),
                                               ("", "disabled", "Disabled")])
    sections.append(f'<section><h2>States</h2><div class="states">{states}</div></section>')
    content = "".join(sections)
    # The light column shows the light theme's file and folder icons.
    light = list(sections)
    for index, section in light_sections:
        light[index] = section
    light_content = "".join(light)
    return f'''<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Sandhill icons · Gruvbox Material + Lucide + Developer Icons</title><style>
body {{ margin:0; font:12px/1.4 -apple-system,system-ui,sans-serif; }}
.cols {{ display:grid; grid-template-columns:1fr 1fr; }}
.theme {{ padding:18px 22px; background:#f3f3f4; color:#24262a; }}
.theme.dark {{ background:#24262a; color:#edf0f3; }}
h1 {{ font-size:15px; margin:0 0 4px; }}
.sub,figcaption {{ opacity:.7; }}
h2 {{ font-size:11px; text-transform:uppercase; margin:14px 0 6px; }}
.grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(86px,1fr)); gap:2px; }}
figure {{ margin:0; padding:6px 2px; display:flex; flex-direction:column;
 align-items:center; gap:4px; border-radius:6px; }}
figure svg {{ width:16px; height:16px; }}
figcaption {{ font-size:10px; text-align:center; overflow-wrap:anywhere; }}
.states {{ display:flex; gap:4px; flex-wrap:wrap; }}
.st {{ display:flex; align-items:center; gap:6px; font:inherit; color:inherit;
 background:none; border:0; border-radius:6px; padding:5px 8px; }}
.st svg {{ width:16px; height:16px; }}
.st.hover {{ background:color-mix(in srgb,currentColor 9%,transparent); }}
.st.sel {{ background:color-mix(in srgb,#4981c1 16%,transparent); }}
.st:disabled {{ opacity:.38; }}
@media(max-width:900px) {{ .cols {{ grid-template-columns:1fr; }} }}
</style></head><body><div class="cols">
<div class="theme"><h1>Sandhill icons</h1><p class="sub">Gruvbox Material (repainted) + Lucide + Developer Icons · 16px · Light (file and folder colours from each family's light colour)</p>{light_content}</div>
<div class="theme dark"><h1>Sandhill icons</h1><p class="sub">Same assets · Dark</p>{content}</div>
</div></body></html>'''


def main():
    check_families()
    catalog = json.loads((HERE / "catalog.json").read_text())
    sources = {}
    for name in ("system-sources.json", "content-sources.json"):
        entries = json.loads((HERE / name).read_text())
        if sources.keys() & entries.keys():
            raise ValueError(f"Duplicate icon source in {name}")
        sources.update(entries)
    if sources.keys() != catalog["icons"].keys():
        raise ValueError(f"Icon source coverage mismatch: {sources.keys() ^ catalog['icons'].keys()}")
    reg = copy.deepcopy(catalog)
    reg["source"] = "docs/design/ui/icons/build.py"
    reg["libraries"] = json.loads((HERE / "vendor/libraries.json").read_text())
    artwork = {}
    for ident, item in reg["icons"].items():
        source = sources[ident]
        path = HERE / "vendor" / source["library"] / source["path"]
        svg = normalize(
            path, ident, item["kind"] == "system",
            source.get("backplate", source["library"] == "developer"),
            source.get("filled", False),
            source.get("recolor"),
            source.get("strip_style", False),
            source.get("viewBox"),
        )
        # Files and folders, and a language mark Sandhill draws itself (the
        # shell's prompt), take their family's colour in each theme.
        coloured = item["kind"] in ("file", "folder") or (
            item["kind"] == "language" and "family" in item)
        if coloured and item.get("family") not in FAMILIES:
            raise ValueError(f"{ident} has no family (catalog.json: one of {', '.join(FAMILIES)})")
        if coloured and source["library"] not in REPAINTED:
            raise ValueError(f"{ident}: file and folder artwork comes from {REPAINTED}")
        unthemed = copy.deepcopy(svg) if coloured else None
        if item["kind"] == "folder":
            paint_folder(svg, item["family"], dark=True)
        elif coloured:
            paint_file(svg, ident, item["family"], source, dark=True)
        if item["kind"] == "system":
            item["paint"] = source.get("paint", "stroke")
            check_line(ident, svg, item["paint"])
            svg.set("aria-hidden", "true")
        else:
            # SVG images do not inherit the app's text colour. Give generic
            # Lucide content symbols neutral ink; controls still inherit it.
            if source["library"] == "lucide":
                for node in svg.iter():
                    for attr in ("fill", "stroke"):
                        if node.get(attr) == "currentColor":
                            node.set(attr, "#808080")
            for each in (svg, unthemed) if unthemed is not None else (svg,):
                each.set("role", "img")
                each.set("aria-label", item["label"])
                ET.SubElement(each, f"{{{NS}}}title").text = item["label"]
        item["source"] = source
        write(HERE / item["file"], ET.tostring(svg, encoding="unicode") + "\n")
        artwork[ident] = body(svg)
        # The light theme's version, painted from each family's light colour
        # (a designed pair, not the dark colours darkened).
        light_path = HERE / item["file"].replace(".svg", ".light.svg")
        if unthemed is not None:
            light = unthemed
            if item["kind"] == "folder":
                paint_folder(light, item["family"], dark=False)
            else:
                paint_file(light, ident, item["family"], source, dark=False)
            item["light"] = item["file"].replace(".svg", ".light.svg")
            write(light_path, ET.tostring(light, encoding="unicode") + "\n")
        elif light_path.exists():
            light_path.unlink()
    write(HERE / "registry.json", json.dumps(reg, indent=1) + "\n")
    rows = ["# Sandhill icon sources", "", "Generated by `build.py` from the two source maps.",
            "Original files and licenses are in `vendor/`; pinned revisions are in `vendor/libraries.json`.",
            "", "| Sandhill ID | Legacy mockup IDs | Source | Substitution note |",
            "|---|---|---|---|"]
    for ident, item in reg["icons"].items():
        source = item["source"]
        rows.append(f"| `{ident}` | {', '.join(item.get('v31', []))} | `{source['library']}/{source['path']}` | {source.get('note', '')} |")
    rows += ["", "File/folder association rules are preserved in `catalog.json`.",
             "Compression suffixes are stripped before extension matching, so `.fastq.gz` remains FASTQ."]
    write(HERE / "MAPPING.md", "\n".join(rows) + "\n")
    js = {"bio": {ident[5:]: artwork[ident] for ident in artwork if ident.startswith("file.")},
          "folders": {ident[7:]: artwork[ident] for ident in artwork if ident.startswith("folder.")},
          "resolve": reg["resolve"],
          "lang": {key: artwork["lang." + name] for key, name in
                   [("r", "r"), ("py", "python"), ("nf", "nextflow"), ("sh", "shell")]}}
    block = "/* ICONS32 (generated by icons/build.py; edit source maps there) */\nconst ICONS32 = " + json.dumps(js, separators=(",", ":")) + ";\n/* /ICONS32 */"
    text = MOCKUP.read_text()
    text, replaced = re.subn(r"/\* ICONS32 .*?/\* /ICONS32 \*/", lambda _: block, text, flags=re.S)
    if replaced != 1:
        raise ValueError("Missing or duplicate generated mockup block")
    for ident, item in reg["icons"].items():
        if item["kind"] not in ("system", "agent"):
            continue
        ids = item.get("v31") or (["i-" + ident.replace(".", "-")] if item["kind"] == "system" else [])
        for old in ids:
            symbol = f'<symbol id="{old}" viewBox="0 0 16 16">{artwork[ident]}</symbol>'
            pattern = rf'<symbol id="{re.escape(old)}"[^>]*>.*?</symbol>'
            text, count = re.subn(pattern, lambda _: symbol, text, flags=re.S)
            if count == 0:
                if item.get("v31"):
                    raise ValueError(f"Missing legacy symbol {old}")
                # New controls have no legacy slot. Generate their sprite
                # entry beside the existing controls, rather than hand-copying SVG.
                text = text.replace("</svg>", f"  {symbol}\n</svg>", 1)
    if text != MOCKUP.read_text():
        MOCKUP.write_text(text)
    write(HERE / "preview.html", preview(reg))
    print("icons:", dict(Counter(item["kind"] for item in reg["icons"].values())),
          "| sources:", dict(Counter(source["library"] for source in sources.values())))


if __name__ == "__main__":
    main()
