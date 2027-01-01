//! Calls that start and restart terminals and jobs, and sign in agents' accounts.

use super::*;

/// What a version of a conversation starts from (see `Daemon::version_of`).
struct NewVersion {
    of: sandhill_proto::VersionOf,
    chat: Vec<Value>,
    /// The name the conversation was given, which the version keeps.
    name: Option<String>,
    /// Claude Code's session to copy.
    resume: Option<String>,
}

impl Daemon {
    pub(super) async fn sign_in_agent_account(
        &self,
        id: String,
        cols: Option<u16>,
        rows: Option<u16>,
    ) -> Result<Value> {
        // Finished sign-ins leave nothing worth keeping; clear them.
        for ended in self
            .terminals
            .list()
            .into_iter()
            .filter(|t| t.kind == sandhill_proto::TERMINAL_LOGIN && !t.running)
        {
            let _ = self.terminals.remove(&ended.id);
        }
        let mut launch = crate::accounts::Registry::from_env().sign_in(&id)?;
        launch.size = cols.zip(rows);
        Ok(serde_json::to_value(self.terminals.start(launch).await?)?)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn start_terminal(
        &self,
        kind: String,
        cwd: Option<String>,
        project: Option<String>,
        cols: Option<u16>,
        rows: Option<u16>,
        options: sandhill_proto::AgentOptions,
        prompt: Option<String>,
    ) -> Result<Value> {
        let project = project.map(|p| projects::normalize(&p)).transpose()?;
        let cwd = match cwd.or_else(|| project.clone()) {
            Some(cwd) => files::resolve(&cwd)?,
            None => PathBuf::from(std::env::var_os("HOME").unwrap_or("/".into())),
        };
        if !cwd.is_dir() {
            anyhow::bail!("{} is not a directory", cwd.display());
        }
        let version = match options.fork_before.as_deref() {
            Some(turn) => Some(self.version_of(&kind, project.as_deref(), &options, turn)?),
            None => None,
        };
        let context = crate::agents::Context {
            executable: &self.options.executable,
            socket: &self.options.socket,
            project: project.as_deref(),
            cwd: &cwd,
            prompt: prompt.as_deref(),
            resume: version.as_ref().and_then(|v| v.resume.as_deref()),
        };
        let mut launch = crate::agents::launch(&kind, &options, &context).await?;
        launch.size = cols.zip(rows);
        self.name_trust(&mut launch).await?;
        let started = match version {
            Some(version) => {
                // Used as it starts: the version keeps where it came from
                // in its own note, not in its options.
                launch.options.fork = None;
                launch.options.fork_before = None;
                self.terminals
                    .start_version(launch, version.of, version.chat, version.name)
                    .await?
            }
            None => self.terminals.start(launch).await?,
        };
        Ok(serde_json::to_value(started)?)
    }

    /// What a version of a conversation starts from
    /// (`docs/design/ai-branches-plan.md`): the `fork` conversation's chat
    /// before the message of `turn`, which the version changes, and the
    /// agent's own conversation, put back here if it ran elsewhere.
    fn version_of(
        &self,
        kind: &str,
        project: Option<&str>,
        options: &sandhill_proto::AgentOptions,
        turn: &str,
    ) -> Result<NewVersion> {
        let source = options
            .fork
            .as_deref()
            .context("A version needs the conversation it comes from.")?;
        let info = self.terminals.info(source)?;
        anyhow::ensure!(
            info.kind == kind && crate::agents::resume_key(kind).is_some(),
            "A version is made with the conversation's own agent."
        );
        anyhow::ensure!(
            info.project.as_deref() == project,
            "A version stays in its conversation's project."
        );
        let chat = crate::terminal::chat::before_turn(&self.terminals.chat(source)?, turn)
            .context("That message is no longer in the conversation.")?;
        let resume = chats::prepare(&self.terminals, &info, &self.homes, &self.machine)?
            .id
            .context("The agent no longer has this conversation here, so no version was made.")?;
        Ok(NewVersion {
            of: sandhill_proto::VersionOf {
                group: info.version.map_or_else(|| info.id.clone(), |v| v.group),
                source: info.id,
                turn: turn.to_string(),
            },
            chat,
            name: info.name.clone(),
            // Claude Code copies the session it resumes (`--fork-session`);
            // Codex's bridge reads the thread from the source itself.
            resume: (kind == crate::agents::CLAUDE).then_some(resume),
        })
    }

    pub(super) async fn start_job(
        &self,
        job: sandhill_proto::JobSpec,
        cwd: Option<String>,
        project: Option<String>,
    ) -> Result<Value> {
        let project = project.map(|p| projects::normalize(&p)).transpose()?;
        let cwd = cwd.map(|cwd| files::resolve(&cwd)).transpose()?;
        let own = self.own_folder();
        let launch = blocking(move || {
            crate::jobs::launch_scoped(&job, cwd.as_deref(), project.as_deref(), own.as_deref())
        })
        .await?;
        // A job with no folder given runs in its script's.
        self.trusted(vec![launch.cwd.clone()], "run jobs").await?;
        let started = self.terminals.start(launch).await?;
        self.keep_awake(&started.id);
        Ok(serde_json::to_value(started)?)
    }

    /// `RestartTerminal` of a job.
    pub(super) async fn restart_terminal_job(&self, terminal: String) -> Result<Value> {
        // A job runs again as it was asked to, in the same place.
        let info = self.terminals.info(&terminal)?;
        let job = info
            .job
            .context("Review this install or removal again on the R and Python page to run it.")?;
        let cwd = PathBuf::from(&info.cwd);
        let project = info.project;
        let own = self.own_folder();
        let launch = blocking(move || {
            crate::jobs::launch_scoped(&job, Some(&cwd), project.as_deref(), own.as_deref())
        })
        .await?;
        let started = self.terminals.restart(&terminal, launch, &[]).await?;
        self.keep_awake(&started.id);
        Ok(serde_json::to_value(started)?)
    }

    /// `RestartTerminal` of anything but a job: an agent or a shell.
    pub(super) async fn restart_terminal_agent(
        &self,
        terminal: String,
        options: Option<sandhill_proto::AgentOptions>,
        cols: Option<u16>,
        rows: Option<u16>,
        prompt: Option<String>,
    ) -> Result<Value> {
        let info = self.terminals.info(&terminal)?;
        if info.kind != sandhill_proto::TERMINAL_SHELL && !crate::agents::is_agent(&info.kind) {
            anyhow::bail!("This terminal cannot be restarted.");
        }
        // It may have run on another machine, or have to start afresh.
        let resume = chats::prepare(&self.terminals, &info, &self.homes, &self.machine)?;
        let cwd = PathBuf::from(&info.cwd);
        let context = crate::agents::Context {
            executable: &self.options.executable,
            socket: &self.options.socket,
            project: info.project.as_deref(),
            cwd: &cwd,
            prompt: prompt.as_deref(),
            resume: resume.id.as_deref(),
        };
        let mut options = options.unwrap_or_else(|| info.options.clone());
        if crate::agents::is_agent(&info.kind) {
            // Conversations saved before the switch had no plot instructions.
            options.use_pubomixr_for_ai_plots =
                Some(info.options.use_pubomixr_for_ai_plots.unwrap_or(false));
            // Those saved before this one had the words for the notes.
            options.suggest_notes = Some(info.options.suggest_notes.unwrap_or(true));
        }
        let mut launch = crate::agents::launch(&info.kind, &options, &context).await?;
        launch.size = cols.zip(rows);
        self.name_trust(&mut launch).await?;
        let keep = &crate::agents::RESUME_KEYS;
        Ok(serde_json::to_value(
            self.terminals
                .restart_afresh(&terminal, launch, keep, resume.afresh.as_ref())
                .await?,
        )?)
    }
}
