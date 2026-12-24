//! The daemon: owns every session and serves clients over a byte stream.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::terminal::{Terminals, ToHost};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use sandhill_proto::{
    Blob, Call, CellEdited, ChatHistory, Event, FileWritten, HelpPage, HelpSource, HelpTopics,
    HistoryPage, Outcome, PROTOCOL_VERSION, PackageUpdates, Packages, PingReply, PlotRedraw,
    Request, ServerMessage, SessionStatus, Subscribed, TERMINAL_JOB, TableRows, TableSummary,
    Variables,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::{Notify, broadcast, mpsc};
use tokio::task::JoinHandle;

use crate::blobs::BlobStore;
use crate::chats;
use crate::journal::Journal;
use crate::pages::Pages;
use crate::paths::StateDir;
use crate::quick::reads::reference::transfer;
use crate::session::{self, SessionHandle};
use crate::tunnels::Tunnels;
use crate::windows::Windows;
use crate::{
    cells, fileops, files, help, memory, notebook, outputs, packages, projects, redraw, sidecar,
    tables, variables, windows,
};

mod approvals;
mod blot_calls;
mod cellmap_calls;
mod compare_calls;
mod connections;
mod document_calls;
mod figure_calls;
mod file_history;
mod guide_request;
mod guide_sessions;
mod help_calls;
mod image_calls;
mod image_runs;
mod install_calls;
mod notes_calls;
mod package_calls;
mod package_scan;
mod pipeline_calls;
mod places;
mod project_package_calls;
mod qpcr_calls;
mod quick_calls;
mod reads_calls;
mod request_helpers;
mod session_calls;
mod session_helpers;
mod step_runs;
mod step_stop;
mod system_calls;
mod table_calls;
mod terminal_calls;

const REPLAY_PAGE: u32 = 500;
/// How much of its log `read_log` returns unless asked for another amount.
const LOG_TAIL: u64 = 64 * 1024;
const HISTORY_LIMIT: u32 = 5000;
/// How many runs the Console gets back unless it asks for another number.
const CONSOLE_RUNS: u32 = 100;
const MAX_CONSOLE_RUNS: u32 = 1000;
/// How many plots `session_plots` returns unless asked for another number.
const PLOTS: u32 = 100;
const MAX_PLOTS: u32 = 500;
/// Pages the Viewer reads back from a session's journal.
const PAGES: u32 = 20;
const MAX_PAGES: u32 = 100;

pub struct Daemon {
    pub(crate) state: StateDir,
    pub(crate) journal: Arc<Journal>,
    history_limits: Mutex<sandhill_proto::FileHistoryLimits>,
    pub(crate) sessions: Mutex<HashMap<String, Arc<SessionHandle>>>,
    /// Variable lists being read from a kernel, by session and path
    /// (`Daemon::list_variables`).
    variable_reads: Mutex<HashMap<(String, Vec<String>), table_calls::VariableRead>>,
    /// Stop for the requests of Guides and explored tables going on.
    step_stops: step_stop::StepStops,
    guide_sessions: guide_sessions::GuideSessions,
    pub(crate) step_runs: step_runs::StepRuns,
    image_runs: image_runs::ImageRuns,
    pub(crate) approvals: approvals::Approvals,
    pub(crate) terminals: Terminals,
    windows: Windows,
    pages: Pages,
    pub(crate) language_servers: crate::lsp::LanguageServers,
    next_connection: AtomicU64,
    options: DaemonOptions,
    /// Milliseconds since the Unix epoch.
    started_ms: i64,
    user: String,
    /// This machine's name, for conversations kept with their project.
    machine: String,
    /// Where the agents keep their own conversations here.
    homes: chats::Homes,
    /// Projects opened since the daemon started, whose conversations from
    /// other machines show in the history.
    opened: Mutex<HashSet<String>>,
    /// Git actions under way, by their askpass token: where their prompts
    /// for a password go.
    askers: Mutex<HashMap<String, Asker>>,
    /// Ends `serve`, for `stop_daemon`.
    stop: Arc<Notify>,
    lifecycle_gate: tokio::sync::RwLock<()>,
    /// Where the latest requests' time went (`Call::Timings`).
    pub(crate) timings: Arc<crate::timings::Recorder>,
    own_sessions: Arc<tokio::sync::RwLock<()>>,
    project_package_plans: Mutex<HashMap<(String, String), sandhill_proto::ProjectFilePlan>>,
    project_setup_plans: Mutex<HashMap<(String, String), crate::quick::project_packages::Work>>,
    own_copy_plan: Mutex<Option<(sandhill_proto::OwnSetup, crate::quick::own::Work)>>,
    guided_runtime_review: Mutex<Option<sandhill_proto::RuntimePlan>>,
    scsa_download_reviews: Mutex<HashSet<PathBuf>>,
    reads_reviews: Mutex<HashMap<PathBuf, sandhill_proto::ReadsPlan>>,
    reads_cleanup_reviews: Mutex<HashMap<PathBuf, sandhill_proto::ReadsCleanupPlan>>,
    reads_tools_review: Mutex<[Option<(String, sandhill_proto::ReadsToolsPlan)>; 2]>,
    reads_gate: tokio::sync::Mutex<()>,
    pipeline_reviews: Mutex<HashMap<PathBuf, sandhill_proto::PipelinePlan>>,
    pipeline_deletes: Mutex<HashMap<PathBuf, sandhill_proto::PipelineDeletePlan>>,
    imaging_tools_review: Mutex<
        Option<(
            String,
            crate::quick::images::Tools,
            sandhill_proto::ReadsToolsPlan,
        )>,
    >,
    imaging_tools_gate: tokio::sync::Mutex<()>,
    image_readers: tokio::sync::Semaphore,
    pipeline_tools_review: Mutex<Option<(String, sandhill_proto::ReadsToolsPlan)>>,
    pathway_download_reviews: Mutex<HashSet<(PathBuf, sandhill_proto::ScPathwayLibrary)>>,
    pub(crate) maintenance: AtomicBool,
    pub(crate) stopping: AtomicBool,
    skills_gate: tokio::sync::Mutex<()>,
    connectors: crate::connectors::Connectors,
}

/// The window a git action came from, on its connection.
struct Asker {
    out: mpsc::UnboundedSender<ServerMessage>,
    project: String,
}

/// How long git waits for someone to type a password.
const CREDENTIAL_WAIT: std::time::Duration = std::time::Duration::from_secs(300);

/// How long the daemon's start waits for the disks its projects are on.
const NAMING: std::time::Duration = std::time::Duration::from_secs(5);

/// How often conversations are copied to and from their projects.
const CHAT_SYNC: std::time::Duration = std::time::Duration::from_secs(5);

/// What the daemon needs to know about how it runs.
#[derive(Debug, Clone)]
pub struct DaemonOptions {
    /// `sandhilld` itself: terminal hosts, agents' hooks and their MCP
    /// server run it.
    pub executable: PathBuf,
    /// The socket clients reach it on, which agents' MCP servers use.
    pub socket: PathBuf,
    /// What started it, as `ping` reports: `app`, `launchd`, `systemd` or
    /// empty.
    pub started_by: String,
}

impl DaemonOptions {
    pub fn for_state(state: &StateDir) -> Self {
        DaemonOptions {
            executable: crate::version::executable(),
            socket: state.socket_path(),
            started_by: String::new(),
        }
    }
}

impl Daemon {
    /// Opens the state directory and reconnects to kernels that kept running
    /// while the daemon was down.
    pub async fn open(state: StateDir) -> Result<Arc<Daemon>> {
        let options = DaemonOptions::for_state(&state);
        Self::open_with(state, options).await
    }

