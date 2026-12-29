//! Names in Chinese, Japanese or Korean in the figures that Python draws
//! (Juanjose, 2026-12-29): in the Python Guide, the blot for a figure and the
//! uncropped blots, and the Immunofluorescence Guide's pictures for a paper.
//! On a Linux computer without such a font, as GitHub's, they say which
//! letters are missing.

use crate::common;

const LETTERS: &str = include_str!("../assets/quick/letters.py");
const GUIDE: [&str; 2] = [
    include_str!("../assets/quick/quick.py"),
    include_str!("../assets/quick/python_figures.py"),
];
const CELLS: &str = include_str!("../assets/quick/images/cells.py");
const BLOTS: &str = include_str!("../assets/quick/blots/blots.py");

/// Runs `check` after the Guides' own `parts` with the test's Python, when it
/// has `packages`.
fn run(packages: &[&str], parts: &[&str], check: &str) {
    let Some(python) = common::python() else {
        return;
    };
    if !common::python_has(&python, packages) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let script = dir.path().join("letters.py");
    std::fs::write(&script, format!("{}\n{check}", parts.join("\n"))).unwrap();
    let out = common::python_command(&python)
        .arg(&script)
        .env("MPLCONFIGDIR", dir.path())
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "done");
}

/// What the Guides say a figure lacks is what matplotlib warned of as it drew
/// the figure; on a Mac that is nothing.
const DRAWN: &str = r#"
import re, sys, warnings
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

WORDS = ["对照 1", "雄激素处理（24 小时）", "세포 A", "細胞 か", "CD8⁺ T – γδ", "Vehicle"]
OWN = list(matplotlib.rcParams["font.family"])


def picture(words, fonts):
    """A figure with `words`, its bytes, and the letters that matplotlib had no font for."""
    with plt.rc_context({"font.family": fonts}), warnings.catch_warnings(record=True) as heard:
        warnings.simplefilter("always")
        figure, ax = plt.subplots(figsize=(6, 4), layout="constrained")
        ax.bar(words, range(1, len(words) + 1))
        ax.set_title(words[0])
        data = io.BytesIO()
        figure.savefig(data)
        said = figure_lacks(figure)
    plt.close(figure)
    missing = {chr(int(m[1])) for w in heard if (m := re.search(r"Glyph (\d+)", str(w.message)))}
    return data.getvalue(), missing, said


fonts = [*OWN, *lettered_fonts()]
_, missing, said = picture(WORDS, fonts)
assert set(said) == missing, (said, missing)
assert sys.platform != "darwin" or not said, said
# With no such font on the computer, each is named.
_, missing, said = picture(WORDS, OWN)
assert set(said) == missing >= set("对照雄激素（세포細か"), (said, missing)
# Plain English is drawn as before.
assert picture(WORDS[-1:] + ["R1881"], fonts)[0] == picture(WORDS[-1:] + ["R1881"], OWN)[0]

# The step's sentence names them, once.
def run_guide(*_):
    return {"sentence": "Done.", "figures": [{"file": "a.png", "label": "A", "lacks": ["对", "照"]}, {"file": "b.png", "label": "B", "lacks": ["照"]}, {"file": "c.png", "label": "C", "lacks": []}]}

out = io.StringIO()
with contextlib.redirect_stdout(out):
    sandhill_quick("{}", "x", "{}")
reply = json.loads(out.getvalue().split("SANDHILL_QUICK_x:")[1])
assert reply["sentence"] == "Done. Python finds no font for 对 and 照 on this computer: the figure has an empty box for each.", reply
assert reply["figures"] == [{"file": f"{f}.png", "label": f.upper()} for f in "abc"], reply
assert no_font_for(list("甲乙丙丁戊己庚")).startswith("Python finds no font for 甲, 乙, 丙, 丁, 戊 and 2 other letters on"), no_font_for(list("甲乙丙丁戊己庚"))
print("done")
"#;

