//! What the message box offers, from the Tauri app's `model/agents.ts` and
//! `model/mentions.ts`: each agent's models, effort and modes, plus the
//! @ menu (files, variables) and # menu
//! (cells of the notebooks named with @). Drawing is in `agents::view`.

use sandhill_daemon::qmd;
use sandhill_proto::{AWAY_CHUNK, AgentOptions, DELETED_CHUNK, TerminalInfo};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct ModelChoice {
    /// What the CLI takes; `None` leaves the CLI's own choice.
    pub id: Option<String>,
    pub label: String,
    /// Not in the agent's list now (a conversation's model it no longer
    /// offers): its label is its ID, and the model popup says "Not offered
    /// now".
    pub gone: bool,
    /// Its thinking levels, lowest first, as the agent lists them for it
    /// (none: it sets its own).
    pub efforts: Vec<String>,
    /// The level it starts with when none is picked: its own.
    pub usual: Option<String>,
}

impl ModelChoice {
    /// A model with no levels known yet.
    pub fn new(id: Option<String>, label: impl Into<String>) -> Self {
        ModelChoice {
            id,
            label: label.into(),
            gone: false,
            efforts: Vec::new(),
            usual: None,
        }
    }

    /// With these levels and usual level.
    pub fn with_levels(mut self, efforts: Vec<String>, usual: Option<String>) -> Self {
        self.efforts = efforts;
        self.usual = usual;
        self
    }
}

/// An agent's models and efforts, as its model menu lists them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Models {
    pub models: Vec<ModelChoice>,
    /// The model new conversations get until another is picked.
    pub start: usize,
    /// Thinking effort levels of the model asked about, lowest first.
    pub efforts: Vec<String>,
    /// The level a session gets when none is picked: the CLI's own.
    pub recommended: String,
    /// Whether these are the agent's own models (Claude Code's known list,
    /// or what an agent listed), not a stand-in while its list loads: only
    /// then is a model missing from them not offered now.
    pub listed: bool,
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// What an agent offers before it lists its own models.
pub fn known_models(kind: &str) -> Models {
    match kind {
        "claude" => Models {
            models: CLAUDE_MODELS
                .iter()
                .map(|(id, label, levels)| {
                    ModelChoice::new(Some(id.to_string()), *label).with_levels(
                        strings(levels),
                        (!levels.is_empty()).then(|| "medium".to_string()),
                    )
                })
                .collect(),
            start: 1,
            efforts: strings(&["low", "medium", "high", "xhigh", "max"]),
            recommended: "medium".into(),
            listed: true,
        },
        "codex" => Models {
            models: vec![ModelChoice::new(None, "Codex's default model").with_levels(
                strings(&["low", "medium", "high", "xhigh"]),
                Some("medium".into()),
            )],
            start: 0,
            efforts: strings(&["low", "medium", "high", "xhigh"]),
            recommended: "medium".into(),
            listed: false,
        },
        _ => Models::default(),
    }
}

/// Claude Code's models: it lists none to Sandhill (it runs in a terminal
/// and reports only the model in use), so this is Sandhill's own list,
/// from Anthropic's current models (Juanjose, 2026-11-27), each with the
/// levels Claude Code offers for it: the newest of each family first,
/// then the older ones. Claude Mythos (verified organizations only) is
/// left out.
const CLAUDE_MODELS: [(&str, &str, &[&str]); 13] = [
    ("claude-fable-5-2", "Fable 5.2", &FIVE),
    ("claude-opus-5-5", "Opus 5.5", &FIVE),
    ("claude-sonnet-5-5", "Sonnet 5.5", &FIVE),
    ("claude-haiku-5-5", "Haiku 5.5", &FIVE),
    ("claude-fable-5-1", "Fable 5.1", &FIVE),
    ("claude-fable-5", "Fable 5", &FIVE),
    ("claude-opus-5", "Opus 5", &FIVE),
    ("claude-opus-4-8", "Opus 4.8", &FIVE),
    ("claude-opus-4-7", "Opus 4.7", &FIVE),
    (
        "claude-opus-4-6",
        "Opus 4.6",
        &["low", "medium", "high", "max"],
    ),
    ("claude-sonnet-5", "Sonnet 5", &FIVE),
    (
        "claude-sonnet-4-6",
        "Sonnet 4.6",
        &["low", "medium", "high", "max"],
    ),
    ("claude-haiku-4-5", "Haiku 4.5", &[]),
];
const FIVE: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

impl Models {
    /// The model as listed, or its ID if the agent no longer lists it.
    pub fn choice(&self, id: &str) -> ModelChoice {
        self.models
            .iter()
            .find(|m| m.id.as_deref() == Some(id))
            .cloned()
            .unwrap_or_else(|| ModelChoice {
                gone: self.listed,
                ..ModelChoice::new(Some(id.into()), id)
            })
    }

    fn lists(&self, id: &str) -> bool {
        self.models.iter().any(|m| m.id.as_deref() == Some(id))
    }

    /// The effort a conversation starts with: exactly the one the box
    /// shows, picked or else the model's recommended level. Sent even when
    /// it is the recommended one, as a CLI left to itself takes its own saved
    /// default (Claude Code's per-model `effortLevel`, Codex's
    /// `model_reasoning_effort`), which may be another. None when the
    /// model has no levels.
    pub fn start_effort(&self, picked: Option<&str>) -> Option<String> {
        let offered = |e: &&str| self.efforts.iter().any(|level| level == e);
        picked
            .filter(offered)
            .or(Some(self.recommended.as_str()).filter(offered))
            .map(str::to_string)
    }
}

