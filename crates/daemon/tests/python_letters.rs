//! Names in Chinese, Japanese or Korean in the figures that Python draws
//! (Juanjose, 2026-12-29), as the Python Guide's. On a Linux computer without
//! such a font, as GitHub's, they say which letters are missing.

use crate::common;

const LETTERS: &str = include_str!("../assets/quick/letters.py");
const GUIDE: [&str; 2] = [
    include_str!("../assets/quick/quick.py"),
    include_str!("../assets/quick/python_figures.py"),
];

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
