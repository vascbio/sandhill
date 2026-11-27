//! Python's Quick Tools runner. The quiet definition uses Sandhill's own
//! source. The visible command carries only the request and its reply token.

use anyhow::Result;
use sandhill_proto::{QuickRequest, SCSA_DATABASE, hex};
use sha2::{Digest, Sha256};

use super::guided_python::RunContext;
use super::run::FigureTarget;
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
    include_str!("../../assets/quick/python_compare.py"),
    "\n",
    include_str!("../../assets/quick/python_pathways.py"),
);

/// JSON strings are also Python string literals.
fn literal(s: &str) -> String {
    serde_json::to_string(s).expect("a string always serializes")
}

pub(crate) fn define_code() -> String {
    let script = format!(
        "SCSA_REFERENCE = ({}, {}, {})\nPATHWAY_REFERENCE_JSON = {}\nPATHWAY_MOUSE_NOTE = {}\nGUIDED_RECORD = {}\nSC_PYTHON_NAMED = {}\n{SCRIPT}",
        literal(SCSA_DATABASE),
        scsa::BYTES,
        literal(scsa::SHA256),
        literal(pathway_libraries::MANIFEST),
        literal(pathway_libraries::MOUSE_NOTE),
        literal(sandhill_proto::GUIDED_RECORD),
        literal(sandhill_proto::SC_PYTHON_NAMED),
    );
    let digest = hex(&Sha256::digest(script.as_bytes()));
    let source = literal(&script);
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
    context: &RunContext,
    figures: Option<&FigureTarget>,
) -> Result<String> {
    Ok(format!(
        "_sandhill_quick_py({}, {}, {}, {})",
        literal(&serde_json::to_string(request)?),
        literal(token),
        literal(&serde_json::to_string(context)?),
        literal(&serde_json::to_string(&figures)?),
    ))
}