/// Keep the agent's listing order and its default for a new conversation.
pub fn listed_models(kind: &str, listed: &[Value], chosen: Option<&str>) -> Models {
    let mut models = known_models(kind);
    if listed.is_empty() {
        if let Some(id) = chosen
            && !models.lists(id)
        {
            models.models.push(models.choice(id));
        }
        return models;
    }
    let start = listed
        .iter()
        .position(|m| m["default"] == true)
        .unwrap_or(0);
    let selected = chosen.or_else(|| listed[start]["id"].as_str());
    // A model whose listing doesn't say keeps the agent's own levels.
    let (own_levels, own_usual) = (models.efforts.clone(), models.recommended.clone());
    models.models.clear();
    models.listed = true;
    for m in listed {
        let id = m["id"].as_str();
        if models.models.iter().any(|row| row.id.as_deref() == id) {
            continue;
        }
        let label = m["label"].as_str().or(id).unwrap_or_default();
        let efforts = m["efforts"].as_array().map_or_else(
            || own_levels.clone(),
            |list| {
                list.iter()
                    .filter_map(|e| e.as_str().map(str::to_string))
                    .collect()
            },
        );
        let usual = m["effort"]
            .as_str()
            .map(str::to_string)
            .or_else(|| (!efforts.is_empty() && !own_usual.is_empty()).then(|| own_usual.clone()));
        let choice = ModelChoice::new(
            id.map(str::to_string),
            model_name(id.unwrap_or_default(), label),
        )
        .with_levels(efforts, usual);
        models.models.push(choice);
    }
    models.start = models
        .models
        .iter()
        .position(|m| m.id.as_deref() == listed[start]["id"].as_str())
        .unwrap_or(0);
    if let Some(model) = listed.iter().find(|m| m["id"].as_str() == selected) {
        // The levels the model lists, exactly: none when it lists none
        // (Juanjose, 2026-11-27: whatever their number). A listing that
        // doesn't say keeps the agent's own.
        if let Some(efforts) = model["efforts"].as_array() {
            models.efforts = efforts
                .iter()
                .filter_map(|e| e.as_str().map(str::to_string))
                .collect();
        }
        if let Some(effort) = model["effort"].as_str() {
            models.recommended = effort.into();
        }
    }
    if let Some(id) = chosen
        && !models.lists(id)
    {
        models.models.push(models.choice(id));
    }
    models
}

/// What a running agent offers: the models it reported, else the known ones.
pub fn running_models(t: &TerminalInfo, chosen: Option<&str>) -> Models {
    let listed = report(t, "models")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    listed_models(
        &t.kind,
        listed,
        chosen.or_else(|| {
            report(t, "status")
                .and_then(|s| s["model_id"].as_str())
                .or(t.options.model.as_deref())
        }),
    )
}

fn report<'a>(t: &'a TerminalInfo, key: &str) -> Option<&'a Value> {
    t.agent.as_ref().map(|a| &a[key]).filter(|v| !v.is_null())
}

/// The model the agent uses: as it last reported, else as it started.
pub fn model_id(t: &TerminalInfo) -> Option<String> {
    report(t, "status")
        .and_then(|s| s["model_id"].as_str())
        .map(str::to_string)
        .or_else(|| t.options.model.clone())
}

/// "Opus 5.5" once the agent says, else what it was started with.
pub fn model_label(t: &TerminalInfo) -> String {
    if let Some(model) = report(t, "status").and_then(|s| s["model"].as_str()) {
        let id = report(t, "status")
            .and_then(|s| s["model_id"].as_str())
            .unwrap_or_default();
        return model_name(id, model.trim_start_matches("Claude "));
    }
    let id = t.options.model.as_deref();
    known_models(&t.kind)
        .models
        .into_iter()
        .find(|m| m.id.as_deref() == id && id.is_some())
        .map(|m| m.label)
        .or_else(|| id.map(str::to_string))
        .unwrap_or_else(|| {
            crate::agents::kind_of(&t.kind).map_or(t.title.clone(), |k| k.name.into())
        })
}

/// The effort the agent last reported, else the one it started with.
pub fn effort_of(t: &TerminalInfo) -> Option<String> {
    report(t, "status")
        .and_then(|s| s["effort"].as_str())
        .map(str::to_string)
        .or_else(|| t.options.effort.clone())
}

/// A model's name as Sandhill shows it, written as Claude's are (Juanjose,
/// 2026-11-27, replacing Codex's names written like their IDs): its family
/// and version from its ID, "Sol 6.2" for `gpt-6.2-sol`, "Opus 5.5" for
/// `claude-opus-5-5`. A name whose ID has no family and version shows as
/// the agent sends it.
pub fn model_name(id: &str, label: &str) -> String {
    family_of(id).map_or_else(
        || label.to_string(),
        |family| format!("{} {}", family.name, family.version_text()),
    )
}

/// A model's family and version, read from its ID: the numbers are the
/// version (a date such as 20251001 isn't), the words its family, the
/// maker's first word left out of its name (`gpt-6.2-sol`: Sol, 6.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// What tells families apart: the ID's words ("gpt-sol").
    pub key: String,
    /// "Sol", "Opus", "Codex Max".
    pub name: String,
    /// 6.2 is `[6, 2]`; newer is higher, number by number.
    pub version: Vec<u32>,
}

impl Family {
    pub fn version_text(&self) -> String {
        self.version
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }

    /// Newer than `other`: 6.10 is newer than 6.9, and 6 is 6.0.
    pub fn newer_than(&self, other: &Family) -> bool {
        let n = self.version.len().max(other.version.len());
        let at = |v: &[u32], i: usize| v.get(i).copied().unwrap_or(0);
        (0..n)
            .map(|i| at(&self.version, i).cmp(&at(&other.version, i)))
            .find(|order| order.is_ne())
            .is_some_and(|order| order.is_gt())
    }
}

/// `id`'s family, when it has words and a version: none for an alias
/// ("opus"), a maker's word alone ("gpt-5") or an ID with a namespace.
pub fn family_of(id: &str) -> Option<Family> {
    if id.contains('/') || id.contains(':') {
        return None;
    }
    let mut words: Vec<&str> = Vec::new();
    let mut version = Vec::new();
    for part in id.split('-') {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if part.len() == 8 && digits(part) {
            continue;
        }
        if part.split('.').all(digits) {
            version.extend(part.split('.').filter_map(|n| n.parse::<u32>().ok()));
        } else {
            words.push(part);
        }
    }
    if version.is_empty() || words.len() < 2 {
        return None;
    }
    let name = words[1..]
        .iter()
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ");
    Some(Family {
        key: words.join("-"),
        name,
        version,
    })
}

