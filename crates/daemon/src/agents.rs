//! Sandhill runs Claude Code and Codex as their own, unmodified CLIs,
//! each in a terminal the daemon keeps (see `terminal`).
//! Sandhill only configures them the way a user could, with command-line
//! flags or environment variables:
//!
//! - its MCP server (`sandhilld mcp`), so they can reach the project's live
//!   R and Python sessions;
//! - for Claude Code, hooks and a status line that report what it is doing
//!   (busy, waiting for the user, model, context use) to its terminal
//!   through `sandhilld terminal-event`;
//! - for Codex, nothing: Sandhill drives its conversation through `codex
//!   app-server` (see `terminal::codex`), and tells it the same things;
//!
//! Sandhill never reads their logins: each signs in through its own
//! `/login` or sign-in (or an API key the user set up for it).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};
use sandhill_proto::{AgentInfo, AgentOptions, TERMINAL_SHELL};
use serde_json::{Value, json};

use crate::terminal::Launch;

pub const CLAUDE: &str = "claude";
pub const CODEX: &str = "codex";
struct Agent {
    kind: &'static str,
    name: &'static str,
    program: &'static str,
    install: &'static str,
}

const AGENTS: [Agent; 2] = [
    Agent {
        kind: CLAUDE,
        name: "Claude Code",
        program: "claude",
        install: "curl -fsSL https://claude.ai/install.sh | bash",
    },
    Agent {
        kind: CODEX,
        name: "Codex",
        program: "codex",
        install: "npm install -g @openai/codex",
    },
];

impl Agent {
    fn install_command(&self) -> &'static str {
        crate::quick::setup::agent_install(self.kind).map_or(self.install, |(_, command)| command)
    }
}

/// What an agent's terminal needs to know about this daemon.
pub struct Context<'a> {
    /// `sandhilld`, for the MCP server and the hooks.
    pub executable: &'a Path,
    /// The daemon's socket, which the MCP server connects to.
    pub socket: &'a Path,
    pub project: Option<&'a str>,
    pub cwd: &'a Path,
    /// The first message, given to the CLI as its prompt.
    pub prompt: Option<&'a str>,
    /// The conversation to go on with, when the agent is started again:
    /// what [`RESUME_KEYS`] names in its report.
    pub resume: Option<&'a str>,
}

/// What an agent reports that finds its conversation again: Claude Code's
/// session (from its hooks), and Codex's thread (from its app-server).
pub const RESUME_KEYS: [&str; 2] = ["session_id", "thread"];

/// Which of [`RESUME_KEYS`] an agent of `kind` reports.
pub fn resume_key(kind: &str) -> Option<&'static str> {
    match kind {
        CLAUDE => Some(RESUME_KEYS[0]),
        CODEX => Some(RESUME_KEYS[1]),
        _ => None,
    }
}