    pub async fn open_with(state: StateDir, options: DaemonOptions) -> Result<Arc<Daemon>> {
        state
            .create()
            .context("cannot create the state directory")?;
        let journal = Arc::new(Journal::open(
            &state.db_path(),
            BlobStore::new(state.blobs_dir()),
        )?);
        let history_limits = file_history::load_limits(state.root());
        file_history::tidy(&journal, history_limits);
        let pages = Pages::open(state.root())?;
        let daemon = Arc::new(Daemon {
            terminals: Terminals::new(state.terminals_dir(), options.executable.clone()),
            pages,
            state,
            journal: journal.clone(),
            history_limits: Mutex::new(history_limits),
            sessions: Mutex::new(HashMap::new()),
            variable_reads: Mutex::default(),
            windows: Windows::default(),
            language_servers: crate::lsp::LanguageServers::default(),
            own_sessions: Arc::new(tokio::sync::RwLock::new(())),
            project_package_plans: Mutex::default(),
            project_setup_plans: Mutex::default(),
            own_copy_plan: Mutex::default(),
            guided_runtime_review: Mutex::default(),
            scsa_download_reviews: Mutex::default(),
            reads_reviews: Mutex::default(),
            reads_cleanup_reviews: Mutex::default(),
            reads_tools_review: Mutex::default(),
            reads_gate: tokio::sync::Mutex::new(()),
            pipeline_reviews: Mutex::default(),
            pipeline_deletes: Mutex::default(),
            imaging_tools_review: Mutex::default(),
            imaging_tools_gate: tokio::sync::Mutex::default(),
            image_readers: tokio::sync::Semaphore::new(4),
            pipeline_tools_review: Mutex::default(),
            pathway_download_reviews: Mutex::default(),
            next_connection: AtomicU64::new(1),
            options,
            started_ms: crate::journal::now_ms(),
            user: user_name(),
            machine: hostname(),
            homes: chats::Homes::from_env(),
            opened: Mutex::default(),
            askers: Mutex::default(),
            stop: Arc::default(),
            lifecycle_gate: tokio::sync::RwLock::new(()),
            step_stops: step_stop::StepStops::default(),
            guide_sessions: Default::default(),
            step_runs: Default::default(),
            image_runs: Default::default(),
            approvals: Default::default(),
            timings: Arc::default(),
            maintenance: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            skills_gate: tokio::sync::Mutex::new(()),
            connectors: crate::connectors::Connectors::default(),
        });
        // A server's disk may not answer.
        let naming = daemon.clone();
        let naming = tokio::task::spawn_blocking(move || naming.name_projects());
        match tokio::time::timeout(NAMING, naming).await {
            Ok(named) => named??,
            Err(_) => tracing::warn!("a project's disk doesn't answer"),
        }
        for record in journal.sessions()? {
            if record.status == SessionStatus::Ended {
                continue;
            }
            let id = record.id.clone();
            match SessionHandle::reattach(journal.clone(), record).await {
                Ok(handle) => {
                    tracing::info!("reattached to session {id}");
                    daemon.insert(handle);
                }
                Err(err) => tracing::warn!("session {id} could not be reattached: {err:#}"),
            }
        }
        daemon.resume_step_runs();
        daemon.resume_image_runs();
        daemon.resume_approvals().await;
        daemon.start_history_tidy();
        Ok(daemon)
    }

    /// Every project with something going on goes by one path from here on:
    /// that of its run, card or session. What an earlier daemon kept by
    /// another path of it takes that one.
    fn name_projects(&self) -> Result<()> {
        let sessions = self.journal.sessions()?;
        let sessions = sessions
            .into_iter()
            .filter(|s| s.status != SessionStatus::Ended);
        let sessions: Vec<_> = sessions.filter_map(|s| Some((s.id, s.project?))).collect();
        let runs = self.state.step_runs_dir();
        let mut going = crate::quick::step_run::projects(&runs);
        going.extend(crate::quick::approved::projects(&runs));
        going.extend(sessions.iter().map(|(_, project)| project.clone()));
        for project in going {
            let _ = projects::normalize(&project);
        }
        for (id, project) in sessions {
            let name = projects::known(&project);
            if name != project {
                self.journal.set_session_project(&id, &name)?;
            }
        }
        for terminal in self.terminals.list() {
            if let Some(project) = &terminal.project
                && let Ok(name) = projects::normalize(project)
                && name != *project
                && let Err(err) = self.terminals.set_project(&terminal.id, &name)
            {
                tracing::warn!("{}: {err:#}", terminal.id);
            }
        }
        Ok(())
    }

    pub fn state(&self) -> &StateDir {
        &self.state
    }

    /// Stops managing every kernel but leaves them running, as happens when
    /// the daemon exits. Used for restarts and in tests.
    pub fn detach_all(&self) {
        self.step_runs.leave();
        self.approvals.leave();
        for session in self.sessions.lock().unwrap().values() {
            session.detach();
        }
    }