/// "High", "Extra high".
pub fn effort_name(level: &str) -> String {
    if level == "xhigh" {
        return "Extra high".into();
    }
    let mut chars = level.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// "12K", "200K", "1M".
pub fn tokens(n: u64) -> String {
    if n >= 1_000_000 {
        let m = (n as f64 / 100_000.).round() / 10.;
        if m.fract() == 0. {
            format!("{m:.0}M")
        } else {
            format!("{m:.1}M")
        }
    } else if n >= 1000 {
        format!("{}K", (n as f64 / 1000.).round() as u64)
    } else {
        n.to_string()
    }
}

/// A mode: what the agent may do without asking, in the agent's own words
/// (Juanjose, 2026-11-16). `permission` is what the daemon starts the agent
/// with; [`DEFAULT`] is always the agent's own default.
#[derive(Debug, PartialEq)]
pub struct Mode {
    pub permission: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    /// Its icon in `docs/design/ui/icons/system`.
    pub icon: &'static str,
}

/// The permission every agent's own default mode has.
pub const DEFAULT: &str = "supervised";

const fn m(
    permission: &'static str,
    label: &'static str,
    icon: &'static str,
    detail: &'static str,
) -> Mode {
    Mode {
        permission,
        label,
        detail,
        icon,
    }
}

const CLAUDE_MODES: [Mode; 5] = [
    m(DEFAULT, "Manual", "ask", "Asks before edits and commands."),
    m(
        "edits",
        "Accept edits",
        "edit.rename",
        "Edits files without asking. Commands still ask.",
    ),
    m(
        "plan",
        "Plan mode",
        "plan",
        "Looks and plans, changing nothing, then asks before carrying the plan out.",
    ),
    m(
        "auto",
        "Auto mode",
        "sparkle.ai",
        "A second model approves safe steps. Risky ones still ask.",
    ),
    m(
        "full",
        "Bypass permissions",
        "auto",
        "Runs everything without asking. Only for folders you can afford to lose.",
    ),
];

const CODEX_MODES: [Mode; 5] = [
    m(
        "readonly",
        "Read Only",
        "read.only",
        "Reads the project. Asks before editing files or using the internet.",
    ),
    m(
        DEFAULT,
        "Default",
        "ask",
        "Reads and edits the project and runs commands. Asks before using the internet or editing other files.",
    ),
    m(
        "auto",
        "Approve for me",
        "sparkle.ai",
        "As Default, but a reviewer model answers its requests instead of you.",
    ),
    m(
        "full",
        "Full Access",
        "auto",
        "Edits anything and uses the internet without asking. Only for folders you can afford to lose.",
    ),
    m(
        "plan",
        "Plan mode",
        "plan",
        "Reads and plans, then asks before carrying the plan out.",
    ),
];

/// The agent's own modes, in its order.
pub fn modes(kind: &str) -> &'static [Mode] {
    match kind {
        "claude" => &CLAUDE_MODES,
        "codex" => &CODEX_MODES,
        _ => &[],
    }
}

/// The agent's mode with `permission`, else its default; `None` when the
/// agent has no modes.
pub fn mode(kind: &str, permission: Option<&str>) -> Option<&'static Mode> {
    let modes = modes(kind);
    modes
        .iter()
        .find(|m| Some(m.permission) == permission)
        .or_else(|| modes.iter().find(|m| m.permission == DEFAULT))
}

/// The mode closest to read-only the agent has, for asking it only to
/// look (a notebook's Explain): Read Only, else Plan.
pub fn read_only_mode(kind: &str) -> Option<&'static str> {
    let modes = modes(kind);
    ["readonly", "plan"]
        .into_iter()
        .find(|p| modes.iter().any(|m| m.permission == *p))
}

/// The permission for a Claude Code permission mode.
pub fn claude_permission(claude: Option<&str>) -> Option<&'static str> {
    match claude? {
        // `manual` is what newer versions call `default`.
        "default" | "manual" => Some(DEFAULT),
        "acceptEdits" => Some("edits"),
        "plan" => Some("plan"),
        "auto" => Some("auto"),
        "bypassPermissions" => Some("full"),
        _ => None,
    }
}

/// The agent's mode now: as it last reported (Claude Code its own), else
/// the one it started in.
pub fn current_mode(t: &TerminalInfo) -> Option<&'static Mode> {
    let permission = claude_permission(report(t, "mode").and_then(Value::as_str))
        .or_else(|| report(t, "permission").and_then(Value::as_str))
        .or(t.options.permission.as_deref());
    mode(&t.kind, permission)
}

/// The permission of the mode Claude Code's terminal shows under its
/// prompt ("⏸ plan mode on"), from its last lines.
pub fn screen_mode(screen: &str) -> Option<&'static str> {
    const SHOWN: [(&str, &str); 5] = [
        ("manual mode on", "default"),
        ("accept edits on", "acceptEdits"),
        ("plan mode on", "plan"),
        ("auto mode on", "auto"),
        ("bypass permissions on", "bypassPermissions"),
    ];
    let last = SHOWN
        .iter()
        .filter_map(|(text, claude)| screen.rfind(text).map(|at| (at, *claude)))
        .max_by_key(|(at, _)| *at);
    if let Some((_, claude)) = last {
        return claude_permission(Some(claude));
    }
    // Older versions show nothing in the default mode.
    screen.contains("? for shortcuts").then_some(DEFAULT)
}

