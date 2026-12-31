//! Wire protocol between Sandhill clients (the Mac app, the `sandhill` CLI)
//! and the `sandhilld` daemon.
//!
//! Framing is one JSON object per line in both directions. A client sends
//! [`Request`]s; the daemon answers each with a [`ServerMessage::Response`]
//! carrying the same `id`, and pushes [`ServerMessage::Event`]s for sessions
//! the client subscribed to. The same stream works over a Unix socket or over
//! `ssh host sandhilld attach`.

mod atac;
mod bench_design;
pub mod bench_samples;
mod blots;
mod bounded;
mod cellmap;
pub mod checks;
mod chip_design;
pub mod client;
mod connectors;
mod design;
mod figure;
mod files;
mod geo;
mod git;
mod guide_ai;
mod guide_approved;
mod guide_asked;
mod guided;
mod h5ad;
mod install;
mod packages;
mod pipeline;
mod projects;
mod qpcr;
mod quick;
mod reads;
#[cfg(test)]
mod rules;
mod sessions;
mod signal;
mod skills;
pub mod skips;
mod step_runs;
mod system;
mod tables;
mod terminals;
mod usage;

pub use atac::*;
pub use bench_design::*;
pub use cellmap::*;
pub use chip_design::*;
pub use connectors::*;
pub use design::*;
pub use figure::*;
pub use files::*;
pub use geo::*;
pub use git::*;
pub use guide_ai::*;
pub use guide_approved::*;
pub use guide_asked::*;
pub use guided::*;
mod imaging;
pub use blots::*;
mod measure;
mod notes;
pub use h5ad::*;
pub use imaging::*;
pub use install::*;
pub use measure::*;
pub use notes::*;
pub use packages::*;
pub use pipeline::*;
pub use projects::*;
pub use qpcr::*;
pub use quick::*;
pub use reads::*;
pub use sessions::*;
pub use signal::*;
pub use skills::*;
pub use step_runs::*;
pub use system::*;
pub use tables::*;
pub use terminals::*;
pub use usage::*;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bumped whenever a change is not backwards compatible.
pub const PROTOCOL_VERSION: u32 = 8;

pub const EVENT_RUN_STARTED: &str = "sandhill.run_started";
pub const EVENT_RUN_FINISHED: &str = "sandhill.run_finished";
pub const EVENT_SESSION_ENDED: &str = "sandhill.session_ended";
/// `View(df)` (R) or `%view df` (Python) ran: `{title}` is what to open in
/// the Data Explorer, as typed.
pub const EVENT_VIEW: &str = "sandhill.view";
/// Running code asks the user something (`input()`, R's `browser()`):
/// `{prompt, password, header}`, on the run that asks. `header` is the
/// kernel's request header, for the daemon's own use. Answered with
/// [`Call::Input`].
pub const EVENT_INPUT_REQUEST: &str = "sandhill.input_request";
/// The question of the run was answered; the answer itself is journaled as
/// the run's stdout, after the prompt (a password as the prompt alone).
pub const EVENT_INPUT_REPLY: &str = "sandhill.input_reply";

/// Sandhill's one folder for its own files, relative to the home folder,
/// on a Mac, on Linux and on servers alike (Juanjose, 2026-11-20;
/// `docs/design/clean-footprint-plan.md`, section 6).
pub const SANDHILL_DIR: &str = ".sandhill";
/// The daemon's state (history, outputs, kernels' files, logs, records).
/// `SANDHILL_STATE_DIR` still points it elsewhere.
pub const STATE_PATH: &str = ".sandhill/state";
/// The daemon on servers, and the helper programs.
pub const BIN_PATH: &str = ".sandhill/bin";
pub const DAEMON_PATH: &str = ".sandhill/bin/sandhilld";
/// What Sandhill installed of itself, with checksums.
pub const INSTALL_PATH: &str = ".sandhill/install";
/// Sandhill's own agent accounts.
pub const ACCOUNTS_PATH: &str = ".sandhill/accounts";
/// The app's settings, windows and servers list.
pub const APP_PATH: &str = ".sandhill/app";
/// The app's caches (previews).
pub const CACHE_PATH: &str = ".sandhill/cache";

/// Where Ark (Posit's R kernel) goes, relative to the home folder. The
/// daemon offers it as the `ark` kernel when R is on `PATH`. It is kept
/// off `PATH`: KDE has a program called `ark` too.
pub const ARK_PATH: &str = ".sandhill/bin/ark";
pub const TY_PATH: &str = ".sandhill/bin/ty";
pub const RUFF_PATH: &str = ".sandhill/bin/ruff";

/// Where earlier versions kept the daemon's files, each moved to its new
/// place on the first start when nothing from before is running:
/// `(old, new)`, relative to the home folder.
pub const OLD_DAEMON_LAYOUT: &[(&str, &str)] = &[
    (".local/state/sandhill", STATE_PATH),
    (".local/share/sandhill/bin", BIN_PATH),
    (".local/share/sandhill/install", INSTALL_PATH),
    (".local/share/sandhill/accounts", ACCOUNTS_PATH),
];

/// Where earlier versions installed the daemon on servers, relative to
/// the home folder; removed once the new one runs, when its manifest says
/// Sandhill put it there.
pub const OLD_DAEMON_PATH: &str = ".local/bin/sandhilld";

/// Key used in place of a large or binary output value that was moved to the
/// blob store. The value becomes `{"sandhill_blob": "<sha256>", "size": n}`,
/// with [`PIXELS_KEY`] for a picture.
pub const BLOB_KEY: &str = "sandhill_blob";

/// Beside [`BLOB_KEY`], a picture's `[width, height]` in pixels, so that its
/// place is known before it is fetched. Older daemons, and results saved by
/// them, leave it out.
pub const PIXELS_KEY: &str = "pixels";

/// Holds fields escaped from an inline MIME object, including an original
/// field of this very name if it was present.
const INLINE_MIME_FIELDS: &str = "sandhill_inline_mime_fields";

/// Protects the reserved blob key at the boundary where a kernel or a
/// notebook file supplies an inline MIME value. Other fields stay visible,
/// including the data and layout of a Plotly figure.
pub fn escape_mime_value(value: &mut Value) {
    let Some(fields) = value.as_object_mut() else {
        return;
    };
    let escaped: serde_json::Map<String, Value> = [BLOB_KEY, INLINE_MIME_FIELDS]
        .into_iter()
        .filter_map(|key| fields.remove(key).map(|value| (key.to_owned(), value)))
        .collect();
    if !escaped.is_empty() {
        fields.insert(INLINE_MIME_FIELDS.to_owned(), Value::Object(escaped));
    }
}

/// Restores fields escaped in an inline MIME object for a Jupyter file.
pub fn unescape_mime_value(value: &Value) -> Option<Value> {
    let escaped = value.get(INLINE_MIME_FIELDS)?.as_object()?;
    if value.get(BLOB_KEY).is_some()
        || escaped.is_empty()
        || escaped
            .keys()
            .any(|key| key != BLOB_KEY && key != INLINE_MIME_FIELDS)
    {
        return None;
    }
    let mut fields = value.as_object()?.clone();
    fields.remove(INLINE_MIME_FIELDS);
    fields.extend(escaped.clone());
    Some(Value::Object(fields))
}

/// Decodes base64 as kernels write it: IRkernel breaks it into lines of 72,
/// and padding may be left off.
pub fn decode_base64(text: &str) -> Result<Vec<u8>, base64::DecodeError> {
    use base64::Engine;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let text: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    LENIENT.decode(text)
}

/// Bytes as lowercase hexadecimal, the way checksums are written. Each
/// digit is looked up rather than formatted, as written for Kani's proof
/// of this rule, removed on 2026-12-06; the property test (`rules`)
/// checks it matches formatting.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0xf)]));
    }
    text
}