    /// Serves clients until `stop_daemon` asks it to stop.
    pub async fn serve(self: Arc<Self>, listener: UnixListener) -> std::io::Result<()> {
        // Conversations go to and from their projects while it serves.
        let daemon = Arc::downgrade(&self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(CHAT_SYNC).await;
                let Some(daemon) = daemon.upgrade() else {
                    return;
                };
                let _guard = daemon.lifecycle_gate.read().await;
                if daemon.maintenance.load(Ordering::Acquire) {
                    continue;
                }
                let syncing = daemon.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    chats::sync(&syncing.terminals, &syncing.homes, &syncing.machine);
                })
                .await;
            }
        });
        let (idle_limit, idle_check) = crate::terminal::idle::timing();
        let daemon = Arc::downgrade(&self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(idle_check).await;
                let Some(daemon) = daemon.upgrade() else {
                    return;
                };
                let _guard = daemon.lifecycle_gate.read().await;
                if !daemon.maintenance.load(Ordering::Acquire)
                    && !daemon.stopping.load(Ordering::Acquire)
                {
                    daemon.terminals.stop_idle(idle_limit).await;
                }
            }
        });
        loop {
            let (stream, _) = tokio::select! {
                accepted = listener.accept() => accepted?,
                _ = self.stop.notified() => return Ok(()),
            };
            let (reader, writer) = stream.into_split();
            tokio::spawn(self.clone().serve_connection(reader, writer));
        }
    }

    async fn call(
        self: &Arc<Self>,
        call: Call,
        project: Option<String>,
        map_transfers: Arc<cellmap_calls::MapTransfers>,
    ) -> Result<Value> {
        Ok(match call {
            Call::ResourceInventory => self.resource_inventory()?,
            Call::StopResources { force } => self.stop_resources(force).await?,
            Call::StorageInventory => self.storage_inventory()?,
            Call::CleanStorage { categories } => self.clean_storage(&categories).await?,
            Call::Footprint => serde_json::to_value(self.footprint().await?)?,
            Call::PlanUninstall { choice } => {
                serde_json::to_value(self.plan_uninstall(choice).await?)?
            }
            Call::RunUninstall { choice, app_pid } => {
                serde_json::to_value(self.run_uninstall(choice, app_pid).await?)?
            }
            Call::Ping => self.ping()?,
            Call::StopStepRun { project, run } => self.stop_step_run(&project, &run)?,
            Call::SeenStepRun { project, run } => self.seen_step_run(&project, &run)?,
            Call::ApprovedGuideRun { project } => self.approved_guide_run(&project).await?,
            Call::ListKernelspecs => {
                serde_json::to_value(crate::kernel::list_scoped(None, self.own_folder()).await)?
            }
            Call::ListProjectKernelspecs { path } => {
                let root = PathBuf::from(projects::normalize(&path)?);
                serde_json::to_value(
                    crate::kernel::list_scoped(Some(root), self.own_folder()).await,
                )?
            }
            Call::ListRWithoutIrkernel { project } => self.list_r_without_irkernel(project).await?,
            Call::InstallIrkernel {
                r,
                project,
                library,
            } => self.install_irkernel(r, project, library).await?,
            Call::ListRLibraries { r } => serde_json::to_value(
                blocking(move || crate::irkernel::libraries(Path::new(&r))).await?,
            )?,
            Call::QuickReadiness => self.quick_readiness().await?,
            Call::PlanPackages { change } => self.plan_packages(change).await?,
            Call::RunPackages { change } => self.run_packages(change).await?,
            Call::MissingPackages {
                path,
                kernel,
                session,
                project,
            } => serde_json::to_value(
                self.missing_packages(path, kernel, session, project)
                    .await?,
            )?,
            Call::MissingInError { session, error } => {
                serde_json::to_value(self.missing_in_error(&session, &error).await?)?
            }
            Call::MissingGuidePackages {
                project,
                session,
                packages,
            } => serde_json::to_value(
                self.missing_guide_packages(&project, session.as_deref(), packages)
                    .await?,
            )?,
            Call::ExplainInstallFailure { log } => {
                let folder = self.state.install_logs_dir();
                serde_json::to_value(
                    blocking(move || {
                        crate::quick::install_failure::explain(&folder, Path::new(&log))
                    })
                    .await?,
                )?
            }
            Call::ListEnvironments => self.list_environments().await?,
            Call::SearchPackages { env, query } => self.search_packages(env, query).await?,
            Call::EnvUpdates { env } => self.env_updates(env).await?,
            Call::PlanEnvAction { action } => self.plan_env_action(action).await?,
            Call::RunEnvAction { action } => self.run_env_action(action).await?,
            Call::ProjectPackageFiles { project } => self.project_package_files(project).await?,
            Call::PlanProjectFile { project, language } => {
                self.plan_project_file(project, language).await?
            }
            Call::WriteProjectFile { project, language } => {
                self.write_project_file(project, language).await?
            }
            Call::PlanProjectSetup { project, file } => {
                self.plan_project_setup(project, file).await?
            }
            Call::RunProjectSetup { project, file } => {
                self.run_project_setup(project, file).await?
            }
            Call::PlanRuntime { runtime } => self.plan_runtime(runtime).await?,
            Call::RunRuntime { runtime } => self.run_runtime(runtime).await?,
            Call::InstallPrefs => self.install_prefs().await?,
            Call::SetInstallPrefs { without_asking } => {
                self.set_install_prefs(without_asking).await?
            }
            Call::ListSources { check } => self.list_sources(check).await?,
            Call::SetSources { sources } => self.set_sources(sources).await?,
            Call::SetPreferredTool { language, tool } => {
                self.set_preferred_tool(language, tool).await?
            }
            Call::FinishInterrupted { id } => self.finish_interrupted(id).await?,
            Call::UndoInterrupted { id } => self.undo_interrupted(id).await?,
            Call::EnvActivation { env } => self.env_activation(env).await?,
            Call::SetEnvMode { mode } => self.set_env_mode(mode).await?,
            Call::PlanOwnSetup { setup } => self.plan_own_setup(setup).await?,
            Call::RunOwnSetup { setup } => self.run_own_setup(setup).await?,
            Call::RemoveOwnEnvironment => self.remove_own_environment().await?,
            Call::InstallDeveloperTools => {
                blocking(crate::quick::own::install_developer_tools).await?;
                Value::Null
            }
            Call::RemoveInstalled { items } => self.remove_installed(items).await?,
            Call::QuickInstallAgent { kind, command } => {
                self.quick_install_agent(kind, command).await?
            }
            Call::QuickAddIpykernel { prefix } => self.quick_add_ipykernel(prefix).await?,
            Call::QuickStart { tables, new_table } => self.quick_start(tables, new_table).await?,
            Call::QuickKeep {
                project,
                parent,
                name,
            } => self.quick_keep(project, parent, name).await?,
            Call::QuickDiscard { project } => self.quick_discard(project).await?,
            Call::QuickAddTables { project, tables } => {
                self.quick_add_tables(project, tables).await?
            }
            Call::QuickListArchive { path } => self.quick_list_archive(path).await?,
            Call::QuickOpenArchives {
                project,
                tables,
                archives,
                combine,
            } => {
                self.quick_open_archives(project, tables, archives, combine)
                    .await?
            }
            Call::QuickPackSize { project } => self.quick_pack_size(project).await?,
            Call::QuickPack { project, path } => self.quick_pack(project, path).await?,
            Call::QuickSaveFile {
                project,
                path,
                replace_mtime_ms,
            } => {
                let root = PathBuf::from(projects::normalize(&project)?);
                let path = files::resolve(&path)?;
                serde_json::to_value(
                    blocking(move || {
                        crate::quick::session_file::save(&root, &path, replace_mtime_ms)
                    })
                    .await?,
                )?
            }
            Call::QuickUnpack { path, fresh, kept } => self.quick_unpack(path, fresh, kept).await?,
            Call::QuickCard { project } => self.quick_card(project).await?,
            Call::QuickReadCells { path } => {
                let path = std::path::PathBuf::from(path);
                let rows = blocking(move || crate::quick::qpcr::table_cells(&path)).await?;
                serde_json::to_value(rows)?
            }
            Call::QuickRenameTable { project, from, to } => {
                let root = std::path::PathBuf::from(crate::projects::normalize(&project)?);
                blocking(move || crate::quick::folder::rename_table(&root, &from, &to)).await?;
                Value::Null
            }
            Call::SaveQuickCard { project, card } => self.save_quick_card(project, card).await?,
            Call::GuidedFigureDraw {
                session,
                project,
                step,
                request,
            } => {
                self.guided_figure_draw(session, project, step, request)
                    .await?
            }
            Call::GuidedFigureExport {
                session,
                project,
                step,
                figure,
                export,
            } => {
                self.guided_figure_export(session, project, step, figure, export)
                    .await?
            }
            Call::QuickFigureExport {
                session,
                project,
                request,
                export,
            } => {
                self.quick_figure_export(session, project, request, export)
                    .await?
            }
            Call::GuidedFigureKeep {
                project,
                step,
                request,
            } => self.guided_figure_keep(project, step, request).await?,
            Call::PlanScsaDownload { project } => self.plan_scsa_download(project).await?,
            Call::RunScsaDownload { project } => self.run_scsa_download(project).await?,
            Call::PathwayLibraries { project, organism } => {
                self.pathway_libraries(project, organism).await?
            }
            Call::PlanPathwayDownload { project, library } => {
                self.plan_pathway_download(project, library).await?
            }
            Call::RunPathwayDownload { project, library } => {
                self.run_pathway_download(project, library).await?
            }
            Call::FindReads {
                folder,
                single_cell,
            } => self.find_reads(folder, single_cell).await?,
            Call::ReadReadsSheet { path, single_cell } => {
                self.read_reads_sheet(path, single_cell).await?
            }
            Call::CreateReads {
                parent,
                name,
                language,
                selection,
            } => self.create_reads(parent, name, selection, language).await?,
            Call::SaveReads { project, selection } => self.save_reads(project, selection).await?,
            Call::PlanReads { project, options } => {
                self.plan_reads(project, Some(options), false).await?
            }
            Call::PlanReadsSmallerIndex { project, options } => {
                self.plan_reads(project, options, true).await?
            }
            Call::StartReads {
                project,
                review,
                allow_scheduler_node,
            } => {
                self.start_reads(project, review, allow_scheduler_node)
                    .await?
            }
            Call::ContinueReads { project } => self.continue_reads(project).await?,
            Call::ResolveReadsCheck {
                project,
                sample,
                decision,
            } => self.resolve_reads_check(project, sample, decision).await?,
            Call::LeaveOutFailedRead { project, sample } => {
                self.leave_out_failed_read(project, sample).await?
            }
            Call::ReadsState { project } => self.reads_state(project).await?,
            Call::ReadsStation { project, station } => self.reads_station(project, station).await?,
            Call::StopReads { project } => self.stop_reads(project).await?,
            Call::PlanCleanReads { project } => self.plan_clean_reads(project).await?,
            Call::CleanReads { project, review } => self.clean_reads(project, review).await?,
            Call::ReadQuality { project } => self.read_quality(project).await?,
            Call::ReadsNotices { after_ms } => self.reads_notices(after_ms).await?,
            Call::SuggestAtacGroups {
                samples,
                sample_sheet,
            } => {
                blocking(move || {
                    Ok(serde_json::to_value(
                        crate::quick::reads::atac_samples::suggest(
                            &samples,
                            sample_sheet.as_deref(),
                        )?,
                    )?)
                })
                .await?
            }
            Call::SuggestExperiments {
                samples,
                sample_sheet,
            } => {
                blocking(move || {
                    Ok(serde_json::to_value(
                        crate::quick::reads::experiments::suggest(
                            &samples,
                            sample_sheet.as_deref(),
                        ),
                    )?)
                })
                .await?
            }
            Call::ReadsExperiments { project } => self.reads_experiments(project).await?,
            Call::ReadsSimilarity { project } => self.reads_similarity(project).await?,
            Call::ExperimentPlans => self.experiment_plans().await?,
            Call::ExperimentPlanSamples { project, samples } => {
                self.experiment_plan_samples(project, samples).await?
            }
            Call::ExperimentPlanCopy {
                project,
                host,
                sheet_sha256,
            } => {
                self.experiment_plan_copy(project, host, sheet_sha256)
                    .await?
            }
            Call::IntoExperimentPlan {
                project,
                experiment,
                destination,
                sheet_sha256,
            } => {
                self.use_experiment_counts_in_plan(project, experiment, destination, sheet_sha256)
                    .await?
            }
            Call::MakeExperimentAnalyses {
                project,
                experiments,
            } => self.make_experiment_analyses(project, experiments).await?,
            Call::MoveExperimentSample {
                project,
                sample,
                to,
            } => self.move_experiment_sample(project, sample, to).await?,
            Call::RenameExperiment { project, from, to } => {
                self.rename_experiment(project, from, to).await?
            }
            Call::ReadAtacSheet { path } => {
                blocking(move || {
                    Ok(serde_json::to_value(
                        crate::quick::reads::find::read_atac_sheet(&path)?,
                    )?)
                })
                .await?
            }
            Call::ReadsEndsDiffer { samples } => {
                blocking(move || {
                    Ok(serde_json::to_value(
                        crate::quick::reads::chip_samples::ends_differ(&samples),
                    )?)
                })
                .await?
            }
            Call::SuggestChipReads {
                samples,
                sample_sheet,
                method,
                antibody,
            } => {
                blocking(move || {
                    Ok(serde_json::to_value(
                        crate::quick::reads::chip_samples::suggest(
                            &samples,
                            sample_sheet.as_deref(),
                            method,
                            antibody.as_deref(),
                        )?,
                    )?)
                })
                .await?
            }
            Call::CreateAtacReads {
                parent,
                name,
                selection,
                assignments,
                needs_confirmation,
                chip,
            } => {
                self.create_atac_reads(
                    parent,
                    name,
                    selection,
                    assignments,
                    needs_confirmation,
                    chip,
                )
                .await?
            }
            Call::SaveAtacReads {
                project,
                selection,
                assignments,
                chip,
            } => {
                self.save_atac_reads(project, selection, assignments, chip)
                    .await?
            }
            Call::PlanPipeline { project, options } => self.plan_pipeline(project, options).await?,
            Call::StartPipeline {
                project,
                review,
                allow_scheduler_node,
            } => {
                self.start_pipeline(project, review, allow_scheduler_node)
                    .await?
            }
            Call::ContinuePipeline { project } => self.continue_pipeline(project).await?,
            Call::ContinuePipelineWithoutGroupTracks { project } => {
                self.continue_pipeline_without_group_tracks(project).await?
            }
            Call::ContinuePipelineWithFragmentLength { project, sample } => {
                self.continue_pipeline_with_fragment_length(project, sample)
                    .await?
            }
            Call::FindPeaksBySampleSize { project } => {
                self.find_peaks_by_sample_size(project).await?
            }
            Call::PipelineState { project } => self.pipeline_state(project).await?,
            Call::PipelineStation { project, station } => {
                self.pipeline_station(project, station).await?
            }
            Call::StopPipeline { project } => self.stop_pipeline(project).await?,
            Call::LeaveOutPipelineSample { project, sample } => {
                self.leave_out_pipeline_sample(project, sample).await?
            }
            Call::PlanPipelineDelete { project, kind } => {
                self.plan_pipeline_delete(project, kind).await?
            }
            Call::DeletePipelineFiles { project, review } => {
                self.delete_pipeline_files(project, review).await?
            }
            Call::PipelineQuality { project } => self.pipeline_quality(project).await?,
            Call::AtacQuality { project } => self.atac_quality(project).await?,
            Call::UseReadsCounts { project, route } => {
                self.use_reads_counts(project, route).await?
            }
            Call::ReadsComparison { project } => self.reads_comparison(project).await?,
            Call::StartReadsCompare { project } => self.start_reads_compare(project).await?,
            Call::SetReadsCompareReport { project, on } => {
                self.set_reads_compare_report(project, on).await?
            }
            Call::PipelineWorkFolder => self.pipeline_work_folder().await?,
            Call::SetPipelineWorkFolder { folder } => self.set_pipeline_work_folder(folder).await?,
            call @ (Call::PlanImagingTools
            | Call::PlanImagingAddon { .. }
            | Call::PlanImageCellTools { .. }
            | Call::ImageToolsProgress
            | Call::SetImageCellMarkers { .. }
            | Call::FindImageCells { .. }
            | Call::TryOtherImageFields { .. }
            | Call::ReadImageOutlines { .. }
            | Call::ReadImageNucleusOutlines { .. }
            | Call::ReadImageCellDetails { .. }
            | Call::ReadImageFoundCells { .. }
            | Call::EditImageCells { .. }
            | Call::UndoImageCellFix { .. }
            | Call::UndoListedImageCellFix { .. }
            | Call::RefreshImageCheckPatches { .. }
            | Call::ImageCellProgress { .. }
            | Call::PlanImageComparison { .. }
            | Call::ConfirmImageCells { .. }
            | Call::ImageThresholds { .. }
            | Call::SaveImageThresholds { .. }
            | Call::ReadImageSampleShares { .. }
            | Call::SetImageAreaMarkers { .. }
            | Call::SaveImageRegions { .. }
            | Call::SaveImageVesselSquares { .. }
            | Call::ConfirmImageVesselSquares { .. }
            | Call::ReadImageVesselSquareCounts { .. }
            | Call::CalibrateImages { .. }
            | Call::SaveImageSingleStains { .. }
            | Call::ReadImageCalibrationTile { .. }
            | Call::ReadImageBleedScatter { .. }
            | Call::ReadImageBleedPreviewTile { .. }
            | Call::PlanImageAreas { .. }
            | Call::MeasureImageAreas { .. }
            | Call::ReadImageAreaOverlay { .. }
            | Call::PrepareImageTissue { .. }
            | Call::ReadImageTissuePreviewTile { .. }
            | Call::ReadImageAreaLineTile { .. }
            | Call::ReadImageAreaProgress { .. }
            | Call::ImportImageQuPath { .. }
            | Call::PlanImageQuPathImport { .. }
            | Call::ApplyImageQuPath { .. }
            | Call::UndoImageQuPathRegion { .. }
            | Call::ExportImageQuPath { .. }
            | Call::ExportImageQuPathFields { .. }
            | Call::PlanImageQuPathExport { .. }
            | Call::ExportImageQuPathInto { .. }
            | Call::CompareImageGroups { .. }
            | Call::PreviewImageSuperPlots { .. }
            | Call::ReportImageCells { .. }
            | Call::ReportImagePaper { .. }
            | Call::RunImagingTools { .. }
            | Call::RunImagingToolsFromFile { .. }
            | Call::DownloadImageToolsBundle { .. }
            | Call::ReceiveImageToolsBundle { .. }
            | Call::FindImages { .. }
            | Call::CreateImaging { .. }
            | Call::ReadImages { .. }
            | Call::SaveImages { .. }
            | Call::ChangeImagesFolder { .. }
            | Call::SaveImageChannels { .. }
            | Call::ReadImageSampleSheet { .. }
            | Call::SaveImageSamples { .. }
            | Call::CheckImages { .. }
            | Call::SaveImageQuality { .. }
            | Call::SetImageExclusion { .. }
            | Call::OpenImage { .. }
            | Call::ReadImageTile { .. }
            | Call::PlanImageDisplayPyramid { .. }
            | Call::PrepareImageDisplayPyramid { .. }
            | Call::ReadImagePixel { .. }
            | Call::ImageDisplayStorage { .. }
            | Call::DeleteImageDisplays { .. }) => self.image_call(call).await?,
            call @ (Call::FindQpcr { .. }
            | Call::CreateQpcr { .. }
            | Call::ReadQpcr { .. }
            | Call::AddQpcrExports { .. }
            | Call::SaveQpcrPlates { .. }
            | Call::SaveQpcrTargets { .. }
            | Call::SaveQpcrSamples { .. }
            | Call::SaveQpcrWells { .. }
            | Call::SaveQpcrReferences { .. }) => self.qpcr_call(call).await?,
            call @ (Call::FindBlots { .. }
            | Call::CreateBlots { .. }
            | Call::ReadBlots { .. }
            | Call::AddBlotPictures { .. }
            | Call::SaveBlots { .. }
            | Call::FindBlotLanes { .. }
            | Call::SaveBlotLanes { .. }
            | Call::SaveBlotSamples { .. }
            | Call::MeasureBlotBands { .. }
            | Call::ReadBlotProfile { .. }
            | Call::SaveBlotNormalise { .. }
            | Call::MakeBlotFigure { .. }
            | Call::PreviewBlotFigure { .. }) => self.blot_call(call).await?,
            Call::PlanPipelineTools => self.plan_pipeline_tools().await?,
            Call::RunPipelineTools { review } => self.run_pipeline_tools(review).await?,
            Call::PipelineStorage => self.pipeline_storage().await?,
            Call::RemovePipelineStorage { item } => self.remove_pipeline_storage(item).await?,
            Call::PlanReadsTools => self.plan_reads_tools(false).await?,
            Call::PlanCellReadsTools => self.plan_reads_tools(true).await?,
            Call::RunReadsTools { review } => self.run_reads_tools(review).await?,
            Call::ListReadsReferences => self.list_reads_references().await?,
            Call::SetReadsReferenceFolder { folder } => {
                self.set_reads_reference_folder(folder).await?
            }
            Call::RemoveReadsReference { reference } => {
                self.remove_reads_reference(reference).await?
            }
            Call::RemoveReadsBarcodeList { folder, kit } => {
                let record = self.install_record();
                let list = blocking(move || {
                    crate::quick::reads::reference::remove_barcode_list(&record, &folder, kit)
                })
                .await?;
                self.with_reads_usage(list).await?
            }
            Call::ListReadsOrganisms => {
                serde_json::to_value(crate::quick::reads::reference::organisms())?
            }
            Call::CheckReadsReference {
                reference,
                single_cell,
            } => self.check_reads_reference(reference, single_cell).await?,
            Call::ReadsReferenceSend { project, pipeline } => {
                self.reads_reference_send(project, pipeline).await?
            }
            Call::PlanReadsReferenceFetch {
                reference,
                barcode_kits,
                source_files,
            } => {
                self.plan_reads_reference_fetch(transfer::Download {
                    reference,
                    barcode_kits,
                    source_files,
                })
                .await?
            }
            Call::FetchReadsReference {
                reference,
                barcode_kits,
                source_files,
            } => {
                self.fetch_reads_reference(transfer::Download {
                    reference,
                    barcode_kits,
                    source_files,
                })
                .await?
            }
            Call::ReadReadsReferenceChunk {
                reference,
                file,
                offset,
            } => {
                self.read_reads_reference_chunk(reference, file, offset)
                    .await?
            }
            Call::ReceiveReadsReferenceChunk {
                project,
                reference,
                file,
                chunk,
                pipeline,
            } => {
                self.receive_reads_reference_chunk(project, reference, file, chunk, pipeline)
                    .await?
            }
            Call::GuidedCreate {
                language,
                kind,
                parent,
                name,
                inputs,
                sheet,
            } => {
                self.guided_create(kind, language, parent, name, inputs, sheet)
                    .await?
            }
            Call::GuidedCreatePlan { kind, parent, name } => {
                self.guided_create_plan(kind, parent, name).await?
            }
            Call::GuidedDesignAdvice { answers } => {
                serde_json::to_value(crate::quick::design::advise(&answers))?
            }
            Call::GuidedDesignSave { project, answers } => {
                self.guided_design_save(project, answers).await?
            }
            Call::GuidedDesignSheet { project } => self.guided_design_sheet(project).await?,
            Call::GuidedPlanReads { project, selection } => {
                self.guided_plan_reads(project, selection).await?
            }
            Call::GuidedPlanCounts { project, counts } => {
                self.guided_plan_counts(project, counts).await?
            }
            Call::GuidedContinuePlan {
                kind,
                parent,
                name,
                design,
                step,
                files,
                selection,
            } => {
                self.guided_continue_plan(kind, parent, name, *design, step, files, selection)
                    .await?
            }
            Call::GuidedDesignContinued { project, continued } => {
                self.guided_design_continued(project, continued).await?
            }
            Call::GeoLookup { query } => self.geo_lookup(query).await?,
            Call::GeoPreviewAuthors {
                accession,
                choice,
                task,
            } => self.geo_preview_authors(accession, choice, task).await?,
            Call::GeoSuggestAuthorMatches {
                agent,
                columns,
                samples,
            } => {
                self.geo_suggest_author_matches(agent, columns, samples)
                    .await?
            }
            Call::GuidedCreateGeo {
                language,
                accession,
                parent,
                name,
                samples,
                group,
                also_use,
                combine,
                task,
                source,
            } => {
                self.guided_create_geo(
                    crate::quick::geo::Create {
                        language,
                        accession,
                        parent,
                        name,
                        samples,
                        group,
                        also_use,
                        combine,
                        source,
                    },
                    task,
                )
                .await?
            }
            Call::GeoProgress { task } => serde_json::to_value(crate::quick::geo::progress(&task))?,
            Call::CancelGeo { task } => serde_json::to_value(crate::quick::geo::cancel(&task))?,
            Call::GuidedStartAgain { project, language } => {
                self.guided_start_again(project, language).await?
            }
            Call::GuidedRead { project } => self.guided_read(project).await?,
            Call::GuideSuggestions { project } => self.guide_suggestions(project).await?,
            Call::GuideNotebookRead { project, file } => {
                self.guide_notebook_read(project, file).await?
            }
            Call::GuideNotebookRefresh { project, file } => {
                let root = PathBuf::from(projects::normalize(&project)?);
                blocking(move || crate::quick::guide_work::refresh_notebook(&root, &file)).await?;
                Value::Null
            }
            Call::GuideReportFigures { project } => {
                let root = PathBuf::from(projects::normalize(&project)?);
                serde_json::to_value(
                    blocking(move || crate::quick::guide_work::report_figures(&root)).await?,
                )?
            }
            Call::GuideReportAdd {
                project,
                notebook,
                caption,
                code,
                png,
            } => {
                let root = PathBuf::from(projects::normalize(&project)?);
                blocking(move || {
                    crate::quick::guide_work::add_figure(&root, &notebook, &caption, code, &png)
                })
                .await?;
                Value::Null
            }
            Call::GuideReportRemove { project, file } => {
                let root = PathBuf::from(projects::normalize(&project)?);
                blocking(move || crate::quick::guide_work::remove_figure(&root, &file)).await?;
                Value::Null
            }
            Call::GuideRunAnswer {
                id,
                conversation,
                result,
            } => json!(self.guide_run_answer(id, conversation, result).await?),
            Call::GuideSuggestionSet { project, id, state } => {
                self.guide_suggestion_set(project, id, state).await?
            }
            Call::NotesSummary { project } => self.notes_summary(project).await?,
            Call::NotesAdd {
                project,
                key,
                section,
                agent,
                conversation,
            } => {
                self.notes_add(project, key, section, agent, conversation)
                    .await?
            }
            Call::NotesDismiss { project, key } => self.notes_dismiss(project, key).await?,
            Call::GuidedPythonReadiness { kernel, project } => {
                self.guided_python_readiness(kernel, project).await?
            }
            Call::GuidedInputs { project } => self.guided_inputs(project).await?,
            Call::GuidedLocate {
                project,
                file,
                replacement,
            } => self.guided_locate(project, file, replacement).await?,
            Call::GuidedSave { project, analysis } => self.guided_save(project, *analysis).await?,
            Call::GuidedReport { project, render } => self.guided_report(project, render).await?,
            Call::StartSession {
                kernel,
                cwd,
                project,
            } => self.start_session(kernel, cwd, project, false).await?,
            Call::ListSessions => {
                let infos = self
                    .journal
                    .sessions()?
                    .iter()
                    .map(|r| self.journal.session_info(r))
                    .collect::<Result<Vec<_>, _>>()?;
                serde_json::to_value(infos)?
            }
            Call::Complete {
                session,
                code,
                cursor_pos,
            } => serde_json::to_value(self.live(&session)?.complete(code, cursor_pos).await?)?,
            Call::Inspect {
                session,
                code,
                cursor_pos,
            } => serde_json::to_value(self.live(&session)?.inspect(code, cursor_pos).await?)?,
            Call::IsComplete {
                session,
                code,
                checked,
            } => serde_json::to_value(self.live(&session)?.is_complete(code, checked).await)?,
            Call::LspStart { .. } | Call::LspSend { .. } | Call::LspStop { .. } => {
                bail!("language server subscriptions require a client connection")
            }
            Call::Execute {
                session,
                code,
                cell,
                quiet,
                by,
                quarto_text,
                chunk_lines,
            } => {
                let document = sidecar::QuartoRun {
                    text: quarto_text,
                    lines: chunk_lines,
                };
                serde_json::to_value(
                    self.live(&session)?
                        .execute(code, cell, quiet, by, Some(document))
                        .await?,
                )?
            }
            Call::SessionPlots { session, limit } => {
                let journal = self.journal.clone();
                let limit = limit.unwrap_or(PLOTS).min(MAX_PLOTS);
                serde_json::to_value(
                    blocking(move || Ok(outputs::session_plots(&journal, &session, limit)?))
                        .await?,
                )?
            }
            Call::SessionPages { session, limit } => {
                let journal = self.journal.clone();
                let limit = limit.unwrap_or(PAGES).min(MAX_PAGES);
                serde_json::to_value(
                    blocking(move || Ok(outputs::session_pages(&journal, &session, limit)?))
                        .await?,
                )?
            }
            Call::PreviewDocument { path, project } => self.preview_document(path, project).await?,
            Call::ServePage { path } => {
                let path = files::resolve(&path)?;
                serde_json::to_value(self.pages.serve(&path).await?)?
            }
            Call::ServeHtml { html, blob } => self.serve_html(html, blob).await?,
            Call::OpenTunnel { .. } | Call::TunnelWrite { .. } | Call::CloseTunnel { .. } => {
                bail!("tunnels are handled by the connection")
            }
            Call::SessionRuns { session, limit } => {
                let journal = self.journal.clone();
                let limit = limit.unwrap_or(CONSOLE_RUNS).min(MAX_CONSOLE_RUNS);
                serde_json::to_value(
                    blocking(move || Ok(outputs::session_runs(&journal, &session, limit)?)).await?,
                )?
            }
            Call::CellmapDescribe { session, path } => {
                self.cellmap(
                    &map_transfers,
                    &session,
                    &path,
                    crate::cellmap::Read::Describe,
                )
                .await?
            }
            Call::CellmapPoints {
                session,
                path,
                embedding,
                components,
                beside,
            } => {
                self.cellmap(
                    &map_transfers,
                    &session,
                    &path,
                    crate::cellmap::Read::Points {
                        embedding: &embedding,
                        components,
                        beside: beside.as_ref(),
                    },
                )
                .await?
            }
            Call::CellmapValues {
                session,
                path,
                source,
                place,
            } => {
                use sandhill_proto::CellMapSource::{Column, Gene};
                let place = place.as_ref();
                let read = match &source {
                    Column { name } => crate::cellmap::Read::Column { name, place },
                    Gene { name, nth, matrix } => crate::cellmap::Read::Gene {
                        name,
                        nth: *nth,
                        matrix,
                        place,
                    },
                };
                self.cellmap(&map_transfers, &session, &path, read).await?
            }
            Call::CellmapGenes {
                session,
                path,
                matrix,
            } => {
                self.cellmap(
                    &map_transfers,
                    &session,
                    &path,
                    crate::cellmap::Read::Genes(&matrix),
                )
                .await?
            }
            Call::CellmapNames {
                session,
                path,
                place,
            } => {
                let read = crate::cellmap::Read::Names {
                    place: place.as_ref(),
                };
                self.cellmap(&map_transfers, &session, &path, read).await?
            }
            Call::CellmapSend {
                session,
                path,
                place,
                positions,
                names,
                send,
            } => {
                let seen = (positions.as_str(), names.as_str());
                serde_json::to_value(self.send_cells(&session, &path, &place, seen, send).await?)?
            }
            Call::CellmapRead { transfer, offset } => {
                blocking(move || {
                    Ok(serde_json::to_value(
                        map_transfers.read(&transfer, offset)?,
                    )?)
                })
                .await?
            }
            Call::CellmapRelease { transfer } => {
                map_transfers.release(&transfer);
                Value::Null
            }
            Call::ListVariables { session, path } => self.list_variables(session, path).await?,
            Call::FindVariables {
                session,
                query,
                root,
            } => self.find_variables(session, query, root).await?,
            Call::DeleteVariables { session, names } => {
                if !names.is_empty() {
                    self.quietly(&session, "delete variables", |language| {
                        variables::delete_code(language, &names)
                    })
                    .await?;
                }
                Value::Null
            }
            Call::TableRows {
                session,
                path,
                offset,
                limit,
                sort,
                filters,
                search,
                columns,
                column_offset,
                column_limit,
                cells_only,
            } => {
                self.table_rows(
                    session,
                    path,
                    offset,
                    limit,
                    sort,
                    filters,
                    search,
                    columns,
                    column_offset,
                    column_limit,
                    cells_only,
                )
                .await?
            }
            Call::TableCopy {
                session,
                path,
                sort,
                filters,
                search,
                offset,
                limit,
                columns,
                titles,
                labels,
            } => {
                self.table_copy(
                    session, path, sort, filters, search, offset, limit, columns, titles, labels,
                )
                .await?
            }
            Call::TableSummary {
                session,
                path,
                filters,
                search,
                column_offset,
                column_limit,
            } => {
                self.table_summary(session, path, filters, search, column_offset, column_limit)
                    .await?
            }
            Call::HelpTopics {
                session,
                query,
                package,
                limit,
            } => self.help_topics(session, query, package, limit).await?,
            Call::HelpPage {
                session,
                topic,
                package,
            } => self.help_page(session, topic, package).await?,
            Call::HelpSource {
                session,
                topic,
                package,
            } => self.help_source(session, topic, package).await?,
            Call::ListPackages { session } => self.list_packages(session).await?,
            Call::PackageUpdates { session } => self.package_updates(session).await?,
            Call::SuggestCell {
                agent,
                cwd,
                language,
                cells,
                output,
            } => {
                self.suggest_cell(agent, cwd, language, cells, output)
                    .await?
            }
            Call::GitStatus { path } => serde_json::to_value(crate::git::status(&path).await?)?,
            Call::GitLog { path, skip, limit } => {
                serde_json::to_value(crate::git::log(&path, skip, limit).await?)?
            }
            Call::GitShow { path, sha } => {
                serde_json::to_value(crate::git::show(&path, &sha).await?)?
            }
            Call::GitOwnCommits { path } => {
                serde_json::to_value(crate::git::own_commits(&path).await?)?
            }
            Call::GitDiff {
                path,
                file,
                staged,
                sha,
            } => {
                serde_json::to_value(crate::git::diff(&path, &file, staged, sha.as_deref()).await?)?
            }
            Call::GitRun { path, action } => {
                serde_json::to_value(crate::git::run_action(&path, action).await?)?
            }
            Call::GitCredential { token, prompt } => self.git_credential(&token, prompt).await?,
            Call::GitWriteMessage { path, agent } => {
                serde_json::to_value(crate::git::write_message(&path, agent.as_deref()).await?)?
            }
            Call::RedrawPlot {
                session,
                run,
                image,
                index,
                file: _,
                format: _,
                width,
                height,
                dpi,
                rasterize: _,
                show,
            } if show => {
                self.redraw_plot_shown(session, run, image, index, width, height, dpi)
                    .await?
            }
            Call::RedrawPlot {
                session,
                run,
                image,
                index,
                file,
                format,
                width,
                height,
                dpi,
                rasterize,
                show: _,
            } => {
                self.redraw_plot_saved(
                    session, run, image, index, file, format, width, height, dpi, rasterize,
                )
                .await?
            }
            Call::TableExport {
                session,
                path,
                sort,
                filters,
                search,
                file,
            } => {
                self.table_export(
                    session,
                    path,
                    sort,
                    filters,
                    search,
                    table_calls::ExportFile::Direct(file),
                )
                .await?
            }
            Call::TableExportFile {
                session,
                path,
                sort,
                filters,
                search,
                file,
                replace_mtime_ms,
            } => {
                self.table_export(
                    session,
                    path,
                    sort,
                    filters,
                    search,
                    table_calls::ExportFile::Chosen {
                        file,
                        replace_mtime_ms,
                    },
                )
                .await?
            }
            Call::Interrupt { session } => {
                // A Guide step's request ends itself, wherever it is.
                if !self.step_stops.ask(&session) {
                    self.live(&session)?.interrupt().await?;
                }
                Value::Null
            }
            Call::Input { session, value } => {
                self.live(&session)?.input(value).await?;
                Value::Null
            }
            Call::Shutdown { session } => {
                let handle = self.live(&session)?;
                handle.shutdown().await?;
                self.sessions.lock().unwrap().remove(&session);
                Value::Null
            }
            Call::ForceStop { session } => {
                self.force_stop_session(&session).await?;
                Value::Null
            }
            Call::History {
                session,
                since_seq,
                limit,
            } => {
                let limit = limit.unwrap_or(HISTORY_LIMIT).min(HISTORY_LIMIT);
                let events = self.journal.events_since(&session, since_seq, limit)?;
                let next_seq = events.last().map_or(since_seq, |e| e.seq);
                serde_json::to_value(HistoryPage { events, next_seq })?
            }
            Call::GetBlob { hash, near } => self.get_blob(hash, near)?,
            Call::ReadFile { path } => {
                serde_json::to_value(blocking(move || files::read_text(&path)).await?)?
            }
            Call::ReadNotebook { path } => self.read_notebook(path).await?,
            Call::ReadDocument { path, max_bytes } => {
                self.read_document(path, max_bytes, project).await?
            }
            Call::FileVersions { path } => self.file_versions(path, project).await?,
            Call::FileVersion { path, id } => self.file_version(path, project, id).await?,
            Call::SetFileHistoryLimits {
                days,
                per_file,
                file_mb,
                total_mb,
            } => {
                self.set_file_history_limits(sandhill_proto::FileHistoryLimits {
                    days,
                    per_file,
                    file_mb,
                    total_mb,
                })
                .await?
            }
            Call::WriteNotebook {
                path,
                text,
                expected_mtime_ms,
            } => {
                self.write_notebook(path, text, expected_mtime_ms, None, project)
                    .await?
            }
            Call::WriteFile {
                path,
                text,
                expected_mtime_ms,
                base64,
                create,
            } => {
                use document_calls::FileSave;
                let save = if create {
                    FileSave::Create
                } else {
                    FileSave::Replace { original: None }
                };
                self.write_file(path, text, expected_mtime_ms, base64, save, project)
                    .await?
            }
            Call::WriteLinkedFile {
                path,
                original,
                text,
                expected_mtime_ms,
                format,
            } => {
                use sandhill_proto::LinkedFileFormat;
                let expected_mtime_ms = Some(expected_mtime_ms);
                match format {
                    LinkedFileFormat::Notebook => {
                        self.write_notebook(path, text, expected_mtime_ms, Some(original), project)
                            .await?
                    }
                    LinkedFileFormat::Text | LinkedFileFormat::Base64 => {
                        self.write_file(
                            path,
                            text,
                            expected_mtime_ms,
                            format == LinkedFileFormat::Base64,
                            document_calls::FileSave::Replace {
                                original: Some(original),
                            },
                            project,
                        )
                        .await?
                    }
                }
            }
            Call::ListDir { path, sizes, marks } => {
                serde_json::to_value(blocking(move || files::list_dir(&path, sizes, marks)).await?)?
            }
            Call::MakeDir { path } => {
                serde_json::to_value(blocking(move || fileops::make_dir(&path)).await?)?
            }
            Call::MovePath { from, to } => {
                serde_json::to_value(blocking(move || fileops::move_path(&from, &to)).await?)?
            }
            Call::CopyPath { from, to } => {
                serde_json::to_value(blocking(move || fileops::copy_path(&from, &to)).await?)?
            }
            Call::SaveFileCopy {
                from,
                to,
                replace_mtime_ms,
            } => serde_json::to_value(
                blocking(move || files::save_file_copy(&from, &to, replace_mtime_ms)).await?,
            )?,
            Call::DeletePath { path, trash } => {
                serde_json::to_value(blocking(move || fileops::delete_path(&path, trash)).await?)?
            }
            Call::CompressPath { path, format, task } => serde_json::to_value(
                blocking(move || crate::archives::compress(&path, format, task)).await?,
            )?,
            Call::ExtractPath { path, task } => serde_json::to_value(
                blocking(move || crate::archives::extract(&path, task)).await?,
            )?,
            Call::ArchiveProgress { task } => {
                serde_json::to_value(crate::archives::progress(&task))?
            }
            Call::CancelArchive { task } => serde_json::to_value(crate::archives::cancel(&task))?,
            Call::ListFiles { path, limit } => {
                let limit = limit.map_or(fileops::LIST_FILES, |l| l as usize);
                serde_json::to_value(blocking(move || fileops::list_files(&path, limit)).await?)?
            }
            Call::ReadBytes {
                path,
                offset,
                limit,
            } => serde_json::to_value(
                blocking(move || fileops::read_bytes(&path, offset, limit)).await?,
            )?,
            Call::SignalRead {
                tracks,
                chromosome,
                start,
                end,
                columns,
            } => serde_json::to_value(
                blocking(move || crate::signal::read(&tracks, &chromosome, start, end, columns))
                    .await?,
            )?,
            Call::SignalDescribe { project } => serde_json::to_value(
                blocking(move || crate::signal::describe(Path::new(&project))).await?,
            )?,
            Call::SignalGenes {
                project,
                chromosome,
                start,
                end,
                coding_only,
            } => serde_json::to_value(
                blocking(move || {
                    crate::signal::kept::genes_in(
                        Path::new(&project),
                        &chromosome,
                        start,
                        end,
                        coding_only,
                    )
                })
                .await?,
            )?,
            Call::SignalFindGene { project, text } => serde_json::to_value(
                blocking(move || crate::signal::kept::find(Path::new(&project), &text)).await?,
            )?,
            Call::SignalRegions {
                path,
                chromosome,
                start,
                end,
                columns,
            } => serde_json::to_value(
                blocking(move || {
                    crate::signal::regions::window(
                        Path::new(&path),
                        &chromosome,
                        start,
                        end,
                        columns,
                    )
                })
                .await?,
            )?,
            Call::SignalChanged {
                project,
                filter,
                order,
                offset,
                limit,
                find,
            } => serde_json::to_value(
                blocking(move || {
                    crate::signal::changed::page(
                        Path::new(&project),
                        filter,
                        order,
                        offset,
                        limit,
                        find.as_deref(),
                    )
                })
                .await?,
            )?,
            Call::SignalChangedIn {
                project,
                chromosome,
                start,
                end,
                columns,
            } => serde_json::to_value(
                blocking(move || {
                    crate::signal::changed::in_window(
                        Path::new(&project),
                        &chromosome,
                        start,
                        end,
                        columns,
                    )
                })
                .await?,
            )?,
            Call::SignalChangedNear {
                project,
                gene,
                chromosome,
                start,
                end,
            } => serde_json::to_value(
                blocking(move || {
                    crate::signal::changed::near_gene(
                        Path::new(&project),
                        &gene,
                        &chromosome,
                        start,
                        end,
                    )
                })
                .await?,
            )?,
            Call::SignalCopy { project, write } => serde_json::to_value(
                blocking(move || crate::signal::copy::list(Path::new(&project), write)).await?,
            )?,
            Call::DescribeH5ad { path } => {
                crate::h5ad::describe(&self.options.executable, path).await?
            }
            Call::FileOutputs { file } => self.file_outputs(file).await?,
            Call::ClearCellOutputs { file, cell_ids } => {
                self.clear_cell_outputs(file, cell_ids).await?
            }
            Call::MoveCellOutputs { file, moves, saved } => {
                self.move_cell_outputs(file, moves, saved).await?
            }
            Call::LetGoCellOutputs { file, cell_ids } => {
                self.let_go_cell_outputs(file, cell_ids).await?
            }
            Call::OpenProject { path } => {
                self.settle_place(&projects::normalize(&path)?).await;
                let journal = self.journal.clone();
                let mine = self.stage_name("");
                let daemon = self.clone();
                let open = move || {
                    let info = projects::open(&journal, &path)?;
                    let root = Path::new(&info.path);
                    crate::quick::staged::opened(root, &mine);
                    // A run from before an update still writes where it goes.
                    if !daemon.step_run_unsettled(&info.path)
                        && root.join(sandhill_proto::GUIDED_RECORD).is_file()
                        && let Err(err) = crate::quick::mixed::opened(root)
                    {
                        tracing::warn!("{}: {err:#}", info.path);
                    }
                    Ok(info)
                };
                let info = blocking(open).await?;
                self.opened.lock().unwrap().insert(info.path.clone());
                chats::adopt(&self.terminals, Path::new(&info.path));
                serde_json::to_value(info)?
            }
            Call::ListRecentProjects => {
                let journal = self.journal.clone();
                // Sessions not kept live in Sandhill's own storage; they
                // aren't the user's projects.
                let explore = self.state.root().join("explore");
                let real = std::fs::canonicalize(&explore).unwrap_or_else(|_| explore.clone());
                let mut recent = blocking(move || projects::recent(&journal)).await?;
                recent.retain(|p| {
                    let path = Path::new(&p.path);
                    !path.starts_with(&explore) && !path.starts_with(&real)
                });
                serde_json::to_value(recent)?
            }
            Call::SaveProjectState { path, state } => {
                let journal = self.journal.clone();
                blocking(move || {
                    Ok(journal.save_project_state(&projects::normalize(&path)?, &state)?)
                })
                .await?;
                Value::Null
            }
            Call::GetProjectSettings { path } => {
                let root = PathBuf::from(projects::normalize(&path)?);
                let own = self.own_folder();
                serde_json::to_value(
                    blocking(move || Ok(projects::setup_scoped(&root, own))).await?,
                )?
            }
            Call::SaveProjectSettings { path, settings } => {
                self.save_project_settings(path, settings).await?
            }
            Call::ForgetProject { path } => {
                let journal = self.journal.clone();
                blocking(move || Ok(journal.forget_project(&projects::normalize(&path)?)?)).await?;
                Value::Null
            }
            Call::TrustFolder { path } => {
                let journal = self.journal.clone();
                blocking(move || projects::trust::trust(&journal, &path)).await?;
                Value::Null
            }
            Call::UntrustFolder { path } => {
                let journal = self.journal.clone();
                blocking(move || projects::trust::untrust(&journal, &path)).await?;
                Value::Null
            }
            Call::ListTrustedFolders => {
                let journal = self.journal.clone();
                serde_json::to_value(blocking(move || projects::trust::list(&journal)).await?)?
            }
            Call::UsageStats {
                days,
                tz_offset_minutes,
            } => {
                let root = self.state.root().to_path_buf();
                serde_json::to_value(
                    blocking(move || Ok(crate::usage::stats(&root, days, tz_offset_minutes)))
                        .await?,
                )?
            }
            // A preview only reads the index and writes its own incoming
            // folder, so a slow download doesn't hold up agents' get_skill.
            call @ Call::PreviewSkills { .. } => {
                crate::skills::call(self.state.root(), call).await?
            }
            call @ (Call::ListSkills
            | Call::InstallSkills { .. }
            | Call::SetSkillEnabled { .. }
            | Call::RemoveSkill { .. }
            | Call::ExportSkill { .. }
            | Call::GetSkill { .. }) => {
                let _gate = self.skills_gate.lock().await;
                crate::skills::call(self.state.root(), call).await?
            }
            call @ (Call::ListConnectors
            | Call::AddConnector { .. }
            | Call::BeginConnectorSignIn { .. }
            | Call::FinishConnectorSignIn { .. }
            | Call::SetConnectorEnabled { .. }
            | Call::RemoveConnector { .. }
            | Call::TestConnector { .. }
            | Call::ExportConnector { .. }
            | Call::ConnectorTools { .. }
            | Call::CallConnector { .. }) => self.connectors.call(self.state.root(), call).await?,
            Call::SystemStats { path } => self.system_stats(path).await?,
            Call::ReadLog { bytes } => self.read_log(bytes).await?,
            Call::Timings { after } => serde_json::to_value(self.timings.after(after))?,
            Call::PrepareAttach { build } => self.prepare_attach(&build)?,
            Call::StopDaemon => {
                tracing::info!("daemon shutdown accepted; waiting for reply flush");
                self.stopping.store(true, Ordering::Release);
                Value::Null
            }
            Call::StatFiles { paths } => {
                serde_json::to_value(blocking(move || Ok(files::stat(&paths))).await?)?
            }
            Call::ListAgents => serde_json::to_value(crate::agents::list().await)?,
            Call::AgentModels { kind } => crate::agents::models(&kind).await?,
            Call::AgentCommands { kind, cwd } => serde_json::to_value(
                crate::agent_commands::list(&kind, &cwd, self.state.root()).await,
            )?,
            Call::AgentAccounts => self.agent_accounts(None, false).await?,
            Call::AgentAccountsQuery { kinds, force } => {
                self.agent_accounts(Some(&kinds), force).await?
            }
            Call::ListAgentAccounts { refresh, ids } => serde_json::to_value(
                crate::accounts::Registry::from_env()
                    .list(refresh, ids.as_deref())
                    .await?,
            )?,
            Call::AddAgentAccount { kind, name } => serde_json::to_value(
                crate::accounts::Registry::from_env()
                    .with_state(self.state.root())
                    .add(&kind, &name)?,
            )?,
            Call::RenameAgentAccount { id, name } => {
                serde_json::to_value(crate::accounts::Registry::from_env().rename(&id, &name)?)?
            }
            Call::RemoveAgentAccount { id } => {
                crate::accounts::Registry::from_env().remove(&id, &self.terminals.list())?;
                Value::Null
            }
            Call::SignInAgentAccount { id, cols, rows } => {
                self.sign_in_agent_account(id, cols, rows).await?
            }
            Call::CheckAgentAccounts { ids } => serde_json::to_value(
                crate::accounts::Registry::from_env()
                    .check(ids.as_deref())
                    .await?,
            )?,
            Call::StartAgentSignIn { id, code } => serde_json::to_value(
                crate::accounts::Registry::from_env()
                    .start_sign_in(&id, code)
                    .await?,
            )?,
            Call::AgentSignInState { login, wait_ms } => serde_json::to_value(
                crate::sign_in::state(
                    &login,
                    std::time::Duration::from_millis(wait_ms.unwrap_or(0)),
                )
                .await,
            )?,
            Call::CancelAgentSignIn { login } => {
                crate::sign_in::cancel(&login);
                Value::Null
            }
            Call::UseAgentReset { id, credit } => {
                crate::accounts::Registry::from_env()
                    .use_reset(&id, credit.as_deref())
                    .await?
            }
            Call::StartTerminal {
                kind,
                cwd,
                project,
                cols,
                rows,
                options,
                prompt,
            } => {
                self.start_terminal(kind, cwd, project, cols, rows, options, prompt)
                    .await?
            }
            Call::StartJob { job, cwd, project } => self.start_job(job, cwd, project).await?,
            Call::StopTerminal { terminal } => {
                self.approved_job_stops(&terminal).await;
                self.image_run_stops(&terminal);
                self.terminals.stop(&terminal).await?;
                Value::Null
            }
            Call::RestartTerminal {
                terminal,
                options: _,
                cols: _,
                rows: _,
                prompt: _,
            } if self
                .terminals
                .info(&terminal)
                .is_ok_and(|t| t.kind == TERMINAL_JOB) =>
            {
                self.restart_terminal_job(terminal).await?
            }
            Call::RestartTerminal {
                terminal,
                options,
                cols,
                rows,
                prompt,
            } => {
                self.restart_terminal_agent(terminal, options, cols, rows, prompt)
                    .await?
            }
            Call::RenameTerminal { terminal, name } => {
                serde_json::to_value(self.terminals.rename(&terminal, name.as_deref())?)?
            }
            Call::ListTerminals => {
                let opened: Vec<String> = self.opened.lock().unwrap().iter().cloned().collect();
                for project in opened {
                    chats::adopt(&self.terminals, Path::new(&project));
                }
                serde_json::to_value(self.terminals.list())?
            }
            Call::TerminalInput { terminal, data } => {
                self.terminals
                    .send(&terminal, ToHost::Input { data })
                    .await?;
                Value::Null
            }
            Call::AnswerTerminal {
                terminal,
                id,
                answer,
            } => {
                self.terminals.answer(&terminal, &id, answer).await?;
                Value::Null
            }
            Call::TellTerminal { terminal, command } => {
                self.terminals
                    .send(&terminal, ToHost::Command { command })
                    .await?;
                Value::Null
            }
            Call::ResizeTerminal {
                terminal,
                cols,
                rows,
            } => {
                self.terminals
                    .send(&terminal, ToHost::Resize { cols, rows })
                    .await?;
                Value::Null
            }
            Call::CloseTerminal { terminal } => {
                let info = self.terminals.info(&terminal)?;
                // A removed Codex conversation, or a version of one, leaves
                // Codex's lists too (Q1526): its thread, read before the
                // conversation's folder goes, is archived after.
                let thread = (info.kind == crate::agents::CODEX)
                    .then(|| self.terminals.agent_report(&terminal))
                    .flatten()
                    .and_then(|report| {
                        report["thread"]
                            .as_str()
                            .filter(|thread| !thread.is_empty())
                            .map(str::to_owned)
                    });
                self.terminals.close(&terminal).await?;
                if let Some(project) = &info.project {
                    chats::forget(Path::new(project), &terminal, &self.machine)?;
                }
                if let Some(thread) = thread {
                    tokio::spawn(crate::terminal::codex::archive_removed(
                        thread,
                        info.options.account.clone(),
                    ));
                }
                Value::Null
            }
            Call::GetFocus { project } => {
                serde_json::to_value(self.windows.focus(&projects::normalize(&project)?))?
            }
            Call::AddCell {
                file,
                code,
                language,
                after,
                run,
                project,
                by,
            } => {
                self.add_cell(file, code, language, after, run, project, by)
                    .await?
            }
            Call::EditCell {
                file,
                cell_id,
                code,
                run,
                project,
                by,
            } => {
                self.edit_cell(file, cell_id, code, run, project, by)
                    .await?
            }
            Call::DeleteCell {
                file,
                cell_id,
                project,
                by,
            } => self.delete_cell(file, cell_id, project, by).await?,
            Call::Answer { id, result, error } => {
                let answer = match (result, error) {
                    (_, Some(error)) => Err(error),
                    (result, None) => Ok(result.unwrap_or(Value::Null)),
                };
                self.windows.answer(id, answer);
                Value::Null
            }
            Call::Subscribe { .. }
            | Call::Unsubscribe { .. }
            | Call::SubscribeTerminal { .. }
            | Call::UnsubscribeTerminal { .. }
            | Call::QuickAgent { .. }
            | Call::GuideAgent { .. }
            | Call::GuideSession { .. }
            | Call::CloseProject { .. }
            | Call::StartStepRun { .. }
            | Call::CurrentStepRun { .. }
            | Call::FollowStepRuns
            | Call::ApproveGuideRun { .. }
            | Call::TakeApprovedStep { .. }
            | Call::ApprovedStepEnded { .. }
            | Call::QuickRun { .. }
            | Call::SetFocus { .. } => unreachable!("handled earlier"),
        })
    }
}