/// Whether Claude Code's screen shows its own prompt, ready for a message:
/// the mode line under it, or its input line (`❯`) between the two rules
/// that box it. Its first-run screens (the theme, the sign-in, the notes
/// after it, the folder question) show neither.
pub fn claude_prompt(screen: &str) -> bool {
    if screen_mode(screen).is_some() {
        return true;
    }
    let rule = |line: &str| line.chars().count() >= 10 && line.chars().all(|c| c == '─');
    let lines: Vec<&str> = screen.lines().map(str::trim).collect();
    lines
        .windows(3)
        .any(|w| rule(w[0]) && w[1].starts_with('❯') && rule(w[2]))
}

/// Whether Claude Code's screen asks if the user trusts the folder (it
/// does once for each folder, before anything else), and if so whether
/// its "Yes" is the one picked: `Some(true)` when Enter would trust it.
/// Its first choice is "No, exit", so a message typed at it ends the
/// conversation.
pub fn trust_question(screen: &str) -> Option<bool> {
    let asks = screen.contains("trust this folder")
        || screen.contains("Do you trust the files in this folder");
    if !asks {
        return None;
    }
    let picked = screen
        .lines()
        .find(|l| l.trim_start().starts_with('❯') || l.trim_start().starts_with('>'))
        .map(|l| l.trim_start().trim_start_matches(['❯', '>']).trim_start());
    Some(picked.is_some_and(|l| l.starts_with("Yes") || l.starts_with("1. Yes")))
}

/// Whether the agent can start again on its conversation: it said which.
pub fn can_resume(t: &TerminalInfo) -> bool {
    if t.kind == "claude" {
        return report(t, "session_id").is_some();
    }
    crate::agents::drives_chat(&t.kind) && report(t, "thread").is_some()
}

/// Where the agent's code goes: `true` for the Console.
pub fn code_to_console(t: &TerminalInfo) -> bool {
    match report(t, "code") {
        Some(code) => code == "console",
        None => t.options.code.as_deref() == Some("console"),
    }
}

/// What the agent runs with now, as it last reported: what it starts again
/// with. Conversations are about the whole project, so no documents or pin.
pub fn live_options(t: &TerminalInfo) -> AgentOptions {
    AgentOptions {
        model: model_id(t),
        effort: effort_of(t),
        permission: current_mode(t).map(|m| m.permission.to_string()),
        code: code_to_console(t).then(|| "console".to_string()),
        documents: Vec::new(),
        pin: None,
        refs: Vec::new(),
        account: t.options.account.clone(),
        use_pubomixr_for_ai_plots: t.options.use_pubomixr_for_ai_plots,
        suggest_notes: t.options.suggest_notes,
        fork: None,
        fork_before: None,
    }
}

/// Something the @ or # menu offers: a message ref (`{kind, name, path?,
/// cell?, session?, language?}`, as the daemon takes them).
#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    pub item: Value,
    /// What the menu shows, when not the ref's name: "cell 3".
    pub label: Option<String>,
    /// Grey text after it: a cell's first line of code.
    pub detail: Option<String>,
    /// What picking it saves first, as a plot's image is saved where the
    /// agent can see it.
    pub source: Option<Value>,
    /// A cell's or chunk's number in its document.
    pub number: Option<usize>,
}

impl Mention {
    pub fn file(path: &str) -> Self {
        Mention {
            item: json!({"kind": "file", "name": path, "path": path}),
            label: None,
            detail: None,
            source: None,
            number: None,
        }
    }

    pub fn name(&self) -> &str {
        self.label
            .as_deref()
            .unwrap_or_else(|| ref_name(&self.item))
    }
}

pub fn ref_name(item: &Value) -> &str {
    item["name"].as_str().unwrap_or_default()
}

pub fn ref_kind(item: &Value) -> &str {
    item["kind"].as_str().unwrap_or_default()
}

/// The @ menu's groups, in order.
pub const GROUPS: [(&str, &str); 4] = [
    ("file", "Files"),
    ("chunk", "Cells"),
    ("variable", "Variables"),
    ("plot", "Plots"),
];

/// At most this many of each group are shown; typing narrows them.
pub const SHOWN: usize = 30;

/// The mentions matching `query` (any part of the name, any case), grouped
/// in menu order.
pub fn filter_mentions<'a>(all: &'a [Mention], query: &str) -> Vec<(String, Vec<&'a Mention>)> {
    let q = query.to_lowercase();
    GROUPS
        .iter()
        .filter_map(|(kind, label)| {
            let hits: Vec<&Mention> = all
                .iter()
                .filter(|m| {
                    ref_kind(&m.item) == *kind
                        && (q.is_empty() || ref_name(&m.item).to_lowercase().contains(&q))
                })
                .take(SHOWN)
                .collect();
            (!hits.is_empty()).then(|| (label.to_string(), hits))
        })
        .collect()
}

/// The "/" list starts with Model, Compact and skills installed through
/// Sandhill, followed by the agent's commands and skills.
pub const SLASH_GROUPS: [(&str, &str); 3] = [
    ("sandhill", "Sandhill"),
    ("command", "Commands"),
    ("skill", "Skills"),
];

fn slash_group(kind: &str) -> &str {
    match kind {
        "model" | "compact" | "guide" => "sandhill",
        kind => kind,
    }
}

/// Puts Sandhill's own commands first in the "/" list: Model, which
/// opens the model popup (Juanjose, 2026-11-27), and Compact while the
/// conversation runs (`compact`), named as agents.md names them (they
/// showed as "model" and "compact" until 2026-12-13, Q1298). A person's own
/// command or skill named "model" keeps its place under Commands or Skills.
pub fn sandhill_commands(listed: &mut Vec<Value>, compact: bool) {
    if compact {
        listed.insert(
            0,
            json!({"kind":"compact","name":"Compact","description":"Compact this conversation"}),
        );
    }
    listed.insert(0, json!({"kind":"model","name":"Model"}));
}