/// `word` as one word to a POSIX shell (`sh`): quoted whole, its own
/// quotes written as `'\''`. Built a character at a time, without
/// `format!` or `replace`, as written for Kani's proof of this rule,
/// removed on 2026-12-06; the property test (`rules`) checks it matches
/// them.
pub fn shell_quote(word: &str) -> String {
    let mut quoted = String::with_capacity(word.len() + 2);
    quoted.push('\'');
    for c in word.chars() {
        if c == '\'' {
            quoted.push_str(r"'\''");
        } else {
            quoted.push(c);
        }
    }
    quoted.push('\'');
    quoted
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Request {
    pub id: u64,
    /// The window's project for document history. Older daemons ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(flatten)]
    pub call: Call,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Call {
    /// Returns [`PingReply`].
    Ping,
    /// Returns `Vec<KernelspecInfo>`.
    ListKernelspecs,
    /// Starts a kernel. Returns [`SessionInfo`].
    StartSession {
        kernel: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// The project the session belongs to (its folder), for listing
        /// sessions per project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    /// The R or Python of `project`'s Guide or explored table (Juanjose,
    /// 2026-12-23, `docs/design/done/guide-background-plan.md`): the running one
    /// that an earlier call started with the same `kernel`, else a new one.
    /// Only these ever end by themselves ([`Call::CloseProject`]). Returns
    /// [`SessionInfo`].
    GuideSession {
        project: String,
        kernel: String,
    },
    /// This connection's window has closed `project`, or Sandhill quits:
    /// stops what the window still ran in the project's sessions for a Guide
    /// or an explored table, then ends each session that
    /// [`Call::GuideSession`] started, unless another window has the project
    /// open, or something else ran in it or still does. An explored table
    /// that isn't kept ends with all its sessions. Answered once they have
    /// ended. Returns the ids of those that did.
    CloseProject {
        project: String,
    },
    /// Runs a step of `project`'s Guide to its end, whether this window
    /// stays or not. Answered as soon as the run is written down, before
    /// anything is asked of R or Python; refused while another run goes on
    /// in the project. Its windows are told how it goes ([`STEP_RUN`]).
    /// Returns [`StepRunStarted`].
    StartStepRun {
        project: String,
        run: Box<StepRunStart>,
    },
    /// The run going on in `project`, or the last one until a window has
    /// shown how it ended ([`Call::SeenStepRun`]): `Option<StepRun>`. Asked
    /// by a window that opens the project; a result that couldn't be written
    /// is tried again first.
    CurrentStepRun {
        project: String,
    },
    /// Stops a run for good, also once the daemon has started again. One
    /// that has ended stays as it is.
    StopStepRun {
        project: String,
        run: String,
    },
    /// A window has shown how the run ended: it is forgotten, unless its
    /// result still waits to be written.
    SeenStepRun {
        project: String,
        run: String,
    },
    /// The steps of `project` whose saved tables lack figures that can be
    /// drawn from them now ([`StepRunWork::Missing`]): nothing that the
    /// tables were made from has changed since, nor the tables themselves.
    /// Returns `Vec<GuidedStepId>`.
    DrawableFigures {
        project: String,
    },
    /// The runs of every project on the device, the ended ones until a
    /// window has shown how they did: `Vec<StepRunNews>`. From now on this
    /// connection is told each change to them ([`STEP_RUN_NEWS`]).
    FollowStepRuns,
    /// What agents wait for in the projects on the device, open or not:
    /// `Vec<GuideCardNews>`. Those who follow the runs are told each change
    /// ([`GUIDE_CARD_NEWS`]).
    WaitingGuideCards,
    /// Returns `Vec<SessionInfo>`, including ended sessions.
    ListSessions,
    /// Kernel-native completion; never executes code or changes history.
    Complete {
        session: String,
        code: String,
        /// Unicode scalar offset (Jupyter), not UTF-8 bytes or LSP UTF-16.
        cursor_pos: usize,
    },
    /// Kernel-native introspection (Jupyter `inspect_request`, detail level
    /// 0); never executes code or changes history.
    Inspect {
        session: String,
        code: String,
        /// Unicode scalar offset (Jupyter), not UTF-8 bytes or LSP UTF-16.
        cursor_pos: usize,
    },
    /// Checks a Console draft without executing it. Returns [`IsCompleteReply`].
    IsComplete {
        session: String,
        code: String,
        /// While the kernel is busy, or doesn't answer within its second,
        /// the session's own R or Python, started apart and running
        /// nothing, answers instead (Juanjose, 2026-12-17, Q1458 B); when
        /// it can't, "busy" if the kernel is busy, else "unknown". Without
        /// it a busy kernel's answer is "unknown".
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        checked: bool,
    },
    /// Attaches this connection to the project's shared language server.
    LspStart {
        project: String,
        language: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        document_kind: Option<String>,
        /// Optional existing kernel, required to select among R sessions.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    LspSend {
        lsp: String,
        message: Value,
    },
    /// Detaches this connection; the shared server stops after an idle grace.
    LspStop {
        lsp: String,
    },
    /// Queues code for execution. Returns [`RunStarted`].
    Execute {
        session: String,
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cell: Option<CellRef>,
        /// Leaves the kernel's history and execution count alone (Jupyter's
        /// `store_history: false`), for code a tool runs to look around.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        quiet: bool,
        /// Who ran the code when it wasn't the user: an agent's name, like
        /// "Claude". The Console marks the run as theirs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        /// The Quarto document as it was in the editor when this run started.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quarto_text: Option<String>,
        /// `code` is only some lines of the Quarto chunk `cell` (⌘↵ in a
        /// Quarto page): the first and the last of them, counted from 0 in
        /// the chunk's code. Kept with the run, beside the chunk's whole
        /// code, when they are in `quarto_text`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chunk_lines: Option<(u32, u32)>,
    },
    /// The session's latest runs, oldest first, for its Console: code typed
    /// there, scripts' lines, agents' runs and notebook cells. Quiet runs
    /// are left out. Returns [`SessionRuns`].
    SessionRuns {
        session: String,
        /// How many runs, at most; 100 unless given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// The session's latest plots, oldest first, for the plot window: every
    /// image a run in it showed (a PNG, JPEG or SVG), whatever ran the code.
    /// Quiet runs are left out. Returns [`SessionPlots`].
    SessionPlots {
        session: String,
        /// How many plots, at most; 100 unless given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// The session's latest web pages, oldest first, for the Viewer: the
    /// HTML outputs of runs outside notebooks and Quarto documents (the
    /// Console's and scripts'). Quiet runs are left out. Returns
    /// [`SessionPlots`], whose `plots` hold the pages.
    SessionPages {
        session: String,
        /// How many pages, at most; 20 unless given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// Serves a file on the daemon's machine over HTTP, with the folder it
    /// is in, so its pictures, scripts and styles load too: an HTML report,
    /// or the page an htmlwidget was saved to. Returns [`PageUrl`].
    ServePage {
        path: String,
    },
    /// Serves HTML (an output's, for opening in a browser): the text, or a
    /// blob that holds it. Returns [`PageUrl`].
    ServeHtml {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        html: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blob: Option<String>,
    },
    /// Previews a Quarto document (`.qmd`, `.Rmd`) with `quarto preview` on
    /// the daemon's machine, in a terminal of kind [`TERMINAL_PREVIEW`],
    /// which renders it again each time it is saved. A preview of the same
    /// file still running is used again. Answers once the preview's page
    /// answers, with [`PreviewInfo`]; fails, with what Quarto said, if it
    /// stops first, or when Quarto isn't installed.
    PreviewDocument {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    /// Connects to `127.0.0.1:port` on the daemon's machine (a Shiny app,
    /// the page server) for a TCP connection the client has, numbered
    /// `tunnel` by the client. What the client sends goes as
    /// [`Call::TunnelWrite`]; what comes back arrives as
    /// [`ServerMessage::Tunnel`]. Returns null once connected.
    OpenTunnel {
        tunnel: u64,
        port: u16,
    },
    /// Bytes for a tunnel, base64. Not answered: a tunnel that has gone
    /// sends [`TunnelData`] with `closed`.
    TunnelWrite {
        tunnel: u64,
        data: String,
    },
    /// Ends a tunnel. Not answered.
    CloseTunnel {
        tunnel: u64,
    },
    /// Draws a plot again, in the kernel that drew it, and saves it to
    /// `file` at `width` × `height` inches (and `dpi`, for a PNG): the image
    /// of `run` holding the blob `image`, else its `index`-th image. Ark
    /// keeps a recording of each plot and Python sessions keep their
    /// matplotlib figures, so those can; IRkernel's plots can't. Without
    /// `file`, only says whether it can. `format` is `png`, `svg` or `pdf`.
    /// Returns [`PlotRedraw`].
    RedrawPlot {
        session: String,
        run: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image: Option<String>,
        #[serde(default)]
        index: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        #[serde(default)]
        format: String,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        height: f64,
        #[serde(default)]
        dpi: u32,
        /// Draws a PNG to show instead of saving one: `file` is ignored, and
        /// [`PlotRedraw::png`] holds the image.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        show: bool,
        /// A PDF drawn as pixels at `dpi` (Juanjose, 2026-11-14): matplotlib's
        /// data layers only, R's whole plot. Ignored for other formats.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rasterize: bool,
    },
    /// Lists a session's variables, or the parts of one: `path` is a
    /// variable's name, then the names of its parts as they were listed
    /// (a data frame's columns, an AnnData's `obs`). Runs a short piece of
    /// code quietly, so it fails while the session is busy. Returns
    /// [`Variables`].
    ListVariables {
        session: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        path: Vec<String>,
    },
    /// Bounded, quiet recursive search of names and short values.
    FindVariables {
        session: String,
        query: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        root: Vec<String>,
    },
    /// Deletes variables from a session and frees their memory: `rm()` and
    /// `gc()` in R, `del` and `gc.collect()` in Python.
    DeleteVariables {
        session: String,
        names: Vec<String>,
    },
    /// Rows of a table in a session, for the Data Explorer: a data frame, a
    /// matrix, or a part of an object (a Seurat object's `meta.data`, an
    /// AnnData's `obs`), at `path` as [`Call::ListVariables`] takes it.
    /// Filtering and sorting run in the kernel, quietly. Returns
    /// [`TableRows`].
    TableRows {
        session: String,
        path: Vec<String>,
        /// The first row to return, counting from 0 after filtering and
        /// sorting.
        #[serde(default)]
        offset: u64,
        /// How many rows, at most; 200 unless given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sort: Vec<TableSort>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        filters: Vec<TableFilter>,
        /// Case-insensitive literal substring in any nonmissing column value.
        /// ANDed with filters before sorting, paging or projection.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        search: String,
        /// Original zero-based column positions, in requested order.
        /// When present, overrides the contiguous column window.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        columns: Option<Vec<u32>>,
        /// The first column to return cells of, from 0.
        #[serde(default, skip_serializing_if = "is_zero")]
        column_offset: u32,
        /// How many columns' cells, at most; 100 unless given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        column_limit: Option<u32>,
        /// Leaves [`TableRows::columns`] empty: for more cells of a table
        /// whose columns are known.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cells_only: bool,
    },
    /// Copies a view's rectangle as tab-separated text. Returns [`TableCopy`].
    TableCopy {
        session: String,
        path: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sort: Vec<TableSort>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        filters: Vec<TableFilter>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        search: String,
        /// Zero-based offset in the filtered, sorted view.
        offset: u64,
        /// Maximum number of data rows.
        limit: u32,
        /// Original zero-based column positions, in clipboard order.
        columns: Vec<u32>,
        titles: bool,
        labels: TableCopyLabels,
    },
    /// Lists the map metadata for an object at a Variables path. Returns
    /// [`CellMapDescription`].
    CellmapDescribe {
        session: String,
        path: Vec<String>,
    },
    /// Reads all positions for two one-based components. Returns [`CellMapPoints`].
    CellmapPoints {
        session: String,
        path: Vec<String>,
        embedding: String,
        components: [u32; 2],
        /// Other positions to hash in the same moment, so that a map that
        /// shows those knows these are of the same cells.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        beside: Option<CellMapPlace>,
    },
    /// Reads a colour source in cell order. Returns [`CellMapValues`].
    CellmapValues {
        session: String,
        path: Vec<String>,
        source: CellMapSource,
        /// Positions to hash in the same moment, so that the map knows the
        /// values belong to the cells where it shows them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<CellMapPlace>,
    },
    /// Reads the names of a matrix's genes. Returns [`CellMapGenes`].
    CellmapGenes {
        session: String,
        path: Vec<String>,
        matrix: CellMapMatrix,
    },
    /// Reads barcodes in cell order. Returns [`CellMapNames`].
    CellmapNames {
        session: String,
        path: Vec<String>,
        /// Positions to hash in the same moment, so that the map knows the
        /// names belong to the cells it shows; asks for
        /// [`CellMapNames::object`] too.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<CellMapPlace>,
    },
    /// Runs code about picked cells as the user's own, only if the object
    /// still has the `positions` at `place` and the `names` the map read
    /// (their hashes), and nothing else was run in between. Returns
    /// [`RunStarted`].
    CellmapSend {
        session: String,
        path: Vec<String>,
        place: CellMapPlace,
        positions: String,
        names: String,
        send: CellMapSend,
    },
    /// Reads the next piece of a map transfer on this connection. Returns
    /// [`CellMapChunk`].
    CellmapRead {
        transfer: String,
        offset: u64,
    },
    /// Cancels a map transfer on this connection.
    CellmapRelease {
        transfer: String,
    },
    /// The summaries of the columns from `column_offset` (100 unless
    /// `column_limit` says) over the rows that pass `filters`: missing
    /// values, distinct values, a histogram or the commonest values.
    /// Returns [`TableSummary`].
    TableSummary {
        session: String,
        path: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        filters: Vec<TableFilter>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        search: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        column_offset: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        column_limit: Option<u32>,
    },
    /// Writes the rows that pass `filters`, sorted, to a CSV file on the
    /// session's machine. Returns [`FileWritten`].
    TableExport {
        session: String,
        path: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sort: Vec<TableSort>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        filters: Vec<TableFilter>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        search: String,
        /// The file to write.
        file: String,
    },
    /// Saves the table to a file chosen in the server's save window. With
    /// no replacement time, the destination must be new. Returns [`FileWritten`].
    TableExportFile {
        session: String,
        path: Vec<String>,
        sort: Vec<TableSort>,
        filters: Vec<TableFilter>,
        search: String,
        file: String,
        replace_mtime_ms: Option<i64>,
    },
    /// Searches a session's help topics: in R, every installed package's;
    /// in Python, the public functions, classes and modules of the modules
    /// already imported. `package` narrows it to one package (or those its
    /// name starts); with no `query`, it lists that package's topics. Runs
    /// quietly. Returns [`HelpTopics`].
    HelpTopics {
        session: String,
        #[serde(default)]
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
        /// How many topics, at most; 50 unless given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// A help page: in R, the topic's page in `package` (or the first
    /// attached or loaded package that has one); in Python, the object a
    /// dotted name like `scanpy.pp.normalize_total` or `sc.pp.neighbors`
    /// names. Returns [`HelpPage`].
    HelpPage {
        session: String,
        topic: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
    },
    /// A function's source: R's deparsed, Python's from its file. Returns
    /// [`HelpSource`].
    HelpSource {
        session: String,
        topic: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
    },
    /// The packages installed for a session's language: R's libraries, or
    /// the Python environment's. Returns [`Packages`].
    ListPackages {
        session: String,
    },
    /// R packages with a newer version on CRAN or Bioconductor
    /// (`old.packages()`, with BiocManager's repositories when it is
    /// installed). Reaches the repositories from the session, so it can take
    /// a while. Returns [`PackageUpdates`].
    PackageUpdates {
        session: String,
    },
    /// What a package change will do, worked out without changing
    /// anything: the tools that suit the target, the folder, each package
    /// and where it comes from, and the exact command. Returns
    /// [`PackagePlan`].
    PlanPackages {
        change: PackageChange,
    },
    /// Does a change exactly as [`Call::PlanPackages`] showed it, in a job
    /// that writes what it installs to Sandhill's record and remembers the
    /// target and tool for Install Without Asking. Returns
    /// [`QuickInstalling`].
    RunPackages {
        change: PackageChange,
    },
    /// A ghost cell: asks a coding agent (Claude Code or Codex, run once
    /// as its own CLI, with no tools) for the code of the cell to come
    /// after the one just run. `cells` is the notebook's cells up to and
    /// including it, oldest first; `output` the text that cell showed.
    /// `agent` is the one to ask first; another installed one stands in.
    /// Returns [`CellSuggestion`].
    SuggestCell {
        #[serde(default)]
        agent: Option<String>,
        cwd: String,
        language: String,
        cells: Vec<String>,
        #[serde(default)]
        output: String,
    },
    /// The Git state of the repository holding `path` (a project folder):
    /// its branch, how far it is ahead of and behind its upstream, and the
    /// changed files. Returns [`GitStatus`], with an empty `repo` when the
    /// folder isn't in a repository.
    GitStatus {
        path: String,
    },
    /// History for the Git pane: the commits of every branch, tag and remote
    /// branch, newest first, `limit` of them (200 unless given) after the
    /// first `skip`. Returns [`GitLog`].
    GitLog {
        path: String,
        #[serde(default)]
        skip: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// A commit's whole message and the files it changed. Returns
    /// [`GitCommitInfo`].
    GitShow {
        path: String,
        sha: String,
    },
    /// The branch's own commits, which [`GitAction::Rewrite`] can squash,
    /// reorder and reword: those on no remote branch, back to the last merge,
    /// at most 50. Returns [`GitOwnCommits`].
    GitOwnCommits {
        path: String,
    },
    /// One file's changes as a unified diff: in the working tree against the
    /// index, or with `staged` the index against HEAD, or with `sha` that
    /// commit against its first parent. `file` is relative to the
    /// repository. Returns [`GitDiff`].
    GitDiff {
        path: String,
        file: String,
        #[serde(default)]
        staged: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha: Option<String>,
    },
    /// What [`GitAction::Discard`] would do to `files` now, to ask first.
    /// Returns [`GitDiscardPlan`].
    GitDiscardPlan {
        path: String,
        files: Vec<String>,
    },
    /// Changes the repository: stages, commits, pulls, pushes, switches
    /// branch. Runs `git` with the user's own configuration and
    /// credentials. When git or ssh needs a password, a token or a
    /// passphrase, the window that asked is sent a `git_credential`
    /// [`AppRequest`] with `{prompt, secret}` and answers it with the text
    /// typed (or an error, to cancel). Returns [`GitDone`].
    GitRun {
        path: String,
        action: GitAction,
    },
    /// From `sandhilld` run as git's or ssh's askpass program: what the user
    /// types for `prompt`, for the [`Call::GitRun`] that `token` names.
    /// Returns the text, a string.
    GitCredential {
        token: String,
        prompt: String,
    },
    /// Asks an agent CLI (Claude Code, or else Codex) for a commit message
    /// for the staged changes. `agent` picks one. Returns [`GitMessage`].
    GitWriteMessage {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    Interrupt {
        session: String,
    },
    /// Answers the question the session's running code asked (see
    /// [`EVENT_INPUT_REQUEST`]). Fails when nothing is being asked.
    Input {
        session: String,
        value: String,
    },
    /// Stops the kernel for good, asking it first and interrupting a run
    /// that keeps it busy; fails if it is still running after that.
    Shutdown {
        session: String,
    },
    /// Kills the kernel (its whole process group) after a [`Call::Shutdown`]
    /// failed: only on the user's explicit Force stop.
    ForceStop {
        session: String,
    },
    /// Streams events for a session. With `since_seq`, journaled events after
    /// that sequence number are replayed first; without it, only new events
    /// are sent. Returns [`Subscribed`].
    Subscribe {
        session: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since_seq: Option<i64>,
    },
    Unsubscribe {
        session: String,
    },
    /// Returns a page of journaled events as [`HistoryPage`].
    History {
        session: String,
        #[serde(default)]
        since_seq: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// Returns [`Blob`]. `near` names a document whose saved outputs may hold
    /// the blob (a `.qmd` sidecar), checked when the daemon's store lacks it.
    GetBlob {
        hash: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        near: Option<String>,
    },
    /// Reads a UTF-8 text file on the daemon's machine. Returns [`FileText`].
    ReadFile {
        path: String,
    },
    /// Reads a `.ipynb` with binary and large output values moved to the
    /// blob store (see [`BLOB_KEY`]), so plots load by URL instead of
    /// travelling inline. Returns [`FileText`] whose `text` is the notebook
    /// JSON with those references, not the file's exact bytes.
    ReadNotebook {
        path: String,
    },
    /// Writes a `.ipynb` sent with blob references in its outputs, as
    /// [`Call::ReadNotebook`] returns them, putting the stored values back.
    /// `text` is the notebook as nbformat lays it out (keys sorted, one-space
    /// indent); values put back are laid out the same way. Conflicts and the
    /// reply are as for [`Call::WriteFile`], including linked originals.
    WriteNotebook {
        path: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_mtime_ms: Option<i64>,
    },
    /// Replaces a text file atomically, making its folder if need be. With
    /// `expected_mtime_ms`, fails with an error starting with
    /// [`CONFLICT_ERROR`] if the file changed on disk since it was read. With
    /// `base64`, `text` holds the file's bytes in base64 (a saved plot).
    /// With `create`, fails if anything is already at `path`, for a new
    /// file. An edit through a link returns [`LINKED_FILE_ERROR`] and the
    /// original path for display. Returns [`FileWritten`].
    WriteFile {
        path: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_mtime_ms: Option<i64>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        base64: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        create: bool,
    },
    /// Saves a linked file after explicit confirmation. `path` is the path
    /// the user opened. `original` must match the original shown for approval
    /// and the link must still point there. `expected_mtime_ms` is from the
    /// opened file. Returns [`FileWritten`] with the linked path.
    WriteLinkedFile {
        path: String,
        original: String,
        text: String,
        expected_mtime_ms: i64,
        format: LinkedFileFormat,
    },
    /// Reads a document and records its text in file history. `max_bytes`
    /// bounds a standalone text read; notebooks are read without that bound.
    ReadDocument {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_bytes: Option<u64>,
    },
    /// Returns the kept versions, newest first, as `Vec<FileVersionInfo>`.
    FileVersions {
        path: String,
    },
    /// Returns the text of one kept version as a string.
    FileVersion {
        path: String,
        id: i64,
    },
    /// Persists the device's file history limits.
    SetFileHistoryLimits {
        days: u32,
        per_file: u32,
        file_mb: u32,
        total_mb: u32,
    },
    /// Returns `Vec<DirEntry>`, directories first, then by name. With
    /// `sizes`, a directory's `size` is the sum of the files in it, for
    /// sorting by size. With `marks`, each directory says whether it is a
    /// Git repository or holds a `.sandhill` folder.
    ListDir {
        path: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sizes: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        marks: bool,
    },
    /// Makes a folder and any folders above it. Fails if anything is
    /// already at `path`. Returns [`FileWritten`].
    MakeDir {
        path: String,
    },
    /// Renames or moves a file or folder, making `to`'s folder if need be,
    /// with the results kept for it: its runs, and a Quarto document's
    /// results folder. Fails if anything is already at `to`; results that an
    /// earlier file left there are kept under a name of their own. Returns
    /// [`FileWritten`] for `to`.
    MovePath {
        from: String,
        to: String,
    },
    /// Copies a file, or a folder and everything in it. Fails if anything
    /// is already at `to`. Returns [`FileWritten`] for `to`.
    CopyPath {
        from: String,
        to: String,
    },
    /// Copies a regular file to a chosen destination. Without a
    /// replacement time the name must be free. Returns [`FileWritten`].
    SaveFileCopy {
        from: String,
        to: String,
        replace_mtime_ms: Option<i64>,
    },
    /// Removes a file or a folder and everything in it. With `trash`, moves
    /// it to the machine's Trash instead (`~/.Trash` on macOS, the
    /// freedesktop.org trash on Linux). Returns [`Deleted`].
    DeletePath {
        path: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        trash: bool,
    },
    /// Packs a file or folder into an archive beside it, keeping the
    /// original: `name.zip`, `name.gz` or (a folder) `name.tar.gz`, or
    /// "name 2.zip" and so on when that's taken. Links inside folders stay
    /// links. With `task`, [`Call::ArchiveProgress`] reports how far it is
    /// and [`Call::CancelArchive`] stops it. Returns [`FileWritten`] for
    /// the archive.
    CompressPath {
        path: String,
        format: ArchiveFormat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<String>,
    },
    /// Unpacks a `.zip`, `.tar.gz`/`.tgz` or `.gz`/`.bgz` (plain or bgzip)
    /// beside it, keeping it: one item inside comes out as itself, several
    /// in a folder named after the archive; taken names are numbered.
    /// `task` as for [`Call::CompressPath`]. Returns [`FileWritten`] for
    /// what came out.
    ExtractPath {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task: Option<String>,
    },
    /// How far a compression or extraction started with this `task` is.
    /// Returns [`ArchiveProgress`], or null once it has finished.
    ArchiveProgress {
        task: String,
    },
    /// Requests that a compression or extraction stop. Returns true when
    /// accepted. A stopped task fails with [`CANCELLED_ERROR`]. Once a
    /// compression has given the archive its final name, Cancel returns
    /// false and the compression still succeeds.
    CancelArchive {
        task: String,
    },
    /// Up to `limit` bytes of a file from `offset` (at most
    /// [`MAX_READ_BYTES`]), for downloading it. Returns [`FileBytes`].
    /// With `limit: 0`, returns full-file size and mtime without file contents.
    ReadBytes {
        path: String,
        #[serde(default)]
        offset: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u64>,
    },
    /// The signal of bigWig `tracks` (paths on the daemon's machine) over
    /// `start..end` of `chromosome`, 0-based with the end excluded, in at
    /// most `columns` columns ([`SIGNAL_MAX_COLUMNS`]): each column's mean
    /// over its bases with data and its highest value, read at the file's
    /// own summary level finer than half a column, or base by base, as
    /// UCSC's `bigWigSummaryArray` and rtracklayer's `summary()` do. At
    /// most [`SIGNAL_MAX_TRACKS`] tracks. Returns [`SignalColumns`].
    SignalRead {
        tracks: Vec<String>,
        chromosome: String,
        start: u32,
        end: u32,
        columns: u32,
    },
    /// What the Signal tab of the ATAC-seq analysis in `project` draws:
    /// its tracks, their chromosomes, the open regions' file and the gene
    /// file's state. Returns [`SignalDescription`].
    SignalDescribe {
        project: String,
    },
    /// The genes of `project`'s reference overlapping `start..end` of
    /// `chromosome`, at most [`SIGNAL_MAX_GENES`]; protein-coding ones
    /// only with `coding_only`. Makes the gene file first when it isn't
    /// kept yet. Returns [`SignalGenes`].
    SignalGenes {
        project: String,
        chromosome: String,
        start: u32,
        end: u32,
        #[serde(default)]
        coding_only: bool,
    },
    /// The genes whose name starts with `text` (any case), exact names
    /// first, or whose id is `text`, at most [`SIGNAL_MAX_FOUND`]. Makes
    /// the gene file first when it isn't kept yet. Returns
    /// `Vec<SignalFound>`.
    SignalFindGene {
        project: String,
        text: String,
    },
    /// The regions of BED file `path` overlapping `start..end` of
    /// `chromosome`, neighbours closer than one of `columns` joined, at
    /// most [`SIGNAL_MAX_REGIONS`]. Returns [`SignalRegions`].
    SignalRegions {
        path: String,
        chromosome: String,
        start: u32,
        end: u32,
        columns: u32,
    },
    /// The changed regions of Find changed regions in the ATAC-seq
    /// analysis in `project` (its first comparison), as the step's cutoffs
    /// count them: `limit` rows (at most [`SIGNAL_MAX_ROWS`]) from
    /// `offset` in `order` among those in `filter`; and where the region
    /// whose id is `find` is in that list. Returns [`SignalChangedPage`].
    SignalChanged {
        project: String,
        #[serde(default)]
        filter: SignalChangeFilter,
        #[serde(default)]
        order: SignalChangeOrder,
        #[serde(default)]
        offset: u32,
        #[serde(default)]
        limit: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        find: Option<String>,
    },
    /// The changed regions of `project` overlapping `start..end` of
    /// `chromosome`, neighbours of the same direction closer than one of
    /// `columns` joined, at most [`SIGNAL_MAX_REGIONS`]. Returns
    /// [`SignalChangedRegions`].
    SignalChangedIn {
        project: String,
        chromosome: String,
        start: u32,
        end: u32,
        columns: u32,
    },
    /// The changed regions of `project` that belong to the gene named
    /// `gene` at `start..end` of `chromosome` (Juanjose, 2026-12-14): those
    /// Nearby genes gives it as their nearest gene, and those within
    /// [`ATAC_PROMOTER`] bases of either end of it, the nearest first: at
    /// most [`SIGNAL_MAX_ROWS`] in `rows`, all of them counted in `total`.
    /// A gene searched in the Signal is shown with them. Returns
    /// [`SignalChangedPage`].
    SignalChangedNear {
        project: String,
        gene: String,
        chromosome: String,
        start: u32,
        end: u32,
    },
    /// What Copy the Tracks to This Mac copies from the ATAC-seq analysis
    /// in `project`: its tracks, the open regions and, once Find changed
    /// regions has run, the opened and closed regions as BED files in
    /// [`SIGNAL_BROWSER_DIR`]. Each file with its size now; the BED files'
    /// sizes are those of the text they hold. Only with `write` (Copy the
    /// Tracks pressed) are the BED files written first; the review writes
    /// nothing. The app copies the files with `ReadBytes`. Returns
    /// [`SignalCopy`].
    SignalCopy {
        project: String,
        #[serde(default)]
        write: bool,
    },
    /// Read a bounded AnnData preview without loading the expression matrix.
    /// Returns [`H5adSummary`].
    DescribeH5ad {
        path: String,
    },
    /// The files under a folder, relative to it, nearest first: hidden
    /// ones and package folders left out. At most `limit` (5000 unless
    /// given). Returns `Vec<String>`.
    ListFiles {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// The latest run of every cell of a notebook file, including runs
    /// still in progress and Quarto or R Markdown sidecar outputs that
    /// are no longer in the journal. Returns [`FileOutputs`].
    FileOutputs {
        file: String,
    },
    /// Clears the outputs of cells of a notebook file: their finished runs
    /// no longer show in [`Call::FileOutputs`] until the cells run again.
    /// The runs stay in the session's history. Returns the number of
    /// journaled runs cleared.
    ClearCellOutputs {
        file: String,
        cell_ids: Vec<String>,
    },
    /// The chunks of a Quarto or R Markdown document have other ids now (an
    /// unlabelled chunk's is its place in the document): their results move
    /// to the new ids in the journal and in the results folder, all at
    /// once, so two can swap. A result that no move names and that is in
    /// the way is set aside under an id of its own ([`DELETED_CHUNK`]).
    /// With `saved`, a document just saved, its chunks' results are kept
    /// so that opening it finds each under its own chunk again. Returns
    /// how many runs moved.
    MoveCellOutputs {
        file: String,
        moves: Vec<CellMove>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saved: Option<SavedChunks>,
    },
    /// The document closed without the chunks these results were set aside
    /// for ([`DELETED_CHUNK`]; other ids are refused): they leave the
    /// results folder and [`Call::FileOutputs`]. Their runs stay in the
    /// session's history, and are not counted as cleared. Returns how many
    /// results the folder let go.
    LetGoCellOutputs {
        file: String,
        cell_ids: Vec<String>,
    },
    /// Opens a folder as a project: records it as recently opened and
    /// returns [`ProjectInfo`] with the state saved for it.
    OpenProject {
        path: String,
    },
    /// Recently opened projects, most recent first. Returns `Vec<ProjectInfo>`
    /// without their saved state.
    ListRecentProjects,
    /// Saves a project's personal state (open tabs and the like). The daemon
    /// keeps it, not the project folder, so nothing is written into a
    /// shared repository.
    SaveProjectState {
        path: String,
        state: Value,
    },
    /// Removes a project from the recent list. Its files are untouched.
    ForgetProject {
        path: String,
    },
    /// Trusts a folder and those inside it, so kernels, terminals, jobs,
    /// agents, language servers and Git start there. A project opened for
    /// the first time is not trusted (`ProjectInfo::trusted`), and those
    /// calls are refused with an error starting "Restricted Mode:".
    TrustFolder {
        path: String,
    },
    /// Stops trusting a folder. What already runs there keeps running.
    UntrustFolder {
        path: String,
    },
    /// The folders trusted on this machine. Returns `Vec<TrustedFolder>`.
    ListTrustedFolders,
    /// What the agents in Sandhill's conversations used on this device on
    /// the last `days` days, today included, counted in the asker's time
    /// zone (minutes east of UTC). Returns [`UsageStats`].
    UsageStats {
        days: u32,
        tz_offset_minutes: i32,
    },
    /// The installed and suggested skills on this device. Returns [`SkillList`].
    ListSkills,
    /// Fetches skills to show before installing: nothing is installed yet.
    /// Returns [`SkillPreview`]; its `token` names what was fetched.
    PreviewSkills {
        fetch: SkillFetch,
    },
    /// Installs the previewed skills named, replacing installed ones of the
    /// same name, and drops the rest of the preview. Returns
    /// `Vec<SkillInfo>`.
    InstallSkills {
        token: String,
        names: Vec<String>,
    },
    /// Turns an installed skill on or off for agents. Returns `null`.
    SetSkillEnabled {
        name: String,
        enabled: bool,
    },
    /// Deletes an installed skill. Returns `null`.
    RemoveSkill {
        name: String,
    },
    /// An installed skill's files, for Copy to…. Returns [`SkillExport`].
    ExportSkill {
        name: String,
    },
    /// For agents (`get_skill`): with no `name`, the skills that are on, as
    /// `{skills: [{name, description}]}`; with a name, `{name, description,
    /// path, files, text}` (`text` is `SKILL.md`, or `file` when given, a
    /// text file of that skill). Turned-off skills are not found.
    GetSkill {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    /// The connectors on this device: added and Sandhill's list. Returns
    /// [`ConnectorList`].
    ListConnectors,
    /// Adds a connector after connecting to it and listing its tools (an
    /// entry of Sandhill's list may first download its program). Fails,
    /// saving nothing, when it doesn't answer. Returns [`ConnectorInfo`].
    AddConnector {
        add: ConnectorAdd,
    },
    /// Turns a connector on or off for agents. Returns `null`.
    SetConnectorEnabled {
        name: String,
        enabled: bool,
    },
    /// Removes a connector, stopping its program. Returns `null`.
    RemoveConnector {
        name: String,
    },
    /// Connects again and lists its tools. Returns [`ConnectorInfo`], with
    /// `error` set when it failed.
    TestConnector {
        name: String,
    },
    /// What Copy to… adds on another device: Sandhill's list entry, or the
    /// spec without its secret. Returns [`ConnectorAdd`].
    ExportConnector {
        name: String,
    },
    /// For agents (`list_connectors`): with no `name`, the connectors that
    /// are on, each with its tools' names and one-line descriptions; with a
    /// name, that connector's tools with their full descriptions and input
    /// schemas. Returns JSON.
    ConnectorTools {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// For agents (`query_connector`, `call_connector`): runs `tool` of
    /// connector `name`. With `read_only`, only on connectors marked
    /// `read_only`, or on a connector from Sandhill's list whose service
    /// marks that tool read-only. Returns the MCP `tools/call` result
    /// (`content`, `isError`).
    CallConnector {
        name: String,
        tool: String,
        #[serde(default)]
        arguments: Value,
        #[serde(default)]
        read_only: bool,
    },
    /// Starts a browser sign-in to a connector's service: discovers its
    /// authorization server, registers Sandhill as a client there (unless
    /// the user gave a client id) and makes the PKCE pair. The browser is
    /// sent back to `redirect_uri` (the Mac app's loopback address).
    /// Returns [`ConnectorSignIn`].
    BeginConnectorSignIn {
        target: SignInTarget,
        redirect_uri: String,
    },
    /// Ends a sign-in with what came back on the redirect: exchanges `code`
    /// for tokens kept on the device, then adds or reconnects the connector.
    /// `error` is the service's refusal, if any. Returns [`ConnectorInfo`].
    FinishConnectorSignIn {
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// A project's shared settings, from `.sandhill/project.toml`, and the
    /// environments its files point to. Returns [`ProjectSetup`].
    GetProjectSettings {
        path: String,
    },
    /// Writes a project's settings to `.sandhill/project.toml`, making
    /// `.sandhill/` (with a `.gitignore` for its `outputs/`) the first time.
    /// Returns [`ProjectSetup`].
    SaveProjectSettings {
        path: String,
        settings: ProjectSettings,
    },
    /// The kernels `list_kernelspecs` returns, and those of the
    /// environments inside a project's folder (`.venv`, pixi's).
    /// Returns `Vec<KernelspecInfo>`.
    ListProjectKernelspecs {
        path: String,
    },
    /// The R installations on the machine that IRkernel could be added to:
    /// those no installed IRkernel runs, including R that Ark runs on, with
    /// `project`'s own pixi environment. Returns `Vec<RWithoutIrkernel>`.
    ListRWithoutIrkernel {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    /// Adds IRkernel to the R at `r` (one `list_r_without_irkernel` named)
    /// in a job, as [`RWithoutIrkernel::plan`] says, so it runs on when
    /// clients disconnect. When the offer `needs_library`, `library` is
    /// the one of R's libraries the user chose; Sandhill never creates
    /// one. Returns the job's [`TerminalInfo`].
    InstallIrkernel {
        r: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        library: Option<String>,
    },
    /// The package libraries of the R at `r`, in R's order. Returns
    /// `Vec<RLibrary>`.
    ListRLibraries {
        r: String,
    },
    /// What Quick Tools needs here (R, an R kernel, its packages) and what
    /// is installed. Returns [`QuickReadiness`].
    QuickReadiness,
    /// What setting up R, Python or Miniforge in an official way will do.
    /// Returns [`RuntimePlan`].
    PlanRuntime {
        runtime: NewRuntime,
    },
    /// Sets it up as [`Call::PlanRuntime`] showed, in a job, recording it.
    /// Returns [`QuickInstalling`].
    RunRuntime {
        runtime: NewRuntime,
    },
    /// This computer's install settings, read without checking anything
    /// else. Returns [`InstallPrefs`].
    InstallPrefs,
    /// What setting up (or adding kits to) Sandhill's own R and Python
    /// will do. Returns [`OwnSetupPlan`].
    PlanOwnSetup {
        setup: OwnSetup,
    },
    /// Sets it up as [`Call::PlanOwnSetup`] showed, in a job; when it
    /// succeeds, "Everything in one folder" becomes the choice. Returns
    /// [`QuickInstalling`].
    RunOwnSetup {
        setup: OwnSetup,
    },
    /// Where Sandhill's R and Python come from; `None` goes back to not
    /// chosen. [`EnvMode::Own`] needs a set-up folder. Removes nothing.
    /// Returns [`InstallPrefs`].
    SetEnvMode {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<EnvMode>,
    },
    /// Stops the kernels running from Sandhill's own folder, deletes the
    /// folder (only one Sandhill made) and sets the choice back to not
    /// chosen, in a job. Returns [`QuickInstalling`].
    RemoveOwnEnvironment,
    /// Opens Apple's own installer for its developer tools
    /// (`xcode-select --install`). macOS only. Returns nothing.
    InstallDeveloperTools,
    /// Every R and Python on this computer, Sandhill's own first, as the R
    /// and Python page's cards. Returns `Vec<EnvCard>`.
    ListEnvironments,
    /// Add Packages' search for the environment `env` (an
    /// [`EnvCard::id`]): CRAN and Bioconductor for R, PyPI for Python,
    /// and conda-forge and bioconda for conda environments, at once; a
    /// GitHub `owner/repo` or a package file's path finds itself. Returns
    /// `Vec<PackageHit>`.
    SearchPackages {
        env: String,
        query: String,
    },
    /// The packages of `env` that have a newer version. Returns
    /// `Vec<PackageUpdate>`.
    EnvUpdates {
        env: String,
    },
    /// What an [`EnvAction`] will do. Returns [`EnvActionPlan`].
    PlanEnvAction {
        action: EnvAction,
    },
    /// Does it as [`Call::PlanEnvAction`] showed, in a job. Returns
    /// [`QuickInstalling`].
    RunEnvAction {
        action: EnvAction,
    },
    /// The packages a script, notebook or Quarto file at `path` uses
    /// (`library()`, `require()`, `requireNamespace()`, `pkg::`,
    /// `import`, `from … import`) that its kernel's environment doesn't
    /// have. `kernel` is the document's chosen kernel, else the one it
    /// would start with; `session` its running session, which answers
    /// best when there is one. Returns [`MissingPackages`].
    MissingPackages {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kernel: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    /// The packages behind an error a session showed ("there is no
    /// package called", `ModuleNotFoundError`), mapped to what installs
    /// them, and where. Returns [`MissingPackages`] (empty `missing` when
    /// the error isn't one).
    MissingInError {
        session: String,
        error: String,
    },
    /// The R packages a Guide step or Explore a Table said were missing
    /// ("Missing R packages: fgsea."), checked again in the R that ran it:
    /// the `session` while it runs in `project`, else the project's R (the
    /// image Guide's Compare groups runs R as a job). Returns
    /// [`MissingPackages`] (empty `missing` when every one is there now).
    MissingGuidePackages {
        project: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        packages: Vec<String>,
    },
    /// Reads a failed install's log (`QuickInstalling::log`) and says what
    /// went wrong in plain words, with a fix when there is one. Returns
    /// `Option<InstallFailure>`.
    ExplainInstallFailure {
        log: String,
    },
    /// The package files a project carries and whether each is set up.
    /// Returns `Vec<ProjectPackageFile>`.
    ProjectPackageFiles {
        project: String,
    },
    /// What Save This Project's Packages will write for `language`.
    /// Returns [`ProjectFilePlan`].
    PlanProjectFile {
        project: String,
        language: String,
    },
    /// Writes it exactly as [`Call::PlanProjectFile`] showed. Returns the
    /// written [`ProjectFilePlan`].
    WriteProjectFile {
        project: String,
        language: String,
    },
    /// What Set Up This Project's Packages will do with `file`. Returns
    /// [`ProjectSetupPlan`].
    PlanProjectSetup {
        project: String,
        file: String,
    },
    /// Does it as [`Call::PlanProjectSetup`] showed, in a job. Returns
    /// [`QuickInstalling`].
    RunProjectSetup {
        project: String,
        file: String,
    },
    /// The download sources for CRAN, Bioconductor, conda and PyPI, each
    /// checked (how fast it answers, whether it works; at most once a day
    /// unless `check`), and the system's proxy. Returns `Vec<SourceInfo>`.
    ListSources {
        #[serde(default)]
        check: bool,
    },
    /// Chooses the sources (`auto` or a URL each). Returns
    /// [`InstallPrefs`].
    SetSources {
        sources: SourcePrefs,
    },
    /// The tool suggested first for `language`; `None` goes back to
    /// Sandhill's own order. Returns [`InstallPrefs`].
    SetPreferredTool {
        language: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool: Option<InstallTool>,
    },
    /// Runs an interrupted install ([`InterruptedInstall::id`]) again to
    /// finish it. Returns [`QuickInstalling`].
    FinishInterrupted {
        id: String,
    },
    /// Puts back what an interrupted install changed, from the snapshot
    /// taken before it. Returns [`QuickInstalling`].
    UndoInterrupted {
        id: String,
    },
    /// The variables that put a Terminal in the environment `env` (an
    /// [`EnvCard::id`]), for Open Terminal Here: `(name, value)`, with
    /// `None` for one to unset. Returns `Vec<(String, Option<String>)>`.
    EnvActivation {
        env: String,
    },
    /// Turns Install Without Asking on or off for this computer. Returns
    /// [`InstallPrefs`].
    SetInstallPrefs {
        without_asking: bool,
    },
    /// Installs Claude Code (`claude`) or Codex (`codex`) with its own
    /// install command in a job, recording it. `command` is the command
    /// the user was shown; the daemon refuses when the one it would run
    /// now differs. Returns [`QuickInstalling`].
    QuickInstallAgent {
        kind: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
    /// Removes the record's `items` that are still as Sandhill left them,
    /// each with the tool that installed it, in a job, and drops them from
    /// the record. Returns [`QuickInstalling`].
    RemoveInstalled {
        items: Vec<InstalledKey>,
    },
    /// Adds ipykernel to the environment at `prefix`, one Getting Ready
    /// listed as having no kernel, in a job, recording it. Returns
    /// [`QuickInstalling`].
    QuickAddIpykernel {
        prefix: String,
    },
    /// Starts an Explore a Table session in Sandhill's own storage, with
    /// links to `tables` (absolute paths), which stay where they are.
    /// Nothing is made beside the tables (Juanjose, 2026-11-19). Returns the
    /// session folder's path. With `new_table` it may start with no table,
    /// for Welcome's New Table… (statistics phase 1), which types one.
    QuickStart {
        tables: Vec<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_table: bool,
    },
    /// Keeps a session the user agreed to keep: makes `parent/name` with
    /// links to the tables and copies of the results, `steps.R` and the
    /// card. Trusts it and copies later results there too. Returns the new
    /// folder's path.
    QuickKeep {
        project: String,
        parent: String,
        name: String,
    },
    /// Deletes a session folder in Sandhill's own storage that the user
    /// didn't keep.
    QuickDiscard {
        project: String,
    },
    /// Adds links to more `tables` in the session `project`, whether or
    /// not it was kept. Returns their names there, in order.
    QuickAddTables {
        project: String,
        tables: Vec<String>,
    },
    /// Lists safe table files in an archive. Returns [`QuickArchiveMember`]s.
    QuickListArchive {
        path: String,
    },
    /// Copies selected archive members into an existing or new Explore
    /// session. Returns [`QuickArchiveOpened`].
    QuickOpenArchives {
        project: Option<String>,
        tables: Vec<String>,
        archives: Vec<QuickArchiveSelection>,
        combine: bool,
    },
    /// What Save as One File… would put in the Explore session `project`'s
    /// file (Q1221). Returns [`QuickPackSize`].
    QuickPackSize {
        project: String,
    },
    /// Packs the Explore session `project` into one file at `path`, which
    /// ends `.sandhill-session` and is not there yet: its tables (the files
    /// its links name), What we know (its card holding no path of this
    /// Mac's), the results, `steps.R` and the scripts. Returns
    /// [`QuickPackSize`].
    QuickPack {
        project: String,
        path: String,
    },
    /// Packs an Explore session at the destination chosen on a server,
    /// replacing it only with a matching modification time. Returns
    /// [`FileWritten`].
    QuickSaveFile {
        project: String,
        path: String,
        replace_mtime_ms: Option<i64>,
    },
    /// Opens the session file at `path` (Q1222-Q1224): the copy opened
    /// before, found in Sandhill's own storage or among `kept` (the kept
    /// sessions the app knows), unless `fresh`; else a new copy unpacked
    /// into Sandhill's own storage. Returns [`QuickUnpacked`].
    QuickUnpack {
        path: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fresh: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        kept: Vec<String>,
    },
    /// The session's What we know card. Returns [`QuickCard`].
    QuickCard {
        project: String,
    },
    /// A table of measurements read from its file (statistics phase 1):
    /// the first sheet with anything in it, each cell's text. At most
    /// 2,000 rows and 100 columns. Returns `Vec<Vec<String>>`.
    QuickReadCells {
        path: String,
    },
    /// Renames a table typed in Sandhill, `tables/<from>.tsv` to
    /// `tables/<to>.tsv` (statistics phase 1): the file moves, `steps.R`'s
    /// lines name the new file so it still runs, and a kept session's old
    /// copy goes. The card is the app's to change.
    QuickRenameTable {
        project: String,
        from: String,
        to: String,
    },
    /// Saves the session's card.
    SaveQuickCard {
        project: String,
        card: QuickCard,
    },
    /// Runs a Quick Tools template in `session`, shown as run by Sandhill.
    /// R records replayable runs in `steps.R`. Returns [`QuickResult`].
    QuickRun {
        session: String,
        project: String,
        request: QuickRequest,
        /// The Guide step asking for this run, including its saved figures if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guided_step: Option<GuidedStepId>,
    },
    /// Draws a Guide figure again with `request`'s options in `session`,
    /// quietly, drawn only into its file and never recorded
    /// (`docs/design/figure-options-plan.md`): a preview into
    /// `.sandhill/figure-preview/`. Returns [`QuickResult`], its figure the
    /// preview's file relative to the project.
    GuidedFigureDraw {
        session: String,
        project: String,
        step: GuidedStepId,
        request: QuickRequest,
    },
    /// The plot window's Save on the Bulk Guides' figure `figure` of
    /// `step`: drawn again in `session`'s R, quietly, from what its step
    /// saved (a figure's options, Read quality's measurements, Nearby
    /// genes' and Motifs' analysis run again with its files aside), at
    /// `export`'s size and format, and written to its `file`. Returns
    /// [`QuickResult`]: its figure the file, or none and the sentence when
    /// the data can't support it.
    GuidedFigureExport {
        session: String,
        project: String,
        step: GuidedStepId,
        figure: String,
        export: FigureExport,
    },
    /// The plot window's Save on Explore's Compare Groups figure
    /// (statistics and graphs, phase 1): `request` (a
    /// [`QuickRequest::CompareGroups`]) drawn again quietly in `session`'s R
    /// at `export`'s size and format, its tables left alone, and written to
    /// its `file`. Returns [`QuickResult`] with the file as its figure.
    QuickFigureExport {
        session: String,
        project: String,
        request: QuickRequest,
        export: FigureExport,
    },
    /// Keep: moves `request`'s preview into `results/figures/`, under the
    /// figure's own name. Returns that file, relative to the project.
    GuidedFigureKeep {
        project: String,
        step: GuidedStepId,
        request: QuickRequest,
    },
    /// Inspect the local database and review its source, size and destination.
    /// Downloads nothing. Returns [`ScsaDownloadPlan`].
    PlanScsaDownload {
        project: String,
    },
    /// After the person approves the review, fetch and verify the SCSA database.
    /// Requires [`Call::PlanScsaDownload`] for this project. Returns [`QuickInstalling`].
    RunScsaDownload {
        project: String,
    },
    /// Lists the Python Pathways choices and their local state. Downloads nothing.
    PathwayLibraries {
        project: String,
        organism: ScPathwaySpecies,
    },
    /// Reviews a single reference file and its source. Downloads nothing.
    PlanPathwayDownload {
        project: String,
        library: ScPathwayLibrary,
    },
    /// After approval, fetch and check the reviewed reference. Returns QuickInstalling.
    RunPathwayDownload {
        project: String,
        library: ScPathwayLibrary,
    },
    /// Finds and groups FASTQ files. Returns [ReadsFound].
    FindReads {
        folder: String,
        #[serde(default)]
        single_cell: bool,
    },
    /// Reads a conditions or nf-core sample sheet. Returns [ReadsSheet].
    ReadReadsSheet {
        path: String,
        #[serde(default)]
        single_cell: bool,
    },
    /// Makes and trusts a FASTQ analysis. A language selects the single-cell Guide. Returns the new project path.
    CreateReads {
        parent: String,
        name: String,
        #[serde(default)]
        language: Option<GuidedLanguage>,
        selection: ReadsSelection,
    },
    /// Saves the sample table and organism before counting. Returns [GuidedAnalysis].
    SaveReads {
        project: String,
        selection: ReadsSelection,
    },
    /// Groups and replicate numbers guessed for the sample table. The
    /// Guide shows and confirms these before starting the pipeline.
    SuggestAtacGroups {
        samples: Vec<ReadsSample>,
        sample_sheet: Option<String>,
    },
    /// Bulk RNA-seq: each sample's experiment, guessed when one reads
    /// folder holds several (sub-folders, a sheet's Experiment column, the
    /// names' first part). Returns [ExperimentsGuess], empty for one
    /// experiment.
    SuggestExperiments {
        samples: Vec<ReadsSample>,
        #[serde(default)]
        sample_sheet: Option<String>,
    },
    /// A run of several experiments' Experiments step: each experiment,
    /// whether each sample's counts are most like its own experiment's,
    /// the samples in none, the analyses made. Returns [ReadsExperiments].
    ReadsExperiments {
        project: String,
    },
    ReadsSimilarity {
        project: String,
    },
    ExperimentPlans,
    ExperimentPlanSamples {
        project: String,
        samples: Vec<String>,
    },
    ExperimentPlanCopy {
        project: String,
        host: String,
        sheet_sha256: String,
    },
    IntoExperimentPlan {
        project: String,
        experiment: String,
        destination: ExperimentPlanDestination,
        sheet_sha256: String,
    },
    /// Make the Analyses: one Bulk RNA-seq analysis for each experiment
    /// named, beside the run, from its own samples' counted results,
    /// standing alone (`docs/design/experiment-groups-plan.md`, section
    /// 3.4); Make Again for one whose folder is gone. Returns
    /// [ReadsExperiments].
    MakeExperimentAnalyses {
        project: String,
        experiments: Vec<String>,
    },
    /// Move to…: a counted sample into another experiment, a new one, or
    /// none. Both experiments are added up again; their analyses, once
    /// made, take the change and their steps after Read quality go out of
    /// date. Returns [ReadsExperiments].
    MoveExperimentSample {
        project: String,
        sample: String,
        #[serde(default)]
        to: Option<String>,
    },
    /// Rename…: an experiment's name in the run. Returns [ReadsExperiments].
    RenameExperiment {
        project: String,
        from: String,
        to: String,
    },
    /// Reads an ATAC or conditions sheet; nf-core's sample column is a group.
    ReadAtacSheet {
        path: String,
    },
    /// ChIP-seq's guesses from the names or a sheet: each file's sample or
    /// control, group, antibody and control, the antibody the analysis is
    /// about, what it is against, and the files to untick. Returns
    /// [ChipSuggestion].
    SuggestChipReads {
        samples: Vec<ReadsSample>,
        sample_sheet: Option<String>,
        method: ChipMethod,
        /// The antibody asked for, else the first found.
        #[serde(default)]
        antibody: Option<String>,
    },
    /// The samples whose files named `_1` and `_2` differ in read length or
    /// size, so may be two samples (Q1109, Q1172), each with the sentence
    /// Your reads says. Returns `[[sample, sentence]]`.
    ReadsEndsDiffer {
        samples: Vec<ReadsSample>,
    },
    /// Makes and trusts an ATAC analysis with its suggested or confirmed groups.
    CreateAtacReads {
        parent: String,
        name: String,
        selection: ReadsSelection,
        assignments: Vec<AtacAssignment>,
        #[serde(default)]
        needs_confirmation: bool,
        /// A ChIP-seq, CUT&RUN or CUT&Tag analysis: its choices.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chip: Option<ChipChoice>,
    },
    /// Saves the ATAC sample table and its confirmed groups before starting.
    SaveAtacReads {
        project: String,
        selection: ReadsSelection,
        assignments: Vec<AtacAssignment>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chip: Option<ChipChoice>,
    },
    /// Reviews the exact work before network access or installation. Returns [ReadsPlan].
    PlanReads {
        project: String,
        #[serde(default)]
        options: ReadsOptions,
    },
    /// Reviews counting with the small index before any sample has finished.
    PlanReadsSmallerIndex {
        project: String,
        #[serde(default)]
        options: Option<ReadsOptions>,
    },
    /// Approves the review and starts the job. Returns [ReadsRunState].
    StartReads {
        project: String,
        review: String,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    /// Starts another job for the remaining samples under the original approval.
    /// Returns [ReadsRunState].
    ContinueReads {
        project: String,
    },
    /// Resolves a sample's pause in the quick check. Starts the remaining work
    /// when there are no other samples that need a decision.
    ResolveReadsCheck {
        project: String,
        sample: String,
        decision: ReadsCheckDecision,
    },
    /// Leaves a sample out of an active bulk count or keeps the partial counts
    /// after a failed sample is left out. Returns [ReadsRunState].
    LeaveOutFailedRead {
        project: String,
        sample: String,
    },
    /// Returns [ReadsRunState] from disk and the current job, if any.
    ReadsState {
        project: String,
    },
    /// Returns [PipelineStationDetail]: one station of the quick count's
    /// small map, its samples' state, time and log (its popup, Q1181).
    ReadsStation {
        project: String,
        station: String,
    },
    /// Stops the job (also cancels a download). Returns [ReadsRunState].
    StopReads {
        project: String,
    },
    /// Returns [ReadsCleanupPlan] and remembers the reviewed items.
    PlanCleanReads {
        project: String,
    },
    /// Removes unfinished sample work after confirmation. Returns [ReadsRunState].
    CleanReads {
        project: String,
        #[serde(default)]
        review: Option<String>,
    },
    /// Returns [Option<ReadsQuality>] once there are published counts.
    ReadQuality {
        project: String,
    },
    /// Returns recent [ReadsNotice]s from jobs which have finished, after this
    /// exclusive Unix timestamp in milliseconds.
    ReadsNotices {
        after_ms: i64,
    },
    /// Returns [ReadsToolsReview], with an approval when a make or repair is available.
    PlanReadsTools,
    /// Reviews the approved additions to sandhill-rnaseq for single-cell reads.
    PlanCellReadsTools,
    /// Starts the reviewed make or repair. Returns [QuickInstalling].
    RunReadsTools {
        review: String,
    },
    /// Reviews the full pipeline (nf-core/rnaseq) on this server before
    /// anything installs or downloads. Returns [PipelinePlan].
    PlanPipeline {
        project: String,
        #[serde(default)]
        options: PipelineOptions,
    },
    /// Approves the review and starts the pipeline's job. Returns
    /// [PipelineRunState].
    StartPipeline {
        project: String,
        review: String,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    /// Continue Counting: runs the same line again with `-resume`. Returns
    /// [PipelineRunState].
    ContinuePipeline {
        project: String,
    },
    /// Continue a stopped ATAC run with merged-group coverage tracks off.
    ContinuePipelineWithoutGroupTracks {
        project: String,
    },
    /// Continue a stopped ChIP-seq run with MACS3 told this sample's
    /// fragment length (Continue with 200 Bases, Q1008).
    ContinuePipelineWithFragmentLength {
        project: String,
        sample: String,
    },
    /// Find the Peaks Again by Sample Size: a finished CUT&RUN or CUT&Tag
    /// run with too few spike-in reads, run again with each sample's own
    /// size, its alignments reused (`docs/design/chip-cut-plan.md`,
    /// section 5). Returns [PipelineRunState].
    FindPeaksBySampleSize {
        project: String,
    },
    /// Returns [PipelineRunState] from disk and the current job, if any.
    PipelineState {
        project: String,
    },
    /// Returns [PipelineStationDetail]: one metro map station's samples,
    /// their state, time and step log (the station's popup).
    PipelineStation {
        project: String,
        station: String,
    },
    /// Stops the pipeline; finished steps are kept. Returns [PipelineRunState].
    StopPipeline {
        project: String,
    },
    /// Leaves a sample out of the sheet after a failure, for Continue
    /// Counting. Returns [PipelineRunState].
    LeaveOutPipelineSample {
        project: String,
        sample: String,
    },
    /// Returns [PipelineDeletePlan] for the work folder or the alignments and
    /// remembers it until confirmed.
    PlanPipelineDelete {
        project: String,
        kind: PipelineDeleteKind,
    },
    /// Deletes what the plan named after confirmation. The work folder is
    /// deleted by a job. Returns [PipelineRunState].
    DeletePipelineFiles {
        project: String,
        review: String,
    },
    /// Returns [Option<ReadsQuality>] for the full pipeline's counts.
    PipelineQuality {
        project: String,
    },
    /// Returns [Option<AtacQuality>] for the ATAC pipeline.
    AtacQuality {
        project: String,
    },
    /// Use These Counts: the way's finished table becomes the analysis's
    /// counts; the other stays beside it, and the steps after Read quality
    /// go out of date. Refused while either way counts. Returns the
    /// [GuidedAnalysis] as saved.
    UseReadsCounts {
        project: String,
        route: ReadsRoute,
    },
    /// Both counts, side by side: per sample and per gene, the figure, the
    /// genes that differ most, and the changed genes once compared. Null
    /// until both ways have counted. Returns [Option<ReadsComparison>].
    ReadsComparison {
        project: String,
    },
    /// Runs Find changed genes' recorded request on both tables, with the
    /// same groups and settings, in a job; then compares what each found.
    /// Returns [Option<ReadsComparison>].
    StartReadsCompare {
        project: String,
    },
    /// The tick to add a paragraph on the comparison to the report.
    /// Returns the [GuidedAnalysis] as saved.
    SetReadsCompareReport {
        project: String,
        on: bool,
    },
    /// Where new work folders go on this server. Returns [PipelineWorkFolders].
    PipelineWorkFolder,
    /// Change… where new work folders go; null puts them inside each
    /// analysis. Returns [PipelineWorkFolders].
    SetPipelineWorkFolder {
        folder: Option<String>,
    },
    /// Returns [ReadsToolsReview] for sandhill-nextflow, with an approval when
    /// a make or repair is available.
    PlanPipelineTools,
    PlanImagingTools,
    PlanImagingAddon {
        addon: ImagingAddon,
    },
    RunImagingTools {
        review: String,
    },
    /// Use a copied tool bundle, cell model archive or verified weights.
    RunImagingToolsFromFile {
        review: String,
        model_file: String,
        #[serde(default)]
        bundle_sha256: Option<String>,
    },
    DownloadImageToolsBundle {
        target: ImageToolsBundleTarget,
    },
    ReceiveImageToolsBundle {
        review: String,
        size: u64,
        offset: u64,
        #[serde(default)]
        data: String,
    },
    PlanImageCellTools {
        finder: CellFinder,
    },
    ImageToolsProgress,
    SetImageCellMarkers {
        project: String,
        revision: u64,
        markers: Vec<CellMarkerUse>,
    },
    FindImageCells {
        project: String,
        revision: u64,
        settings: FindCellSettings,
        #[serde(default)]
        trial: bool,
        #[serde(default)]
        replace_fixes: bool,
        #[serde(default)]
        allow_scheduler_node: bool,
        /// Who asked for a run the analyst approved on its card, for the
        /// step's History.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author: Option<GuideAuthor>,
    },
    TryOtherImageFields {
        project: String,
        revision: u64,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    ReadImageOutlines {
        project: String,
        field: String,
        #[serde(default)]
        trial: bool,
        level: u32,
        x: u32,
        y: u32,
        #[serde(default)]
        threshold: Option<CellThreshold>,
        #[serde(default)]
        second_threshold: Option<CellThreshold>,
        #[serde(default)]
        classical_trial: bool,
    },
    /// Nucleus labels use the same cell IDs and flags as ReadImageOutlines.
    ReadImageNucleusOutlines {
        project: String,
        field: String,
        level: u32,
        x: u32,
        y: u32,
        #[serde(default)]
        trial: bool,
        #[serde(default)]
        classical_trial: bool,
        #[serde(default)]
        threshold: Option<CellThreshold>,
        #[serde(default)]
        second_threshold: Option<CellThreshold>,
    },
    ReadImageCellDetails {
        project: String,
        revision: u64,
        field: String,
        cell: u32,
        #[serde(default)]
        trial: bool,
        #[serde(default)]
        classical_trial: bool,
    },
    ReadImageFoundCells {
        project: String,
        revision: u64,
    },
    ImageCellProgress {
        project: String,
    },
    EditImageCells {
        project: String,
        revision: u64,
        field: String,
        corrections: Vec<CellCorrection>,
    },
    UndoImageCellFix {
        project: String,
        revision: u64,
    },
    UndoListedImageCellFix {
        project: String,
        revision: u64,
        field: String,
        index: usize,
    },
    RefreshImageCheckPatches {
        project: String,
        revision: u64,
    },
    ConfirmImageCells {
        project: String,
        revision: u64,
        #[serde(default)]
        hand_counts: Vec<HandCount>,
    },
    ImageThresholds {
        project: String,
        revision: u64,
        #[serde(default)]
        groups_hidden: Option<bool>,
        #[serde(default)]
        thresholds: Vec<CellThreshold>,
    },
    SaveImageThresholds {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dab_bands: Option<[f64; 2]>,
        project: String,
        revision: u64,
        groups_hidden: bool,
        thresholds: Vec<CellThreshold>,
        #[serde(default)]
        double_positive: Option<DoublePositive>,
    },
    ReadImageSampleShares {
        project: String,
        revision: u64,
    },
    SetImageAreaMarkers {
        project: String,
        revision: u64,
        markers: Vec<ImageAreaMarker>,
    },
    SaveImageRegions {
        project: String,
        revision: u64,
        regions: Vec<ImageRegion>,
    },
    SaveImageVesselSquares {
        project: String,
        revision: u64,
        channel: u32,
        squares: Vec<ImageVesselSquare>,
    },
    ReadImageVesselSquareCounts {
        project: String,
        revision: u64,
        channel: u32,
    },
    ConfirmImageVesselSquares {
        project: String,
        revision: u64,
        channel: u32,
        counts: Vec<ImageVesselHandCount>,
    },
    SaveImageSingleStains {
        project: String,
        revision: u64,
        single_stains: std::collections::BTreeMap<String, u32>,
    },
    CalibrateImages {
        project: String,
        revision: u64,
        settings: ImageCalibration,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    ReadImageBleedScatter {
        project: String,
        revision: u64,
        source_channel: u32,
        receiving_channel: u32,
        #[serde(default)]
        field: Option<String>,
    },
    ReadImageBleedPreviewTile {
        project: String,
        revision: u64,
        field: String,
        source_channel: u32,
        receiving_channel: u32,
        level: u32,
        x: u32,
        y: u32,
    },
    ReadImageCalibrationTile {
        project: String,
        revision: u64,
        field: String,
        layer: ImageLayer,
        channel: u32,
        level: u32,
        x: u32,
        y: u32,
    },
    PlanImageAreas {
        project: String,
        revision: u64,
        #[serde(default)]
        groups_hidden: Option<bool>,
        #[serde(default)]
        settings: ImageAreaSettings,
        #[serde(default)]
        thresholds: Vec<CellThreshold>,
    },
    MeasureImageAreas {
        project: String,
        revision: u64,
        #[serde(default)]
        groups_hidden: Option<bool>,
        #[serde(default)]
        settings: ImageAreaSettings,
        thresholds: Vec<CellThreshold>,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    ReadImageAreaProgress {
        project: String,
    },
    PrepareImageTissue {
        project: String,
        revision: u64,
        #[serde(default)]
        settings: ImageAreaSettings,
        #[serde(default)]
        fields: Vec<String>,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    ReadImageTissuePreviewTile {
        project: String,
        revision: u64,
        field: String,
        level: u32,
        x: u32,
        y: u32,
    },
    ReadImageAreaLineTile {
        project: String,
        revision: u64,
        field: String,
        #[serde(default)]
        settings: ImageAreaSettings,
        threshold: CellThreshold,
        level: u32,
        x: u32,
        y: u32,
    },
    ReadImageAreaOverlay {
        project: String,
        revision: u64,
        field: String,
        layer: ImageAreaLayer,
        channel: Option<u32>,
        level: u32,
        x: u32,
        y: u32,
    },
    #[serde(rename = "plan_image_qupath_import")]
    PlanImageQuPathImport {
        project: String,
        revision: u64,
        #[serde(default)]
        field: String,
        geojson: String,
        measurements: Option<String>,
        #[serde(default)]
        exclude: bool,
        #[serde(default)]
        class_regions: std::collections::BTreeMap<String, String>,
    },
    #[serde(rename = "import_image_qupath")]
    ImportImageQuPath {
        project: String,
        revision: u64,
        #[serde(default)]
        field: String,
        geojson: String,
        measurements: Option<String>,
        #[serde(default)]
        exclude: bool,
        #[serde(default)]
        class_regions: std::collections::BTreeMap<String, String>,
    },
    #[serde(rename = "export_image_qupath")]
    ExportImageQuPath {
        project: String,
        revision: u64,
        field: String,
        #[serde(default)]
        include: ImageQuPathExport,
    },

    #[serde(rename = "export_image_qupath_fields")]
    ExportImageQuPathFields {
        project: String,
        revision: u64,
        fields: Vec<String>,
        #[serde(default)]
        include: ImageQuPathExport,
    },

    #[serde(rename = "plan_image_qupath_export")]
    PlanImageQuPathExport {
        project: String,
        revision: u64,
        fields: Vec<String>,
        #[serde(default)]
        include: ImageQuPathExport,
        #[serde(default)]
        into: Option<String>,
    },
    #[serde(rename = "export_image_qupath_into")]
    ExportImageQuPathInto {
        project: String,
        revision: u64,
        fields: Vec<String>,
        into: String,
        #[serde(default)]
        include: ImageQuPathExport,
    },

    #[serde(rename = "apply_image_qupath")]
    ApplyImageQuPath {
        project: String,
        revision: u64,
        field: String,
        #[serde(default)]
        use_detections: bool,
        #[serde(default)]
        complete: bool,
        #[serde(default)]
        settings: FindCellSettings,
    },

    #[serde(rename = "undo_image_qupath_region")]
    UndoImageQuPathRegion {
        project: String,
        revision: u64,
        fix: String,
    },

    CompareImageGroups {
        project: String,
        revision: u64,
        #[serde(default)]
        comparison: ImageComparison,
        #[serde(default)]
        allow_scheduler_node: bool,
        /// Who asked for a run the analyst approved on its card, for the
        /// step's History.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author: Option<GuideAuthor>,
    },
    /// The SuperPlots with `comparison`'s figure options, drawn into
    /// `.sandhill/figure-preview/` only (Options…' Preview, Q1378): the
    /// comparison worked out again there, nothing published and the
    /// analysis left as it is. Returns a `GuidedFigure` for each, its file
    /// relative to the project.
    PreviewImageSuperPlots {
        project: String,
        revision: u64,
        #[serde(default)]
        comparison: ImageComparison,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    PlanImageComparison {
        project: String,
        revision: u64,
    },
    ReportImageCells {
        project: String,
        revision: u64,
        #[serde(default)]
        fields: Vec<String>,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    ReportImagePaper {
        project: String,
        revision: u64,
        #[serde(default)]
        fields: Vec<String>,
        #[serde(default)]
        vessel_channel: Option<u32>,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
    /// RT-qPCR: the exports in a folder, by their names and first bytes.
    /// Returns [QpcrFound].
    FindQpcr {
        folder: String,
    },
    /// Makes and trusts an RT-qPCR analysis: the exports linked into
    /// `data/` and read. Returns the new project path.
    CreateQpcr {
        parent: String,
        name: String,
        folder: String,
    },
    /// Reads the exports again, with the person's changes. Returns
    /// [GuidedQpcr].
    ReadQpcr {
        project: String,
    },
    /// Add the Export…: a plan made in Experiment design gets the PCR
    /// machine's exports in `folder`, linked into `data/` and read.
    /// Refused once the analysis has its exports. Returns [GuidedQpcr].
    AddQpcrExports {
        project: String,
        folder: String,
    },
    /// Your plates: the person's changes, and Continue (`confirm`), which
    /// waits for every swap, table and target to be answered (Q1052).
    /// Returns [GuidedQpcr].
    SaveQpcrPlates {
        project: String,
        revision: u64,
        edits: QpcrEdits,
        #[serde(default)]
        confirm: bool,
    },
    /// Targets: each one's kind and efficiency. Returns [GuidedQpcr].
    SaveQpcrTargets {
        project: String,
        revision: u64,
        targets: Vec<QpcrTargetChoice>,
    },
    /// Your samples. Returns [GuidedQpcr].
    SaveQpcrSamples {
        project: String,
        revision: u64,
        samples: ImageSamples,
    },
    /// Replicates and blanks: the wells left out with their reasons, and
    /// Continue (`confirm`). Returns [GuidedQpcr].
    SaveQpcrWells {
        project: String,
        revision: u64,
        left_out: Vec<QpcrLeftOut>,
        #[serde(default)]
        confirm: bool,
    },
    /// Reference genes: the genes ticked (none: Sandhill's choice), and
    /// Continue (`confirm`), which writes `results/qpcr/samples.tsv`.
    /// Returns [GuidedQpcr].
    SaveQpcrReferences {
        project: String,
        revision: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        used: Option<Vec<String>>,
        #[serde(default)]
        confirm: bool,
    },
    /// Western blot: the pictures in a folder, and the files set aside
    /// with why. Returns [BlotFound].
    FindBlots {
        folder: String,
    },
    /// Makes and trusts a Western blot analysis: the pictures linked into
    /// `data/`, read afterwards by [Call::ReadBlots]. Returns the new
    /// project path.
    CreateBlots {
        parent: String,
        name: String,
        folder: String,
    },
    /// Reads the pictures again, with the person's changes. Returns
    /// [GuidedBlots].
    ReadBlots {
        project: String,
    },
    /// Your blots' Add Pictures…: the pictures in another folder linked
    /// into `data/` beside the others and read. Returns [GuidedBlots].
    AddBlotPictures {
        project: String,
        revision: u64,
        folder: String,
    },
    /// Your blots: what each picture shows, the only-picture tick and the
    /// antibodies, and Continue (`confirm`). Returns [GuidedBlots].
    SaveBlots {
        project: String,
        revision: u64,
        edits: BlotEdits,
        #[serde(default)]
        confirm: bool,
    },
    /// Lanes: found again on a membrane, or `count` even lanes between
    /// `ends` ("How many lanes?"), with the pictures turned by `turn`
    /// degrees (Straighten…). Returns [GuidedBlots].
    FindBlotLanes {
        project: String,
        revision: u64,
        membrane: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ends: Option<(f64, f64)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<f64>,
    },
    /// Lanes: the person's edges and what each lane holds, the marker's
    /// sizes, and Confirm (`confirm`). Returns [GuidedBlots].
    SaveBlotLanes {
        project: String,
        revision: u64,
        membrane: u32,
        lanes: Vec<BlotLane>,
        #[serde(default)]
        marker_sizes: Vec<f64>,
        #[serde(default)]
        confirm: bool,
    },
    /// Your samples. Returns [GuidedBlots].
    SaveBlotSamples {
        project: String,
        revision: u64,
        samples: ImageSamples,
    },
    /// Bands: the bands asked for, the boxes moved by hand, the
    /// background, and Continue (`confirm`). Returns [GuidedBlots].
    MeasureBlotBands {
        project: String,
        revision: u64,
        asks: Vec<BlotAsk>,
        fixes: Vec<BlotFix>,
        background: BlotBackground,
        #[serde(default)]
        confirm: bool,
    },
    /// One lane's profile and background, for the Bands chart. Returns
    /// [BlotProfile].
    ReadBlotProfile {
        project: String,
        picture: String,
        lane: u32,
    },
    /// Normalise: what each band is divided by and how its table shows
    /// it (none: as it was, else Sandhill's), and Continue (`confirm`),
    /// which writes the samples' table Compare groups tests. Returns
    /// [GuidedBlots].
    SaveBlotNormalise {
        project: String,
        revision: u64,
        #[serde(default)]
        divide: Option<BlotDivide>,
        #[serde(default)]
        show: Option<BlotShow>,
        /// The group the folds are of (Change…); none: as it was.
        #[serde(default)]
        reference: Option<String>,
        #[serde(default)]
        confirm: bool,
    },
    /// The blot for a figure and the uncropped blots, cut from the
    /// imager's own pictures (section 8). Returns [GuidedBlots].
    MakeBlotFigure {
        project: String,
        revision: u64,
        #[serde(default)]
        options: BlotFigureOptions,
    },
    /// The blot for a figure with these choices, drawn into
    /// `.sandhill/figure-preview/` only (Options…' Preview, Q1378): the
    /// analysis is left as it is. Returns the picture's path, relative to
    /// the project.
    PreviewBlotFigure {
        project: String,
        revision: u64,
        #[serde(default)]
        options: BlotFigureOptions,
    },
    FindImages {
        folder: String,
    },
    CreateImaging {
        parent: String,
        name: String,
        folder: String,
        /// An optional sample sheet on the same device, linked into `data/`
        /// for Your samples.
        #[serde(default)]
        sheet: Option<String>,
    },
    ReadImages {
        project: String,
        #[serde(default)]
        allow_scheduler_node: bool,
        /// The person's own channel endings, saved before the files are
        /// read again (Change the Endings…); an empty list goes back to the
        /// usual ones, and none keeps what is saved.
        #[serde(default)]
        channel_endings: Option<Vec<String>>,
    },
    SaveImages {
        project: String,
        revision: u64,
        assignments: Vec<ImageAssignment>,
        projection: ImageProjection,
        field_choice: FieldChoice,
        manual_pixel_um: Option<[f64; 2]>,
        /// The typed pixel size is for every image, not only for those
        /// whose files have none.
        #[serde(default)]
        pixel_for_all: bool,
        /// Go On Without Brightness: the fields are pictures saved for
        /// display only; none keeps what is saved.
        #[serde(default)]
        without_brightness: Option<bool>,
    },
    /// Choose the Microscope Files… or Choose Another Folder…: the
    /// analysis's images come from another folder on the same device, and
    /// are read again.
    ChangeImagesFolder {
        project: String,
        revision: u64,
        folder: String,
    },
    SaveImageChannels {
        project: String,
        revision: u64,
        markers: Vec<ImageMarker>,
    },
    ReadImageSampleSheet {
        path: String,
        #[serde(default)]
        worksheet: Option<String>,
    },
    SaveImageSamples {
        project: String,
        revision: u64,
        samples: ImageSamples,
    },
    CheckImages {
        project: String,
        #[serde(default)]
        allow_scheduler_node: bool,
        /// Who asked for a run the analyst approved on its card, for the
        /// step's History.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author: Option<GuideAuthor>,
    },
    SaveImageQuality {
        project: String,
        revision: u64,
        settings_confirmed: bool,
        exclude_autofluorescence: bool,
    },
    SetImageExclusion {
        project: String,
        revision: u64,
        field: String,
        reason: Option<String>,
    },
    OpenImage {
        source: ImageSource,
    },
    PlanImageDisplayPyramid {
        source: ImageSource,
        channel: u32,
    },
    PrepareImageDisplayPyramid {
        source: ImageSource,
        channel: u32,
        #[serde(default)]
        approved: bool,
    },
    ReadImageTile {
        source: ImageSource,
        layer: ImageLayer,
        channel: u32,
        level: u32,
        x: u32,
        y: u32,
    },
    ReadImagePixel {
        source: ImageSource,
        layer: ImageLayer,
        x: u32,
        y: u32,
    },
    ImageDisplayStorage {
        project: String,
    },
    DeleteImageDisplays {
        project: String,
    },

    /// Starts the reviewed make or repair of sandhill-nextflow. Returns
    /// [QuickInstalling].
    RunPipelineTools {
        review: String,
    },
    /// The pipeline's rows in Sandhill's Files. Returns [PipelineStorage].
    PipelineStorage,
    /// Removes an idle STAR index, the images or Nextflow's pipelines after
    /// confirmation in the row. Returns [PipelineStorage].
    RemovePipelineStorage {
        item: PipelineStorageItem,
    },
    /// Lists the reference root and managed indexes. Returns [ReadsReferences].
    ListReadsReferences,
    /// Remembers where to put new references. Null selects the default.
    /// Returns [ReadsReferences].
    SetReadsReferenceFolder {
        folder: Option<String>,
    },
    /// Removes an idle, managed index after confirmation. Returns [ReadsReferences].
    RemoveReadsReference {
        reference: ReadsReferenceUsed,
    },
    /// Removes a downloaded list from a managed reference folder.
    RemoveReadsBarcodeList {
        folder: String,
        kit: ReadsKit,
    },
    /// Published reference choices for Your reads.
    ListReadsOrganisms,
    /// Checks a person's own reference files on the counting device.
    CheckReadsReference {
        reference: ReadsReferenceInput,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        single_cell: bool,
    },
    /// Returns the approved reference and partial files on the receiver.
    /// `pipeline`: the full pipeline's review (its genome and GTF), not
    /// the quick count's; the reply says it back.
    ReadsReferenceSend {
        project: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pipeline: bool,
    },
    /// Reviews the space and downloads needed on the sending device.
    PlanReadsReferenceFetch {
        reference: ReadsReferenceUsed,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        barcode_kits: Vec<ReadsKit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_files: Option<Vec<String>>,
    },
    /// After approval, starts a job that downloads the pinned sources here.
    FetchReadsReference {
        reference: ReadsReferenceUsed,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        barcode_kits: Vec<ReadsKit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_files: Option<Vec<String>>,
    },
    /// Reads at most READS_SEND_CHUNK published bytes from the source device.
    ReadReadsReferenceChunk {
        reference: ReadsReferenceUsed,
        file: String,
        offset: u64,
    },
    /// Writes the next chunk for the approved reference on the receiver.
    /// `pipeline` as for `ReadsReferenceSend`.
    ReceiveReadsReferenceChunk {
        project: String,
        reference: ReadsReferenceUsed,
        file: String,
        chunk: ReadsReferenceChunk,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pipeline: bool,
    },
    /// Makes a guided analysis (`docs/design/guided-analysis-plan.md`):
    /// the folder `parent/name` with `data/` (links to `inputs` and the
    /// optional `sheet`, all absolute paths), `results/`, an Explore card
    /// and `.sandhill/analysis.json`, and trusts it. `inputs`: bulk, the
    /// one count table; single-cell, one Cell Ranger output per sample (an
    /// `outs` folder or the folder above it, a `filtered_feature_bc_matrix`
    /// folder or its `.h5` file), of which only the filtered matrix is
    /// linked. Refuses a name already taken, a folder it can't write, a raw
    /// (unfiltered) matrix, and inputs it can't use. Returns the new
    /// folder's path.
    GuidedCreate {
        #[serde(default)]
        language: GuidedLanguage,
        kind: GuidedKind,
        parent: String,
        name: String,
        inputs: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sheet: Option<String>,
    },
    /// Makes an analysis from a plan, before sequencing
    /// (`docs/design/done/experiment-design-plan.md`): the folder
    /// `parent/name` with `design/`, `data/` and `results/` (empty) and the
    /// record, whose Guide opens on Experiment design and waits for the
    /// reads. Bulk RNA-seq or Bulk ATAC-seq. Returns the new folder's path.
    GuidedCreatePlan {
        kind: GuidedKind,
        parent: String,
        name: String,
    },
    /// Experiment design's suggestions for `answers`, from Sandhill's own
    /// rules, saving nothing. Returns [`DesignAdvice`].
    GuidedDesignAdvice {
        answers: DesignAnswers,
    },
    /// Saves Experiment design's answers (Fill In saves the first ones of
    /// an analysis made from data) with the suggestions they get. Nothing
    /// already run changes. Returns [`DesignAdvice`].
    GuidedDesignSave {
        project: String,
        answers: DesignAnswers,
    },
    /// Make the Sheet: writes `design/` (the facility's sheet as text, and
    /// as a PDF when Quarto 1.4 or later is there; `samples.csv`;
    /// `design.md`) and marks Experiment design done. Returns
    /// [`DesignSheet`].
    GuidedDesignSheet {
        project: String,
    },
    /// The reads came for a plan (`docs/design/done/experiment-design-plan.md`,
    /// section 6): links them as Start an Analysis's Your reads does, with
    /// the plan's `design/samples.csv` as the sample sheet when it is
    /// there, and records how they differ from the plan. Refused for a
    /// small RNA plan. Returns [`GuidedAnalysis`].
    GuidedPlanReads {
        project: String,
        selection: ReadsSelection,
    },
    /// Use a Count Table Instead…: a plan's analysis starts from the count
    /// table the facility sent (absolute path), keeping the plan. Returns
    /// [`GuidedAnalysis`].
    GuidedPlanCounts {
        project: String,
        counts: String,
    },
    /// Continue on…: the reads are on this device, the plan on another.
    /// Makes the analysis `parent/name` here as a plan with the other
    /// project's `design` record, its Experiment design step and its
    /// `design/` files, then uses the reads as [`Call::GuidedPlanReads`]
    /// does. Returns the new folder's path.
    GuidedContinuePlan {
        kind: GuidedKind,
        parent: String,
        name: String,
        design: Box<GuidedDesign>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<GuidedStep>,
        #[serde(default)]
        files: Vec<DesignFile>,
        selection: ReadsSelection,
    },
    /// The plan's own project records where the analysis continued.
    /// Returns [`GuidedAnalysis`].
    GuidedDesignContinued {
        project: String,
        continued: DesignContinued,
    },
    /// Finds a GEO series by accession or GEO page URL. Returns [`GeoStudy`].
    GeoLookup {
        query: String,
    },
    /// Reads a chosen supplementary count source. Returns [`GeoAuthorPreview`].
    /// Cancel the task to stop the download or discard an unused preview.
    GeoPreviewAuthors {
        accession: String,
        choice: GeoAuthorChoice,
        task: String,
    },
    /// Asks a signed-in helper for optional GEO column matches. Returns
    /// `Vec<GeoAuthorMatch>`; nothing is applied without the user's click.
    GeoSuggestAuthorMatches {
        agent: String,
        columns: Vec<(usize, String)>,
        samples: Vec<GeoSample>,
    },
    /// Downloads selected GEO counts and starts a guided analysis on this
    /// device. A filtered 10x study supports either language. Returns the project path.
    /// `group` is the label to compare; `also_use` lists extra factors in display order.
    /// `combine` lists labels to compare as one factor instead, in display order.
    GuidedCreateGeo {
        #[serde(default)]
        language: GuidedLanguage,
        accession: String,
        parent: String,
        name: String,
        samples: Vec<String>,
        group: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also_use: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        combine: Vec<String>,
        task: String,
        #[serde(default)]
        source: GeoCountSource,
    },
    /// Returns [`GeoProgress`], or null when the task isn't running.
    GeoProgress {
        task: String,
    },
    /// Stops a GEO download or discards its unused count preview.
    CancelGeo {
        task: String,
    },
    /// Start a sibling analysis with the same sample inputs, in the other language.
    GuidedStartAgain {
        project: String,
        language: GuidedLanguage,
    },
    /// The project's guided analysis. Returns [`GuidedAnalysis`].
    GuidedRead {
        project: String,
    },
    /// Checks the selected Python kernel, or the pinned one when omitted.
    /// Returns [`GuidedPythonReadiness`] without running a kernel or installing.
    GuidedPythonReadiness {
        #[serde(default)]
        kernel: Option<String>,
        #[serde(default)]
        project: Option<String>,
    },
    /// Lists missing originals, if any. Returns [`GuidedInputsStatus`].
    GuidedInputs {
        project: String,
    },
    /// Repoints the recorded input `file` to an absolute `replacement`
    /// with the same SHA-256. Returns [`GuidedInputsStatus`].
    GuidedLocate {
        project: String,
        file: String,
        replacement: String,
    },
    /// Saves the project's guided analysis. The name, inputs, GEO symbol
    /// source and report file and hash stay as stored.
    GuidedSave {
        project: String,
        analysis: Box<GuidedAnalysis>,
    },
    /// Writes `report.qmd` from the analysis (a new `report-N.qmd` when the
    /// user changed it), and with `render` also its HTML with Quarto.
    /// Returns [`GuidedReportWritten`].
    GuidedReport {
        project: String,
        render: bool,
    },
    /// Passes an Explore AI tool to the Explore window for this session.
    QuickAgent {
        project: String,
        tool: QuickAgentTool,
        params: Value,
    },
    /// An agent's Guide tool for a guided analysis
    /// (`docs/design/ai-guide-plan.md`): its steps as the record has them,
    /// or a change suggested to a step, which waits as a card in the Guide.
    /// `agent` and `conversation` say who suggests.
    GuideAgent {
        project: String,
        tool: GuideAgentTool,
        params: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation: Option<String>,
    },
    /// The suggestions an analysis keeps. Returns `Vec<GuideSuggestion>`.
    GuideSuggestions {
        project: String,
    },
    /// Provenance of a notebook made from the Guide and the inputs that changed.
    GuideNotebookRead {
        project: String,
        file: String,
    },
    /// The analyst ran all of a Guide notebook's chunks successfully.
    GuideNotebookRefresh {
        project: String,
        file: String,
    },
    GuideReportFigures {
        project: String,
    },
    GuideReportAdd {
        project: String,
        notebook: String,
        caption: String,
        code: String,
        png: String,
    },
    GuideReportRemove {
        project: String,
        file: String,
    },
    /// The project's card that waits for the analyst, for a window that
    /// opens it: `Option<GuideAsked>`. Later changes come as
    /// [`GUIDE_ASKED`].
    AskedGuideRun {
        project: String,
    },
    /// The analyst pressed Run on the waiting card `asked`, in a window that
    /// has the project open; from anybody else it is refused. `rows` is what
    /// the card changes there, for History. This window may start the first step; `plans` is for
    /// those that begin with no window there. Returns
    /// `Option<GuideApproved>`: `None` when the Guide changed since the
    /// agent asked, which the card then says, and nothing runs.
    ApproveGuideRun {
        project: String,
        asked: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<GuideChangeRow>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        plans: Vec<GuideStepPlan>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        forms: Vec<GuideStepForm>,
    },
    /// The analyst has made other choices in a window since Run: the steps
    /// left go on with those, wherever they begin. `holds` is the Guide as
    /// that window knows it: another may have changed it since. Returns
    /// `Option<u32>`: [`GuideApproved::chosen`] with these, or `None` when
    /// they weren't taken.
    ApprovedChoices {
        project: String,
        approved: String,
        holds: GuideHolds,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        plans: Vec<GuideStepPlan>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        forms: Vec<GuideStepForm>,
    },
    /// Don't Run on the waiting card `asked`: the agent is told.
    DeclineGuideRun {
        project: String,
        asked: String,
    },
    /// What is left of the project's approved card, for a window that opens
    /// it: `Option<GuideApproved>`. Later changes come as
    /// [`GUIDE_APPROVED`].
    ApprovedGuideRun {
        project: String,
    },
    /// The step that couldn't begin while the project was closed, for a
    /// window that opens it: `Option<GuideNotBegun>`. Later changes come as
    /// [`GUIDE_NOT_BEGUN`].
    StepNotBegun {
        project: String,
    },
    /// The analyst has made other choices for that step of the card
    /// `approved`: it isn't said any more.
    NotBegunChanged {
        project: String,
        approved: String,
    },
    /// Asks to start the card's next step. True for one window only, until
    /// it closes the project; the step then starts as any other, with the
    /// card's author.
    TakeApprovedStep {
        project: String,
        approved: String,
        step: GuidedStepId,
    },
    /// The step that this window may start can't, for `why`: then the agent
    /// is told, and the steps after it don't run. How one that began ended
    /// the daemon knows by itself.
    ApprovedStepEnded {
        project: String,
        approved: String,
        step: GuidedStepId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
    },
    /// Apply or Dismiss on a suggestion's card: records what the user
    /// chose. It changes nothing in the analysis.
    GuideSuggestionSet {
        project: String,
        id: String,
        state: GuideSuggestionState,
    },
    /// The project notes for the new conversation page
    /// (`docs/design/rho-ideas-plan.md`, Q1436–Q1440): their sections, the
    /// latest added, the open items, the sections that may be out of date
    /// and the cards already decided. Returns [`NotesSummary`]. It writes
    /// nothing in the project.
    NotesSummary {
        project: String,
    },
    /// Add to Notes on a suggestion's card (`key`, `<conversation>/<step>`):
    /// writes `section` into `.sandhill/notes.md`, in place of a section
    /// with the same title, keeps the fingerprints of the files it names,
    /// and makes `.sandhill/` if need be. `agent` and `conversation` (its
    /// name) go in the section's first line. Returns [`NotesSummary`].
    NotesAdd {
        project: String,
        key: String,
        section: NotesSection,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation: Option<String>,
    },
    /// Dismiss on a suggestion's card: kept in the daemon's own state;
    /// nothing in the project changes. Returns [`NotesSummary`].
    NotesDismiss {
        project: String,
        key: String,
    },
    /// What the machine is doing: CPU, memory, GPUs, the disk `path` is on
    /// (the home folder without it), and the memory each running kernel
    /// holds. Returns [`SystemStats`].
    SystemStats {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// The end of the daemon's log, at most `bytes` of it (64 KiB without).
    /// Returns [`LogTail`].
    ReadLog {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bytes: Option<u64>,
    },
    /// Where the latest requests' time went, oldest first: the Guide's and
    /// Explore a Table's requests, stage by stage
    /// (`docs/design/performance-plan.md`, phase 0). Only those numbered
    /// after `after`. Returns `Vec<Timing>`.
    Timings {
        #[serde(default, skip_serializing_if = "is_zero_u64")]
        after: u64,
    },
    /// Stops the daemon once it has answered. Kernels and terminals keep
    /// running, and the next `attach --start` starts a daemon that
    /// reattaches to them. Returns `null`.
    StopDaemon,
    /// Live kernels and every terminal kind, including agents, jobs and previews.
    /// Returns `{resources: [{id, kind, label, project, state}], errors: []}`.
    ResourceInventory,
    /// Stops owned background work, never the daemon. Force must be an
    /// explicitly confirmed choice; false never escalates to SIGKILL.
    /// Returns `{stopped, remaining: [resource], errors: []}`.
    StopResources {
        force: bool,
    },
    /// Categorized storage with safe paths, byte counts and removal eligibility.
    StorageInventory,
    /// Cleans only explicitly selected categories: cache, logs or history.
    /// Project-local data and program files cannot be cleaned by this call.
    CleanStorage {
        categories: Vec<String>,
    },
    /// Everything Sandhill has put on this computer, outside the user's
    /// projects: its folder, the places the system decides, agent settings
    /// entries it added, the record of what it installed into the user's
    /// R and Python, and the agents it installed. Returns [`Footprint`].
    Footprint,
    /// What Uninstall Sandhill will remove and keep with `choice`, without
    /// changing anything. Returns [`UninstallPlan`].
    PlanUninstall {
        choice: UninstallChoice,
    },
    /// Uninstalls as [`Call::PlanUninstall`] showed: stops this device's
    /// kernels, terminals and jobs first, removes what it can at once and
    /// leaves what can only go once Sandhill has closed to a finisher that
    /// runs after the daemon exits (and, with `app_pid`, after the local
    /// app that asked has quit). Returns [`UninstallReport`].
    RunUninstall {
        choice: UninstallChoice,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app_pid: Option<u32>,
    },
    /// Modification times of files, to notice changes made outside the app
    /// (by an agent, say). Returns `Vec<FileStat>` in the same order; with
    /// `pixels`, each picture's with its size.
    StatFiles {
        paths: Vec<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pixels: bool,
    },
    /// The coding agents this machine can run, and whether their CLIs are
    /// installed. Returns `Vec<AgentInfo>`.
    ListAgents,
    /// The models an agent offers before any conversation, as its model
    /// menu lists them: `[{id, label, efforts?, effort?, default?}]`. Codex
    /// reports its models. Sandhill supplies Claude Code's list.
    AgentModels {
        kind: String,
    },
    /// Commands and skills available before a conversation.
    /// Returns `[{kind, name, description, path?, prompt?}]`; names omit `/`.
    AgentCommands {
        kind: String,
        cwd: String,
    },
    /// Read-only official CLI account snapshots, without starting conversations.
    /// Returns `[{kind, account, observed_at_ms, status: {rate_limits?}}]`.
    /// A null account explicitly means signed out, not merely unavailable.
    AgentAccounts,
    /// Selects only these providers for official account/quota discovery.
    /// An empty list queries none. Force bypasses snapshots cached before this
    /// request, while concurrent requests share an in-flight discovery.
    AgentAccountsQuery {
        kinds: Vec<String>,
        #[serde(default)]
        force: bool,
    },
    /// The accounts each agent can run on, on this device: the agent's own
    /// login first, then the ones added with `add_agent_account`. With
    /// `refresh`, asks each agent whether it is signed in and how much it
    /// has used (official CLI queries only), or only the accounts in `ids`;
    /// otherwise returns what was last known. Returns `Vec<AgentAccount>`.
    ListAgentAccounts {
        #[serde(default)]
        refresh: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ids: Option<Vec<String>>,
    },
    /// The accounts as `list_agent_accounts` gives them, each asked only
    /// whether it is signed in, as whom and on which plan, never its limits
    /// (official CLI queries only), or only the accounts in `ids`: what
    /// Settings → Agents asks as it opens. Returns `Vec<AgentAccount>`.
    CheckAgentAccounts {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ids: Option<Vec<String>>,
    },
    /// Adds an account for `kind` in its own Sandhill folder. Sign in with
    /// `sign_in_agent_account`. Returns [`AgentAccount`].
    AddAgentAccount {
        kind: String,
        name: String,
    },
    /// Renames an added account. Returns [`AgentAccount`].
    RenameAgentAccount {
        id: String,
        name: String,
    },
    /// Removes an added account and its login (never the agent's own).
    /// Refused while a running conversation uses it. Returns null.
    RemoveAgentAccount {
        id: String,
    },
    /// Starts the agent's own sign-in for an account, in a terminal of kind
    /// [`TERMINAL_LOGIN`] the app shows; it ends when sign-in is done.
    /// Returns [`TerminalInfo`].
    SignInAgentAccount {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
    },
    /// Starts Codex's sign-in for an account through `codex app-server`
    /// (`account/login/start`), in the account's own home: in a browser on
    /// this device, or with `code`, a code entered on any device (for a
    /// server, whose own browser is out of reach). The daemon keeps the
    /// app-server running until the sign-in ends; starting another sign-in
    /// ends one still waiting. Returns [`AgentSignIn`].
    StartAgentSignIn {
        id: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        code: bool,
    },
    /// A sign-in's state: at once once it has ended, else after it ends or
    /// `wait_ms` (at most 20 s), whichever is sooner. One the daemon no
    /// longer knows (it was restarted) reads as ended without signing in.
    /// Returns [`AgentSignIn`].
    AgentSignInState {
        login: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wait_ms: Option<u64>,
    },
    /// Ends a sign-in still waiting; Codex is asked to stop it. Returns
    /// null.
    CancelAgentSignIn {
        login: String,
    },
    /// Uses one of a Codex account's banked resets now: `credit` (the
    /// `next_id` in its usage's `reset_credits`, the soonest to expire),
    /// else the one Codex picks. Cannot be undone. Returns `{outcome,
    /// account}`: Codex's outcome (`reset`, `nothingToReset`, `noCredit`,
    /// `alreadyRedeemed`) and the account read again.
    UseAgentReset {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credit: Option<String>,
    },
    /// Atomically checks whether an attaching app can reuse this daemon.
    /// Returns `{restart: bool}`; a restart decision also shuts the daemon down.
    PrepareAttach {
        build: String,
    },
    /// Starts a program in a terminal that keeps running when clients
    /// disconnect and when the daemon restarts: a shell, or an agent CLI.
    /// Returns [`TerminalInfo`].
    StartTerminal {
        /// [`TERMINAL_SHELL`], or an agent's `kind` from `list_agents`.
        kind: String,
        /// Where it starts: the project folder, else the home folder.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
        /// For agents: model, effort, permissions and documents.
        #[serde(default, skip_serializing_if = "AgentOptions::is_empty")]
        options: AgentOptions,
        /// For agents: the first message, which the agent answers as it starts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
    },
    /// Starts a terminal's program again in the same terminal, keeping its
    /// output and conversation: an agent resumes where it left off (Claude
    /// Code its session, Codex its thread). A program still running is
    /// ended first. Returns [`TerminalInfo`].
    RestartTerminal {
        terminal: String,
        /// For agents: the settings to start again with, in place of the
        /// ones it started with.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<AgentOptions>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
        /// For agents: a message to go on with.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
    },
    /// Runs a script or a command line in the background on the daemon's
    /// machine, in a terminal of kind [`TERMINAL_JOB`], which keeps running
    /// when clients disconnect and when the daemon restarts, and keeps its
    /// log. See [`JobSpec`] for what runs. `restart_terminal` runs a job
    /// again; `stop_terminal` stops it. Returns [`TerminalInfo`].
    StartJob {
        #[serde(flatten)]
        job: JobSpec,
        /// Where it runs: the project folder, else the script's folder.
        /// Quarto renders always start in the document directory.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    /// Ends a terminal's program, as hanging up its terminal does, and
    /// keeps the terminal and its output.
    StopTerminal {
        terminal: String,
    },
    /// Names a terminal, as the user renames a conversation; a blank or
    /// missing name takes the name away. Returns [`TerminalInfo`].
    RenameTerminal {
        terminal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Every terminal, including those whose program has ended, oldest
    /// first. Returns `Vec<TerminalInfo>`.
    ListTerminals,
    /// Streams a terminal's output as [`ServerMessage::Terminal`] messages:
    /// what it printed from byte `from` on (or its recent output without
    /// `from`), then new output as it comes. Returns [`TerminalSubscribed`].
    SubscribeTerminal {
        terminal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<u64>,
        /// Also send the agent's conversation, from this entry on (see
        /// [`ChatEntry`]). Without it, no conversation is sent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chat_from: Option<u64>,
    },
    /// Answers what an agent asked in its conversation (an `ask` entry):
    /// `{behavior: "allow" | "deny", scope?: "once" | "chat" | "project",
    /// answers?: {question: answer}}`.
    AnswerTerminal {
        terminal: String,
        id: String,
        answer: Value,
    },
    /// Tells an agent whose chat Sandhill drives what the user did in the
    /// chat: `{kind: "say", text}`, `{kind: "interrupt"}`, `{kind:
    /// "set", model?, effort?, permission?}`, `{kind: "compact"}` or
    /// `{kind: "login", method: "browser" | "code"}`. Permission names
    /// select the agent's own modes (see [`AgentOptions::permission`]).
    /// Returns null.
    TellTerminal {
        terminal: String,
        command: Value,
    },
    UnsubscribeTerminal {
        terminal: String,
    },
    /// Types into a terminal: keys and pasted text, as the terminal
    /// emulator encodes them.
    TerminalInput {
        terminal: String,
        data: String,
    },
    /// Sets a terminal's size, and asks the program to redraw.
    ResizeTerminal {
        terminal: String,
        cols: u16,
        rows: u16,
    },
    /// Ends a terminal's program if it still runs (as closing a terminal
    /// window does) and forgets the terminal.
    CloseTerminal {
        terminal: String,
    },
    /// A project window says where the user is, so agents can see it. The
    /// daemon keeps the latest place per project (also once the window has
    /// gone), and which files this connection's window has open: agents'
    /// edits to those go through the window. Returns null.
    SetFocus {
        project: String,
        focus: Focus,
    },
    /// Where the user last was in a project. Returns `Option<Focus>`.
    GetFocus {
        project: String,
    },
    /// The chunks of a Quarto or R Markdown document as they are now: in
    /// the window that shows it as a page, unsaved text too, else on disk.
    /// Returns [`ChunksNow`].
    ReadChunks {
        file: String,
    },
    /// Adds a code cell to a notebook or Quarto/R Markdown document, after
    /// cell `after`, else where the user is in it, else after the last cell
    /// (a script gets the code at its end). When a window has the file open,
    /// the window makes the edit and saves (a Quarto page it leaves
    /// unsaved), then with `run` runs the cell; otherwise the daemon edits
    /// the file and leaves running it to the caller. Refused, saying why,
    /// when it can't be made without touching what the user wrote. Returns
    /// [`CellEdited`].
    AddCell {
        file: String,
        code: String,
        /// `r` or `python`; by default the language of the cell before it,
        /// or of the document.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
        /// The code of `after` as the agent read it, in a Quarto or R
        /// Markdown document, where an id is a chunk's place.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_code: Option<String>,
        /// The line of `after`, when several chunks have that code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        run: bool,
        /// The project asking, to pick its window when several have the file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        /// The agent asking, as the window names it ("Claude Code").
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Replaces the code of a cell, as [`Call::AddCell`] adds one. Returns
    /// [`CellEdited`].
    EditCell {
        file: String,
        cell_id: String,
        code: String,
        /// Its code as the agent read it: a chunk of a Quarto or R Markdown
        /// document changes only if it still holds that.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        old_code: Option<String>,
        /// The chunk's line, when several have that code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        run: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        /// The agent asking, as the window names it ("Claude Code").
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Deletes a Jupyter notebook's cell, as [`Call::EditCell`] changes
    /// one: in the window that has the file open (which can bring it back),
    /// else in the file; or a chunk of a Quarto page a window has open.
    /// Returns [`CellEdited`] for the cell deleted.
    DeleteCell {
        file: String,
        cell_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        old_code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        /// The agent asking, as the window names it ("Claude Code").
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// A window's answer to a [`ServerMessage::Request`]: `result`, or
    /// `error`. Returns null.
    Answer {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Response {
        id: u64,
        #[serde(flatten)]
        outcome: Outcome,
    },
    Event {
        event: Event,
    },
    /// Output and news from a terminal the client subscribed to.
    Terminal {
        terminal: TerminalEvent,
    },
    /// A request for a window, sent only to clients that said with
    /// [`Call::SetFocus`] which files they have open.
    Request {
        request: AppRequest,
    },
    /// Bytes from a tunnel's connection (see [`Call::OpenTunnel`]), sent
    /// only to the client that opened it.
    Tunnel {
        tunnel: TunnelData,
    },
    /// JSON-RPC object from a language server subscribed to by this connection.
    LspMessage {
        lsp: String,
        message: Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Result(Value),
    Error(String),
}

/// One journaled message for a session. Kernel messages keep their Jupyter
/// `msg_type` and `content`; daemon events use the `sandhill.` prefix.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Event {
    /// Monotonic across the whole daemon; use it to resume after a disconnect.
    pub seq: i64,
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    pub msg_type: String,
    /// Milliseconds since the Unix epoch, as recorded by the daemon.
    pub ts_ms: i64,
    pub content: Value,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_u64(n: &u64) -> bool {
    *n == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn geo_create_accepts_requests_without_extra_or_combined_labels() {
        let old = json!({
            "method": "guided_create_geo",
            "params": {
                "accession": "GSE337220", "parent": "/projects", "name": "Strain study",
                "samples": ["GSM9850914", "GSM9850917"], "group": "treatment", "task": "geo-1"
            }
        });
        let mut call: Call = serde_json::from_value(old).unwrap();
        let Call::GuidedCreateGeo {
            group,
            also_use,
            combine,
            ..
        } = &mut call
        else {
            panic!("expected a GEO create request");
        };
        assert_eq!(group.as_deref(), Some("treatment"));
        assert!(also_use.is_empty());
        assert!(combine.is_empty());
        also_use.push("genotype".into());

        let wire = serde_json::to_value(&call).unwrap();
        assert_eq!(wire["params"]["also_use"], json!(["genotype"]));
        assert!(wire["params"].get("combine").is_none());
        assert_eq!(serde_json::from_value::<Call>(wire).unwrap(), call);
    }

    #[test]
    fn quota_selection_preserves_the_legacy_account_request() {
        let legacy = json!({"method": "agent_accounts"});
        assert_eq!(
            serde_json::from_value::<Call>(legacy.clone()).unwrap(),
            Call::AgentAccounts
        );
        assert_eq!(serde_json::to_value(Call::AgentAccounts).unwrap(), legacy);
        let selected = json!({"method": "agent_accounts_query",
            "params": {"kinds": ["codex"]}});
        assert_eq!(
            serde_json::from_value::<Call>(selected).unwrap(),
            Call::AgentAccountsQuery {
                kinds: vec!["codex".into()],
                force: false
            }
        );
        let force = Call::AgentAccountsQuery {
            kinds: vec![],
            force: true,
        };
        assert_eq!(
            serde_json::from_value::<Call>(serde_json::to_value(&force).unwrap()).unwrap(),
            force
        );
    }

    #[test]
    fn legacy_ping_has_unknown_lifecycle() {
        let reply: PingReply = serde_json::from_value(json!({
            "protocol_version": 1, "daemon_version": "old"
        }))
        .unwrap();
        assert!(reply.lifecycle.is_empty());
    }

    #[test]
    fn hardware_snapshots_accept_old_daemons_and_preserve_unknown() {
        let legacy: SystemStats = serde_json::from_value(json!({
            "cpu": {"percent": 17.5, "cores": 8, "load": 2.0},
            "memory": {"used": 100, "total": 200},
            "gpus": [{"name":"NVIDIA", "percent":0.0, "memory_used":0, "memory_total":1024}]
        }))
        .unwrap();
        assert_eq!(legacy.cpu.percent, Some(17.5));
        assert_eq!(legacy.cpu.temperature_celsius, None);
        assert_eq!(legacy.gpu_status, GpuStatus::Unknown);
        assert_eq!(legacy.gpus[0].percent, Some(0.0));
        assert_eq!(legacy.gpus[0].temperature_celsius, None);
        let unavailable: SystemStats = serde_json::from_value(json!({
            "cpu": {"cores":8, "percent":null, "load":null},
            "memory": null,
            "gpus": [{"name":"Apple GPU", "percent":null, "memory_used":null, "memory_total":null}],
            "gpu_status": "unavailable",
            "gpu_error": "driver query failed"
        }))
        .unwrap();
        assert_eq!(unavailable.cpu.percent, None);
        assert_eq!(unavailable.memory, None);
        assert_eq!(unavailable.gpus[0].percent, None);
        assert_eq!(unavailable.gpu_status, GpuStatus::Unavailable);
        let roundtrip: SystemStats =
            serde_json::from_value(serde_json::to_value(&unavailable).unwrap()).unwrap();
        assert_eq!(roundtrip, unavailable);
    }

    #[test]
    fn legacy_read_file_wire_shape_is_unchanged() {
        let legacy = json!({"method": "read_file", "params": {"path": "/data/a.csv"}});
        let parsed: Call = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(
            parsed,
            Call::ReadFile {
                path: "/data/a.csv".into()
            }
        );
        assert_eq!(serde_json::to_value(parsed).unwrap(), legacy);
    }

    #[test]
    fn base64_in_lines_or_without_padding_decodes() {
        assert_eq!(decode_base64("aGVs\nbG8=\n").unwrap(), b"hello");
        assert_eq!(decode_base64("aGVsbG8").unwrap(), b"hello");
        assert!(decode_base64("not base64!").is_err());
    }

    #[test]
    fn unit_call_round_trips() {
        let req = Request {
            project: None,
            id: 7,
            call: Call::Ping,
        };
        let text = serde_json::to_string(&req).unwrap();
        assert_eq!(text, r#"{"id":7,"method":"ping"}"#);
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), req);
    }

    #[test]
    fn call_with_params_parses_from_hand_written_json() {
        let req: Request = serde_json::from_value(json!({
            "id": 1,
            "method": "subscribe",
            "params": {"session": "abc", "since_seq": 10}
        }))
        .unwrap();
        assert_eq!(
            req.call,
            Call::Subscribe {
                session: "abc".into(),
                since_seq: Some(10)
            }
        );
    }

    #[test]
    fn server_messages_are_tagged() {
        let resp = ServerMessage::Response {
            id: 3,
            outcome: Outcome::Error("nope".into()),
        };
        assert_eq!(
            serde_json::to_value(&resp).unwrap(),
            json!({"type": "response", "id": 3, "error": "nope"})
        );
        let back: ServerMessage =
            serde_json::from_value(json!({"type": "response", "id": 3, "result": [1, 2]})).unwrap();
        assert_eq!(
            back,
            ServerMessage::Response {
                id: 3,
                outcome: Outcome::Result(json!([1, 2]))
            }
        );
    }

    #[test]
    fn a_step_run_says_only_what_there_is() {
        let run: StepRunStart = serde_json::from_value(json!({
            "session": "r", "step": "markers", "words": "Finding marker genes…",
            "requests": [{"action": "sc_markers", "input": "results/a.rds", "table": "m"}],
        }))
        .unwrap();
        let call = Call::StartStepRun {
            project: "/data/PBMC".into(),
            run: Box::new(run),
        };
        assert_eq!(
            serde_json::to_value(&call).unwrap(),
            json!({"method": "start_step_run", "params": {"project": "/data/PBMC", "run": {
                "session": "r", "step": "markers", "words": "Finding marker genes…",
                "requests": [{"action": "sc_markers", "input": "results/a.rds", "table": "m"}],
            }}})
        );
        let going = json!({"id": "1", "session": "r", "words": "Reading…", "elapsed_ms": 5});
        let state: StepRun = serde_json::from_value(going.clone()).unwrap();
        assert!(state.step.is_none() && !state.stopping && state.end.is_none());
        assert_eq!(serde_json::to_value(&state).unwrap(), going);
        let end = json!({"how": "kernel_ended", "ago_ms": 9, "took_ms": 5});
        let ended: StepRunEnd = serde_json::from_value(end.clone()).unwrap();
        assert_eq!(serde_json::to_value(&ended).unwrap(), end);
    }

    #[test]
    fn lifecycle_calls_have_stable_shapes_and_no_implicit_force() {
        for (call, wire) in [
            (
                Call::ResourceInventory,
                json!({"method":"resource_inventory"}),
            ),
            (
                Call::StopResources { force: false },
                json!({"method":"stop_resources","params":{"force":false}}),
            ),
            (
                Call::StorageInventory,
                json!({"method":"storage_inventory"}),
            ),
            (
                Call::CleanStorage {
                    categories: vec!["cache".into()],
                },
                json!({"method":"clean_storage","params":{"categories":["cache"]}}),
            ),
            (
                Call::RunUninstall {
                    choice: UninstallChoice {
                        installed: vec![],
                        agents: vec![],
                        keep_history: true,
                    },
                    app_pid: None,
                },
                json!({"method":"run_uninstall","params":{"choice":{"installed":[],"agents":[],"keep_history":true}}}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&call).unwrap(), wire);
            assert_eq!(serde_json::from_value::<Call>(wire).unwrap(), call);
        }
        assert!(
            serde_json::from_value::<Call>(json!({"method":"stop_resources","params":{}})).is_err()
        );
        assert!(
            serde_json::from_value::<Call>(
                json!({"method":"run_uninstall","params":{"choice":{}}})
            )
            .is_err()
        );
    }
    #[test]
    fn data_context_additions_keep_old_wire_shapes_readable() {
        let variable: Variable = serde_json::from_value(json!({
            "name":"df", "kind":"data", "class":"data.frame", "summary":"3 x 2"
        }))
        .unwrap();
        assert_eq!(variable.accessor, None);
        assert!(
            serde_json::to_value(variable)
                .unwrap()
                .get("accessor")
                .is_none()
        );
        let focus: Focus = serde_json::from_value(json!({"open":[]})).unwrap();
        assert_eq!(focus.table, None);
        let rows: TableRows = serde_json::from_value(json!({
            "session":"s", "path":["df"], "code":"df", "width":2,
            "total":3, "rows":3, "offset":0, "labels":[], "values":[]
        }))
        .unwrap();
        assert_eq!(rows.column_indices, None);
        let old: Call = serde_json::from_value(json!({
            "method":"table_rows", "params":{"session":"s","path":["df"]}
        }))
        .unwrap();
        assert!(matches!(old, Call::TableRows { columns: None, .. }));
        let search: Call = serde_json::from_value(json!({
            "method":"find_variables", "params":{"session":"s","query":"x"}
        }))
        .unwrap();
        assert_eq!(
            search,
            Call::FindVariables {
                session: "s".into(),
                query: "x".into(),
                root: vec![],
            }
        );
        let projected: Call = serde_json::from_value(json!({
            "method":"table_rows", "params":{"session":"s","path":["df"],"columns":[2,0]}
        }))
        .unwrap();
        assert_eq!(
            serde_json::to_value(projected).unwrap()["params"]["columns"],
            json!([2, 0])
        );
    }

    #[test]
    fn table_search_defaults_empty_and_round_trips_literal_text() {
        for method in ["table_rows", "table_summary", "table_export"] {
            let mut wire = json!({
                "method": method,
                "params": {"session": "s", "path": ["df"], "file": "out.csv"}
            });
            let old: Call = serde_json::from_value(wire.clone()).unwrap();
            let search = match &old {
                Call::TableRows { search, .. }
                | Call::TableSummary { search, .. }
                | Call::TableExport { search, .. } => search,
                _ => unreachable!(),
            };
            assert!(search.is_empty());
            assert!(
                serde_json::to_value(old).unwrap()["params"]
                    .get("search")
                    .is_none()
            );
            wire["params"]["search"] = json!("A\"\\\n[.]");
            let call: Call = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(call).unwrap()["params"]["search"],
                wire["params"]["search"]
            );
        }
    }
}