/// The conversation an agent of `kind` would resume, from its report.
pub fn resume_id(kind: &str, report: Option<&serde_json::Value>) -> Option<String> {
    let key = resume_key(kind)?;
    report?[key]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// The agents Sandhill offers and whether this machine has their CLIs.
pub async fn list() -> Vec<AgentInfo> {
    let mut list = Vec::new();
    for agent in &AGENTS {
        if let Some(info) = describe(agent.kind).await {
            list.push(info);
        }
    }
    list
}

/// One agent and whether this machine has its CLI (it runs `--version`).
pub async fn describe(kind: &str) -> Option<AgentInfo> {
    let agent = AGENTS.iter().find(|agent| agent.kind == kind)?;
    let path = find(agent.program);
    let version = match &path {
        Some(path) => version(path).await,
        None => None,
    };
    Some(AgentInfo {
        kind: agent.kind.into(),
        name: agent.name.into(),
        path: path.map(|p| p.to_string_lossy().into_owned()),
        version,
        install: agent.install_command().into(),
    })
}

/// The models `kind` offers before any conversation, for a new one's model
/// menu.
pub async fn models(kind: &str) -> Result<Value> {
    let agent = AGENTS
        .iter()
        .find(|a| a.kind == kind)
        .with_context(|| format!("no agent {kind:?}"))?;
    let program = find(agent.program).with_context(|| {
        format!(
            "{} is not installed: {}",
            agent.name,
            agent.install_command()
        )
    })?;
    match kind {
        CODEX => crate::terminal::codex::list_models(&program).await,
        _ => bail!("{} lists its models itself", agent.name),
    }
}

/// One cache per provider, shared by every monitor connected to this daemon.
/// The lock spans discovery. A forced waiter may share a query completed after
/// it arrived, but can never receive a snapshot cached before its request.
struct AccountCache {
    snapshot: tokio::sync::Mutex<Option<(std::time::Instant, Option<Value>)>>,
}

impl AccountCache {
    const fn new() -> Self {
        Self {
            snapshot: tokio::sync::Mutex::const_new(None),
        }
    }

    async fn query<F, Fut>(&self, force: bool, query: F) -> Option<Value>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Option<Value>>,
    {
        let requested = std::time::Instant::now();
        let mut cache = self.snapshot.lock().await;
        if let Some((at, snapshot)) = cache.as_ref()
            && ((!force && at.elapsed() < Duration::from_secs(30)) || *at >= requested)
        {
            return snapshot.clone();
        }
        let snapshot = query().await;
        *cache = Some((std::time::Instant::now(), snapshot.clone()));
        snapshot
    }
}

/// Account identity and quotas from official CLI interfaces only. Failure is not
/// sign-out: identity queries are omitted; anonymous usage reports carry an error.
/// None selects every supported provider for the unchanged CLI request; an
/// explicit empty selection performs no discovery at all.
pub async fn accounts(kinds: Option<&[String]>, force: bool) -> Result<Value> {
    static CODEX_CACHE: AccountCache = AccountCache::new();
    static CLAUDE_CACHE: AccountCache = AccountCache::new();
    Ok(json!(
        account_snapshots(
            kinds,
            force,
            &[(CODEX, &CODEX_CACHE), (CLAUDE, &CLAUDE_CACHE),],
            query_account
        )
        .await
    ))
}

async fn account_snapshots<F, Fut>(
    kinds: Option<&[String]>,
    force: bool,
    providers: &[(&'static str, &AccountCache)],
    query: F,
) -> Vec<Value>
where
    F: Fn(&'static str) -> Fut,
    Fut: Future<Output = Option<Value>>,
{
    let mut accounts = Vec::with_capacity(providers.len());
    for &(kind, cache) in providers {
        if kinds.is_some_and(|kinds| !kinds.iter().any(|selected| selected == kind)) {
            continue;
        }
        if let Some(snapshot) = cache.query(force, || query(kind)).await {
            accounts.push(snapshot);
        }
    }
    accounts
}

async fn query_account(kind: &str) -> Option<Value> {
    match kind {
        CODEX => {
            let codex = find("codex")?;
            let mut snapshot = crate::terminal::codex::read_account(&codex).await.ok()?;
            snapshot["kind"] = json!(CODEX);
            Some(snapshot)
        }
        CLAUDE => {
            let claude = find("claude")?;
            let account = claude_account(&claude).await.ok()?;
            Some(json!({"kind": CLAUDE, "account": account,
                "observed_at_ms": crate::journal::now_ms()}))
        }
        _ => None,
    }
}

/// Official read-only identity query shared by discovery and quota status hooks.
pub(crate) async fn claude_account(claude: &Path) -> Result<Value> {
    claude_account_in(claude, None).await
}

/// Queries the account selected for this run, never the daemon's other accounts.
pub(crate) async fn claude_account_in(claude: &Path, config: Option<&Path>) -> Result<Value> {
    let mut command = tokio::process::Command::new(claude);
    command
        .args(["auth", "status", "--json"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    if let Some(path) = path_for(claude)? {
        command.env("PATH", path);
    }
    if let Some(config) = config {
        command.env("CLAUDE_CONFIG_DIR", config);
    }
    let output = tokio::time::timeout(Duration::from_secs(10), command.output()).await??;
    let status: Value = serde_json::from_slice(&output.stdout)?;
    match status["loggedIn"].as_bool() {
        Some(true) => Ok(
            json!({"type": status["authMethod"], "email": status["email"],
            "plan": status["subscriptionType"], "organization": status["orgId"]}),
        ),
        Some(false) => Ok(Value::Null),
        None => bail!("Claude did not report its authentication state"),
    }
}

/// What to run for a new terminal of `kind`.
pub async fn launch(kind: &str, options: &AgentOptions, context: &Context<'_>) -> Result<Launch> {
    let mut launch = Launch {
        kind: kind.to_string(),
        title: String::new(),
        program: PathBuf::new(),
        args: Vec::new(),
        env: Vec::new(),
        cwd: context.cwd.to_path_buf(),
        project: context.project.map(str::to_string),
        options: options.clone(),
        size: None,
        job: None,
    };
    if kind == TERMINAL_SHELL {
        launch.title = "Terminal".into();
        launch.program = shell();
        launch.args = vec!["-l".into()];
        return Ok(launch);
    }
    // Record the defaults for new chats started by clients that omit a switch.
    launch.options.use_pubomixr_for_ai_plots.get_or_insert(true);
    launch.options.suggest_notes.get_or_insert(true);
    let Some(agent) = AGENTS.iter().find(|a| a.kind == kind) else {
        bail!("unknown kind of terminal: {kind}");
    };
    let Some(program) = find(agent.program) else {
        bail!(
            "{} is not installed on this machine; install it with `{}`",
            agent.name,
            agent.install_command()
        );
    };
    let help = help_text(&program).await;
    launch.env =
        crate::accounts::Registry::from_env().environment(kind, options.account.as_deref())?;
    launch.title = agent.name.into();
    match kind {
        CLAUDE => {
            // A version resumed without a copy would write into the
            // conversation it comes from.
            if options.fork_before.is_some() && !help.contains("--fork-session") {
                bail!(
                    "This Claude Code can't copy a conversation; update it with `{}`",
                    agent.install_command()
                );
            }
            launch.args = claude_args(options, context, &help);
            launch.program = program.clone();
            if crate::mcp::quick::is_explore(context.project)
                || crate::quick::guide_work::available(context.project)
            {
                let wait = crate::mcp::quick::RUN_WAIT + Duration::from_secs(5);
                launch
                    .env
                    .push(("MCP_TOOL_TIMEOUT".into(), wait.as_millis().to_string()));
            }
        }
        _ => {
            if !help.contains("app-server") {
                bail!(
                    "this Codex is too old for Sandhill's chat; update it with `{}`",
                    agent.install
                );
            }
            // Sandhill drives Codex's conversation itself (see
            // `terminal::codex`), with Codex underneath.
            launch.args = codex_args(options, context, &program);
            launch.program = context.executable.to_path_buf();
        }
    }

    if let Some(path) = path_for(&program)? {
        launch.env.push(("PATH".into(), path));
    }
    Ok(launch)
}

/// `PATH` with the CLI's folder first, when it isn't on it already: an
/// npm-installed CLI runs under `node` from the same folder, which may not be
/// on the daemon's `PATH` (as on a server reached over ssh).
pub(crate) fn path_for(program: &Path) -> Result<Option<String>> {
    let Some(dir) = program.parent() else {
        return Ok(None);
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    if std::env::split_paths(&path).any(|p| p == dir) {
        return Ok(None);
    }
    let joined = std::env::join_paths(
        std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path)),
    )?;
    Ok(Some(joined.to_string_lossy().into_owned()))
}

/// General's switches (Settings → General → AI agents) that decide what a
/// conversation's agent is told and which tools it has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Switches {
    /// "Use PubOmixR for AI-made R plots".
    pub pubomixr: bool,
    /// "Suggest adding to the project notes" (Juanjose, 2027-01-01).
    pub suggest_notes: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Switches {
            pubomixr: true,
            suggest_notes: true,
        }
    }
}

impl From<&AgentOptions> for Switches {
    fn from(options: &AgentOptions) -> Self {
        Switches {
            pubomixr: options.use_pubomixr_for_ai_plots.unwrap_or(true),
            suggest_notes: options.suggest_notes.unwrap_or(true),
        }
    }
}

/// `sandhilld`'s arguments for its MCP server for the project.
fn mcp_args(context: &Context<'_>, switches: Switches) -> Vec<String> {
    let mut args = vec![
        "--socket".to_string(),
        context.socket.to_string_lossy().into_owned(),
        "mcp".into(),
    ];
    if !switches.pubomixr {
        args.push("--no-pubomixr-for-ai-plots".into());
    }
    if !switches.suggest_notes {
        args.push("--no-notes-suggestions".into());
    }
    if let Some(project) = context.project {
        args.extend(["--project".into(), project.into()]);
    }
    args
}

fn claude_args(options: &AgentOptions, context: &Context<'_>, help: &str) -> Vec<String> {
    let exe = context.executable.to_string_lossy();
    let switches = Switches::from(options);
    let mcp = json!({"mcpServers": {"sandhill": {"type": "stdio", "command": exe, "args": mcp_args(context, switches)}}});
    // One command for every hook: it reports the agent's state, keeps its
    // conversation for the chat, adds what the user added with @ and # to
    // each prompt, and asks the user in the app for permissions.
    let command = format!(
        "{} --socket {} terminal-event hook{}",
        shell_quote(&exe),
        shell_quote(&context.socket.to_string_lossy()),
        context
            .project
            .map(|p| format!(" {}", shell_quote(p)))
            .unwrap_or_default()
    );
    let hook = json!([{"hooks": [{"type": "command", "command": command}]}]);
    let tool_hook = json!([{"matcher": "*", "hooks": [{"type": "command", "command": command}]}]);
    // A permission waits for the user, who may be away for a while.
    let ask_hook = json!([{"matcher": "*", "hooks": [{"type": "command", "command": command, "timeout": ASK_TIMEOUT_S}]}]);
    let mut allowed = crate::mcp::never_ask_tools_in(context.project);
    allowed.retain(|tool| switches.suggest_notes || tool != crate::mcp::notes::SUGGEST);
    if crate::quick::guide_work::available(context.project) {
        // Q1447: Sandhill's own card asks before every Guide run.
        allowed.push(sandhill_proto::GuideAgentTool::Run.method().into());
    }
    let settings = json!({
        "hooks": {
            "SessionStart": hook,
            "UserPromptSubmit": hook,
            "MessageDisplay": hook,
            "PreToolUse": tool_hook,
            "PostToolUse": tool_hook,
            "PostToolUseFailure": tool_hook,
            "PermissionRequest": ask_hook,
            "Notification": hook,
            "Stop": hook,
        },
        "permissions": {"allow": allowed.iter().map(|t| format!("mcp__sandhill__{t}")).collect::<Vec<_>>()},
        "statusLine": {"type": "command", "command": format!("{} terminal-event status", shell_quote(&exe)), "padding": 0},
    });
    let mut args = vec!["--mcp-config".to_string(), mcp.to_string()];
    if help.contains("--settings") {
        args.extend(["--settings".into(), settings.to_string()]);
    }
    if help.contains("--append-system-prompt") {
        args.extend([
            "--append-system-prompt".into(),
            instructions_for(options, context.project),
        ]);
    }
    if let Some(model) = &options.model {
        args.extend(["--model".into(), model.clone()]);
    }
    if let Some(effort) = &options.effort
        && help.contains("--effort")
    {
        args.extend(["--effort".into(), effort.clone()]);
    }
    // Unknown values from older sessions use the agent's default too.
    let mode = match options.permission.as_deref() {
        Some("edits") => "acceptEdits",
        Some("auto") if help.contains("\"auto\"") => "auto",
        Some("full") => "bypassPermissions",
        Some("plan") => "plan",
        _ => "default",
    };
    if help.contains("--permission-mode") {
        args.extend(["--permission-mode".into(), mode.into()]);
    }
    if let Some(session) = context.resume
        && help.contains("--resume")
    {
        args.extend(["--resume".into(), session.into()]);
        // A version (`docs/design/ai-branches-plan.md`): a copy of the
        // session, which leaves the original as it was (`launch` checked
        // that this Claude Code can).
        if options.fork_before.is_some() {
            args.push("--fork-session".into());
        }
    }
    push_prompt(&mut args, context);
    args
}

/// `sandhilld codex-chat`'s arguments: the conversation's settings, and
/// Sandhill's MCP server for `codex app-server`.
fn codex_args(options: &AgentOptions, context: &Context<'_>, codex: &Path) -> Vec<String> {
    let exe = context.executable.to_string_lossy();
    let mcp_args = mcp_args(context, options.into());
    let mut args = vec![
        "--socket".to_string(),
        context.socket.to_string_lossy().into_owned(),
        "codex-chat".into(),
        "--codex".into(),
        codex.to_string_lossy().into_owned(),
        "--options".into(),
        serde_json::to_string(options).unwrap_or_else(|_| "{}".into()),
    ];
    if let Some(project) = context.project {
        args.extend(["--project".into(), project.into()]);
    }
    if let Some(prompt) = context.prompt.filter(|p| !p.trim().is_empty()) {
        args.extend(["--prompt".into(), prompt.into()]);
    }
    if let Some(thread) = context.resume {
        args.extend(["--thread".into(), thread.into()]);
    }
    args.extend([
        "--".into(),
        "-c".into(),
        format!("mcp_servers.sandhill.command={}", toml_string(&exe)),
        "-c".into(),
        format!("mcp_servers.sandhill.args={}", toml_array(&mcp_args)),
    ]);
    if crate::mcp::quick::is_explore(context.project)
        || crate::mcp::guide::is_guided(context.project)
    {
        args.extend([
            "-c".into(),
            format!(
                "mcp_servers.sandhill.tool_timeout_sec={}",
                crate::mcp::quick::RUN_WAIT.as_secs() + 5
            ),
        ]);
    }
    args
}

fn push_prompt(args: &mut Vec<String>, context: &Context<'_>) {
    if let Some(prompt) = context.prompt.filter(|p| !p.trim().is_empty()) {
        args.extend(["--".into(), prompt.into()]);
    }
}

/// How long, in seconds, Claude Code waits for the user to answer a
/// permission request in the app before asking in its terminal.
const ASK_TIMEOUT_S: u64 = 24 * 60 * 60;

pub(crate) const BIO_GUIDANCE: &str = "Python analysis and plotting prefer omicverse when its \
installed interfaces fit. Use other tools when needed and explain why. Keep analysis code in \
the user's document. Checks establish technical facts. Biological conclusions require human \
review. Ordinary questions do not authorize starting an analysis, downloading data or installing \
packages. The CLI's shell and file access are independent of these tools.";

const PUBOMIXR_GUIDANCE: &str = "When writing R plot code, keep any style the user chose. For an unstyled ggplot, use the matching \
PubOmixR function when one fits, e.g. `PubOmixR::vizVolcano()` or `PubOmixR::vizEnrichment()`. \
Otherwise write `+ PubOmixR::theme_pubomixr()` into the code and add the matching PubOmixR colour or \
fill scale for mapped data. Leave base R and Python plots alone. If this R lacks PubOmixR 0.2.0 or \
later, say so and offer to install or update it through Sandhill’s package tools. Wait for \
permission.";

pub(crate) fn append_plot_guidance(text: &mut String, enabled: bool) {
    if enabled {
        text.push_str("\n\n");
        text.push_str(PUBOMIXR_GUIDANCE);
    }
}

/// Explore has its own tools and no editor to put code in; a guided
/// analysis has the Guide's (`docs/design/ai-guide-plan.md`).
pub fn instructions_for(options: &AgentOptions, project: Option<&str>) -> String {
    if crate::mcp::quick::is_explore(project) || crate::mcp::guide::is_guided(project) {
        explore_instructions(project, options.into())
    } else {
        // The project notes, read first when there are any
        // (`docs/design/rho-ideas-plan.md`, Q1439).
        let suggest = Switches::from(options).suggest_notes;
        instructions(options) + &crate::mcp::notes::read_first(project, false, suggest)
    }
}

/// The provider and the tool connection both tell the helper which language to use.
pub(crate) fn explore_instructions(project: Option<&str>, switches: Switches) -> String {
    let python = project
        .and_then(|path| crate::quick::guided::read(Path::new(path)).ok())
        .is_some_and(|analysis| analysis.language == sandhill_proto::GuidedLanguage::Python);
    // A guided analysis is told about the Guide, not about Explore a
    // Table's window (it got Explore's words until 2026-12-13, Q1330).
    let (general, r, py) = if crate::mcp::guide::is_guided(project) {
        (
            crate::mcp::guide::GUIDANCE,
            crate::mcp::guide::GUIDANCE_R,
            crate::mcp::guide::GUIDANCE_PYTHON,
        )
    } else {
        (
            crate::mcp::quick::GUIDANCE,
            crate::mcp::quick::GUIDANCE_R,
            crate::mcp::quick::GUIDANCE_PYTHON,
        )
    };
    let mut text = format!("{general}\n\n{}", if python { py } else { r });
    append_plot_guidance(&mut text, !python && switches.pubomixr);
    let guided = crate::mcp::guide::is_guided(project);
    let notes = crate::mcp::notes::guidance(project, guided, switches.suggest_notes);
    if !notes.is_empty() {
        text.push_str("\n\n");
        text.push_str(&notes);
    }
    text
}

/// What an agent is told about Sandhill when it starts.
pub fn instructions(options: &AgentOptions) -> String {
    let switches = Switches::from(options);
    let mut text = String::from(
        "You are running inside Sandhill, an IDE for R and Python data analysis, next to the \
         user's editor. The user's live R and Python sessions are reachable through the \
         `sandhill` MCP tools: list_sessions, list_variables, run_code and get_outputs. Use \
         them to look at the objects and results the user already has in memory instead of \
         recomputing them. When the user asks you to compute, load, plot or make something, \
         write the code into their document with add_cell: it goes below the cell they are in \
         and runs in their session, so they see the code and the result together. If a cell \
         you added fails, fix it with edit_cell instead of adding another. Use run_code only \
         for quick looks they don't need to keep. get_focus says where the user is. \
         get_console shows what they ran lately and its errors, get_plots their plots, \
         view_table a data frame's first rows, get_help a function's help page as installed, \
         and list_packages what is installed; delete_cell removes a notebook cell. \
         list_jobs and read_job_log show the scripts and pipelines running in the background \
         and what they printed. Files you edit show up in the user's open editor.",
    );
    text.push(' ');
    text.push_str(
        "When a reply finishes what the user asked, end it with one more line, which \
         Sandhill hides and shows as buttons: one or two short next steps they might ask \
         for, in their words, as `<!-- next: Plot the top 20 genes | Save the table as CSV -->`.",
    );
    text.push(' ');
    text.push_str(BIO_GUIDANCE);
    text.push(' ');
    text.push_str(crate::mcp::skills::GUIDANCE);
    text.push(' ');
    text.push_str(crate::mcp::connectors::GUIDANCE);
    if switches.suggest_notes {
        text.push(' ');
        text.push_str(crate::mcp::notes::GUIDANCE);
    }
    if let Some(pin) = &options.pin {
        text.push_str(&format!(
            " The user pinned this session to {pin}; add_cell writes there."
        ));
    } else if !options.documents.is_empty() {
        text.push_str(&format!(
            " The user started this session in {}. add_cell writes into the document in \
             front of them when they send a message, unless they pin one.",
            options.documents.join(", ")
        ));
    } else {
        text.push_str(
            " This conversation is about the whole project, not one file. Files the user \
             names with @ (and notebook cells, with #) come with their message: work on a \
             file only when the user names it. add_cell writes into the document the \
             message names; when it names none, into the document in front of them, and \
             with no document open it runs the code in the Console. Unless the user has \
             chosen to have your code go to the Console, everything they ask you to compute, \
             load or plot goes in with add_cell; run_code is only for quick checks.",
        );
    }
    append_plot_guidance(&mut text, switches.pubomixr);
    text
}

/// The user's login shell.
pub fn shell() -> PathBuf {
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .or_else(|| {
            ["/bin/zsh", "/bin/bash", "/bin/sh"]
                .iter()
                .map(PathBuf::from)
                .find(|p| p.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("/bin/sh"))
}

/// Whether `kind` is a coding agent's terminal, rather than a shell's or a job's.
pub fn is_agent(kind: &str) -> bool {
    AGENTS.iter().any(|a| a.kind == kind)
}

/// Finds a CLI on `PATH`, or where its installers put it. In a test, an
/// agent is only ever one the test itself provides.
pub fn find(program: &str) -> Option<PathBuf> {
    if is_agent(program)
        && let Some(scope) = crate::test_runtime::Scope::for_discovery()
    {
        return scope.agent(program);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = &home {
        for dir in [
            ".local/bin",
            ".claude/local",
            ".npm-global/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ] {
            dirs.push(home.join(dir));
        }
        // nvm keeps one folder per Node version; prefer the newest.
        let root = home.join(".nvm/versions/node");
        let entries = (!crate::paths::privacy_guarded(&root))
            .then(|| std::fs::read_dir(root).ok())
            .flatten();
        let mut nvm: Vec<PathBuf> = entries
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join("bin"))
            .collect();
        nvm.sort();
        dirs.extend(nvm.into_iter().rev());
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter()
        .map(|dir| dir.join(program))
        .find(|path| !crate::paths::privacy_guarded(path) && is_executable(path))
}

pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub(crate) async fn version(program: &Path) -> Option<String> {
    version_in(&run(program, "--version").await?)
}

/// The version a CLI's `--version` gives: "2.1.296 (Claude Code)",
/// "codex-cli 0.162.1"
/// (then its build and commit).
fn version_in(output: &str) -> Option<String> {
    let starts_with_digit = |word: &str| word.starts_with(|c: char| c.is_ascii_digit());
    output
        .split_whitespace()
        .map(|word| {
            word.strip_prefix('v')
                .filter(|rest| starts_with_digit(rest))
                .unwrap_or(word)
        })
        .find(|word| starts_with_digit(word))
        .map(str::to_string)
}

/// The CLI's `--help`, to know which flags it takes: an older version
/// rejects a flag it doesn't know. Cached per executable and its mtime.
pub(crate) async fn help_text(program: &Path) -> String {
    /// Per executable: its mtime and its help.
    type Cache = HashMap<PathBuf, (Option<SystemTime>, String)>;
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    let mtime = std::fs::metadata(program).and_then(|m| m.modified()).ok();
    if let Some((when, text)) = CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .get(program)
        && *when == mtime
    {
        return text.clone();
    }
    let text = run(program, "--help").await.unwrap_or_default();
    CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(program.to_path_buf(), (mtime, text.clone()));
    text
}

async fn run(program: &Path, arg: &str) -> Option<String> {
    let mut command = tokio::process::Command::new(program);
    if cfg!(target_os = "macos")
        && let Some(path) = crate::paths::discovery_path()
    {
        command.env("PATH", path);
    }
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        command
            .arg(arg)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text)
}

/// Quotes a word for `sh`, which runs hook commands and jobs.
pub use sandhill_proto::shell_quote;

fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn toml_array(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|i| toml_string(i)).collect();
    format!("[{}]", items.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever this computer's home folder and `PATH` hold: only the one
    /// named for the tests, as GitHub's checks name theirs.
    #[test]
    fn unit_tests_find_no_agent_of_this_computer() {
        for agent in &AGENTS {
            let named = crate::test_runtime::named_agent(agent.kind);
            assert_eq!(find(agent.program), named);
        }
    }

    #[tokio::test]
    async fn provider_selection_excludes_disabled_discovery() {
        let codex = AccountCache::new();
        let claude = AccountCache::new();
        let providers = [(CODEX, &codex), (CLAUDE, &claude)];
        let calls = std::sync::Mutex::new(Vec::new());
        let query = |kind| {
            calls.lock().unwrap().push(kind);
            std::future::ready(Some(json!({"kind": kind})))
        };
        let only_codex = vec![CODEX.to_string()];
        assert_eq!(
            account_snapshots(Some(&only_codex), false, &providers, query).await,
            vec![json!({"kind": CODEX})]
        );
        assert_eq!(*calls.lock().unwrap(), vec![CODEX]);
        assert!(
            account_snapshots(Some(&[]), false, &providers, query)
                .await
                .is_empty()
        );
        assert_eq!(*calls.lock().unwrap(), vec![CODEX]);
        // Explicit refresh selects the disabled provider without polling the
        // enabled one or changing the caller's persistent selection.
        let only_claude = vec![CLAUDE.to_string()];
        assert_eq!(
            account_snapshots(Some(&only_claude), true, &providers, query).await,
            vec![json!({"kind": CLAUDE})]
        );
        assert_eq!(*calls.lock().unwrap(), vec![CODEX, CLAUDE]);
        account_snapshots(Some(&only_codex), false, &providers, query).await;
        assert_eq!(*calls.lock().unwrap(), vec![CODEX, CLAUDE]);
    }

    #[tokio::test]
    async fn forced_provider_refresh_bypasses_cache_and_preserves_failure() {
        let cache = AccountCache::new();
        let old = json!({"observed_at_ms": 1});
        assert_eq!(
            cache.query(false, || async { Some(old.clone()) }).await,
            Some(old.clone())
        );
        assert_eq!(
            cache
                .query(false, || async { panic!("cached provider queried") })
                .await,
            Some(old)
        );
        let fresh = json!({"observed_at_ms": 2});
        assert_eq!(
            cache.query(true, || async { Some(fresh.clone()) }).await,
            Some(fresh)
        );
        assert_eq!(cache.query(true, || async { None }).await, None);
        assert_eq!(
            cache
                .query(false, || async { panic!("failed discovery queried again") })
                .await,
            None
        );
    }

    #[tokio::test]
    async fn concurrent_forced_monitors_share_provider_work() {
        let cache = AccountCache::new();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let query = || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            tokio::task::yield_now().await;
            Some(json!({"observed_at_ms": 42}))
        };
        let (first, second, third) = tokio::join!(
            cache.query(true, query),
            cache.query(true, query),
            cache.query(false, query)
        );
        assert_eq!(first, second);
        assert_eq!(second, third);
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[test]
    fn explore_uses_its_guide_without_changing_normal_project_instructions() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().to_str().unwrap();
        let options = AgentOptions {
            pin: Some("analysis.qmd".into()),
            ..AgentOptions::default()
        };
        assert_eq!(instructions_for(&options, None), instructions(&options));
        assert_eq!(
            instructions_for(&options, Some(project)),
            instructions(&options)
        );
        std::fs::create_dir(dir.path().join(".sandhill")).unwrap();
        std::fs::write(dir.path().join(".sandhill/quick.json"), "{}").unwrap();
        let explore = instructions_for(&options, Some(project));
        assert!(explore.contains("Call quick_state first"));
        assert!(explore.contains("quick_suggest") && explore.contains("quick_make"));
        assert!(explore.contains("only write your own R code"));
        assert!(!explore.contains("add_cell"));
    }

    #[test]
    fn python_guide_helper_uses_python_and_sends_names_as_suggestions() {
        use sandhill_proto::{GuidedAnalysis, GuidedKind, GuidedLanguage};

        let dir = tempfile::tempdir().unwrap();
        let matrix = dir.path().join("filtered_feature_bc_matrix");
        std::fs::create_dir(&matrix).unwrap();
        for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
            std::fs::write(matrix.join(file), "").unwrap();
        }
        let project = crate::quick::guided::create(
            GuidedKind::SingleCell,
            GuidedLanguage::Python,
            dir.path().to_str().unwrap(),
            "Python Guide",
            &[matrix.to_str().unwrap().into()],
            None,
        )
        .unwrap();
        let record: GuidedAnalysis = crate::quick::guided::read(&project).unwrap();
        assert_eq!(record.language, GuidedLanguage::Python);
        let prompt = instructions_for(&AgentOptions::default(), project.to_str());
        assert!(prompt.contains("This guided analysis uses Python"));
        // The Guide's own words and tools (Q1318, Q1330): it reads the
        // steps through guide_state, not the record's file, and is not
        // told it sits in Explore a Table's window.
        assert!(prompt.contains("Call guide_state first"));
        assert!(prompt.contains("guide_suggest"));
        assert!(!prompt.contains(".sandhill/analysis.json"));
        assert!(!prompt.contains("Explore a Table window"));
        assert!(!prompt.contains("There is no editor"));
        assert!(prompt.contains("Compare conditions"));
        assert!(prompt.contains("two of that cluster's top markers"));
        assert!(prompt.contains("`quick_suggest` with `cluster_names`"));
        assert!(!prompt.contains("only write your own R code"));
        assert!(!prompt.contains("PubOmixR"));
        // The project notes (Q1438, Q1439): suggested for what the Guide
        // doesn't record, and read after guide_state once there are some.
        assert!(prompt.contains("call notes_suggest once"));
        assert!(prompt.contains("work in the notebooks beside it"));
        assert!(!prompt.contains("call notes_read after guide_state"));
        std::fs::write(
            project.join(".sandhill/notes.md"),
            "# Project notes\n\n## Clusters\n\n**Still open**\n\n- Name cluster 4\n",
        )
        .unwrap();
        let prompt = instructions_for(&AgentOptions::default(), project.to_str());
        assert!(prompt.contains("call notes_read after guide_state"));
        // General's switch off: read, not suggested.
        let prompt = instructions_for(&unsuggested(), project.to_str());
        assert!(prompt.contains("call notes_read after guide_state"));
        assert!(!prompt.contains("notes_suggest") && !prompt.contains("work in the notebooks"));
    }

    /// "Suggest adding to the project notes" turned off.
    fn unsuggested() -> AgentOptions {
        AgentOptions {
            suggest_notes: Some(false),
            ..Default::default()
        }
    }

    /// The project notes (`docs/design/rho-ideas-plan.md`, Q1438, Q1439):
    /// every agent is told when to suggest a section, and to read the
    /// notes first only once there are some; neither tool asks first. With
    /// General's switch off (Juanjose, 2027-01-01) nothing is said of
    /// suggesting, and the notes are still read.
    #[test]
    fn notes_are_read_first_only_when_the_project_has_some() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().to_str().unwrap();
        let options = AgentOptions::default();
        let plain = instructions_for(&options, Some(project));
        assert!(plain.contains("call notes_suggest once"));
        assert!(!plain.contains("call notes_read before"));
        let allowed = crate::mcp::never_ask_tools_in(Some(project));
        assert!(allowed.iter().any(|t| t == "notes_read"));
        assert!(allowed.iter().any(|t| t == "notes_suggest"));
        let off = unsuggested();
        let quiet = instructions_for(&off, Some(project));
        assert!(!quiet.contains("notes_suggest") && !quiet.contains("project notes"));
        for (options, suggests) in [(&options, true), (&off, false)] {
            let args = claude_args(options, &context(), "--settings").join(" ");
            assert!(args.contains("mcp__sandhill__notes_read"));
            assert_eq!(args.contains("mcp__sandhill__notes_suggest"), suggests);
            assert_eq!(args.contains("--no-notes-suggestions"), !suggests);
        }

        std::fs::create_dir(dir.path().join(".sandhill")).unwrap();
        std::fs::write(
            dir.path().join(".sandhill/notes.md"),
            "# Project notes\n\n## PCA\n\n**Found**\n\n- PC1 splits treated from untreated\n",
        )
        .unwrap();
        assert!(
            instructions_for(&options, Some(project))
                .contains("call notes_read before your first answer")
        );
        let read_only = |text: String| {
            assert!(text.contains("call notes_read before your first answer"));
            assert!(text.contains("Don't change the notes file unless the user asks."));
            assert!(!text.contains("notes_suggest"));
        };
        read_only(instructions_for(&off, Some(project)));
        // Explore a Table is told the same.
        std::fs::write(dir.path().join(".sandhill/quick.json"), "{}").unwrap();
        read_only(instructions_for(&off, Some(project)));
        let explore = instructions_for(&options, Some(project));
        assert!(explore.contains("call notes_read before your first answer"));
        assert!(explore.contains("call notes_suggest once"));
        let allowed = crate::mcp::never_ask_tools_in(Some(project));
        assert!(allowed.iter().any(|t| t == "notes_suggest"));
    }

    fn context() -> Context<'static> {
        Context {
            executable: Path::new("/opt/it's/sandhilld"),
            socket: Path::new("/state/sandhilld.sock"),
            project: Some("/data/pbmc"),
            cwd: Path::new("/data/pbmc"),
            prompt: None,
            resume: None,
        }
    }

    #[test]
    fn claude_run_card_is_the_only_added_permission_in_the_guides_an_agent_works() {
        use sandhill_proto::{GuidedKind, GuidedLanguage};

        let dir = tempfile::tempdir().unwrap();
        let counts = dir.path().join("counts.csv");
        std::fs::write(&counts, "gene,control,treated\nENSG00000000001,4,9\n").unwrap();
        let project = crate::quick::guided::create(
            GuidedKind::BulkRnaseq,
            GuidedLanguage::R,
            dir.path().to_str().unwrap(),
            "Bulk counts",
            &[counts.to_str().unwrap().into()],
            None,
        )
        .unwrap();
        let allowed = |project| {
            let context = Context {
                project: Some(project),
                ..context()
            };
            let args = claude_args(&AgentOptions::default(), &context, "--settings");
            let settings = args
                .windows(2)
                .find(|pair| pair[0] == "--settings")
                .unwrap();
            let settings: Value = serde_json::from_str(&settings[1]).unwrap();
            settings["permissions"]["allow"].as_array().unwrap().clone()
        };
        let actual = allowed(project.to_str().unwrap());
        let mut expected: Vec<_> = crate::mcp::never_ask_tools_in(project.to_str())
            .iter()
            .map(|tool| json!(format!("mcp__sandhill__{tool}")))
            .collect();
        expected.push(json!("mcp__sandhill__guide_run"));
        assert_eq!(actual, expected);
        assert!(
            !allowed(dir.path().to_str().unwrap()).contains(&json!("mcp__sandhill__guide_run"))
        );
        // The same card in every other Guide (Juanjose, 2026-12-22).
        let record = project.join(sandhill_proto::GUIDED_RECORD);
        let mut analysis: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        for kind in [
            GuidedKind::BulkAtacseq,
            GuidedKind::ChipCut,
            GuidedKind::SingleCell,
            GuidedKind::Rtqpcr,
            GuidedKind::WesternBlot,
            GuidedKind::Immunofluorescence,
        ] {
            analysis["kind"] = json!(kind);
            std::fs::write(&record, analysis.to_string()).unwrap();
            assert!(
                allowed(project.to_str().unwrap()).contains(&json!("mcp__sandhill__guide_run")),
                "{kind:?}"
            );
            assert!(
                !allowed(project.to_str().unwrap())
                    .contains(&json!("mcp__sandhill__guide_notebook"))
            );
        }
    }

    #[test]
    fn the_first_message_comes_last() {
        let context = Context {
            prompt: Some("-v is what?"),
            ..context()
        };
        let help = "--mcp-config --settings";
        let args = claude_args(&AgentOptions::default(), &context, help);
        assert_eq!(args[args.len() - 2..], ["--", "-v is what?"]);
        // Codex's goes to Sandhill's bridge, which sends it as a message.
        let args = codex_args(&AgentOptions::default(), &context, Path::new("codex"));
        assert!(args.windows(2).any(|w| w == ["--prompt", "-v is what?"]));
    }

    #[test]
    fn claude_gets_the_mcp_server_hooks_and_only_flags_it_knows() {
        let options = AgentOptions {
            model: Some("opus".into()),
            effort: Some("high".into()),
            permission: Some("edits".into()),
            documents: vec!["analysis.qmd".into()],
            ..Default::default()
        };
        let help = "--mcp-config --settings --append-system-prompt --permission-mode";
        let args = claude_args(&options, &context(), help);
        let mcp: serde_json::Value = serde_json::from_str(&args[1]).unwrap();
        assert_eq!(
            mcp["mcpServers"]["sandhill"]["command"],
            "/opt/it's/sandhilld"
        );
        assert_eq!(
            mcp["mcpServers"]["sandhill"]["args"],
            json!([
                "--socket",
                "/state/sandhilld.sock",
                "mcp",
                "--project",
                "/data/pbmc"
            ])
        );
        let settings: serde_json::Value = serde_json::from_str(&args[3]).unwrap();
        // Every hook runs the same command, which can ask the daemon where
        // the user is in the project.
        let command = r"'/opt/it'\''s/sandhilld' --socket '/state/sandhilld.sock' terminal-event hook '/data/pbmc'";
        for event in ["UserPromptSubmit", "Stop", "MessageDisplay", "PreToolUse"] {
            assert_eq!(settings["hooks"][event][0]["hooks"][0]["command"], command);
        }
        assert_eq!(settings["hooks"]["PreToolUse"][0]["matcher"], "*");
        assert_eq!(
            settings["permissions"]["allow"][2],
            "mcp__sandhill__get_focus"
        );
        assert_eq!(
            settings["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"],
            ASK_TIMEOUT_S
        );
        assert!(args[5].contains("analysis.qmd"));
        assert!(args[5].contains("add_cell"));
        assert!(args.windows(2).any(|w| w == ["--model", "opus"]));
        assert!(
            args.windows(2)
                .any(|w| w == ["--permission-mode", "acceptEdits"])
        );
        // This CLI's help doesn't list --effort.
        assert!(!args.contains(&"--effort".to_string()));
    }

    #[test]
    fn a_conversation_started_again_resumes() {
        let context = Context {
            prompt: Some("go on"),
            resume: Some("5f3c-session"),
            ..context()
        };
        let options = AgentOptions {
            permission: Some("full".into()),
            ..Default::default()
        };
        let args = claude_args(&options, &context, "--resume --permission-mode");
        assert_eq!(
            args[args.len() - 6..],
            [
                "--permission-mode",
                "bypassPermissions",
                "--resume",
                "5f3c-session",
                "--",
                "go on"
            ]
        );
        let args = codex_args(&options, &context, Path::new("codex"));
        assert!(args.windows(2).any(|w| w == ["--thread", "5f3c-session"]));

        let report = json!({"session_id": "s1", "thread": "t1", "state": "idle"});
        assert_eq!(resume_id(CLAUDE, Some(&report)).as_deref(), Some("s1"));
        assert_eq!(resume_id(CODEX, Some(&report)).as_deref(), Some("t1"));
        assert_eq!(resume_id(CLAUDE, Some(&json!({"session_id": ""}))), None);
        assert_eq!(resume_id(TERMINAL_SHELL, Some(&report)), None);
        assert_eq!(resume_id(CLAUDE, None), None);
    }

    #[test]
    fn claude_defaults_and_unknown_modes_use_manual() {
        for permission in [
            None,
            Some("supervised"),
            Some("restricted"),
            Some("ask"),
            Some("unknown"),
            Some("readonly"),
        ] {
            let options = AgentOptions {
                permission: permission.map(str::to_string),
                ..Default::default()
            };
            let args = claude_args(&options, &context(), "--permission-mode");
            assert!(
                args.windows(2)
                    .any(|w| w == ["--permission-mode", "default"]),
                "{permission:?}"
            );
        }
    }

    #[test]
    fn claude_uses_native_modes_and_checks_auto_support() {
        for (permission, mode) in [
            ("edits", "acceptEdits"),
            ("auto", "auto"),
            ("full", "bypassPermissions"),
            ("plan", "plan"),
        ] {
            let options = AgentOptions {
                permission: Some(permission.into()),
                ..Default::default()
            };
            let args = claude_args(&options, &context(), "--permission-mode \"auto\"");
            assert!(
                args.windows(2).any(|w| w == ["--permission-mode", mode]),
                "{permission}"
            );
        }
        let options = AgentOptions {
            permission: Some("auto".into()),
            ..Default::default()
        };
        let args = claude_args(&options, &context(), "--permission-mode");
        assert!(
            args.windows(2)
                .any(|w| w == ["--permission-mode", "default"])
        );
    }

    #[test]
    fn codex_runs_under_sandhills_bridge_with_the_mcp_server() {
        let options = AgentOptions {
            permission: Some("full".into()),
            ..Default::default()
        };
        let args = codex_args(&options, &context(), Path::new("/usr/bin/codex"));
        assert_eq!(
            args[..5],
            [
                "--socket",
                "/state/sandhilld.sock",
                "codex-chat",
                "--codex",
                "/usr/bin/codex"
            ]
        );
        let settings: AgentOptions =
            serde_json::from_str(&args[args.iter().position(|a| a == "--options").unwrap() + 1])
                .unwrap();
        assert_eq!(settings, options);
        // After `--`: for `codex app-server`.
        let rest = &args[args.iter().position(|a| a == "--").unwrap() + 1..];
        assert!(
            rest.contains(&r#"mcp_servers.sandhill.command="/opt/it's/sandhilld""#.to_string())
        );
        assert!(rest.contains(
            &r#"mcp_servers.sandhill.args=["--socket", "/state/sandhilld.sock", "mcp", "--project", "/data/pbmc"]"#
                .to_string()
        ));
    }

    #[test]
    fn versions_are_read_from_each_cli() {
        assert_eq!(
            version_in("2.1.296 (Claude Code)").as_deref(),
            Some("2.1.296")
        );
        assert_eq!(version_in("codex-cli 0.162.1").as_deref(), Some("0.162.1"));
        assert_eq!(version_in("no version here"), None);
    }
}