/// The "/" list's items matching `query` (any part of the name or
/// description, any case), grouped in list order.
pub fn filter_commands<'a>(all: &'a [Mention], query: &str) -> Vec<(String, Vec<&'a Mention>)> {
    let q = query.to_lowercase();
    SLASH_GROUPS
        .iter()
        .filter_map(|(group, label)| {
            let hits: Vec<&Mention> = all
                .iter()
                .filter(|m| {
                    slash_group(ref_kind(&m.item)) == *group
                        && (q.is_empty()
                            || ref_name(&m.item).to_lowercase().contains(&q)
                            || m.detail
                                .as_deref()
                                .is_some_and(|d| d.to_lowercase().contains(&q)))
                })
                .take(SHOWN)
                .collect();
            (!hits.is_empty()).then(|| (label.to_string(), hits))
        })
        .collect()
}

/// What a message with a "/" pick sends: its text, and for Codex's skills
/// the skill as a ref (Codex takes it as part of the message). Commands
/// and other agents' skills go as "/name text", as typed in the agent's
/// own screen. A skill installed through Sandhill puts its instruction first.
pub fn slash_message(kind: &str, pick: &Value, text: &str) -> (String, Option<Value>) {
    let name = ref_name(pick);
    match ref_kind(pick) {
        "guide" => {
            let prompt = pick["prompt"].as_str().unwrap_or_default();
            let joined = if text.is_empty() {
                prompt.to_string()
            } else {
                format!("{prompt}\n\n{text}")
            };
            (joined, None)
        }
        "skill" if kind == "codex" => (
            text.to_string(),
            Some(json!({"kind": "skill", "name": name, "path": pick["path"]})),
        ),
        _ => (format!("/{name} {text}").trim_end().to_string(), None),
    }
}

/// Whether a chip is a "/" pick: one per message, first.
pub fn is_slash(item: &Value) -> bool {
    matches!(ref_kind(item), "command" | "skill" | "guide")
}

/// The "@" (or "#", for cells) being typed before the caret (a byte
/// offset), and what follows it: `(where the sign is, query, sign)`. "/"
/// counts only at the start of the message, as agents read it there.
pub fn typed_mention(text: &str, caret: usize) -> Option<(usize, String, char)> {
    let before = text.get(..caret)?;
    if let Some(query) = before.strip_prefix('/') {
        return (!query.contains(char::is_whitespace)).then(|| (0, query.to_string(), '/'));
    }
    let start = before
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace() || *c == '@' || *c == '#')?;
    let (at, sign) = start;
    if sign.is_whitespace() {
        return None;
    }
    // The sign starts the text or follows a space, so "me@x" isn't one.
    if before[..at]
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace())
    {
        return None;
    }
    Some((at, before[at + 1..].to_string(), sign))
}

/// The documents a message names with @ whose cells # can pick.
pub fn cell_documents(refs: &[Value]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for r in refs {
        if ref_kind(r) != "file" {
            continue;
        }
        let Some(path) = r["path"].as_str() else {
            continue;
        };
        let lower = path.to_lowercase();
        if (lower.ends_with(".ipynb") || lower.ends_with(".qmd") || lower.ends_with(".rmd"))
            && !paths.iter().any(|p| p == path)
        {
            paths.push(path.to_string());
        }
    }
    paths
}

/// A code cell of a document, as the # menu names it.
#[derive(Debug, Clone, PartialEq)]
pub struct DocCell {
    pub id: String,
    /// "cell 3" in a notebook (its place among all cells), a chunk's label
    /// or "chunk 2" in Quarto.
    pub name: String,
    /// The number in that name; a chunk with a label has one too.
    pub number: usize,
    pub code: String,
}

/// A document's code cells, read from its saved text.
pub fn document_cells(path: &str, text: &str) -> Vec<DocCell> {
    if path.to_lowercase().ends_with(".ipynb") {
        let nb: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let cells = nb["cells"].as_array().cloned().unwrap_or_default();
        return cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c["cell_type"] == "code" && c["id"].is_string())
            .map(|(i, c)| DocCell {
                id: c["id"].as_str().unwrap_or_default().to_string(),
                name: format!("cell {}", i + 1),
                number: i + 1,
                code: match &c["source"] {
                    Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect(),
                    other => other.as_str().unwrap_or_default().to_string(),
                },
            })
            .collect();
    }
    qmd::parse_chunks(text)
        .into_iter()
        .enumerate()
        .map(|(i, c)| DocCell {
            name: c.label.clone().unwrap_or(format!("chunk {}", i + 1)),
            number: i + 1,
            id: c.cell_id,
            code: c.code,
        })
        .collect()
}

/// A document's cells as # menu items: "cell 3", with its first line. A
/// Quarto chunk says its code too: its id can be another chunk's by the
/// time the message arrives, and the daemon looks it up by both.
pub fn cell_mentions(path: &str, name: &str, cells: &[DocCell]) -> Vec<Mention> {
    let quarto = !path.to_lowercase().ends_with(".ipynb");
    let item = |cell: &DocCell| {
        let mut item = json!({
            "kind": "chunk",
            "name": format!("{name} › {}", cell.name),
            "path": path,
            "cell": cell.id,
        });
        if quarto {
            item["text"] = json!(cell.code);
        }
        item
    };
    cells
        .iter()
        .map(|cell| Mention {
            item: item(cell),
            source: None,
            number: Some(cell.number),
            label: Some(cell.name.clone()),
            detail: cell
                .code
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(str::to_string),
        })
        .collect()
}

/// The chips of `refs` that name a chunk of the document `path` (within its
/// project), as its chunks are now, `cells`. `moved` says what a chunk's id
/// became. One deleted since keeps the code it had.
pub fn chunks_now(
    refs: &mut [Value],
    path: &str,
    moved: impl Fn(&str) -> Option<String>,
    cells: &[DocCell],
) {
    let name = crate::welcome::base_name(path);
    let now = cell_mentions(path, name, cells);
    for r in refs.iter_mut() {
        if ref_kind(r) != "chunk" || r["path"] != path {
            continue;
        }
        if let Some(id) = r["cell"].as_str().and_then(&moved) {
            r["cell"] = json!(id);
        }
        if let Some(chunk) = now.iter().find(|m| m.item["cell"] == r["cell"]) {
            *r = chunk.item.clone();
        }
    }
}