fn on_disk(file: String, edited: cells::Edited) -> CellEdited {
    CellEdited {
        file,
        cell_id: edited.cell_id,
        language: edited.language,
        in_window: false,
        kernel: edited.kernel,
    }
}

/// Runs filesystem and SQLite work off the async worker threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await?
}

fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its whole length, and gethostname
    // writes at most that many bytes.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return String::new();
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// The user the daemon runs as, from the environment or the password
/// database.
fn user_name() -> String {
    if let Some(user) = ["USER", "LOGNAME"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|user| !user.is_empty())
    {
        return user;
    }
    // SAFETY: getpwuid returns null or a pointer to a record that stays
    // valid until the next call; the name is copied out at once. This runs
    // once, as the daemon opens.
    unsafe {
        let record = libc::getpwuid(libc::getuid());
        if record.is_null() || (*record).pw_name.is_null() {
            return String::new();
        }
        std::ffi::CStr::from_ptr((*record).pw_name)
            .to_string_lossy()
            .into_owned()
    }
}

pub(crate) fn response(id: u64, result: Result<Value>) -> ServerMessage {
    ServerMessage::Response {
        id,
        outcome: match result {
            Ok(value) => Outcome::Result(value),
            Err(err) => Outcome::Error(format!("{err:#}")),
        },
    }
}