#[test]
fn what_a_figure_lacks_is_what_matplotlib_warned_of() {
    let [quick, figures] = GUIDE;
    run(&["matplotlib"], &[quick, LETTERS, figures], DRAWN);
}

/// Pillow takes one font for a whole label.
const PANELS: &str = r#"
from PIL import Image, ImageDraw

def drawn(word, label):
    image = Image.new("L", (60, 60))
    ImageDraw.Draw(image).text((5, 5), word, font=paper_font(20, label), fill=255)
    return image.tobytes()

for label in ("CD31（血管）", "平滑肌 αSMA", "세포", "核 DAPI µ²"):
    lacks = letters_lacking([label], ["DejaVu Sans", *lettered_fonts()])
    boxes = [letter for letter in label if not letter.isspace() and drawn(letter, label) == drawn("\uffff", label)]
    assert set(boxes) >= set(lacks) and (lacks or not boxes), (label, boxes, lacks)
assert paper_font(20, "αSMA + DAPI").path == paper_font(20).path
print("done")
"#;

#[test]
fn a_panels_label_has_a_font_with_all_its_letters() {
    run(
        &["numpy", "matplotlib", "PIL.Image"],
        &[LETTERS, CELLS],
        PANELS,
    );
}

/// The blot for a figure and the uncropped blots, from a made-up picture of
/// four lanes, with a font for their names and without.
const BLOT: &str = r#"
import warnings
import matplotlib
import tifffile
from matplotlib.figure import Figure

y, x = np.mgrid[:200, :320]
tifffile.imwrite("磷酸化 AKT.tif", (60000 - 40000 * np.exp(-((y - 100) / 9.0) ** 2) * (abs(x % 80 - 40) < 28)).astype(np.uint16))
picture = {"path": "磷酸化 AKT.tif", "name": "磷酸化 AKT.tif", "sha256": "0", "width": 320, "height": 200, "bits": 16,
           "lanes": [[i * 80 + 10, i * 80 + 70, name, True] for i, name in enumerate(["对照组", "雄激素", "Enza", "2 h"])],
           "cuts": [{"left": 5, "right": 300, "top": 70, "bottom": 130, "label": "磷酸化 AKT (figure)"}]}
request = {"out": ".", "lanes": [[i * 80 + 10, i * 80 + 70, i + 1] for i in range(4)], "strips": [{"protein": "磷酸化 AKT", "picture": picture, "top": 70, "bottom": 130}],
           "header": [{"label": "处理", "values": ["对照组", "雄激素", "Enza", "2 h"]}]}
own = list(matplotlib.rcParams["font.family"])
write = Figure.text
for fonts in (LETTERED, ()):
    LETTERED = fonts
    matplotlib.rcParams["font.family"] = own
    texts = []
    Figure.text = lambda self, *a, **k: (texts.append((a[2], k.get("rotation"))), write(self, *a, **k))[1]
    with warnings.catch_warnings(record=True) as heard:
        warnings.simplefilter("always")
        figure_action(request)
        uncropped_action({"out": ".", "pictures": [picture]})
    boxes = any("Glyph" in str(w.message) for w in heard)
    assert sum(text == NO_FONT for text, _ in texts) == (2 if boxes else 0), (boxes, texts)
    assert boxes == (not lettered_fonts()), [str(w.message) for w in heard]
    # Plain English says nothing of boxes, whatever fonts there are.
    assert figure_fonts(["Vehicle", "αSMA", "2 h"]) is None
    # Lanes this far apart have room for three Chinese letters.
    assert dict(texts)["对照组"] == 0 and dict(texts)["Enza"] == 35, texts
assert narrow("siR", 1) and narrow("对照组", 20) and not narrow("对照组", 19) and not narrow("siAR", 99)
print("done")
"#;

#[test]
fn a_blots_names_have_a_font_or_the_blot_says_so() {
    run(
        &["numpy", "scipy", "tifffile", "PIL.Image", "matplotlib"],
        &[LETTERS, BLOTS.split("if __name__ ==").next().unwrap()],
        BLOT,
    );
}