/// A chip of a chunk deleted since goes as the code it had, which is no
/// chunk of the document any more.
pub fn deleted_chunk(r: &mut Value) {
    let deleted = r["cell"]
        .as_str()
        .is_some_and(|id| id.starts_with(DELETED_CHUNK) || id.starts_with(AWAY_CHUNK));
    if ref_kind(r) == "chunk" && deleted {
        *r = json!({
            "kind": "selection",
            "name": format!("{} (deleted since)", ref_name(r)),
            "path": r["path"],
            "text": r["text"],
        });
    }
}

/// The # menu: the cells matching `query` (a number finds that cell, words
/// its name or code), under their document's name. The one with that number
/// comes first, then one with exactly that name, then the others in order
/// (Juanjose, 2026-12-24).
pub fn filter_cells<'a>(all: &'a [Mention], query: &str) -> Vec<(String, Vec<&'a Mention>)> {
    let q = query.to_lowercase();
    let mut hits: Vec<(u8, &Mention)> = Vec::new();
    for m in all {
        let name = m.name().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&q);
        let rank = if q.is_empty() {
            2
        } else if m.number.is_some_and(|number| number.to_string() == q) {
            0
        } else if name == q {
            1
        } else if has(&format!(
            "{name} {}",
            m.detail.as_deref().unwrap_or_default()
        )) {
            2
        } else {
            continue;
        };
        hits.push((rank, m));
    }
    hits.sort_by_key(|(rank, _)| *rank);
    let mut groups: Vec<(String, Vec<&Mention>)> = Vec::new();
    for (_, m) in hits {
        let doc = m.item["path"]
            .as_str()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
        match groups.iter_mut().find(|(d, _)| *d == doc) {
            Some((_, list)) if list.len() < SHOWN => list.push(m),
            Some(_) => {}
            None => groups.push((doc, vec![m])),
        }
    }
    groups
}

/// Whether a ref is already a chip: the same kind and name.
pub fn same_ref(a: &Value, b: &Value) -> bool {
    // Selections: the same code from the same place, whatever the name.
    if ref_kind(a) == "selection" && ref_kind(b) == "selection" {
        return a["path"] == b["path"] && a["cell"] == b["cell"] && a["text"] == b["text"];
    }
    ref_kind(a) == ref_kind(b) && ref_name(a) == ref_name(b)
}

