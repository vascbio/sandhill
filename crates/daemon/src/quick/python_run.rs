//! Python's Quick Tools runner. The quiet definition uses Sandhill's own
//! source. The visible command carries only the request and its reply token.

use std::io::Write;
use std::path::Path;

use anyhow::Result;
use sandhill_proto::{QuickRequest, SCSA_DATABASE, hex};
use sha2::{Digest, Sha256};

use super::guided_python::RunContext;
use super::run::FigureTarget;
use super::staged::Stage;
use super::{pathway_libraries, scsa};

pub(super) const SCRIPT: &str = concat!(
    "import sys\n",
    "_sandhill_had_guard = any(getattr(f, '_sandhill_omicverse_privacy', False) for f in sys.meta_path)\n",
    include_str!("../../assets/omicverse_privacy.py"),
    "\n",
    include_str!("../../assets/quick/omicverse_version.py"),
    "\n",
    include_str!("../../assets/quick/quick.py"),
    "\n",
    include_str!("../../assets/quick/python_words.py"),
    "\n",
    include_str!("../../assets/quick/python_sheets.py"),
    "\n",
    include_str!("../../assets/quick/letters.py"),
    "\n",
    include_str!("../../assets/quick/python_figures.py"),
    "\n",
    include_str!("../../assets/quick/python_quality.py"),
    "\n",
    include_str!("../../assets/quick/python_quality_plots.py"),
    "\n",
    include_str!("../../assets/quick/python_normalise.py"),
    "\n",
    include_str!("../../assets/quick/python_clusters.py"),
    "\n",
    include_str!("../../assets/quick/python_markers.py"),
    "\n",
    include_str!("../../assets/quick/python_names.py"),
    "\n",
    include_str!("../../assets/quick/python_sccoda.py"),
    "\n",
    include_str!("../../assets/quick/python_compare.py"),
    "\n",
    include_str!("../../assets/quick/python_pathways.py"),
);

/// JSON strings are also Python string literals.
pub(super) fn literal(s: &str) -> String {
    serde_json::to_string(s).expect("a string always serializes")
}

pub(super) fn source() -> String {
    format!(
        "SCSA_REFERENCE = ({}, {}, {})\nPATHWAY_REFERENCE_JSON = {}\nPATHWAY_MOUSE_NOTE = {}\nGUIDED_RECORD = {}\nSC_PYTHON_NAMED = {}\n{SCRIPT}",
        literal(SCSA_DATABASE),
        scsa::BYTES,
        literal(scsa::SHA256),
        literal(pathway_libraries::MANIFEST),
        literal(pathway_libraries::MOUSE_NOTE),
        literal(sandhill_proto::GUIDED_RECORD),
        literal(sandhill_proto::SC_PYTHON_NAMED),
    )
}

pub(super) fn write_templates(project: &Path) -> Result<()> {
    let path = project.join(".sandhill/quick.py");
    let script = format!(
        "REPORT_TESTED_OMICVERSE = {}\n{}\n{}",
        literal(super::guided_python::TESTED),
        source(),
        include_str!("../../assets/quick/python_report.py"),
    );
    if std::fs::read_to_string(&path).ok().as_deref() != Some(&script) {
        let mut temp = tempfile::NamedTempFile::new_in(project.join(".sandhill"))?;
        temp.write_all(script.as_bytes())?;
        temp.persist(path)?;
    }
    Ok(())
}

/// The Guide's Python code and its digest, worked out once: both were
/// made again for every request.
fn script_and_digest() -> &'static (String, String) {
    static SCRIPT_AND_DIGEST: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    SCRIPT_AND_DIGEST.get_or_init(|| {
        let script = source();
        let digest = hex(&Sha256::digest(script.as_bytes()));
        (script, digest)
    })
}

/// Quiet code that prints `True` when this version of the Guide's code is
/// already in the session: a few bytes, where [`define_code`] carries all
/// 150 KB of it, which cost 98 ms of every request for Python to read and
/// set aside (`docs/design/performance-plan.md`, phase 3), as R's did
/// before phase 1.
pub(crate) fn defined_code() -> String {
    let (_, digest) = script_and_digest();
    format!(
        "print(globals().get('_sandhill_quick_py_digest') == '{digest}' and callable(globals().get('_sandhill_quick_py')))"
    )
}

pub(crate) fn define_code() -> String {
    let (script, digest) = script_and_digest();
    let source = literal(script);
    format!(
        "if globals().get('_sandhill_quick_py_digest') != '{digest}':\n    \
             _sandhill_quick_py_scope = {{}}\n    \
             exec(compile({source}, 'quick.py', 'exec'), _sandhill_quick_py_scope)\n    \
             _sandhill_quick_py = _sandhill_quick_py_scope['sandhill_quick']\n    \
             _sandhill_quick_py_digest = '{digest}'\n    \
             del _sandhill_quick_py_scope"
    )
}

pub(crate) fn visible_code(
    request: &QuickRequest,
    token: &str,
    context: Option<&RunContext>,
    figures: Option<&FigureTarget>,
    answer: Option<&Path>,
    staged: Option<&Stage>,
) -> Result<String> {
    let answer = answer.map_or_else(String::new, |file| {
        format!(", answer={}", literal(&file.to_string_lossy()))
    });
    // What it writes goes beside the results first: this is the project.
    let source = staged.map_or_else(String::new, |staged| {
        format!(", source={}", literal(&staged.root().to_string_lossy()))
    });
    Ok(format!(
        "_sandhill_quick_py({}, {}, {}, {}{answer}{source})",
        literal(&serde_json::to_string(request)?),
        literal(token),
        literal(&serde_json::to_string(&context)?),
        literal(&serde_json::to_string(&figures)?),
    ))
}

#[cfg(test)]
mod tests {
    /// Python's own look at where a file of the project really is.
    #[test]
    fn python_takes_results_that_a_link_leads_to() {
        let Some(python) = crate::test_runtime::python() else {
            return;
        };
        let source = include_str!("../../assets/quick/python_figures.py");
        let start = source.find("def guide_place(").unwrap();
        let place = source[start..].split("\n\n\n").next().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("places.py");
        let code = format!(
            r#"from pathlib import Path
import sys

{place}

top = Path(sys.argv[1]).resolve()
project, data, more = top / "Project", top / "data" / "results", top / "more"
for folder in (project, data, more):
    folder.mkdir(parents=True)
for file in (project / "record.json", data / "cells.csv", more / "terms.csv"):
    file.write_text("x")
(project / "results").symlink_to(data)
(data / "pathways").symlink_to(more)
(project / "theirs.csv").symlink_to(more / "terms.csv")
names = ("record.json", "results/cells.csv", "results/pathways/terms.csv", "theirs.csv")
assert [guide_place(project, project / name) for name in names] == [True, True, False, False]
(project / "results").unlink()
(project / "results").mkdir()
(project / "results" / "cells.csv").write_text("x")
(project / "results" / "theirs.csv").symlink_to(more / "terms.csv")
assert guide_place(project, project / "results" / "cells.csv")
assert not guide_place(project, project / "results" / "theirs.csv")
"#
        );
        std::fs::write(&script, code).unwrap();
        let ran = crate::test_runtime::python_command(&python)
            .arg(&script)
            .arg(temp.path())
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "{}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}