/// Where attached files go, in the project (kept out of git).
pub const ATTACHMENTS: &str = ".sandhill/attachments";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_conversations_listed_model_is_its_row_not_a_second_one() {
        // Claude Code lists no models: its running model is one of the known rows.
        let terminal: TerminalInfo = serde_json::from_value(json!({
            "id": "t1", "kind": "claude", "title": "Claude", "cwd": "/p",
            "created_ms": 0, "running": true, "end": 0,
            "agent": {"status": {"model_id": "claude-haiku-5-5", "effort": "medium"}}
        }))
        .unwrap();
        let models = running_models(&terminal, None);
        assert_eq!(models.models, known_models("claude").models);
        let current = model_id(&terminal);
        let matching: Vec<_> = models.models.iter().filter(|m| m.id == current).collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].label, "Haiku 5.5");
        // A model no row has is still offered, once.
        let other = listed_models("claude", &[], Some("claude-opus-4-1"));
        assert_eq!(other.models.len(), known_models("claude").models.len() + 1);
    }

    #[test]
    fn a_new_conversation_starts_with_exactly_the_effort_shown() {
        let claude = known_models("claude");
        // Nothing picked: the recommended level the slider shows, sent so the
        // CLI's own saved default can't replace it.
        assert_eq!(claude.start_effort(None).as_deref(), Some("medium"));
        assert_eq!(claude.start_effort(Some("high")).as_deref(), Some("high"));
        // A level this model doesn't offer shows (and starts) as recommended.
        let codex = listed_models(
            "codex",
            &[json!({"id": "a", "efforts": ["low", "high"], "effort": "high", "default": true})],
            None,
        );
        assert_eq!(codex.start_effort(Some("medium")).as_deref(), Some("high"));
        assert_eq!(codex.start_effort(Some("low")).as_deref(), Some("low"));
    }

    #[test]
    fn finds_the_sign_being_typed() {
        assert_eq!(
            typed_mention("look at @an", 11),
            Some((8, "an".into(), '@'))
        );
        assert_eq!(typed_mention("@", 1), Some((0, "".into(), '@')));
        assert_eq!(typed_mention("fix #3", 6), Some((4, "3".into(), '#')));
        assert_eq!(typed_mention("issue#3", 7), None);
        assert_eq!(typed_mention("mail me@x", 9), None);
        assert_eq!(typed_mention("@seu and more", 13), None);
    }

    #[test]
    fn slash_counts_only_at_the_start() {
        assert_eq!(typed_mention("/rev", 4), Some((0, "rev".into(), '/')));
        assert_eq!(typed_mention("/review now", 11), None);
        assert_eq!(typed_mention("see /tmp", 8), None);
        assert_eq!(typed_mention("@data/x", 7), Some((0, "data/x".into(), '@')));
    }

    #[test]
    fn slash_lists_model_first_with_sandhills_own() {
        let mut listed = vec![
            json!({"kind": "command", "name": "model", "description": "My own model command"}),
            json!({"kind": "guide", "name": "rnaseq", "description": "RNA-seq"}),
        ];
        sandhill_commands(&mut listed, true);
        let all: Vec<Mention> = listed
            .into_iter()
            .map(|item| Mention {
                detail: item["description"].as_str().map(str::to_owned),
                item,
                label: None,
                source: None,
                number: None,
            })
            .collect();
        let groups = filter_commands(&all, "");
        let names: Vec<(String, Vec<&str>)> = groups
            .iter()
            .map(|(group, items)| (group.clone(), items.iter().map(|m| m.name()).collect()))
            .collect();
        assert_eq!(
            names,
            [
                ("Sandhill".to_owned(), vec!["Model", "Compact", "rnaseq"]),
                ("Commands".to_owned(), vec!["model"]),
            ]
        );
        // Typing narrows to it; it is no chip.
        let typed = filter_commands(&all, "mod");
        assert_eq!(typed[0].1[0].item["kind"], "model");
        assert!(!is_slash(&typed[0].1[0].item));
        // Without a running conversation, no Compact.
        let mut listed = Vec::new();
        sandhill_commands(&mut listed, false);
        assert_eq!(listed, [json!({"kind": "model", "name": "Model"})]);
    }

    #[test]
    fn slash_picks_go_as_each_agent_takes_them() {
        let skill = json!({"kind": "skill", "name": "scanpy", "path": "/s/SKILL.md"});
        assert_eq!(
            slash_message("claude", &skill, "on adata"),
            ("/scanpy on adata".into(), None)
        );
        let (text, sent) = slash_message("codex", &skill, "on adata");
        assert_eq!(text, "on adata");
        assert_eq!(sent.unwrap()["path"], "/s/SKILL.md");
        let command = json!({"kind": "command", "name": "review"});
        assert_eq!(slash_message("claude", &command, "").0, "/review");
        let guide = json!({"kind": "guide", "name": "g", "prompt": "Follow g."});
        assert_eq!(
            slash_message("codex", &guide, "Plan it").0,
            "Follow g.\n\nPlan it"
        );
    }

    #[test]
    fn groups_matches_in_menu_order() {
        let all = vec![
            Mention {
                item: json!({"kind": "variable", "name": "markers"}),
                source: None,
                label: None,
                detail: None,
                number: None,
            },
            Mention::file("R/markers.R"),
            Mention {
                item: json!({"kind": "plot", "name": "umap · analysis.qmd"}),
                source: None,
                label: None,
                detail: None,
                number: None,
            },
        ];
        let groups: Vec<(String, Vec<&str>)> = filter_mentions(&all, "MARK")
            .into_iter()
            .map(|(label, list)| (label, list.iter().map(|m| ref_name(&m.item)).collect()))
            .collect();
        assert_eq!(
            groups,
            vec![
                ("Files".to_string(), vec!["R/markers.R"]),
                ("Variables".to_string(), vec!["markers"]),
            ]
        );
    }

    #[test]
    fn lists_the_cells_of_named_notebooks_by_number() {
        let refs = vec![
            json!({"kind": "file", "name": "de.ipynb", "path": "de.ipynb"}),
            json!({"kind": "file", "name": "R/markers.R", "path": "R/markers.R"}),
            json!({"kind": "file", "name": "report.qmd", "path": "docs/report.qmd"}),
        ];
        assert_eq!(cell_documents(&refs), vec!["de.ipynb", "docs/report.qmd"]);
        let nb = json!({"cells": [
            {"cell_type": "markdown", "id": "t", "source": "# QC"},
            {"cell_type": "code", "id": "load", "source": ["\n", "adata = sc.read('x')\n"]},
            {"cell_type": "code", "id": "umap", "source": "sc.pl.umap(adata)"},
        ]});
        let cells = document_cells("de.ipynb", &nb.to_string());
        let names: Vec<&str> = cells.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["cell 2", "cell 3"]);
        let qmd = document_cells(
            "docs/report.qmd",
            "```{r setup}\nlibrary(x)\n```\n\n```{r}\nplot(1)\n```\n",
        );
        let names: Vec<&str> = qmd.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["setup", "chunk 2"]);
        let all = cell_mentions("de.ipynb", "de.ipynb", &cells);
        assert_eq!(all[0].item["name"], "de.ipynb › cell 2");
        assert_eq!(all[0].item["cell"], "load");
        assert_eq!(all[0].detail.as_deref(), Some("adata = sc.read('x')"));
        let by_number = filter_cells(&all, "3");
        assert_eq!(by_number.len(), 1);
        assert_eq!(by_number[0].0, "de.ipynb");
        assert_eq!(by_number[0].1[0].name(), "cell 3");
        assert_eq!(filter_cells(&all, "umap")[0].1[0].item["cell"], "umap");
    }

    #[test]
    fn a_number_finds_its_cell_first() {
        // Forty chunks: the third has a label, the second's code a 3.
        let mut qmd = String::new();
        for n in 1..=40 {
            let (label, code) = match n {
                2 => ("", "x <- 3".to_owned()),
                3 => (" load", "library(Seurat)".to_owned()),
                5 => (" umap-cells", "a".to_owned()),
                6 => (" umap", "b".to_owned()),
                n => ("", format!("y{}", "z".repeat(n % 5))),
            };
            qmd.push_str(&format!("Text\n\n```{{r{label}}}\n{code}\n```\n\n"));
        }
        let found = |all: &[Mention], query: &str| -> Vec<Vec<String>> {
            let named = |m: &&Mention| m.name().to_owned();
            let groups = filter_cells(all, query);
            (groups
                .iter()
                .map(|(_, list)| list.iter().map(named).collect()))
            .collect()
        };
        let chunks = cell_mentions("a.qmd", "a.qmd", &document_cells("a.qmd", &qmd));
        let three = found(&chunks, "3").remove(0);
        assert_eq!(three[..3], ["load", "chunk 2", "chunk 13"]);
        // The rest in their order, after it.
        let one = found(&chunks, "1").remove(0);
        assert_eq!(one[..4], ["chunk 1", "chunk 10", "chunk 11", "chunk 12"]);
        // A name typed in full, before one that only holds it.
        assert_eq!(found(&chunks, "umap"), [["umap", "umap-cells"]]);
        assert_eq!(found(&chunks, "UMAP")[0][0], "umap");
        // Nothing typed: as they stand in the document.
        assert_eq!(found(&chunks, "")[0][..3], ["chunk 1", "chunk 2", "load"]);

        // A notebook, its text cells counted; the list ends at 30, and the
        // one asked for is in it.
        let cells: Vec<Value> = (1..=60)
            .map(|n| {
                let kind = if n == 1 { "markdown" } else { "code" };
                json!({"cell_type": kind, "id": format!("c{n}"), "source": "n = 50"})
            })
            .collect();
        let text = json!({"cells": cells}).to_string();
        let cells = cell_mentions("b.ipynb", "b.ipynb", &document_cells("b.ipynb", &text));
        let fifty = found(&cells, "50").remove(0);
        assert_eq!(fifty[..3], ["cell 50", "cell 2", "cell 3"]);
        assert_eq!(fifty.len(), SHOWN);

        // Two documents: the one with that number comes first.
        let short = cell_mentions(
            "short.qmd",
            "short.qmd",
            &document_cells("short.qmd", "```{r}\nx <- 40\n```\n"),
        );
        let both: Vec<Mention> = short.into_iter().chain(chunks).collect();
        let forty = filter_cells(&both, "40");
        let documents: Vec<&str> = forty.iter().map(|(doc, _)| doc.as_str()).collect();
        assert_eq!(documents, ["a.qmd", "short.qmd"]);
    }

    #[test]
    fn reads_the_mode_from_claude_codes_screen() {
        let id = screen_mode;
        assert_eq!(
            id("❯ \n⏸ manual mode on · ? for shortcuts"),
            Some("supervised")
        );
        assert_eq!(
            id("⏸ manual mode on · ? for shortcuts\n⏵⏵ accept edits on (shift+tab to cycle)"),
            Some("edits")
        );
        assert_eq!(id("⏸ plan mode on (shift+tab to cycle)"), Some("plan"));
        assert_eq!(id("⏵⏵ bypass permissions on"), Some("full"));
        assert_eq!(id("  ? for shortcuts"), Some("supervised"));
        assert_eq!(id("Do you trust the files in this folder?"), None);
    }

    #[test]
    fn sees_claude_codes_trust_question() {
        let screen = |picked_yes: bool| {
            format!(
                " Accessing workspace:\n /home/juanjose/proj\n Quick safety check: Is this a project you created or one you trust?\n {} No, exit\n {} Yes, I trust this folder\n Enter to confirm · Esc to cancel",
                if picked_yes { " " } else { "❯" },
                if picked_yes { "❯" } else { " " },
            )
        };
        assert_eq!(trust_question(&screen(false)), Some(false));
        assert_eq!(trust_question(&screen(true)), Some(true));
        assert_eq!(
            trust_question("❯ \n⏸ manual mode on · ? for shortcuts"),
            None
        );
    }

    #[test]
    fn sees_claude_codes_own_prompt_and_not_its_first_run() {
        // What the sign-in sheet showed after Juanjose's sign-in on
        // 2026-12-16 (Claude Code 2.1.351), and the same prompt in the
        // default mode, whose line under it may be empty.
        let rule = "─".repeat(60);
        let banner = " ▐▛███▜▌   Claude Code v2.1.351\n▝▜█████▛▘  Opus 5.5 · Claude Team\n  ▘▘ ▝▝    ~/trial/home\n";
        let signed_in = format!(
            "{banner}\n{rule}\n❯ Try \"fix lint errors\"\n{rule}\n  ⏵⏵ accept edits on (shift+tab to cycle)\n"
        );
        assert!(claude_prompt(&signed_in));
        assert!(claude_prompt(&format!("{banner}\n{rule}\n❯ \n{rule}\n")));
        assert!(claude_prompt("  ? for shortcuts"));
        // Its first run: the theme, the sign-in, the notes after it and the
        // folder question are not the prompt.
        for first_run in [
            "Let's get started.\n\nChoose the text style that looks best with your terminal\n❯ 1. Auto (match terminal)\n  2. Dark mode\n  3. Light mode",
            "Select login method:\n\n❯ 1. Claude account with subscription · Pro, Max, Team, or Enterprise\n  2. Anthropic Console account · API usage billing\n  3. 3rd-party platform",
            "Opening browser to sign in…\n\nPaste code here if prompted >",
            "Login successful. Press Enter to continue…",
            " Accessing workspace:\n ~/trial/home\n Quick safety check: Is this a project you created or one you trust?\n ❯ 1. Yes, I trust this folder\n   2. No, exit\n Enter to confirm · Esc to cancel",
        ] {
            assert!(!claude_prompt(first_run), "{first_run}");
        }
    }

    #[test]
    fn names_models_efforts_and_sizes() {
        assert_eq!(effort_name("xhigh"), "Extra high");
        assert_eq!(effort_name("high"), "High");
        assert_eq!(tokens(12_300), "12K");
        assert_eq!(tokens(1_000_000), "1M");
        assert_eq!(tokens(1_500_000), "1.5M");
        assert_eq!(tokens(900), "900");
        let listed = vec![
            json!({"id": "a", "label": "A", "efforts": ["low", "high"], "effort": "high"}),
            json!({"id": "b", "label": "B", "default": true}),
        ];
        let models = listed_models("codex", &listed, Some("a"));
        assert_eq!(models.start, 1);
        assert_eq!(models.efforts, vec!["low", "high"]);
        assert_eq!(models.recommended, "high");
        assert_eq!(listed_models("codex", &listed, None).efforts.len(), 4);
    }
}

#[cfg(test)]
mod account_tests {
    use super::live_options;
    use sandhill_proto::TerminalInfo;
    use serde_json::json;

    #[test]
    fn resumed_options_keep_the_conversations_account() {
        let terminal: TerminalInfo = serde_json::from_value(json!({
            "id":"chat", "kind":"codex", "title":"Codex", "cwd":"/project",
            "created_ms":1, "running":true, "end":0,
            "options":{"account":"codex:work"}
        }))
        .unwrap();
        assert_eq!(
            live_options(&terminal).account.as_deref(),
            Some("codex:work")
        );
        let mut default = terminal;
        default.options.account = None;
        assert_eq!(live_options(&default).account, None);
    }
}
