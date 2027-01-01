# sandhilld protocol

Clients talk to `sandhilld` over a byte stream carrying **one JSON object per
line**: a Unix socket locally (`~/.sandhill/state/sandhilld.sock`), or
the stdin/stdout of `ssh host '~/.sandhill/bin/sandhilld attach --start'`
for a remote server. `SANDHILL_STATE_DIR` overrides the state folder.
Types live in `crates/proto`; this page is the overview.

Protocol version 2 removes the built-in guides from `list_skills` and
retires the three requests for guide-based analysis records and checks.
Version 3 gives single-cell's steps to the daemon (`start_step_run`,
"A Guide's step, to its end" below): an app that sends them one request at a
time would write the result a second time.
Version 4 does the same for the other Guides' steps with one result, and has
the daemon keep every Guide's approved cards (`approved_step_ended` replaces
`approved_step_failed`).
Version 5 gives the daemon the rest of the steps: tables with the figures
after them, new cutoffs, and figures drawn again.
Version 6 tells of the runs outside their project (`follow_step_runs`).
Version 7 keeps an agent's card in the daemon until the analyst answers it
(`asked_guide_run`), and begins no step in an agent's name without its
approved card.
Version 8 draws only the figures that a step's saved tables lack
(`drawable_figures`).
An app and a daemon of different
versions don't work together: the app puts its own daemon in place, or says
which of the two to update.

## Requests and responses

```json
{"id": 1, "method": "start_session", "params": {"kernel": "python3", "cwd": "/data/project"}}
{"type": "response", "id": 1, "result": {"id": "8f90b94e…", "status": "running", …}}
{"type": "response", "id": 2, "error": "no running session abc"}
```

Responses can arrive out of order; match them by `id`.

| Method | Params | Result |
|---|---|---|
| `ping` | | `{protocol_version, daemon_version, home, hostname, build, user, started_ms, started_by, lifecycle?}`; lifecycle distinguishes `ready`, `maintenance`, `stopping`, omitted by older daemons |
| `list_kernelspecs` | | `[{name, display_name, language, env?}]` |
| `start_session` | `kernel`, `cwd?`, `project?` | `SessionInfo` once the kernel is ready |
| `list_sessions` | | `[SessionInfo]`, including ended sessions |
| `execute` | `session`, `code`, `cell?: {file, cell_id}`, `quiet?`, `by?`, `quarto_text?`, `chunk_lines?` | `{run, msg_id}` |
| `complete` | `session`, `code`, `cursor_pos` | `{matches, cursor_start, cursor_end, metadata}`; Jupyter completion, no execution |
| `inspect` | `session`, `code`, `cursor_pos` | `{found, data}`; Jupyter `inspect_request` (detail level 0), no execution; `data` is the kernel's MIME bundle |
| `is_complete` | `session`, `code` | `{status: "complete" \| "incomplete" \| "invalid" \| "unknown", indent?}`; Jupyter `is_complete_request`, no execution |
| `lsp_start` | `project`, `language`, `document_kind?`, `session?` | `{lsp, capabilities}`; capabilities is the full LSP InitializeResult |
| `lsp_send` | `lsp`, `message` | `null` after forwarding/handling the JSON-RPC object |
| `lsp_stop` | `lsp` | `null`; detaches only this connection |
| `session_runs` | `session`, `limit?` | `{session, runs, seq}`: the session's latest runs, for its Console |
| `session_plots` | `session`, `limit?` | `{session, plots, seq}`: the images the session's runs showed, for the plot window, the @ menu and agents |
| `session_pages` | `session`, `limit?` | `{session, plots, seq}`: the web pages the session's Console and scripts showed, for the Viewer |
| `serve_page` | `path` | `{port, path}`: where the daemon serves a file and its folder, including HTML and binary PDF/image previews |
| `serve_html` | `html?`, `blob?` | `{port, path}`: where the daemon serves an output's HTML |
| `preview_document` | `path`, `project?` | `{url, terminal}` once the `quarto preview` of a `.qmd` or `.Rmd` answers |
| `open_tunnel` | `tunnel`, `port` | `null` once connected to `127.0.0.1:port` on the daemon's machine |
| `tunnel_write` | `tunnel`, `data` | not answered: bytes (base64) for the tunnel |
| `close_tunnel` | `tunnel` | not answered |
| `redraw_plot` | `session`, `run`, `image?`, `index?`, `file?`, `format?`, `width?`, `height?`, `dpi?`, `show?` | `{can, reason?, png?}`: whether the session can draw the plot again, or draws it into `file`, or with `show` answers a PNG |
| `list_variables` | `session`, `path?` | `Variables` |
| `find_variables` | `session`, `query`, `root?` | `{session, matches: [{path, name, class, summary, accessor, children, table}], complete}` |
| `delete_variables` | `session`, `names` | `null` once they are gone and memory is collected |
| `table_rows` | `session`, `path`, `offset?`, `limit?`, `sort?`, `filters?`, `search?`, `columns?`, `column_offset?`, `column_limit?`, `cells_only?` | `TableRows`: a page of a data frame or matrix, for the Data Explorer |
| `table_summary` | `session`, `path`, `filters?`, `search?`, `column_offset?`, `column_limit?` | `TableSummary`: each column's counts, range and commonest values |
| `table_export` | `session`, `path`, `sort?`, `filters?`, `search?`, `file` | `{path, mtime_ms}` once the CSV is written |
| `table_export_file` | `session`, `path`, `sort`, `filters`, `search`, `file`, `replace_mtime_ms?` | `{path, mtime_ms}` once the chosen CSV is written |
| `table_copy` | `session`, `path`, `sort?`, `filters?`, `search?`, `offset`, `limit`, `columns`, `titles`, `labels` | `{text, rows, columns}` for the clipboard |
| `cellmap_describe` | `session`, `path` | `{kind, cells, too_large, embeddings, columns, has_genes, matrices}` |
| `cellmap_points` | `session`, `path`, `embedding`, `components`, `beside?` | `{cells, missing, hash, beside?, transfer}` |
| `cellmap_values` | `session`, `path`, `source`, `place?` | `{cells, kind, hash, positions?, transfer}` |
| `cellmap_genes` | `session`, `path`, `matrix` | `{genes, hash, transfer}` |
| `cellmap_names` | `session`, `path`, `place?` | `{cells, hash, positions?, object?, transfer}` |
| `cellmap_send` | `session`, `path`, `place`, `positions`, `names`, `send` | `{run, msg_id}`, as `execute`: runs code about picked cells, or a figure of the map, if the object still has what the map shows |
| `cellmap_read` | `transfer`, `offset` | `{offset, data}`: the next piece of a map download |
| `cellmap_release` | `transfer` | `null`: cancel a map download |
| `help_topics` | `session`, `query?`, `package?`, `limit?` | `HelpTopics`: the help topics that match, for the Help pane |
| `help_page` | `session`, `topic`, `package?` | `HelpPage`: R's page as HTML, or Python's signature, docstring and members |
| `help_source` | `session`, `topic`, `package?` | `{session, topic, package, text, file?, line?}`: a function's source |
| `list_packages` | `session` | `Packages`: what's installed for the session's language |
| `package_updates` | `session` | `PackageUpdates`: packages with newer versions (R: CRAN, Bioconductor; Python: PyPI, conda's channels) |
| `suggest_cell` | `cwd`, `language`, `cells`, `output?`, `agent?` | `{agent, code}`: a ghost cell, the code an agent suggests for the next cell (`code` null when it sees none) |
| `git_status` | `path` | `GitStatus`: the branch, the changed files and the refs of the repository `path` is in |
| `git_log` | `path`, `skip?`, `limit?` | `{commits, more}`: a page of every branch's commits, newest first |
| `git_show` | `path`, `sha` | `GitCommitInfo`: a commit's whole message and the files it changed |
| `git_own_commits` | `path` | `{commits, base?, note?}`: the branch's own commits that `rewrite` can squash and reorder |
| `git_diff` | `path`, `file`, `staged?`, `sha?` | `{file, text, truncated, binary}`: a file's unified diff |
| `git_discard_plan` | `path`, `files` | `{changed, new_files, new_file, seen}`: what discarding them would do now |
| `git_run` | `path`, `action` | `{output, changed}` once git has done it: stage, commit, push and the rest |
| `git_credential` | `token`, `prompt` | What the user typed for git's prompt; `sandhilld` calls it as git's askpass program |
| `git_write_message` | `path`, `agent?` | `{summary, body, agent}`: a commit message an agent wrote for the staged changes |
| `interrupt` | `session` | `null` |
| `shutdown` | `session` | `null` |
| `subscribe` | `session`, `since_seq?` | `{session, from_seq}`, then events |
| `unsubscribe` | `session` | `null` |
| `history` | `session`, `since_seq`, `limit?` | `{events, next_seq}` |
| `get_blob` | `hash`, `near?` | `{hash, data}` |
| `read_file` | `path` | `{path, text, mtime_ms}` |
| `read_notebook` | `path` | `{path, text, mtime_ms}`, plots and large values as blob references |
| `write_notebook` | `path`, `text`, `expected_mtime_ms?` | `{path, mtime_ms}`; blob references in outputs are written out as their values |
| `write_file` | `path`, `text`, `expected_mtime_ms?`, `base64?`, `create?` | `{path, mtime_ms}` |
| `list_dir` | `path`, `sizes?` | `[{name, kind, size, mtime_ms}]`, directories first |
| `make_dir` | `path` | `{path, mtime_ms}` once the folder and any above it exist |
| `move_path` | `from`, `to` | `{path, mtime_ms, earlier?}` of `to`: a rename or move, with the results kept for it (its runs, a Quarto document's results folder). `earlier` is where the results folder of an earlier file named `to` is kept now |
| `copy_path` | `from`, `to` | `{path, mtime_ms}` of `to`, a folder copied with everything in it |
| `save_file_copy` | `from`, `to`, `replace_mtime_ms?` | `{path, mtime_ms}` of the saved copy |
| `quick_save_file` | `project`, `path`, `replace_mtime_ms?` | `{path, mtime_ms}` of the saved Explore session archive |
| `delete_path` | `path`, `trash?` | `{path, trashed_to?}` |
| `read_bytes` | `path`, `offset?`, `limit?` | `{path, offset, data, size, mtime_ms}`: up to 4 MiB of the file, `data` in base64; `limit: 0` returns metadata without content |
| `signal_read` | `tracks`, `chromosome`, `start`, `end`, `columns` | `{chromosome, start, end, columns, tracks: [{path, size, mtime_ms, level, mean, max, error?}]}`: bigWig tracks' signal over a window, one mean and one highest value a column (see below) |
| `signal_describe` | `project` | `{tracks: [{path, group, sample?, bytes, control?}], chromosomes: [{name, length}], regions?, genes: {annotation, ready, error?}, genome, left_out, groups_skipped}`: what the Signal tab of an ATAC-seq analysis draws (see below) |
| `signal_genes` | `project`, `chromosome`, `start`, `end`, `coding_only?` | `{genes: [{name, id, kind, start, end, strand, exons, coding?}], more}`: the reference's genes in a window, one transcript each |
| `signal_find_gene` | `project`, `text` | `[{name, id, chromosome, start, end, strand}]`: the genes the Signal's field finds |
| `signal_regions` | `path`, `chromosome`, `start`, `end`, `columns` | `{regions: [[start, end]], total}`: a BED file's regions in a window, neighbours closer than a column joined |
| `signal_changed` | `project`, `filter?`, `order?`, `offset?`, `limit?`, `find?` | `{ran, chip?, table, file, higher, lower, padj, lfc, opened, closed, total, offset, rows: [{id, chromosome, start, end, fold, padj, gene, place, distance?}], found?, size, mtime_ms}`: a page of Find changed regions' changed regions (see below) |
| `signal_changed_in` | `project`, `chromosome`, `start`, `end`, `columns` | `{ran, regions: [{start, end, opened}], total}`: the changed regions in a window, neighbours of one direction closer than a column joined |
| `signal_copy` | `project`, `write?` | `{name, files: [{path, name, bytes, kind, group?, sample?, regions?}], higher?, lower?, genome, chip?}`: what Copy the Tracks to This Mac copies (see below) |
| `list_files` | `path`, `limit?` | `[path]`: the files under the folder, relative to it, nearest first; hidden files and package folders (`node_modules`, `renv`, …) left out; at most 5000 unless `limit` |
| `file_outputs` | `file` | `{file, cells, seq, renamed_from?}`. `renamed_from` is the path the file had, when another program renamed it since it was last read here: its results came along with this call |
| `clear_cell_outputs` | `file`, `cell_ids` | the number of runs cleared: the cells' finished runs leave `file_outputs` until they run again, and stay in `session_runs` |
| `move_cell_outputs` | `file`, `moves: [{from, to}]`, `saved?: {text, cell_ids}` | the number of runs moved: a Quarto document's results go to the ids its chunks have now (see below) |
| `let_go_cell_outputs` | `file`, `cell_ids` | the number of results the results folder let go: those of chunks deleted from the document (see below) |
| `open_project` | `path` | `ProjectInfo` with its saved `state` and whether the folder is `trusted` |
| `list_recent_projects` | | `[ProjectInfo]`, most recent first, `state` null |
| `save_project_state` | `path`, `state` | `null` |
| `forget_project` | `path` | `null` |
| `trust_folder` | `path` | `null`: the folder and those inside it are trusted |
| `untrust_folder` | `path` | `null`; what already runs there keeps running |
| `list_trusted_folders` | | `[{path, trusted_ms, exists}]`, by path |
| `get_project_settings` | `path` | `ProjectSetup`: the project's settings and the environments its files point to |
| `save_project_settings` | `path`, `settings` | `ProjectSetup` once `.sandhill/project.toml` is written |
| `list_project_kernelspecs` | `path` | `[{name, display_name, language, env?}]`: `list_kernelspecs` and the kernels of the environments inside the project's folder |
| `system_stats` | `path?` | `SystemStats` for the daemon's machine; optional CPU/memory/GPU readings and temperatures, `gpu_status` and bounded `gpu_error` distinguish unavailable metrics from no devices |
| `read_log` | `bytes?` | `{path, text, size}`: whole lines from the end of the daemon's log, 64 KiB unless `bytes` says |
| `stop_daemon` | | `null` is flushed before shutdown; app clients require an `attach --confirm-exit` bridge and confirm EOF plus its successful exit, not the reply alone; kernels and terminals remain independent |
| `prepare_attach` | `build` | `{restart: bool}`; lifecycle-gated reuse/restart decision for `attach --start`, serialized against cleanup/uninstall |
| `stat_files` | `paths`, `pixels?` | `[{path, mtime_ms?, size?, pixels?}]`; no `mtime_ms` when a file is missing; with `pixels: true`, a PNG's, GIF's or JPEG's `[width, height]` as it is shown, read from the start of the file (older daemons leave it out); older daemons omit `size`, so use `read_bytes` metadata when enforcing a byte limit |
| `list_agents` | | `[{kind, name, path?, version?, install}]` |
| `agent_models` | `kind` | `[{id, label, default?, effort?, efforts?}]`: Codex's model list before a message, from `model/list`. A live conversation's model list replaces it. Sandhill supplies Claude Code's list. |
| `agent_accounts` | | Read-only CLI-reported account identity and timestamped quota windows; never starts a conversation or extracts authentication tokens |
| `agent_accounts_query` | `kinds: [string]`, `force?` | Same account shape, only selected providers; empty selection queries none, force bypasses pre-request cached values while concurrent queries share work |
| `list_agent_accounts` | `refresh?` | `[AgentAccount]`: device-local runnable accounts; cached unless `refresh: true` requests official CLI identity/quota queries |
| `add_agent_account` | `kind`, `name` | `AgentAccount` with an isolated login folder |
| `rename_agent_account` | `id`, `name` | `AgentAccount`; added accounts only, preserving the ID and login folder |
| `remove_agent_account` | `id` | `null`; added accounts only, refused while a running terminal uses the account |
| `sign_in_agent_account` | `id`, `cols?`, `rows?` | `TerminalInfo` of kind `login`, running the agent's own sign-in |
| `check_agent_accounts` | `ids?` | `[AgentAccount]`: as `list_agent_accounts`, each (or each of `ids`) asked only whether it is signed in, as whom and on which plan, never its limits |
| `start_agent_sign_in` | `id`, `code?` | `AgentSignIn` `{login, account, url, code?}`: Codex's sign-in through `codex app-server`, in a browser or (`code`) with a code entered on any device |
| `agent_sign_in_state` | `login`, `wait_ms?` | `AgentSignIn`, with `finished` (and `error`) once it has ended; waits for the end up to `wait_ms`, at most 20 s |
| `cancel_agent_sign_in` | `login` | `null`; Codex is asked to stop the sign-in and its app-server ends |
| `use_agent_reset` | `id`, `credit?` | `{outcome, account}`; Codex accounts only; spends one banked reset |
| `start_terminal` | `kind`, `cwd?`, `project?`, `cols?`, `rows?`, `options?`, `prompt?` | `TerminalInfo` |
| `restart_terminal` | `terminal`, `options?`, `cols?`, `rows?`, `prompt?` | `TerminalInfo` |
| `start_job` | `path?`, `command?`, `cwd?`, `project?` | `TerminalInfo` |
| `stop_terminal` | `terminal` | `null`; the terminal and its output stay |
| `rename_terminal` | `terminal`, `name?` | `TerminalInfo` |
| `list_terminals` | | `[TerminalInfo]`, oldest first |
| `subscribe_terminal` | `terminal`, `from?`, `chat_from?` | `{terminal, from}`, then terminal messages |
| `unsubscribe_terminal` | `terminal` | `null` |
| `terminal_input` | `terminal`, `data` | `null` |
| `answer_terminal` | `terminal`, `id`, `answer` | `null` |
| `tell_terminal` | `terminal`, `command` | `null` |
| `resize_terminal` | `terminal`, `cols`, `rows` | `null` |
| `close_terminal` | `terminal` | `null` once its program has ended and its files are gone |
| `set_focus` | `project`, `focus` | `null` |
| `get_focus` | `project` | `Focus` or `null` |
| `read_chunks` | `file` | `ChunksNow` |
| `add_cell` | `file`, `code`, `language?`, `after?`, `after_code?`, `line?`, `run?`, `project?`, `by?` | `CellEdited` |
| `edit_cell` | `file`, `cell_id`, `code`, `old_code?`, `line?`, `run?`, `project?`, `by?` | `CellEdited` |
| `delete_cell` | `file`, `cell_id`, `old_code?`, `line?`, `project?`, `by?` | `CellEdited` |
| `answer` | `id`, `result?`, `error?` | `null` |
| `resource_inventory` | | `{resources: [{id, kind, label, project?, state}], errors}` |
| `stop_resources` | `force` | `{stopped, remaining: [resource], errors}`; explicit force confirmation required by clients |
| `storage_inventory` | | `{entries: [{id, category, path, bytes, removable, reason?}], errors}` |
| `clean_storage` | `categories: [string]` | `{success, results, entries, errors}`; selected categories only; project directories are protected |
| `uninstall_components` | `delete_data` | `{success, results, remaining, errors, data_preserved}`; data preserved by default |
| `list_skills` | | `SkillList`: installed and suggested skills |
| `preview_skills` | `fetch` | `SkillPreview`: token, source, candidates and refusals; no install |
| `install_skills` | `token`, `names` | `[SkillInfo]`: installs or replaces the selected candidates |
| `set_skill_enabled` | `name`, `enabled` | `null`; off hides the skill from agents |
| `remove_skill` | `name` | `null`; deletes its files and index record |
| `export_skill` | `name` | `SkillExport`: files as base64, executable bits and original source |
| `get_skill` | `name?`, `file?` | Enabled skill summaries, or text, path and file list |
| `list_connectors` | | `ConnectorList`: added by title and Suggested entries |
| `add_connector` | `add` | `ConnectorInfo`; connects and lists tools before saving |
| `set_connector_enabled` | `name`, `enabled` | `null`; off stops its program |
| `remove_connector` | `name` | `null`; deletes the record, secret and unshared downloaded program |
| `test_connector` | `name` | `ConnectorInfo`; reconnects, refreshing tools or recording an error |
| `export_connector` | `name` | `ConnectorAdd`, without a secret |
| `connector_tools` | `name?` | Enabled connector summaries, or one connector's full tool schemas |
| `call_connector` | `name`, `tool`, `arguments`, `read_only` | MCP tool result, with content items and `isError` |
| `begin_connector_sign_in` | `target`, `redirect_uri` | `{state, authorize_url, service}`; begins browser sign-in |
| `finish_connector_sign_in` | `state`, `code?`, `error?` | `ConnectorInfo`; exchanges the code and adds or reconnects |

Management calls are device-wide, not project-wide. Clients must show affected
resources/projects and obtain confirmation before destructive operations.
`stop_resources` confirms actual shutdown and reports remaining resources; it
does not stop the daemon. Only explicit force may escalate. `uninstall_components`
requires stopped resources, verifies installation provenance and reports
unowned/changed components rather than deleting them. The client stops the
daemon after a successful operation and suppresses automatic reconnect.
Uninstall leaves an `uninstalled` marker in the state directory so stale clients
and service restarts cannot recreate removed resources. Automatic `serve` and
`attach --start` refuse this state until explicitly reinstalled.

`SessionInfo` is `{id, kernel, language, language_version?, cwd, pid, status, created_ms, ended_ms?, last_seq, project?}`
with `status` one of `starting`, `running`, `ended`. `language_version` is
what the kernel reports in its `kernel_info_reply` ("4.4.1", "3.12.4").

`SystemStats` is `{cpu: {percent, cores, model, load}, memory: {total, used},
gpus: [{name, percent, memory_used, memory_total}], disk?: {path, total, used,
available}, sessions: [{session, rss}], jobs: [{terminal, cpu?, rss}]}`, sizes in bytes. CPU `percent` is the
whole machine's use since the previous call (or over a quarter second for the
first), `load` the one-minute load average. Memory `used` leaves out caches the
system can drop. `gpus` come from `nvidia-smi` when there is one. `disk` is the
file system holding `path` (default: the home folder). `sessions` gives the
memory each running kernel holds, with the processes it started. `jobs` does
the same for each running job (below), with `cpu` the share of one core it
and its processes used since the previous call, as `top` counts (200 is two
cores busy); there is none the first time a job is measured.

`ProjectInfo` is `{path, name, opened_ms, exists, state, trusted}`. A project is a
folder on the daemon's machine, named by its absolute path without a trailing
slash (the daemon normalizes what it is given). `open_project` records it as
opened now and returns the `state` the app last saved for it with
`save_project_state` (any JSON; the app keeps its open tabs and shown outputs
there), or `null`. The daemon keeps that state in its own journal, never in
the folder, so opening a colleague's repository leaves no trace in it. `forget_project`
removes a project from the recent list and touches no files. A session
started with `project` lists it in its `SessionInfo`, also after a daemon
restart.

A project opened for the first time is not `trusted`: starting a kernel or
an agent acts on files in its folder (`.Rprofile`, env files, `CLAUDE.md`,
hooks, a repository's Git configuration). Until `trust_folder`, the calls
that start something there (`start_session`, `lsp_start`, `start_terminal`,
`start_job`, `restart_terminal`, `preview_document`, `suggest_cell` and the
`git_*` calls that run Git) fail with an error starting `Restricted Mode:`.
Trust is kept in the daemon's journal, never in the folder; it covers the
folders inside, and paths outside every opened project are not held back.
Projects recorded before folder trust existed are trusted. A daemon from
before it sends no `trusted`, which clients read as true. An agent's run in
a trusted folder gets `SANDHILL_TRUSTED_FOLDER`. The Codex bridge passes it
on through Codex's `projects` override for that run only.

A project's shared settings live in `.sandhill/project.toml`, which can be
committed. `ProjectSettings` is `{r?, python?, documents, env_files,
chat_history}`: the kernel each language runs in (none: detect it), where
notebook and Quarto chunks run (`document`, their own folder, or `project`),
the env files, relative to the project, whose `NAME=value` lines its kernels
start with (`[".env"]` unless set), and where agent conversations are kept
(`project`, the default, or `machine`; see "Conversations kept with the
project" below). `save_project_settings` makes `.sandhill/` the first time,
with a `.gitignore` for `outputs/`, and keeps the rest of an existing file,
comments included. Saving `machine` moves the project's conversations out of
its folder. `ProjectSetup` is `{settings, saved, problem?,
found, r?, python?}`: `saved` says whether the file exists, `problem` why it
couldn't be read, `found` lists the environments the folder's files point
to, best first for each language, as `{language, file, label, kernel?,
hint?}` (`renv.lock`, the environments inside the folder such as `.venv` and
pixi's, `pixi.toml` or `uv.lock` before they are installed, and the conda
environment `environment.yml` names; `hint` says how to get a kernel for one
that has none), and `r` and `python` are the kernels the project runs: the
saved one, else the first found that is installed.

`start_session` with `project` starts the kernel with the variables of the
project's env files (they don't replace what the kernelspec sets, such as
the `PATH` of its environment). An R kernel starts in the project's folder,
so its `.Rprofile` and `.Renviron` apply (this is how renv loads a project's
library), and then moves to `cwd`. Kernels of the environments inside the
project's folder are found by name, as `list_project_kernelspecs` lists them.

`build` identifies the daemon's executable (a short sha256). `sandhilld attach
--start` stops a running daemon whose `build` differs from its own (an older
app left it running) and starts its own build; kernels keep running and the
new daemon reattaches to them.

`started_by` says what started the daemon: `app` (`attach --start`),
`launchd` or `systemd`, or empty when it was run by hand. The app's
connection pop-up shows it, with `user` and how long ago `started_ms` was.

A `quiet` execute stores no history and doesn't stop the queue on an error,
for code the user didn't write (the variable listing). One that the kernel
drops behind an error in the user's code, before it ran, is asked again as the
same run, which then has another request than `msg_id`. `by` names an agent
that ran the code ("Claude", "Codex"), for the Console to mark it.

`session_runs` returns a session's latest runs that weren't quiet, oldest
first (100 unless `limit` says, at most 1000), with their outputs: what the
app's Console shows for the session, whatever ran the code (the Console's
prompt, a script line, a notebook cell, an agent). Each run is `{run, cell?,
by?, code, started_ms, finished_ms?, status?, execution_count?, outputs}`,
outputs as in `file_outputs`. `seq` is where to subscribe from.

`session_plots` returns the images a session's runs showed, oldest first (the
latest 100 unless `limit` says, at most 500), leaving out quiet runs: every
`display_data` and `execute_result` with a PNG, JPEG, GIF or SVG, whatever ran
the code, as the run's last `update_display_data` for it left it. Each is `{run, seq, ts_ms, cell?, by?, code, data, metadata}`:
`data` is the output's MIME bundle, with images as blob references (an SVG
under 64 KB stays inline), and `ts_ms` is when the kernel sent it. `seq` is
where to subscribe from.

`session_pages` returns the web pages a session showed, oldest first (the
latest 20 unless `limit` says, at most 100), in the same form: outputs of
runs from the Console, agents and scripts that are pages (see *The Viewer*
below), and apps (`{url}` pages) from anywhere. Notebooks' and Quarto
documents' other pages stay under their cells.

`redraw_plot` draws one of a run's plots again, in the session that drew it,
at another size. The plot is the image holding the blob `image`, else the
`index`-th image the run showed. Ark keeps a recording of each plot it shows
(named by the output's `transient.display_id`), and an IRkernel session keeps
the recordings of its last 10 plots and a Python session its last 10
matplotlib figures: code run when the session starts tags each plot's image
with `sandhill_plot` in the output's metadata. Plain images, plots no longer
kept and ended sessions can't be drawn again; `{can: false, reason}` says why,
as in "only plots R drew can be drawn again". Without
`file`, the call only asks. With it, the session draws the plot into `file`
(a path, or `~/...`; its folder is made) as `format` (`png`, `svg` or `pdf`),
`width` × `height` inches (0.5 to 100) at `dpi` (36 to 2400, for PNG), out of
sight, so nothing shows in the Console. It fails while the session is busy.
With `show: true` it draws a PNG to show instead (`file` and `format` are
ignored) and answers it in `png`, in base64, keeping nothing: the plot
window's Redraw preview asks for one at its own size.

`list_variables` runs a quiet snippet in the session and returns `Variables`:
`{session, path, variables: [{name, kind, class, size?, children, table,
summary, accessor?}], more}`. `kind` is `data`, `value` or `function`; `size` is in bytes
when the language can tell; `children` says whether the variable has parts;
`table` whether it opens in the Data Explorer (a data frame or a matrix). With an
empty `path` it lists the session's global variables; with a `path` (a
variable's name, then the names of parts within it) it lists the parts: a data
frame's columns, a list's items, an AnnData's `X`, `obs`, `var`, `obsm`,
`layers` and `uns` and the columns inside `obs` and `var`, a Seurat object's
assays and metadata. At most 200 come back; `more` counts the rest.
`delete_variables` removes variables from the session's globals and collects
memory (R: `rm()` and `gc()`; Python: `del`, IPython's output history, and
`gc.collect()`). Both refuse while the session runs other code, and give up
after 30 seconds.

`accessor` is executable code generated by the daemon's walker, not by the
client. It is optional for compatibility with older daemons. Assay5 layers
use `SeuratObject::LayerData(seu@assays$RNA, layer = "counts")`: calling the
namespaced method on the already-walked assay preserves its native layer
matrix and dimnames, without requiring Seurat to be attached or reconstructing
the parent object. Older Assay slots remain `seu@assays$RNA@counts`.
AnnData matrix columns use `adata.obsm["X_pca"][:, 0]` (path component
`[:,0]`); DataFrame-valued mappings use their column labels. `varm`, layers
and nested `uns` dictionaries follow the same walker.

`find_variables` searches names and the first 200 characters of summaries,
case-insensitively, beneath `root` (empty means visible global variables).
It runs as one silent kernel request, with no history or journaled run,
like `list_variables`. The traversal visits at most 20,000 nodes, at most
six edges below each root, and stops at a two-second deadline. R also uses
its evaluator's elapsed-time limit. `complete: false` means a depth, node,
or time bound prevented a full search; clients must label partial results.
Matches contain full paths, so clients can expand their ancestors. Each match
also carries `children` (has expandable parts) and `table` (opens in the table
viewer), with the same meaning as `Variable`; both default to false when
reading responses from older daemons.

```json
{"id": 20, "method": "find_variables", "params": {"session": "s", "query": "leiden", "root": ["adata"]}}
{"type": "response", "id": 20, "result": {"session": "s", "matches": [{"path": ["adata", "obs", "leiden"], "name": "leiden", "class": "Series", "summary": "3 values, category: 0, 1, 0", "accessor": "adata.obs['leiden']", "children": false, "table": false}], "complete": true}}
```

The `table_*` calls read a data frame or matrix by the same `path` as
`list_variables` (`["seu", "meta.data"]`, `["adata", "obs"]`), in a quiet
snippet that filters and sorts in the session, so only the rows asked for
leave it. They refuse while the session runs other code, as listing does.
Columns are named by position from 0. `sort` is `[{column, descending?}]`,
first key first, with missing values last. `filters` is `[{column, op,
values}]`, all of which a row must pass: `<`, `<=`, `>`, `>=`, `=` and `!=`
take one value, `between` two, `in` and `not in` any number, `contains` one
(ignoring case), and `missing` and `present` none. Values are text, read as
numbers for a number column; a row whose value is missing passes no filter
but `missing`.

All three calls accept optional `search` (a string, empty by default). It is
a case-insensitive **literal substring**, not a regular expression: a row
matches when any nonmissing column value, converted to its language's text,
contains the keyword. Search checks full values, not the display's truncated
or formatted text, and all original columns, including hidden/unrequested
ones. It is ANDed with `filters` before sorting, row paging, column
projection, summaries or CSV export, in the same live session query.
An empty keyword leaves the filter result unchanged; missing values do not
match text such as `NA`, `None` or `nan`. Copy as code uses the same search
semantics and applies hidden-column selection only afterward.

`table_rows` returns `{session, path, code, matrix, columns, column_indices?,
column_offset, width, total, rows, offset, labels, values}`: `code` is the table as code in
the session's language (`seu@meta.data`, `adata.obs`); `matrix` says it is a
matrix (or a NumPy array) rather than a data frame; `columns` is `[{name,
kind, type}]` for all `width` columns (empty with `cells_only`), `kind` being
`number`, `text`, `category`, `logical`, `date` or `other` and `type` the
language's own (`dbl`, `fct`, `float64`); `total` counts the table's rows and
`rows` those that pass the filters and search. Then from `offset`, `limit` rows (200
unless asked, at most 2000): each row's name or index label in `labels`, and
its cells in `values`, numbers in number columns, text otherwise, `null` where
missing. A row's cells are those of `column_limit` columns (100 unless asked,
at most 1000) from `column_offset`, so a wide table is read a block of
columns at a time, as it is a page of rows; `cells_only` leaves out the
`columns` of a table already known.

Optional `columns: [2, 0]` projects original zero-based positions in that
order, overriding `column_offset`/`column_limit`. With projection, the
response's `columns` contains only projected headers (or is empty for
`cells_only`), and `column_indices: [2, 0]` maps each cell/header back to
the original column. `width` remains the original width. Omitting `columns`
preserves existing contiguous-page behavior and omits `column_indices`.
An empty projection returns no columns; out-of-range positions and more than
1000 requested columns return clear errors. Sorting/filtering still uses
original positions and runs before projection. Old daemons may ignore
`columns`; clients detect the absent echo and hide/project locally.
`named_rows` is true when the labels are supplied by the table. Automatic
R row numbers, the default pandas index (0, 1, 2, …), and NumPy array
indices are not names. This field is present in cells-only replies too.

```json
{"id": 21, "method": "table_rows", "params": {"session": "s", "path": ["df"], "columns": [2, 0], "limit": 1}}
{"type": "response", "id": 21, "result": {"session": "s", "path": ["df"], "code": "df", "matrix": false, "columns": [{"name": "score", "kind": "number", "type": "int64"}, {"name": "gene", "kind": "text", "type": "object"}], "column_indices": [2, 0], "column_offset": 0, "width": 3, "total": 3, "rows": 3, "offset": 0, "labels": ["0"], "named_rows": false, "values": [[42, "TP53"]]}}
```

`table_summary` returns `{session, path, rows, columns}` for the rows that
pass the filters and search, a summary per column, for `column_limit` columns (100 unless
asked, at most 1000) from `column_offset`: `{column, missing, distinct?, min?,
max?, mean?, median?, histogram, top}`, with a 20-bin `histogram` from `min` to
`max` for numbers, and for other columns of at most 1000 distinct values the
10 commonest as `top: [{value, count}]` (a factor's in level order when it has
at most 10).

`table_export` writes the rows that pass the filters and search, sorted, to a CSV `file`
(made with its folders if need be; R's `write.csv`, pandas' `to_csv`), with
the row names or index first when the table has them, and returns the file's `{path, mtime_ms}`.
`table_export_file` uses the same export for a destination chosen on a
server. Its containing folder must exist. A new destination is published
only when the name is free (`exists:` otherwise). To replace a file, send
the modification time from the chooser (`conflict:` if it has changed).

`table_copy` reads one rectangle with a quiet kernel call. The `offset` is zero
based and `limit` is the maximum number of data rows, both after applying the
same filters, literal search and sort as `table_rows`. `columns` is a list of
zero-based original column positions in clipboard order. `titles` adds a
header row. `labels` is `"none"` to omit the index, `"shown"` to include
the labels as displayed, or `"named"` to include them only if the table has
row names. An included label column has an empty header.

The result `{text, rows, columns}` includes any label column in the width and
excludes the title row from the height. The text is tab-separated, with
missing values left empty and no truncation of cell text. Cells with tabs,
line breaks or quotes are quoted, with doubled inner quotes. A single cell
is returned bare. The call refuses requests over 1,000,000 data cells,
counting an included label column, and output over 64 MiB of UTF-8 text. It
fails for busy or ended sessions.

```json
{"id": 22, "method": "table_copy", "params": {"session": "s", "path": ["df"], "offset": 0, "limit": 1, "columns": [0, 2], "titles": true, "labels": "named"}}
{"type": "response", "id": 22, "result": {"text": "gene\tscore\nTP53\t42", "rows": 1, "columns": 2}}
```

`list_variables` can include `cellmap: {path, embedding?}` on a row. The
path is to the owning object even when the row represents an embedding.
Pass that path to all the cell map calls. The optional `embedding` is
the row's requested starting embedding.

`cellmap_describe` describes an `ann_data`, `seurat`, or
`single_cell_experiment` object. Each embedding is
`{name, components, fingerprint: {cells, shape, sample_hash}}`. Only
embeddings with at least two components are listed. The shape is
`[rows, columns]` for the original embedding matrix and `sample_hash`
is an opaque hash of sampled positions. Each column is
`{name, kind, values, colors?}`. For `kind: "category"`, `values` is the
number of labels, including unused levels, and `colors` is the optional
palette in label order. For `kind: "number"`, `values` counts finite
entries. When the object has more than 10,000,000 cells, `too_large` is
true, the lists are empty and requests for its data fail.

`matrices` lists the places with expression values as `{matrix, genes}`,
the one the object's own tool plots from first:

- AnnData: `{"kind":"raw"}` when there is one (as scanpy), then
  `{"kind":"x"}` and `{"kind":"layer","name":"counts"}`.
- Seurat: `{"kind":"seurat_layer","assay":"RNA","layer":"data"}`, the
  default assay's first; layers split by sample (`data.1`, `data.2`) are
  one, under the name they share.
- SingleCellExperiment: `{"kind":"assay","name":"logcounts"}`, then the
  other assays.

`cellmap_genes` sends the names of a matrix's genes in its order, as the
UTF-8 JSON object `{names, symbols}`. `symbols` is null unless most names
are Ensembl IDs and the object has a column of symbols for them.

`cellmap_points` takes an embedding's exact name and two one-based
component numbers, for example `[2, 3]`. Payloads preserve the object's
cell order across calls.

- Positions are interleaved pairs of little-endian 32-bit floats, 8
  bytes per cell. A missing or non-finite position has two NaNs and
  contributes to `missing`.
- Values accept `source: {"kind":"column","name":"leiden"}`. Numeric
  payloads are little-endian 64-bit floats with NaN for missing or
  non-finite values. Categorical payloads start with one little-endian
  signed 32-bit code per cell, using zero-based codes and -1 for missing,
  followed at byte `cells * 4` by a UTF-8 JSON array of label strings.
  A gene is `source: {"kind":"gene","name":"CD3E","matrix":{"kind":"raw"}}`;
  its values are numbers. Only its exact name finds it. When several genes
  of the matrix share the name, `nth` (from 1) says which, and without it
  the call fails and says how many there are. A cell that the matrix
  doesn't cover (a Seurat assay on some of the cells) is NaN, never zero.
- Names are a UTF-8 JSON array of barcodes in cell order, with null for
  absent names.

`hash` is a SHA-256 of the payload: a client that holds the same one can
release the transfer unread. With `place: {embedding, components}`,
`cellmap_values` also gives `positions`, the hash that `cellmap_points`
would give for that place in the same moment; it is absent when the object
no longer has the embedding. Values belong to the positions a client holds
only when the two hashes are equal: an object can keep its size and its
names while its cells change places. `cellmap_points` takes such a place as
`beside` and answers with its hash: equal to the hash a client holds, it
says that the new positions are of the same cells in the same order.

With a `place`, `cellmap_names` gives `positions` too, and `object`, what
code about some of the cells, or a figure of them, needs to know: `{code,
on_disk, sparse, folder, variables, reserved, columns, reserved_columns,
packages, keys}`. `code` is the object as the session's language writes it,
`sparse` whether the embedding is a sparse matrix, `folder` the folder the
session works in, `reserved` and `reserved_columns` the names that a
variable and a column can't have, `packages` the versions of those packages
installed that a figure can use, and `keys` what a Seurat object's assays
put before a gene's name.

`cellmap_send` runs `send: {code, name, column, replace, file?, values?}` as
an ordinary run. First, in a session where nothing else can run in between, it
reads the names and positions again. It runs nothing and fails with
`the object's cells have changed since the map read them` unless their
hashes are `names` and `positions`, and with `the name is already used` when
`name` is a variable (with `column`, a column) already and `replace` is
false, or is reserved; an empty `name` is none. With
`values: [{source, hash}, …]` it reads those colourings again too, and fails
with `the object's values have changed since the map read them` unless their
hashes are these.
`file: {path, cells, lines}` is a file that the code
reads the cells from, written just before it runs, in the session's folder
and never over another file, and removed when the code doesn't start:
`cells` is one bit a cell in the object's order, the lowest bit of each byte
first, in base64, and `lines` says what a line has: `names`,
`numbers_and_names` (with a tab between) or `numbers`, counted from 0 for
Python and from 1 for R.

A column, gene, layer or assay that the object doesn't have fails with
`the object doesn't have it`. A read that takes the session more than five
minutes fails with `the session took more than five minutes to read it`.

These calls run quietly and fail with
`the session is busy running code; try again once it is idle` when it
is busy, `cellmap_send` too. Each data call writes its payload to a temporary file shared by
the session and daemon and returns a `transfer: {id, size}`, where `size`
is in decoded bytes. Read it on the same connection with `cellmap_read`,
passing the transfer's `id` as `transfer` and starting at byte offset 0.
Advance by the number of decoded bytes. Each response carries base64
for at most 4 MiB of decoded bytes. Stop at `size`; zero-sized transfers need
no reads. The daemon releases the file on the last read, on
`cellmap_release`, or when the connection closes.

`help_topics`, `help_page`, `help_source`, `list_packages` and
`package_updates` also run quiet snippets, so they fail while the session runs
other code.

`help_topics` returns `{session, topics, more}`, each topic `{topic, package,
title}`, at most `limit` of them (50 unless asked, at most 500), and how many
more matched. In R the topics are every installed package's help aliases (read
from each package's `Meta/Rd.rds` once, then kept in the session in
`options("sandhill.help")` until a library folder changes), leaving out
internal ones and S4 methods' aliases; the title is searched too. In Python
they are the public functions, classes and modules of the modules already
imported, each by its shortest public name (`pandas.read_csv`), with `package`
its top-level module. An exact name comes first, then names that start with
the query, then names (and in R titles) that contain it; packages the user
attached or imported come first among equals. `package` keeps one package, or
those its name starts with when none has that exact name; without `query` it
lists that package's topics. In R, `vignettes` lists up to 30 of the packages'
vignettes too (`package`'s, or those whose name or title has `query`), each
`{name, package, title, file, code?}`: `file` is the built HTML or PDF and
`code` its R code, on the session's machine, for the app to read with
`read_file` or `read_bytes`. Only vignettes whose built file is installed are
listed.

`help_page` returns `{session, topic, package, title, version, ...}`. For R,
`html` is the page from `tools::Rd2HTML` without its `<head>`, its links to
other topics as `../../{package}/help/{topic}` and to its examples as
`../Example/{topic}`; without `package`, the first attached, then loaded, then
installed package with the topic is used, and `alternatives` lists the others
as topics. For Python, `topic` is a dotted name, which may start with the
user's own name for a module (`sc.pp.neighbors`, shown as
`scanpy.pp.neighbors`); a module named that way is imported if need be, as
`pydoc` does. The page has `kind` (`module`, `class`, `function`, `method`,
`property` or `value`), `signature` from `inspect.signature`, `text` (the
docstring) and `members`, a module's or class's public names as `{name, kind,
title}`.

`help_source` gives a function's source: R's deparsed, Python's from its file
(`inspect.getsource`) with the `file` and the `line` it starts on.

`list_packages` returns `{session, packages, libraries, cran, bioconductor,
conda}`. Packages, by name, are `{name, version, title, library, attached,
loaded, base, modules?, installer?}`: in R, from `installed.packages()` with
`attached` meaning `library()`'d and `base` R's own; in Python, the
environment's distributions, `attached` meaning the user's code imported one
of its `modules`, and `installer` what installed it (`pip`, `conda`).
`libraries` are R's `.libPaths()` or the Python environment's prefix; `cran`
says R has a CRAN mirror set, `bioconductor` that BiocManager is installed, and
`conda` that the Python environment is a conda one. Installing and removing
aren't calls: the app runs the code in the Console, where its output shows.

`package_updates` asks R's repositories which installed packages have a newer
version (`old.packages()`): CRAN as `options("repos")` names it
(cloud.r-project.org when it's unset) and, when BiocManager is installed, the
repositories of the Bioconductor release that goes with this R
(`BiocManager::repositories()`). It returns `{session, updates, repos,
unreached}`, each update `{name, installed, available, library,
bioconductor}`, and `unreached` the repositories that didn't answer; when none
did, the call fails ("couldn't reach ...") rather than saying nothing is new. The session
downloads the repositories' indexes, so it can take a while (at most three
minutes). In Python, a conda environment's own packages (installer `conda`)
are asked of its channels with a dry run of `conda update --all` (or mamba's),
so only versions that fit the environment count; the others, unless installed
from a path or URL, are asked of PyPI's JSON API (`SANDHILL_PYPI_URL` in the
kernel's environment names another index). `library` is where the package is,
and `repos` lists "conda's channels" and the index as they were asked.

`suggest_cell` asks a coding agent for a notebook's next cell: `cells` are the
cells up to and including the one just run (the last twelve are sent), and
`output` the text it showed. `agent` (`claude` or `codex`) is asked when it
is installed, else Claude Code, else Codex. The agent runs once as its own
CLI in `cwd`, with no tools and nothing saved as a conversation (`claude -p
--model haiku --tools ""`, `codex exec --sandbox read-only`), and answers with
one fenced block, which the call returns as `code`. It can take up to two
minutes; the app asks only after a cell the user ran ends well, and only
while its "Suggest" switch is on.

The `git_*` calls run the `git` program on the daemon's machine (a command
line git, which on macOS is the Xcode one only when its tools are installed),
in the root of the repository that `path` is in. Git runs without a
terminal; when it (or ssh) needs a username, a password or token, or a key's
passphrase that no credential helper or ssh agent has, it runs `sandhilld`
as its askpass program (`GIT_ASKPASS`, and `SSH_ASKPASS` with
`SSH_ASKPASS_REQUIRE=force`), which calls `git_credential` with the run's
token and git's prompt. The daemon sends the window that called `git_run` a
`git_credential` request, `{prompt, secret}` (`secret` unless it asks for a
username or a yes/no), and gives git the text the window answers; an error
answer, or none within five minutes, makes git give up. Nothing is kept: a
credential helper the user has (the macOS keychain) stores what worked.
Reads time out after a minute, changes after five.

`git_status` returns `{repo, branch?, head?, upstream?, ahead, behind, files,
more, stashes, state?, merge_message?, refs, branches, remote_branches, tags,
remotes, user_name, user_email}`; `repo` is empty when `path` isn't in a repository. `branch` is
missing on a detached HEAD and `head` before the first commit. Files are
`{path, from?, staged?, unstaged?, conflict, staged_lines?, lines?, size?}`:
`staged` and `unstaged` are git's letters (`M`, `A`, `D`, `R`, `C`, `T`, and
`?` for a new file), `from` a renamed file's old path, `staged_lines` and
`lines` `{added, removed, binary}`, and `size` a new file's bytes. A new folder
is one entry ending in `/`. At most 2000 files are listed; `more` counts the
rest. `state` is `rebasing`, `merging`, `cherry-picking` or `reverting` while
git is stopped in one, and while merging `merge_message` is the message git
has ready for the merge's commit (`MERGE_MSG` without its comments). `refs` changes whenever a branch, tag or HEAD moves, so
a client reads the log again only then. `tags` are the newest 500 tags, the
newest first. `user_name` and `user_email` are what a commit would be signed
with.

`git_log` lists the commits of every branch, remote branch and tag, and HEAD,
in date order: `limit` of them (200 unless asked, at most 2000) after the
first `skip`. A commit is `{sha, parents, author, email, time_ms, subject,
refs, coauthors?}`, each ref `{kind, name}` with `kind` `head` (the branch
checked out, or `HEAD` when detached), `branch`, `remote` or `tag`, and
`coauthors` from `Co-authored-by:` lines. `git_show` gives one commit's
`message` and its `files` as `{path, from?, status, lines?}`.

`git_diff` with `sha` is what that commit changed in `file`; without it, the
file's staged changes when `staged`, else the ones not staged (all of a new
file). The text is git's unified diff from the first `@@`, cut at 2 MB.
`lines` says whether its lines can be staged, unstaged or thrown away a few at
a time: a changed file git already tracks, not a new, deleted, renamed or
conflicted one, with all of its diff there.

`git_run`'s `action` has an `op`: `stage`, `unstage` and `discard` take
`files` (discarding a new file deletes it); `stage_lines`, `unstage_lines`
and `discard_lines` take a `file`, the `diff` text `git_diff` gave for it, and
`lines`, places among that text's lines (from 0), and change only those lines
(`git apply` of a patch made from them, which git refuses if the file no
longer is as that diff showed it). `discard` also takes the `seen` that
`git_discard_plan` gave with the files it puts back (`changed`), how many new
ones it deletes (`new_files`, a new folder's counted) and the name when that
is one (`new_file`). `discard` and `discard_lines` do nothing and answer
`changed: true` when a file isn't as it was then, or its diff is another one.
`commit` takes `message` and
`amend`; `fetch` fetches every remote; `pull` merges unless `pull.rebase` or
`pull.ff` says otherwise, or with `rebase: true` rebases the branch's own
commits onto what it pulled (stopping on conflicts as a rebase does); `push` sets the branch's upstream the first time,
on `origin` or the only remote; `undo_commit` moves the branch back one commit
and keeps its changes staged; `switch` takes a `branch` (a remote one makes or
checks out the local branch that tracks it); `create_branch` takes a `name`
and switches to it; `merge` takes a `branch`, local or remote, and merges it
into the one checked out (`merge --no-edit`; stopping on conflicts isn't a
failure: `state` becomes `merging` and the files show as conflicts);
`rebase` takes a `branch`, local or remote, and makes the branch checked
out's own commits again on top of it (stopping on conflicts with `state`
`rebasing`); `continue` goes on with a rebase, cherry-pick or revert once its
conflicts are staged (with git's messages, no editor), or commits a merge;
`rewrite` takes the commits `git_own_commits` gave (each `{sha, time_ms,
message}`, oldest first: those on no remote branch, back to the last merge, at
most 50, on top of `base`) as `{sha, squash?, message?}` in a new order, oldest
first, with that `base`, and makes them again so: `squash` folds a commit into
the one before it, and `message` gives the commit it makes (with those folded
into it) that message. It is an interactive rebase (`--autostash`, so changes
not committed are put aside and back) whose list of commits the daemon writes;
it fails when the commits changed since they were listed, and stops on
conflicts as `rebase` does. `note` says why older commits aren't offered;
`resolve` takes a conflicted `file` and a `side`, `ours` (the branch checked
out, or while rebasing the branch's own commit) or `theirs`, and stages that
side's version of all of it (deleting the file when that side did);
`create_tag` makes an annotated tag `name` (its message the name) on HEAD or
the commit `sha`; `delete_tag` deletes the tag `name` here; `push_tag` pushes
it to the upstream's remote, else `origin` or the only one; `stash` (with an optional `message`, new files included)
and `stash_pop`; `abort` stops a merge, rebase, cherry-pick or revert; `init`
makes `path` a repository; and `set_user` sets the global `user.name` and
`user.email`. A failure's message is git's own.

`git_write_message` asks Claude Code (`claude -p` with the small model and no
tools) or else Codex (`codex exec` in a read-only sandbox), or the `agent`
named, for a message for the staged changes. It is given the recent commit
subjects and the staged diff, at most 4000 bytes of each file and 40,000 in
all, and returns the summary line, the rest as `body`, and which agent wrote
it. It runs the agent as its CLI, signed in as the user is in a terminal.

`list_kernelspecs` lists the kernels in Jupyter's standard folders and also
those inside conda environments, pyenv versions and the environment of the
first Python on `PATH`, which need no `ipykernel install`. Kernels found in a
conda environment are named `conda-env-<env>-py` (or `-r`), as
nb_conda_kernels names them, and run with the environment activated. `env`
names the environment a kernel runs in. `list_project_kernelspecs` lists
the environments inside a project's folder first: `.venv`, `venv`, `env` and
`.conda` as `project-venv-py` and so on, and pixi's as
`project-pixi-<env>-py` (or `-r`).

## Completion and language servers

Kernel completion uses Jupyter `complete_request` on the existing shell channel:

```json
{"id":80,"method":"complete","params":{"session":"kernel-id","code":"import os; os.pa","cursor_pos":16}}
{"type":"response","id":80,"result":{"matches":["os.path"],"cursor_start":11,"cursor_end":16,"metadata":{}}}
```

The reply above illustrates the shape; matches and replacement boundaries come
from the kernel. Offsets count Unicode scalar values, **not UTF-8 bytes or UTF-16
units**. This is separate from LSP positions below. Completion never creates a
run, changes execution count/history, or journals output. A busy/queued shell
returns `kernel_busy: kernel busy`; a completion that does not answer within
two seconds returns a bounded error rather than queuing more typing behind it.
Ark, IRkernel and ipykernel use the same standard request.
The currently pinned Ark implements that shell request with an empty completion
list (upstream limitation); do not invent runtime matches or execute code as a
fallback. Ark's LSP still supplies static/document completion. Runtime-sensitive
Ark suggestions require an upstream kernel implementation.

Kernel introspection uses Jupyter `inspect_request` the same way, with the
same scalar offsets, busy rule and two-second bound; the app asks it for a
call's signature where no language server answers (the Python Console):

```json
{"id":86,"method":"inspect","params":{"session":"kernel-id","code":"np.mean(a, ","cursor_pos":7}}
{"type":"response","id":86,"result":{"found":true,"data":{"text/plain":"Signature: np.mean(a, axis=None, …)\n…"}}}
```

The Console sends the entire draft to the session's kernel when Enter is pressed.

```json
{"id":87,"method":"is_complete","params":{"session":"kernel-id","code":"def f():"}}
{"type":"response","id":87,"result":{"status":"incomplete","indent":"    "}}
```

An `incomplete` reply adds a continuation line. `indent` is optional and carries
the kernel's suggested whitespace for that line. `complete` runs the draft,
`invalid` runs it to show the kernel's syntax error, and `unknown` runs it as a
fallback. A busy kernel or a request that cannot get an answer within one second
returns `unknown`. The check creates no run and leaves execution count, history,
and the journal untouched.

Language servers live on the daemon's machine, reached through the same wire
over Unix sockets or SSH; no client TCP connections or extra remote ports:

```json
{"id":81,"method":"lsp_start","params":{"project":"/data/project","language":"python","document_kind":"notebook","session":"kernel-id"}}
{"type":"response","id":81,"result":{"lsp":"language-id","capabilities":{"capabilities":{"positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":1,"save":{"includeText":true}}}}}}
{"id":82,"method":"lsp_send","params":{"lsp":"language-id","message":{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"general":{"positionEncodings":["utf-16"]}}}}}}
{"type":"lsp_message","lsp":"language-id","message":{"jsonrpc":"2.0","id":1,"result":{"capabilities":{"positionEncoding":"utf-16"}}}}
{"id":83,"method":"lsp_send","params":{"lsp":"language-id","message":{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///data/project/analysis.ipynb.sandhill.python.py","languageId":"python","version":1,"text":"import os\nos.pa\n"}}}}}
{"id":84,"method":"lsp_send","params":{"lsp":"language-id","message":{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///data/project/analysis.ipynb.sandhill.python.py"},"position":{"line":1,"character":5}}}}}
{"id":85,"method":"lsp_stop","params":{"lsp":"language-id"}}
```

Capabilities in these examples are abbreviated: use the full InitializeResult
returned by `lsp_start` or the synthetic `initialize` reply. The daemon initializes
the underlying servers once with workspace root, snippet support disabled and
**UTF-16 only**. Clients may use that result directly, or send standard
`initialize`/`initialized`; initialization params do not reconfigure the shared
servers. All LSP positions/ranges are zero-based UTF-16, including non-BMP text.
Send `didOpen`, full-text `didChange` (`contentChanges: [{"text":"..."}]`), `didSave`,
and `didClose`. Formatting and client configuration changes are not enabled.
Inner request IDs are private to each connection and may overlap; replies go
only to the requesting connection. Diagnostics/notifications go to subscribers.
`lsp_send` acknowledges forwarding, **not** the eventual LSP result.

One host exists per normalized `(project, language)`; `document_kind` is a
client hint and does not create another server. `lsp_start` subscribes the
calling connection. `lsp_stop` and disconnect detach it and release its open
documents; only the last subscriber's close reaches the server. Shared document
versions are normalized by the host. After all clients detach, a 60-second idle
grace shuts down the host. A crash sends
`{"type":"lsp_message","lsp":"...","message":{"jsonrpc":"2.0","method":"sandhill/lspExited","params":{"code":"lsp_exited","message":"..."}}}`
and fails outstanding requests; the next `lsp_start` creates a new host/id.
After reconnect/restart, start again and synchronize every open document's
**full text**; no replay or journal is available for language messages.

Python merges `ty server` (completion, hover, navigation) and `ruff server`
(diagnostics) into one language ID. ty diagnostics are off. Ruff selects
`E9,F63,F7,F82`: syntax/runtime-invalid constructs, invalid comparisons/control
flow, undefined names and unbound locals; no F401 unused-import or style noise.
The editor-only low-noise configuration deliberately avoids inheriting a
project's broad lint/style policy. Server requests for configuration and
capability registration are handled by the daemon, not by windows.
Discovery is `.venv/bin`, `venv/bin`, the selected project kernel's interpreter
directory (including conda), daemon/login PATH, then
`~/.sandhill/bin/{ty,ruff}`. The kernel interpreter, or the project's
Python environment when no live kernel exists, is passed to ty's
`initializationOptions.configuration.environment.python` (the `server`
subcommand has no `--python` flag). User environments are never modified.

The payload builder pins [ty 0.0.102](https://github.com/astral-sh/ty/releases/tag/0.0.102)
and [Ruff 0.17.5](https://github.com/astral-sh/ruff/releases/tag/0.17.5), with official
release archive SHA-256 values recorded in `app/build-server-daemons.sh`.
Linux x86-64 musl and Apple-silicon Mac payloads are verified before extraction.
SSH and local Mac attachment install into Sandhill's own bin directory with the
same per-component provenance/checksum ownership rules as Ark; uninstall
preserves changed/unowned programs and legacy backups.

R connects only to an existing Ark kernel in the project. Supply `session`
to select the document's kernel; otherwise the newest live matching session
is selected. Missing sessions return `ark_session_required` (UI: “Start the R
session for language features”); IRkernel returns an explicit unsupported error.
The daemon opens Ark's MIT `positron.lsp` comm with
`{"ip_address":"127.0.0.1"}`, receives
`{"msg_type":"server_started","content":{"port":12345}}`, and relays standard
Content-Length framed JSON-RPC over loopback TCP. Python uses identical framing
over stdio. Neither transport is exposed directly to the Mac.

For notebooks and mixed-language Quarto, the Mac concatenates matching-language
cells in document order, separated by two newlines, and keeps the cell/virtual-line
mapping. YAML, prose and fences are excluded; `#|` options remain code comments.
Use stable absolute **file URIs on the daemon's
machine**, e.g. `file:///data/project/report.qmd.sandhill.r.R` and
`file:///data/project/report.qmd.sandhill.python.py`, with `languageId` `r` or
`python`. These are in-memory documents, never files written by the daemon.
Avoid fragments (`#r`) and custom schemes: servers need a real project-relative
file path and a language extension for environment/import resolution. Percent
encode path bytes in URIs. Map diagnostics, completion edits and definitions
back to cells; discard stale asynchronous results. Diagnostics display waits
until save or 500 ms without typing; the server transport itself is immediate.
Versioned diagnostic notifications are rejected when their shared server version
is obsolete; the daemon translates accepted versions back to each connection's
document version, which the Mac checks before mapping ranges. Notebook editors
share one hover/diagnostic bubble owner, dismiss bubbles on scroll, and prefer
the diagnostic bubble over a symbol hover at the same squiggle.

## Events

```json
{"type": "event", "event": {"seq": 42, "session": "8f90…", "run": "f3d7…",
  "msg_type": "stream", "ts_ms": 1791681116453, "content": {"name": "stdout", "text": "hello\n"}}}
```

- `seq` increases across the whole daemon. To resume after a disconnect,
  subscribe with `since_seq` set to the last `seq` you saw.
- Without `since_seq`, `subscribe` sends only new events.
- Kernel outputs keep their Jupyter `msg_type` and `content`: `stream`,
  `display_data`, `update_display_data`, `execute_input`, `execute_result`,
  `error`, `clear_output`.
- Daemon events use a `sandhill.` prefix:
  - `sandhill.run_started` `{code, cell, quiet?, by?}`: always the first
    event of a run. `quiet` and `by` are as given to `execute`.
  - `sandhill.run_finished` `{status, execution_count?}`: `status` is the
    kernel's `ok`, `error` or `aborted` (dropped behind an error, before it
    ran), or `unknown` if the run ended while no daemon was connected to hear
    the reply.
  - `sandhill.session_ended` `{reason}`.
  - `sandhill.view` `{title}`: the run called `View(x)` (R) or `%view x`
    (Python), and `title` is what it was given, as typed (`seu@meta.data`).
    Ark's `View()` opens a `positron.dataExplorer` comm, which the daemon
    reads and closes; IRkernel and IPython sessions get a `View` and a
    `%view` when they start, which send a display_data of type
    `application/vnd.sandhill.view+json`. Neither is journaled as output.

## Terminals and agents

The daemon keeps terminals: a shell (`kind` `shell`, the user's login shell)
or a coding agent (`claude` for Claude Code, `codex` for Codex).
Each CLI runs unmodified under a terminal holder on the daemon's machine.
`list_agents` says which agent CLIs are installed, and how to install the
others.

`TerminalInfo` is `{id, kind, title, cwd, project?, created_ms, started_ms,
running, exit?: {code?, signal?, ended_ms, idle?}, end, options?, agent?,
outdated?, name?, job?, output_paths?, version?}`. `started_ms` is when its program last started. `end`
is the number of output bytes so far. `options` is what the agent was started
with: `{model?, effort?, permission?, documents?, code?, pin?, web?, refs?, account?, fork?, fork_before?}`,
where `permission` is `supervised`, `edits`, `auto`, `full`, `plan`,
`restricted` or `ask`, `code: "console"` sends the agent's code to the
Console (below), and the rest are the message box's choices (below).
`name` is what the user named it with `rename_terminal` (a blank `name`
takes it away). `outdated` is true for an agent that
another build of sandhilld started, such as before an update: it keeps that
build's MCP server, hooks and instructions until it is started again, so the
app suggests a new session. Without `cwd`, a terminal starts in the `project`
folder, else the home folder. An agent's `prompt` is its first message, which
it answers as it starts.
For Codex, `options.fork` is the source terminal ID for a new conversation.
The bridge reads its `agent.thread`, copies its chat entries through the new
terminal host (preserving timestamps and `revert` markers, assigning sequential
entry numbers), then calls `thread/fork`. The new conversation gets its own
thread; restarting it resumes that thread rather than forking again. A source
without a thread produces a visible chat error.

`options.fork_before`, with `options.fork`, makes a version of a Codex or
Claude Code conversation (`docs/design/ai-branches-plan.md`): a new
conversation that changes the source's message of turn `fork_before`. Its
chat starts with the source's entries of the turns before that message,
wherever they were written, and the notes before it, with their timestamps.
Its `version` is `{group, source, turn}`: `group` the first conversation of
its versions (every version names it), `source` the conversation it was made
from, and `turn` the message it changes. It keeps the source's `name`.
Codex's bridge forks the source's thread through the turn before
(`thread/fork` with `lastTurnId`, the turn found with `thread/turns/list`),
or starts a new thread when the first message changes. Claude Code starts
with `--resume <session> --fork-session`, which copies the session and leaves
the original as it was; a Claude Code without `--fork-session` is refused.
The version's agent then has the whole conversation in its memory: the app
takes the turns from the changed message out by Claude Code's rewind menu
before it sends the new message. The app sends the version's message once
the agent says its conversation started (`session`); `prompt` isn't used.
An unknown `turn` fails with "That message is no longer in the
conversation."; an agent that no longer has the source's conversation fails
with "The agent no longer has this conversation here, so no version was
made."


`restart_terminal` starts a terminal's program again in the same terminal,
ending it first if it still runs (an exit with `ended_ms` before the new
`started_ms` is the old program's). Its output and conversation go on where
they were. An agent resumes its conversation: Claude Code the session its
hooks last reported (`agent.session_id`) and Codex its thread
(`agent.thread`). `options`
replace the ones it started with, so a Claude Code conversation can go on in
a mode it can't switch to while running, such as `full`. `prompt` is a
message to go on with.

`options.account` selects an ID from `list_agent_accounts`; omitted means
the agent's default login. To switch accounts, wait for the current turn to
finish or ask the user to stop it, then call `restart_terminal` with the
replacement options and account ID. This is always a user action, never
automatic quota rotation. The terminal ID, retained output and conversation
stay the same. Claude Code resumes its session and Codex resumes its
thread. An account change writes a journaled chat entry of kind
`account`, displayed as "Switched to <account>", so reconnecting clients
replay the same divider.

The daemon stops a resumable agent after 30 minutes with no input, output
or agent report, only while its reported state is `idle`. Busy agents and
agents waiting for an answer are never stopped this way. This requires
a reported `session_id` for Claude Code or a reported `thread` for Codex.
The stop uses the same gentle hang-up as `stop_terminal`, keeps the
conversation, and sends the usual terminal exit to followers with
`exit.idle: true`. This flag is omitted when false, including manual stops.
The next message resumes the ended conversation through `restart_terminal`;
the new run does not inherit the idle exit.

For integration tests only, `SANDHILL_TEST_AGENT_IDLE_MS` on the daemon
process shortens the inactivity limit in milliseconds (positive integers;
invalid/zero values use 30 minutes). The daemon reads it once when serving
starts and checks every quarter of that limit, capped at once a minute.
Activity is measured in the terminal host, including while clients or the
daemon are disconnected; no extra filesystem polling is needed for it.

After `subscribe_terminal`, output arrives as

```json
{"type": "terminal", "terminal": {"terminal": "3f2a9c1e04b7", "offset": 1024, "data": "<base64>"}}
```

`offset` is where `data` starts in the terminal's output, so a client that
reconnects subscribes with `from` set to the end of what it has. Without
`from`, the replay starts at the recent output (the last MiB, from a line
start). The reply's `from` is where the replay really starts; it is later
than asked when that output is no longer kept (the last 4 MiB are). Other
terminal messages carry `agent` (what an agent reported, below) or `exit`.

Historical output is marked `replay: true` (omitted/false for live data).
Render it without sending terminal protocol replies back to the process.
An escape sequence begun in replay remains historical through its terminating
byte, even when the rest arrives in a live chunk; later live queries still
receive their normal replies. The daemon snapshots the host's exact output
boundary before reading retained log bytes, including for old terminal hosts
that have not restarted. Older daemons do not send this marker and need an
upgrade to provide replay-safe terminal emulation.


Agents report through hooks that run `sandhilld terminal-event`: `agent` is
`{state: "busy" | "waiting" | "idle", message?, mode?, session_id?, status?, ts_ms}`.
`waiting` means it asks the user something (a permission prompt, a question).
`mode` is Claude Code's permission mode as its hooks last reported it
(`default`, `acceptEdits`, `plan`, `auto`, `bypassPermissions`...), so a mode
changed in the terminal shows.
`status` comes from Claude Code's status line: `{model?, model_id?, context?,
context_size?, effort?, rate_limits?, cost_usd?, version?, last?, total?,
duration_ms?, api_duration_ms?, lines_added?, lines_removed?}`. `context` is
the percentage of the context window in use, `context_size` is tokens, and
`rate_limits` is the plan's 5-hour and weekly use. `last` has token counts
`{input?, cache_read?, cache_write?, output?}` from the current request;
`total` has conversation token counts `{input?, output?}`. Cost is USD at API
prices, durations are milliseconds (wall time and API time respectively), and
line counts are conversation additions/removals. Missing measurements are
omitted, including `last` when Claude reports no current usage.

Claude Code's hooks also record its conversation, so the app can show it as
a chat while the agent runs unmodified in its terminal. With `chat_from`,
`subscribe_terminal` also sends the conversation from entry `chat_from` on (0
for all of it), then each new entry, as terminal messages with `chat`:
`{seq, event}`. Each `event` has a `kind` and `at_ms`:

- `prompt {turn, text, place?}`: the user's message, with where they were.
- `text {turn, message, index, text, final}`: part of a reply.
- `step {turn, id, tool, input}`, then `step_done {turn, id, output, ms}` or
  `step_failed {turn, id, error, interrupted}`.
- `ask {turn, id, tool, input, remember?, scopes?, step?}`: the agent waits
  for permission, or for answers to `AskUserQuestion`, until an
  `answered {id, answer}` entry. `remember` is what allowing it for the chat
  or the project would also allow from then on (`Bash(npm test:*)`,
  `files in /data`); `scopes` says which of `chat` and `project` it can be
  allowed for, when not both. `step` is the id of the step it is about, when
  the agent says (Codex); otherwise it is the latest step of that tool with
  the same input.
- `stop {turn}`, and `session {source, model?}` when a session starts,
  resumes, is cleared or compacted.
- `error {turn?, text}`: something went wrong, such as a turn Codex couldn't
  start or finish; without `turn` it is about the conversation.
- `revert {turn}`: Codex undid this exchange. Remove every entry with that
  turn ID, including the user's `prompt`, when applying or replaying the log.
  The append-only log retains those entries and this marker.
- `account {account, name}`: the daemon's account-switch divider, where
  `account` is the selected account ID and `name` its display name. It is
  retained across terminal restarts and replayed with the conversation.

`answer_terminal` answers an `ask`: `answer` is `{behavior: "allow" |
"deny", scope?: "once" | "chat" | "project", answers?: {question: answer}}`.

The Restricted and Ask modes (`permission` `restricted` and `ask`) are
Sandhill's own: `agent.guard` says which is on. It is set from the mode an
agent starts in, and by `tell_terminal` with `{kind: "set", permission}`
for any agent (Codex also takes the mode itself). For Claude Code, which
runs in its default mode underneath, the hook before each step enforces it:
in Restricted mode it asks the user about every step (an `ask` with `step`
and `scopes: []`, so it is allowed once at a time), and in Ask mode it blocks
steps that change something, with a `step_failed` entry saying so. Codex
runs Restricted with its `untrusted` approval policy and Ask in a read-only
sandbox that never asks. In Ask mode, each message tells the agent it is
read-only, and Sandhill's MCP tools that change something refuse.

Codex runs differently: `start_terminal` with kind `codex` runs Sandhill's
bridge, `sandhilld codex-chat`, in the terminal, and the bridge runs
`codex app-server` and writes the conversation and the agent's reports
itself, from what Codex sends. In Chat mode the terminal shows a transcript. Codex's
steps take the shapes above where there is one (`Bash`, `TodoWrite`,
`mcp__sandhill__add_cell`); its own are `apply_patch` (`{changes: [{path,
kind: "add" | "delete" | "update", diff, move_path?}]}`, `diff` being the
whole file when added or deleted) and `reasoning` (`{text}`, its summary of
what it is thinking). `permissions` asks for more access
(`{reason, permissions}`). What the user does in the chat goes to the bridge
with `tell_terminal`; `command` is one of `{kind: "say", text}`,
`{kind: "interrupt"}`, `{kind: "set", model?, effort?, permission?}` (from
the next turn on; `model: null` is Codex's default), `{kind: "compact"}`,
`{kind: "undo"}` and `{kind: "login", method: "browser" | "code"}`.
Undo calls `thread/revert` before the most recently ended durable turn and
appends `revert` with that turn's ID on success. It refuses while a turn runs
or when there is no exchange, and reports failures as chat errors. It changes
conversation history only, not local files. Commands sent while the bridge
isn't connected wait for it. Its `agent` reports also have `thread` (Codex's
thread id), `permission` (the mode it is in, named as in `options`), `models` (`[{id, label, efforts?,
effort?, default?}]`), `account` (`{type, email?, plan?}`, or null when it
isn't signed in), `auth_required` and `login` (`{url, code?}` while signing
in, or `{error}`).
Codex's `agent.status` also carries `context` (percent), `context_size` (tokens),
`last: {input?, cache_read?, cache_write?, output?, reasoning?}` and
`total: {input?, output?, reasoning?}` (all token counts). Last-request `input`
is `max(0, inputTokens - cachedInputTokens)`; total input includes cache hits.
Reasoning is the agent's reported reasoning output, not extra output to add
to `output`. Counts remain available even without a known context window.
`instructions`, when supplied, is an array of absolute instruction-source
paths from thread start/resume/fork; it survives subsequent status updates.
Undo leaves usage to the next Codex token-usage notification rather than
estimating a replacement.


The Codex bridge accepts `{kind: "view", mode: "terminal" | "chat"}`.
Terminal mode hands the existing terminal to the unmodified native CLI
(`codex resume <thread>`) with the same working directory, model,
permission settings and Sandhill MCP configuration. The bridge releases
the thread first. Chat commands received during the handoff wait until
Chat mode resumes. `terminal_input` reaches the native interface directly.
Returning to Chat requests the native CLI's exit, waits for it to finish,
then resumes the same thread and imports new turns from Codex's history
API. A native CLI exit also returns to Chat.

The bridge reports `agent.view_mode`: `switching_terminal`, `terminal`,
`switching_chat` or `chat`. Clients give the terminal keyboard focus in
Terminal mode and withhold the composer until the bridge resumes.
`agent.thread` stays the same across both modes.

Each agent starts Sandhill's MCP server, `sandhilld mcp --project <folder>`.
Its tools reach the user's live sessions through this
same protocol: `list_sessions`, `list_variables`, `run_code` and
`get_outputs`, `get_console`, `get_plots`, `view_table`, `get_viewer`, `get_help` and
`list_packages`; and the user's documents (below): `get_focus`, `read_cells`, `add_cell`,
`edit_cell` and `delete_cell`. Claude Code's prompt hook (`terminal-event prompt`) adds what
the user added with @ and # to each prompt, never where the user is; the agent
asks `get_focus` for that.

`notes_read` reads the project notes and `notes_suggest` suggests a section
for them, which the client shows as a card. The start option `suggest_notes:
false` (`sandhilld mcp --no-notes-suggestions`) leaves out the second and
every word about it. A conversation keeps the choice it was started with;
without one, it suggests.

`view_table` accepts `view: "current" | "original"`. When the requested
path/session matches `Focus.table`, the default is `current`: use its sort,
filters and hidden columns, and say `filtered N of M rows` in the result.
The focused session is also the default for that object. `original` ignores
those view settings. Without a matching focused table the original is read.

`get_viewer {session?}` reads the latest journaled Viewer page of that session
(an unambiguous session ID prefix is accepted), or the project's latest
page when omitted. It is read-only and allowed in Ask/Plan. Its text item
contains JSON `{title, widget_types, visible_text, tables, plot_series,
limitation, truncated}`. Widget types include `DT`, `plotly`, `leaflet` and
other htmlwidgets names. HTML/DT tables return up to 20 rows, 100 columns,
and 20 tables; plotly returns up to 100 traces with `{type, name, point_count,
axis_titles}`. Visible text is at most 16 KiB, individual cells/names 1 KiB,
and the entire serialized MCP result is at most 64 KiB, reducing tables,
series and text further as needed. Script source is never returned and
JavaScript is never executed. This is saved page content, not a live browser
snapshot: in-page plotly zoom, DT filtering/sorting, leaflet navigation,
and dynamic content without declarative widget data are unavailable.

### Skills

Skills are device-wide folders with a `SKILL.md`, installed only after the
user confirms the preview. `list_skills` returns installed skills by name
and the pinned Suggested catalog with installation status.

`preview_skills` accepts a tagged `fetch`: `git {url, commit?}`,
`suggested {id}`, `update {name}`, `zip {label, base64}`, or
`files {label, files, source?}`. Each file is `{path, base64, executable}`.
Git accepts `owner/repo`, GitHub repository and `/tree/<ref>/<folder>`
addresses, or another git URL. A shallow fetch records the exact commit;
Suggested uses its catalog pin, while Update fetches the repository's
current HEAD and restricts discovery to the installed skill's folder.
Uploads cannot be checked for updates. Export followed by Files with
`source` keeps the original Git source when copying between devices.

Previews live in `skills/.incoming/<token>/` under the daemon's state
folder. Tokens expire after one hour; each preview removes old incoming
folders. Install consumes its token, including on failure. It installs
only the selected names, replacing an existing folder when requested.
`skills/<name>/` keeps the files and executable bits; `skills/index.json`
records description, source, enabled state, install time, counts, scripts,
licence and a SHA-256 digest. Index writes use a temporary file and rename;
the daemon serializes skill operations. Replacement preserves the on/off
state.

Discovery looks for `SKILL.md` up to six folders deep, skipping `.git`.
Each candidate includes its whole folder tree and needs frontmatter
`name` and `description`. Names are lowercased, unsafe characters become
hyphens, outer dots and hyphens are trimmed, and the result is at most
64 characters. Empty names are refused. Candidates with symlinks, escaping
paths, more than 20 MiB or 2,048 files are refused. Duplicate names in a
preview are refused after the first. Git trees and uploads are limited to
100 MiB; zip archives and folder uploads to 10,000 entries. Zip paths and
symlinks are checked before extraction. Mac metadata files are ignored.
Script paths are shown in the preview. A nearest ancestor licence inside
the fetched tree is copied as `LICENSE` when the skill has none.
`replaces` signals a name already installed; `changed` compares file bytes,
relative paths and executable bits to the installed digest.

Every agent gets the read-only MCP tool `get_skill`. With no name it lists
enabled skills as `{skills: [{name, description}]}`. A name returns
`{name, description, path, files, text}`, with `SKILL.md` as the text.
`file` reads another relative UTF-8 text file inside the skill, at most
256 KiB, with no `..` components or symlinks. Disabled or missing skills
are not readable through this tool. Enabled skills appear in
`agent_commands` as `kind: "guide"` picks that instruct the agent to read
the skill first. Sandhill does not write to agents' own skill folders or
run installed scripts on their behalf.

### Connectors

Connectors are MCP servers added per device: a web address or a program.
`list_connectors` reads the index without connecting. `add_connector` takes
`suggested {id}` or `custom {title, spec, secret?, client_id?}`; a spec is
`http {url, header?}` or `command {command, args, env}`. Add initializes
the server and lists its tools before saving anything. Suggested entries
use their ids; custom names are lowercased safe title slugs with numeric
suffixes for duplicates. `sign_in` identifies account-based services.
Only Suggested entries may be queried without approval, either as a
read-only connector or for a tool the service marks read-only.

The state folder's `connectors/index.json` records enabled state, source,
cached tool summaries and the last error. `connectors/secrets.json` keeps
header values or OAuth tokens by name, mode 0600 from creation. Both use atomic writes;
mutations are serialized. Replies, agent tool results, errors and exports
never include secret values. Export returns a Suggested id or a Custom
definition without its secret or tokens, keeping a client id the user typed,
for Add and a separate browser sign-in on another device.

The daemon speaks MCP 2025-06-18, 2025-03-26 and 2024-11-05 over stdio or
Streamable HTTP (JSON and SSE, session ids, protocol-version headers and
one reinitialization on an expired session). Initialization precedes the
initialized notification and paginated tool discovery. Calls time out at
60 seconds, including initialization; tool results over 1 MiB of JSON
are replaced with a truncation notice. Program connectors share one child
across conversations, use the user's login PATH, and stop after ten
minutes unused, when disabled or removed, and with their daemon.

Suggested BioMCP is downloaded only on Add, checked against the catalog's
pinned SHA-256 and extracted into `connectors/bin/biomcp-<version>/`.
BioContextAI requires uv on the device; Open Targets uses its web address.
Consensus, Synapse, Wiley Scholar Gateway and BioRender use browser sign-in.

An Add or Test error starting with `Sign-in needed:` (`CONNECTOR_SIGN_IN`)
asks the app to offer browser sign-in; it is also stored on a connector
whose account needs signing in again. A 401 without an OAuth description
keeps the ordinary sign-in-or-key error.

`begin_connector_sign_in` takes `target: {kind: "add", add}` or
`{kind: "existing", name}` and an app-owned `http://127.0.0.1:<port>/…` or
`http://localhost:<port>/…` redirect. The daemon discovers RFC 9728 protected
resource metadata and RFC 8414/OIDC authorization metadata, registers
Sandhill dynamically (RFC 7591), or uses the custom client id. It returns
the service name, random state and authorize URL carrying a PKCE S256
challenge, resource and scopes. Pending sign-ins stay in memory for 15
minutes and disappear on daemon restart.

`finish_connector_sign_in` consumes the state even on refusal. The daemon
exchanges the code using its private verifier and exact redirect, then
connects and lists tools before saving an Add. Tokens stay on that device
in `secrets.json`: access token, refresh token, expiry, token endpoint,
client id, optional client secret, resource and scope. Legacy header-string
entries remain supported. Bearer tokens are refreshed within 60 seconds
of expiry and once on a 401; failures require signing in again. Tokens,
codes, verifiers and client secrets never appear in replies, exports,
agent tool output or daemon logs.

Agents get `list_connectors {connector?}`: without a name, cached
`{connectors: [{name, title, description, read_only, tools: [{name,
description, read_only}]}]}` for enabled connectors; with one, live `{name, title,
read_only, tools: [{name, description, inputSchema, read_only}]}` with full tool
descriptions. `query_connector {connector, tool, arguments}` is read-only
and refuses custom connectors; a Suggested connector also allows querying
its individually read-only tools. Unknown tools trigger one cache refresh.
`call_connector` takes the same arguments
but is not read-only and is refused in Plan mode. Both preserve the
server's text/image content and tool-error flag. Missing or disabled
connectors are unavailable to agents; call failures update the row's
error. No connector is written into an agent's own settings.

### Agent accounts

Accounts belong to the device running the daemon, not to a project or to
the app. `AgentAccount` is
`{id, kind, name, method, default, signed_in?, identity?, usage?}`.
`kind` is `claude` or `codex` and `method` is `login`. `signed_in` is
omitted when unknown, rather than reporting a
failed query as signed out. `identity` is the email or name the official CLI
reports. `usage` holds the last reading as
`{rate_limits: {<window>: {used_percentage, resets_at?}}, observed_at_ms}`.
Clients retain its timestamp and do not treat a missing reading as zero use.

`list_agent_accounts` synthesizes a "Default" account for each supported
agent, with `id` equal to its kind and `default: true`. These represent the
agent's existing login and cannot be renamed or removed. Added accounts
have stable IDs `<kind>:<slug>` and `default: false`; display names are
independent of IDs. Without `refresh`, listing uses the last known state.
With `refresh: true`, it asks the official CLIs about login and usage;
Sandhill does not extract OAuth credentials. The older `agent_accounts`
and `agent_accounts_query` calls remain read-only provider snapshots, not
the account registry.

For Claude and Codex, `add_agent_account` creates
`~/.sandhill/accounts/<kind>/<slug>/` with Sandhill metadata
in `account.json`. Runs receive that folder as `CLAUDE_CONFIG_DIR` or
`CODEX_HOME`. Extra Codex accounts use
`cli_auth_credentials_store="file"` for that run, keeping their login out
of a shared keyring.

The account folder links to the user's existing agent folder:

| Agent | Shared links |
|---|---|
| Claude | `projects`, `settings.json`, `CLAUDE.md`, `agents`, `commands`, `skills`, `plugins`, `todos` |
| Codex | `sessions`, `archived_sessions`, `config.toml`, `AGENTS.md`, `prompts`, `skills` |

Claude's `.credentials.json` and `.claude.json`, Codex's `auth.json`,
and Codex's SQLite databases are not linked. Links are created only inside
Sandhill's account folder. If missing, Sandhill creates only the empty
default `projects` (Claude) or `sessions` (Codex) directory so the shared
history link resolves. Optional links are made only for existing targets;
Sandhill does not create their files or directories or change credentials.
Removing an added account deletes its Sandhill-owned folder and login,
not the shared targets or the default login. Removal fails while a running
conversation or sign-in terminal uses that account.

`sign_in_agent_account` opens a terminal of kind `login` running the
agent's own interactive sign-in with that account's environment. Clients
display and subscribe to it as a terminal; Sandhill does not fill in,
read or copy login tokens.

`start_agent_sign_in` signs a Codex account in through Codex's own
`account/login/start` in `codex app-server`, started in the account's
environment (an added account's `CODEX_HOME` and file-backed login, as its
runs). It returns Sandhill's `login` id and where to go: `url`, Codex's
sign-in page for a browser on the same device, or with `code: true` the page
where `code` is entered, from any device (for a server). The daemon keeps
the app-server running until Codex reports `account/login/completed`, the
sign-in is cancelled or 15 minutes pass, then reads the account again
(`account/read`, never its limits) so `list_agent_accounts` shows it signed
in. One sign-in waits at a time: starting another ends the one waiting.
`agent_sign_in_state` answers once the sign-in has ended (`finished`: whether
it signed in, and `error` when it did not), or after `wait_ms`; a `login` the
daemon no longer knows, as after a restart, reads as ended. Claude Code has
no such call: it signs in only in its own screens (`sign_in_agent_account`).
Each account's `plan` is the plan its agent reports (Claude Code's
`subscriptionType`, Codex's `planType`), when signed in.

Codex accounts' `usage.reset_credits` is `{available, expires_at, next_id,
observed_at_ms}`, read from Codex's `account/rateLimits/read`
(`rateLimitResetCredits`): how many banked resets are left, when the
soonest one expires (Unix seconds, null when it does not or details are
absent) and its id. `use_agent_reset` spends one through Codex's own
`account/rateLimitResetCredit/consume`, in the account's home, with the
`credit` asked for (else Codex picks) and a fresh idempotency key, then reads
the account again. `outcome` is Codex's: `reset`, `nothingToReset` (no limit
is used enough for a reset yet), `noCredit` or `alreadyRedeemed`. Claude Code
has no official way to report its limit resets, so Claude accounts never
carry `reset_credits`.

### Conversations kept with the project

A project keeps its agent conversations in its folder unless its settings
say `chat_history = machine`, so they go with the folder to another
computer (a portable drive, a synced copy). Each conversation still runs in
a terminal on the machine; every few seconds the daemon copies what changed
to `.sandhill/agents/<terminal id>/`, which `.sandhill/.gitignore` lists:

- `conversation.json`: its title, agent, options, `resume` (the agent's
  session, thread or conversation), `session_file`, `machine` (the one it
  last ran on) and, while it runs, `running_ms`, renewed every minute.
- `chat.jsonl`: the chat entries, as the terminal keeps them.
- `session.jsonl`: the agent's own copy of the conversation, from the
  `transcript` path the agent reports (Claude Code's transcript, Codex's
  newest rollout). `session_file` is that file's name. When another file
  takes its place and the old one isn't on this machine, its copy stays as
  `session-<ms>.jsonl`.

Both files only grow, so the longer copy is the newer, and the daemon copies
what one side has beyond the other: this machine's news to the folder, or
another machine's news into an ended terminal here. Only the machine with
news, else the one that wrote last, writes `conversation.json`.

`open_project` makes an ended terminal (with the project's path on this
machine as its `project` and `cwd`) for each conversation in the folder
that this machine doesn't have; `list_terminals` does again for the projects
opened since the daemon started. `restart_terminal` first puts
`session.jsonl` back, under its own name, where the agent looks (Claude Code's
`~/.claude/projects/<the path, every character but letters and digits made
a dash>/<session>.jsonl`, or under Codex's `~/.codex/sessions/`) and resumes
it. A file that is there gets only what the copy has after its end; what an
agent wrote is never changed. Codex keeps a thread in one file, and after
each turn taken out (`thread/revert`) goes on in a new one that holds only
what came after and names the file it goes on from, so `session.jsonl` isn't
put where the files before it aren't.

An agent starts afresh in the same chat when its record isn't on this
machine, when one of a Codex thread's files goes on from itself, is gone or
is too short, or when Codex refused the thread at the last start (its report
then has `refused`: the thread). The chat gets `{kind: "session", source:
"afresh", text}`, whose `text` tells the user what the agent knows now, and
the agent is told with the next message, outside the message's own text.
`.sandhill/agents/<id>/earlier.md` is the chat as text, without the agent's
steps and the turns taken out: Codex gets that text with the message, Claude
Code is told to read the file (the last 200,000 bytes of a longer one). What
is told, and the turn it was told with, is in the terminal's
`earlier-note.json`; once that turn is taken out, the next message tells it
again, as does the first message of a version that starts before it.
`restart_terminal` fails while `conversation.json` says another machine runs
the conversation.
`close_terminal` removes the folder's copy too, all but a
`conversation.json` with `removed_ms` and the machine that removed it (no
title or chat). For a Codex conversation it then archives the
conversation's thread in Codex (`thread/archive` from an app-server started
for it, as the conversation's account), so a conversation or a version
removed in Sandhill leaves Codex's lists too (Q1526); a failure is logged
and changes nothing else. The other machines then remove theirs at their next copy, and
`open_project` doesn't bring it back; `restart_terminal` fails with "This
conversation was removed on ...". One still running on another machine stays
there and goes back to the folder, so nothing in use is lost. Logins never
move.

Older records can contain other agent kinds. History can read the saved
`prompt` and `text` entries from these records. `restart_terminal` supports
the two current agent kinds.

### Jobs

`start_job` runs a long script or pipeline in the background, in a terminal of
kind `job`, so it goes on when the app disconnects or the daemon restarts, and
its output is its log (`subscribe_terminal`, as above). `job` in its
`TerminalInfo` is what it runs, `{path?, command?}`. It runs in the user's
login shell, started as an interactive one so that conda and modules are set up
as in their Terminal, in `cwd`, else the project folder, else the script's
folder, with the project's env files. `path` is a script, which runs with the
program for its kind:

- `.R`: `Rscript`, and `.py`: `python`, each from the environment of the
  project's kernel for the language (its settings, else what its files point
  to), with that environment's `bin` first on `PATH`; without one, the shell's
  `Rscript` or `python3`;
- `.sh`: `bash`; `.nf`: `nextflow run`; `.smk` or `Snakefile`: `snakemake
  --snakefile` (with `--cores all` when nothing else is said);
- `.qmd`/`.Rmd`: `quarto render <absolute-file>`, using the same Quarto
  discovery as previews. `.md` is not treated as a render job. Rendering
  starts in the document's directory even when a different `cwd` is given;
  Quarto discovers the containing project and applies its own project rules.
- any other file runs itself, if it is executable.

`command` is the arguments after the script, or without `path`, a command line
for the shell. A job's `title` is the script's name or the command line.
`restart_terminal` runs a job again as it was started, its log going on;
`stop_terminal` ends it (and works for any terminal), keeping it and its log;
`close_terminal` removes it. While it runs, `system_stats` says how much CPU and
memory it uses.

Quarto rendering uses a fresh process, not live kernel variables. Missing
Quarto is an error with installation advice. On a successful render, the
independent terminal host parses Quarto's `Output created: ...` lines
(including chunked output and terminal escape sequences), resolves existing
output files relative to the document directory, and persists their canonical
paths. They appear as `output_paths: ["/data/project/report.html"]` in
`TerminalInfo` and the terminal finish message alongside `exit`. This uses
Quarto's actual outputs, including format/project output choices, rather than
guessing extensions. Failed renders and restarted jobs clear previous outputs.
The paths remain available after app close or daemon restart. Clients can
open HTML with `serve_page`, or PDFs with the existing file-preview calls.

```json
{"id": 22, "method": "start_job", "params": {"path": "/data/project/report.qmd", "project": "/data/project"}}
{"type": "terminal", "terminal": {"terminal": "job-id", "exit": {"code": 0, "ended_ms": 42}, "output_paths": ["/data/project/report.html"]}}
```

### Experiment design

The Bulk RNA-seq and Bulk ATAC-seq Guides' first step, used before
sequencing (`docs/design/done/experiment-design-plan.md`). Connect to the
daemon on the device the plan is kept on; text paths are on that device. In Rust the
requests are in `Call` and the types in `crates/proto/src/design.rs`.
No kernel, R, Python or AI helper runs: the daemon works the
suggestions out from its own rules (`assets/quick/design-rules.json`).

| Method | Parameters | Result |
|---|---|---|
| `guided_create_plan` | `kind`, `parent`, `name` | Absolute project path |
| `guided_design_advice` | `answers` | `DesignAdvice` |
| `guided_design_save` | `project`, `answers` | `DesignAdvice` |
| `guided_design_sheet` | `project` | `DesignSheet` |
| `guided_plan_reads` | `project`, `selection` | `GuidedAnalysis` |
| `guided_plan_counts` | `project`, `counts` (an absolute path) | `GuidedAnalysis` |
| `guided_continue_plan` | `kind`, `parent`, `name`, `design`, optional `step`, `files`, `selection` | Absolute project path |
| `guided_design_continued` | `project`, `continued` (`{host, path}`) | `GuidedAnalysis` |

**A plan.** `guided_create_plan` makes `parent/name` with `design/`,
`data/` and `results/` empty, the Explore card and the record, and
trusts the new folder. `kind` is `"bulk-rnaseq"`, `"bulk-atacseq"`,
`"western-blot"` or `"rtqpcr"` (phase 5 of
`docs/design/western-qpcr-plan.md`; a bench plan stays on This Mac);
any other is refused ("Only Bulk RNA-seq, Bulk ATAC-seq, Western blot
and RT-qPCR can be planned in Sandhill."). A bench plan's answers add
`blot` or `qpcr` (its own questions), its advice a `layout` (the gel's
lanes or the plates' wells and their checks), and `guided_design_sheet`
writes `design/loading-order.tsv` or `design/plate-layout.tsv` with
`design/samples.tsv`, `design/design.md` and the PDF; its steps are the
Guide's with `design` first, and it waits for its pictures or exports
(`waits_for_bench_data`). A Western blot or RT-qPCR analysis made from
data has the step too, skipped. The name is refused
as `guided_create` refuses it ("A folder named “…” is already there.
Choose another name.", a name with `/` or `:` or a leading dot, a
parent that isn't a folder or can't be written). The record's `design`
is `{start: "planned", answers}` with the first answers: nothing picked,
groups `Control` 3 and `Treated` 3, and `kind` the plan's. Its steps
are the FASTQ order with `design` first (`design`, `reads`,
`count-reads`, `read-quality`, `samples`, `quality`, `changed`,
`pathways`, `report`), all `not-run`, until the reads or a count table
come; for Bulk ATAC-seq `design`, `reads`, `find-peaks`,
`read-quality`, `samples`, `quality`, `nearby-genes`, `changed`,
`motifs`, `pathways`, `report`.

**The record.** `GuidedAnalysis.design` is set when an analysis is made
and says whether it has the step. Every new Bulk RNA-seq and Bulk
ATAC-seq analysis has it: `start: "planned"` from `guided_create_plan`,
`start: "from-data"` from `guided_create`, `create_reads`,
`create_atac_reads` and `guided_create_geo`. Records
made before the step have none and never get it. A `from-data` design
with no `answers` is the skipped step; `guided_design_save` fills it in.
Its other fields are `suggestions` (as last shown), `rules_version`,
`rules_checked`, `sheet` (what Make the Sheet last wrote), `compared`
(one line per way the reads differ from the plan, once they came),
`sequenced` (what the reads are: `samples`, `paired`, `length`, the
shortest first read of any lane, `planned`, and the planned names
`missing` and the ones not planned, `extra`) and `continued` (`{host,
path}`: the analysis continued on another device). The daemon owns the field and the `design` step: `guided_save`
keeps both as stored.

**Answers.** Every field may be left out. `kind` (`bulk-rnaseq`, left
out, or `bulk-atacseq`; the daemon keeps it as the analysis's own and
drops the other kind's answers). `samples` (`cells`,
`tissue`, `whole-blood`); `kept` (`fresh`, `frozen`, `ffpe`; tissue
only for `ffpe`); `rich_in_blood` (tissue); `collected_in` (whole blood:
`rna-tubes`, `ordinary`, `not-yet`); `organism` (`human`, `mouse`,
`zebrafish`, `rat`, `own`); `find` (`changed`, `low-expressed`,
`splicing`, `new-transcripts`); `rna` (`mrna`, `all`, `small`);
`amount` (`over-100`, `10-to-100`, `under-10`, `not-measured`);
`quality` (`rin-over-7`, `rin-5-to-7`, `rin-under-5`, or for FFPE
`dv200-over-55`, `dv200-30-to-55`, `dv200-under-30`; `not-measured`
either way); `groups` (`[{name, samples}]`); `paired`; `collected`
(`at-once`, `in-batches`); `batches` (how many, when collected in
batches; no suggestion depends on it, and more than the people when
paired, or the samples otherwise, counts as that many); and Work It
Out's `work_it_out` (`{fold, variation}`, `variation` `inbred`,
`people` or `not-sure`). Bulk ATAC-seq answers `samples` (`cells`,
`tissue`), `kept` (`fresh`, `frozen`), `mito_rich` (tissue: heart,
muscle), `cells` (`50000-or-more`, `5000-to-50000`, `under-5000`,
`not-counted`), `organism`, `find` (`open-regions`, `footprints`,
`nucleosomes`), `groups` (each sample a replicate), `collected`,
`batches` and `work_it_out`; it has no pairs. Answers that don't apply
(how whole blood is kept, say) are ignored.

**Advice.** `guided_design_advice` saves nothing and never fails.
`DesignAdvice` has `complete` (every question needed is answered),
`summary` and `rail` (the page's and the rail's short lines),
`suggestions`, `work_it_out` (`[{fold, people, inbred}]` for 1.5, 2 and
3-fold changes, each at least 3), `work_it_out_sources`,
`rules_version` and `rules_checked`. Until `complete`, `suggestions` is
empty. Each suggestion has `rule`, `setting`, `label`, `group`
(`suggest`, `prepare` for Before sequencing, or `note`), `suggest`,
`why`, `sources` (`{id, short, url}`), `rule_of_thumb`, `checked` and,
for reads, `min_reads` (the lower bound Read quality compares with the
median), and for the read length `paired` (true: paired-end asked
for, false: single-end; left out: either) and `length_from` (the
shortest read suggested), which Your reads compares with the reads.

`guided_design_save` stores the answers and the suggestions they get,
and returns the same `DesignAdvice`. When the answers change (Work It
Out's choices aside) after the sheet was made, the `design` step goes
back to `not-run`; nothing else changes, and no later step is put out of
date. A record with no `design` is refused ("This analysis has no
Experiment design step.").

**Make the Sheet.** `guided_design_sheet` needs the folder trusted
("Restricted Mode: trust the folder … to make the sequencing sheet").
It refuses a record with no `design` (as above), one not filled in
("Fill in Experiment design first."), answers that aren't complete
("Answer every question first: the sheet needs them all.") and a
`design` that is a link ("design/ isn't a folder in the analysis.").
It writes `design/sequencing-request.txt`, `design/samples.csv`
(`sample,group`, then `replicate` for Bulk ATAC-seq, `person` when
paired and `batch` when collected in batches: each sample's batch from
1 when `batches` is set, else empty)
and `design/design.md`, then the PDF from a
Markdown-only `.qmd` with Quarto's Typst output, found as previews find
Quarto; the `.qmd` is removed afterwards. `DesignSheet` has `files` (the
three), `pdf` (`design/sequencing-request.pdf`, when made), `note` (why
there is none: no Quarto, a Quarto older than 1.4, or "The PDF wasn't
made; the plain text has everything." with Quarto's last lines) and
`date`. The step becomes `done`, with `sentence` the summary,
`facts.rail` the rail's line, `methods` the report's paragraph and the
files as `outputs`. The paragraph starts "The experiment was planned in
Sandhill before sequencing" for a plan and "The experiment's design was
recorded in Sandhill after sequencing" otherwise; the report puts it
first among the methods, and the slides a "Methods: Experiment design"
slide first. When the analysis has reads, `compared` and `sequenced`
are worked out again, the paragraph gets one more sentence where the
reads differ ("The reads arrived as paired-end 2×75 (paired-end,
2×100 or longer was planned), and 11 of the 12 planned samples were
sequenced (P4_T was not).") and `design.md` an "As sequenced" section:
a table with the plan beside what came (Samples and Reads; Strand and
Reads per sample once Read quality measured them, which `read_quality`
fills in), then the lines. The report adds what Read quality found
against the plan ("Salmon found the reads unstranded, though stranded
libraries were planned.", "The median was 12 million reads per sample,
against at least 20 million planned.").

**When the reads come.** `guided_plan_reads` takes a `selection` as
`create_reads` does, normally the plan's `design/samples.csv` as
`sample_sheet`, and needs the folder trusted ("… to use the reads for
the plan"). It refuses an analysis that already has reads or a count
table ("This analysis already has its reads or a count table."), one
not filled in ("Fill in Experiment design first."), a small RNA plan
("Sandhill can’t analyse small RNA yet: the plan and its sheet are kept,
and the reads aren’t counted here.") and a selection `create_reads`
would refuse. It links the reads into `data/` as `create_reads` does,
marks `reads` done with `data/reads.csv` as its output, sets the card's
organism and sources, and records `sequenced` and `compared`: the
planned samples missing or new ("Planned 12 samples; 11 arrived. P4_T
is missing.", "None of the samples is named as planned: Your reads
matches the sample sheet to them.") and the layout and read length
against the plan's, measured from each lane's first read ("Planned
paired-end, 2×100 or longer; these reads are single-end 75. They are
counted as they are."; for ATAC-seq "Sandhill finds the peaks in them
as they are."). The reads win: these are notes, never warnings. The
`design` step's paragraph gets the sentence and `design.md` its
section. A Bulk ATAC-seq plan's reads take each sample's group and
replicate from the plan when every included sample is named as planned
(`atac.needs_confirmation` false, `reads` done); otherwise they are
guessed from the names and Your reads asks to confirm them, as for an
analysis made from reads. The steps after it are today's
FASTQ steps; Read quality's notes from the plan (stranded, and the
reads' median against `min_reads`) are `design_quality_notes` in
`crates/proto/src/design.rs`, worked out from the record.

`guided_plan_counts` (Use a Count Table Instead…) needs the folder
trusted ("… to use the count table for the plan") and refuses an
analysis that already has reads or a count table (as above), a path
that isn't absolute, a file, or a table Sandhill reads, and a link it
can't make ("cannot link … into the analysis"). It links the table as
the `counts` input, `data/<file name>`, and the steps become
`design`, `samples`, `quality`, `changed`, `pathways` and `report`,
keeping the plan. Bulk RNA-seq only.

**Continue on another device.** `guided_continue_plan` goes to the
daemon on the device holding the reads. It makes `parent/name` there
as a plan of `kind` with the other project's `design` record (`start:
"planned"`, its answers kept to `kind`, nothing compared yet), its
`design` step when given, and `files` (`[{path, base64}]`, each
`design/` and one level only: "Only the plan's design/ files are
copied: …"), trusts it, then uses `selection` as `guided_plan_reads`
does, with the copied `design/samples.csv` as the sample sheet when the
selection names none. If the reads can't be used, the new folder is
removed and the refusal returned. `guided_design_continued`, on the
plan's own device, records `continued` and returns the record; a plan
that already has its reads or a count table is refused.

### RNA-seq from FASTQ

Connect to the daemon on the device holding the FASTQ files. Text paths
are on that device. In Rust the requests are in `Call` and the response
types are in `crates/proto/src/reads.rs`. On the wire use these method and
parameter names.

| Method | Parameters | Result |
|---|---|---|
| `find_reads` | `folder`, optional `single_cell` (false) | `ReadsFound` |
| `read_reads_sheet` | `path`, optional `single_cell` (false) | `ReadsSheet` |
| `create_reads` | `parent`, `name`, `selection`, optional `language` | Absolute project path |
| `save_reads` | `project`, `selection` | `GuidedAnalysis` |
| `plan_reads` | `project`, optional `options` | `ReadsPlan` |
| `plan_reads_smaller_index` | `project` | `ReadsPlan` with the small index |
| `start_reads` | `project`, `review`, optional `allow_scheduler_node` (false) | `ReadsRunState` |
| `continue_reads` | `project` | `ReadsRunState` |
| `resolve_reads_check` | `project`, `sample`, `decision` (`leave_out` or `go_on`) | `ReadsRunState` |
| `leave_out_failed_read` | `project`, `sample` | `ReadsRunState` |
| `reads_state` | `project` | `ReadsRunState` |
| `stop_reads` | `project` | `ReadsRunState` |
| `plan_clean_reads` | `project` | `ReadsCleanupPlan` |
| `clean_reads` | `project`, `review` | `ReadsRunState` |
| `read_quality` | `project` | `ReadsQuality` or null |
| `reads_notices` | `after_ms` | `ReadsNotice[]` |
| `plan_reads_tools` | None | `ReadsToolsReview` |
| `plan_cell_reads_tools` | None | `ReadsToolsReview` for the add-on |
| `run_reads_tools` | `review` | `QuickInstalling` |
| `list_reads_references` | None | `ReadsReferences` |
| `set_reads_reference_folder` | `folder` (null for the default) | `ReadsReferences` |
| `remove_reads_reference` | `reference` from a listed entry | `ReadsReferences` |
| `remove_reads_barcode_list` | `folder` and `kit` from a listed barcode entry | `ReadsReferences` |
| `list_reads_organisms` | None | `ReadsReferenceSpecies[]` |
| `check_reads_reference` | `reference` (the `files` choice below) | `ReadsReferenceCheck` |
| `reads_reference_send` | `project` on the counting device; `pipeline: true` for the full pipeline | `ReadsReferenceSend` |
| `plan_reads_reference_fetch` | `reference` from `ReadsReferenceSend` | `ReadsReferenceFetchPlan` on this Mac |
| `fetch_reads_reference` | `reference` from the Mac's fetch plan | `QuickInstalling` |
| `read_reads_reference_chunk` | `reference`, `file`, `offset` on the sending device | `ReadsReferenceChunk` |
| `receive_reads_reference_chunk` | `project`, `reference`, `file`, `chunk` on the receiving device; `pipeline` as the review said | `ReadsReferenceSendFile` |

**Single-cell reads.** Set `single_cell` when finding reads or
reading a sheet and pass `language` (`r` or `python`) when creating
the analysis. Both reads are required. Lanes can have a `run` label.
A library can have `expected_cells` and a `kit` (`tenx_v2`,
`tenx_v3`, `tenx_v4`, `tenx_v25_prime`, or `tenx_v35_prime`). Its
`name` identifies it in the job and remains unique. An optional
`sample_name` identifies the biological sample for Your samples.
Libraries with the same `sample_name` are counted separately. The options add `expected_cells` and
`keep_mapping`. The review uses index kind `single_cell` and lists the
`barcode_lists` to verify. `salmon_version` carries the piscem version
for this index kind. Checked samples include `kit` evidence, and count
rows may be `finding_cells` and include `cells` measurements. Read
quality has route `single_cell` and uses a `cells` record per library.
The Guide receives one Cell Ranger input per biological sample. For a
single library with its original name this is
`results/reads/<sample>/filtered_feature_bc_matrix`. Joined samples use
`results/reads/samples/<sample>/<library-set>/filtered_feature_bc_matrix`.
The companion `raw_feature_bc_matrix` stays with either result. Joined
matrices give each library a barcode suffix in selection order. During a
run, `assignment_samples` gives distinct names for conditions, and count
progress and Read quality continue to describe each library.

**Your reads.** `ReadsFound` fields are `folder`, `samples`, `excluded`,
`layout` (`empty`, `single_end`, `paired_end`, `mixed`) and total
`bytes`. Each sample has `name`, `included` and `lanes`. Each lane
has `lane`, `read1` and nullable `read2`. A file has `path` and
`bytes`. Excluded rows have `file` and `reason`.
`ReadsSheet` is `{kind:"nf_core", samples}` or
`{kind:"conditions", samples, columns, rows}`. In a conditions sheet,
`samples` is the list of source names in row order, and `rows` holds
each row's condition values in column order. Match exact names first
and confirm guesses before passing factors to Your samples.
A `selection` has `organism` (`human`, `mouse` or `other`),
`samples`, optional `sample_sheet` (a source path) and optional
`reference`. Human and mouse use their pinned GENCODE releases with
an omitted reference choice. With `organism: "other"`, use one of
the following reference choices.

- `{kind: "ensembl", species}`, using the `species` identifier from
  `list_reads_organisms`. Each entry has `organism`, `species`, `name`,
  `scientific_name`, `provider`, `release` and `genome`.
- `{kind: "files", name, annotation, genome, transcripts}`, with paths
  on the counting device. Supply a GTF and one or both FASTA files.
  `genome` and `transcripts` are optional. Plain and gzip files work.
  `check_reads_reference` returns `files`, nullable `transcripts` and
  `genes` counts, and `problems` ready to show. If only the genome
  is given, Sandhill makes transcript sequences from the annotated
  exons. With only transcript FASTA it uses the smaller index. A
  supplied FASTA may have fewer transcripts than the GTF. Every
  indexed transcript must map to a gene in the GTF.

Use the file objects from
discovery or supply paths the reader selected on this device. Saving
replaces the linked selection before the first approval or when the quick
check pauses before any sample finishes. A failure with kind
`reference_input` also allows editing before any sample finishes.
Editing after either clears the count approval. Review the selection
before starting again.

**Review.** `options` has optional `cores` and `keep_trimmed` (false).
`ReadsPlan` has `review`, `options`, `device_cores`, `memory_bytes`,
`minimum_cores`, `minimum_memory_bytes`, `full_index_memory_bytes`,
`cores_to_use`, `scheduler`, `tools`, `reference`, `space`,
`download_bytes`, `estimated_seconds`, `problems` and `script`.
The estimate covers building the index if needed, counting and adding
up the genes. Network and install time depend on the device.
A null `review` means the device cannot start the count. Show the
review before passing its value to Start. A new review or edited
selection invalidates the previous approval. When `scheduler` names a
command, Start requires `allow_scheduler_node: true` after the person
confirms. A stopped job keeps its approved settings and reference.
Reopen its review if an installed prerequisite needs to be rebuilt.
`plan_reads_smaller_index` supplies a new review if the full build needs
more memory. Once a sample finishes, the count keeps the same index.

- `tools` has `name`, `folder`, `tool`,
  `state` (`not_installed`, `ready`, `needs_repair`, `unsupported`),
  `packages` (`name`, `spec`, `source`, `version`),
  `download_bytes`, `installed_bytes` and `steps` (`what`, `command`).
- `reference` has `reference`, `ready`, `files`
  (`name`, `url`, `md5`, `bytes`, `ready`, optional `sha256`,
  optional `role` of `transcripts`, `annotation`, or `genome`, and
  optional `input` for a file the person chose), `download_bytes`, `copy_bytes`,
  `build_bytes`, `build_seconds` and `note`.
- `space` has one row per disk with `path`, `purposes`, `free_bytes`,
  `reserve_bytes`, `needed_bytes` and `enough`.

**Progress.** Poll `reads_state` after reconnecting or while counting.
Its fields are `stage`, `terminal`, `started_at` (Unix seconds),
`elapsed_seconds`, `estimated_remaining_seconds`, `completed_samples`,
`samples`, `transfer`, `message`, `counts`, `multiqc_report`,
`can_continue`, `temporary_bytes`, `quick_check`, `failures`,
`assignment_samples`, `assignments_wait_for_counts`, `partial` and
`left_out` (`sample`, `reason`). Stop can initially
return the current stage while a tool or transfer exits. The stages are
`not_started`, `installing_tools`, `waiting_for_reference`,
`downloading_reference`, `building_index`, `counting_samples`,
`adding_up_counts`, `making_report`, `done`, `stopped` and `failed`.
A sample row contains `name`, `stage` (`waiting`, `trimming`,
`counting`, `done`, `failed`), `reads` (fragments processed by Salmon),
`percent_counted` (0–100), `library_type` (Salmon's code) and
`message`. A transfer contains `file`, `bytes` and `total_bytes`,
cumulative across the current download. Show Log uses the `terminal` ID
in Jobs.

**Quick check.** Check `quick_check.stage` before showing the ordinary
counting or stopped state. Its values are `waiting`, `checking`,
`paused` and `checked`. The other fields are `sample` (current sample
while checking), `samples` (`sample`, `examined`, `percent_counted`,
`library_type`), `problems` and `checksums` (`file`, `matched_files`).
The check runs after the index is ready. `resolve_reads_check` answers
one flagged sample and starts a new job when the last answer is given.
Use the actions in each problem to decide which choices to offer. A
damaged sample can fail separately while the others finish.
`leave_out_failed_read` keeps the partial table and stops retrying the
named sample.

**Failures.** Both `failures` and `quick_check.problems` hold
`ReadsFailure` rows with `kind`, nullable `sample` and `file`, plain
`message`, `advice` and `actions`. Kinds are `memory`, `disk`,
`damaged_fastq`, `pair_mismatch`, `not_fastq`, `missing_fastq`,
`input_changed`, `missing_tool`, `network`, `checksum`,
`reference_folder`, `low_mapping`, `library_type`, `restarted`,
`r_stopped`, `multiqc` and `other`. Actions are `smaller_index`,
`other_device`, `free_space`, `continue`, `replace_fastq`, `leave_out`,
`choose_files`, `repair_tools`, `try_again`, `change_reference_folder`,
`change_organism`, `go_on` and `run`.

**Clean Up.** Show the result of `plan_clean_reads` before confirming.
Its fields are `review`, `items` (`sample`, project-relative `path`,
`bytes`), total `bytes` and `keeps`. Pass `review` to `clean_reads`
on confirmation. A running count or changed list of files needs a fresh
review.

**Read quality.** `ReadsQuality` has `summary`, `samples`,
`median_reads`, `median_percent_counted`, `warning_count`, `checks`,
`table`, `figures`, `figure_notes` and `multiqc_report`. Each sample
has `sample`, `paired`, `reads`, `kept`, `counted`, `percent_kept`,
`percent_counted`, `library_type`, `library_type_label`,
`percent_duplicated`, `percent_ribosomal` and `percent_mitochondrial`.
Counts are pairs for paired-end input and reads for single-end input.
The share kept uses the input as its denominator. The share counted uses
the kept reads. Ribosomal and mitochondrial shares use the unrounded
transcript estimates. Missing measurements are null.
Each check has `kind` (`counted`, `read_depth`, `library_type`,
`ribosomal`), `outcome`, optional `sample` and `text`. A warning's
sample is the one to offer to leave out. Each figure is a `GuidedFigure`
with `file` and `label`. `table` and `multiqc_report` are project-relative
paths for the table and HTML Viewer. Read quality is also saved in the
Guide's `read-quality` step for the report.

**Your samples.** The record is still `bulk-rnaseq` in R. Its optional
`reads` field has `selection`, `reference` and `tools`
(`name`, `version`). The three leading steps are `reads`,
`count-reads` and `read-quality` in that order. Show `assignment_samples`
so people can assign groups and save `QuickCard.factors` with
`save_quick_card` during the count. Run count-based checks once
`assignments_wait_for_counts` is false. When `counts` becomes
available, read the record again with `guided_read`. The generated table
is the `counts` input at `results/reads/gene_counts.tsv`. Load it through
the existing `quick_run` with the `load` request. The daemon owns the
three reads steps when `guided_save` saves the Guide. A partial run can
have `stage: "failed"`, `partial: true` and a usable count table for the
completed samples.
If Continue adds samples, the dependent steps become out of date. Each
`fastq` input stores its `file`, original `source`, `bytes`, `sample`
and `sha256`. The checksum is filled in when its sample finishes.

**Reference folder.** `ReadsReferences` has the current `folder` and
`entries` (`reference`, optional `sources_only`, `built_on`, `bytes`, `in_use`, `intact`,
`source_bytes`, `removable_bytes`, `downloads_next_time`, `build_seconds`,
`analyses`). `bytes` counts the index directory. `source_bytes` counts
the release's shared managed files, including unfinished sends. A
`sources_only` row has no index yet, so `built_on` is empty and `bytes`
is zero. `analyses` has
`project`, `name` and `counting` for known projects. Each reference
object has `organism`, `release`, `genome`, `index` (`small`, `full`
or `single_cell`), `folder`, `salmon_version` (the index builder's
version) and optional `origin`. Missing
`origin` means GENCODE. Ensembl's origin is `{kind: "ensembl", species, name}`.
A person's own is `{kind: "files", name, fingerprint}`, where the
fingerprint covers the reference name and file checksums. Confirm removal using an entry
from the list. The daemon refuses if a job holds that index or if the
index has changed since it was built. The folder choice is per device
and applies to new reviews. Previously installed indexes stay at their
original locations and remain listed.

`list_reads_organisms` lists published species and releases.
`check_reads_reference` accepts a file choice on the counting device.
With `single_cell: true`, it checks the genome FASTA and GTF and reports
the genes and transcripts selected by the single-cell filter.

**Download on This Mac and Send.** The counting device can return
`DownloadAndSend` as the `download_and_send` action on a reference
network or barcode download failure. Use the server's
`reads_reference_send` with the approved, idle count. It returns
`reference`, `space` on the server,
and `files`. Each file has `name`, `bytes`, `received` and `ready`.
Single-cell replies also name the reviewed `barcode_kits` whose pinned
lists are in `files`.
Review the local download through `plan_reads_reference_fetch` (local
`reference`, `files`, `download_bytes`, `space`, `problems`). Pass
the missing `barcode_kits` and the missing published `source_files` by
name. Omitting `source_files` requests every published source.
Use the reply's local `reference` and the same choices with
`fetch_reads_reference` after confirmation. It returns `job` and
`log`. The job finishes when the Mac has checked the pinned files.
Use the existing job Stop action to
cancel that download.

Then use `sandhill_link::reads::send_reference` with the two attached
clients and `project`. It reports `ReadsReferenceSendFile` as it sends
each part. On the wire `file` is its `name` and `chunk` is
`{offset, data}` with Base64 data and at most 1 MiB decoded. Offsets are
bytes in the original file. The server verifies size and checksum
before returning `ready: true`. The app stops between full requests
with `send_reviewed_reference` and reviews again to resume at the saved offsets. Call
`continue_reads` on the server once all files are ready. The server
builds its own index and needs the pinned counting tools. For a custom
reference, choose files already on the counting device. Barcode lists
for that count can still be sent. They are kept in the selected reference
folder and shared by counts on that device.

**For the full pipeline.** The full pipelines (RNA-seq's and ATAC-seq's)
return `download_and_send` among a `reference` failure's `actions` when
the server couldn't download a published reference file (it couldn't
connect, the download broke off, or what arrived failed its checksum),
never for a folder problem. Call `reads_reference_send` with
`pipeline: true`: the server reads the pipeline's approved review, not
the quick count's, and lists only its genome FASTA and GTF, with
`reference` the full index's. The reply says `pipeline: true` back; an
older server leaves it out, and then nothing is sent (the link's
`send_reference` returns `SendError::Outdated`). Each
`receive_reads_reference_chunk` then carries `pipeline: true`, and the
server refuses parts while the pipeline holds its lock ("Stop the
pipeline on this server before sending its reference files."). Once
every file is ready, call `continue_pipeline` as usual; its reference
step finds the checked files and downloads nothing. `sandhill_link::reads::send_reference` takes the
same `pipeline` switch.

**Counting tools.** `ReadsToolsReview` has `plan` (the `ReadsToolsPlan`
above), `review`, `space` (one disk row), measured `bytes`, `in_use`,
`installed` (an `InstalledKey` for `remove_installed`),
`pinned_packages`, `differences` (`name`, `expected`, `installed`) and
`problems`. Confirm Make or Repair before using its `review` token.

**Notices.** Poll each connected device with `reads_notices` after the
last seen Unix timestamp in milliseconds. Results are ordered by
`ended_ms` and `terminal`. Each notice has `terminal`, `project`,
`ended_ms`, `kind` (`ready`, `partial`, `stopped` or `failed`),
`title`, `body`, `completed_samples`, `total_samples` and
`elapsed_seconds`. The daemon makes a notice available when the job
ends. A pause for a quick-check decision is shown through `reads_state`.
Use a one-millisecond overlap and deduplicate by terminal ID. The app owns macOS permission, focus and
delivery. Use a fresh timestamp when the app opens and read project
state for earlier outcomes in Recent.

### The full pipeline (nf-core/rnaseq)

Count the reads' second way, on servers only: nf-core/rnaseq 3.28.0
with nf-core's default settings, pinned by its commit. The same
FASTQ analysis, sample sheet and reference folder as above; the run is a
job titled `Full pipeline` with its own record (`.sandhill/pipeline/`)
and lock. Types are in `crates/proto/src/pipeline.rs`.

| Method | Parameters | Result |
|---|---|---|
| `plan_pipeline` | `project`, optional `options` (`cores`) | `PipelinePlan` |
| `start_pipeline` | `project`, `review`, optional `allow_scheduler_node` (false) | `PipelineRunState` |
| `continue_pipeline` | `project` | `PipelineRunState` |
| `pipeline_state` | `project` | `PipelineRunState` |
| `stop_pipeline` | `project` | `PipelineRunState` |
| `leave_out_pipeline_sample` | `project`, `sample` | `PipelineRunState` |
| `plan_pipeline_delete` | `project`, `kind` (`work_folder` or `alignments`) | `PipelineDeletePlan` |
| `delete_pipeline_files` | `project`, `review` | `PipelineRunState` |
| `pipeline_quality` | `project` | `ReadsQuality` or null |
| `pipeline_work_folder` | None | `PipelineWorkFolders` |
| `set_pipeline_work_folder` | `folder` (null: inside each analysis) | `PipelineWorkFolders` |
| `plan_pipeline_tools` | None | `ReadsToolsReview` for sandhill-nextflow |
| `run_pipeline_tools` | `review` | `QuickInstalling` |
| `pipeline_storage` | None | `PipelineStorage`: its `images` and `pipelines` rows carry `releases`, the pipelines and versions they serve (`nf-core/cutandrun 3.3.0dev`): Nextflow's folder the pinned pipelines it fetched, the images those of the analyses using them |
| `remove_pipeline_storage` | `item`: `{kind, folder}`, kind `star_index`, `images`, `pipelines`, `work_folder` or `gene_file` | `PipelineStorage` |
| `use_reads_counts` | `project`, `route` (`quick` or `pipeline`) | `GuidedAnalysis` |
| `reads_comparison` | `project` | `ReadsComparison` or null |
| `start_reads_compare` | `project` | `ReadsComparison` or null |
| `set_reads_compare_report` | `project`, `on` | `GuidedAnalysis` |

For bulk ATAC-seq, the same pipeline calls operate on a `bulk-atacseq`
project. See [Find the peaks](#find-the-peaks-nf-coreatacseq) for its
review, progress, hand-over and Read quality.

**Review.** `PipelinePlan` has `review` (null when the server can't run
it), `options`, `device_cores`, `memory_bytes`, `minimum_cores` (16),
`minimum_memory_bytes` (64 GB), `typical_free_bytes` (500 GB),
`cores_to_use` (all but two, up to 16, unless `options.cores`),
`memory_to_use_bytes` (the server's less 8 GB), `scheduler`,
`containers`, `tools`, `pipeline`, `reference`, `work_folder`, `space`,
`download_bytes`, `estimated_seconds`, `problems` and `files`.
- `containers` has `chosen`, `found` and `problem` (the administrator
  line). Each system has `kind` (`apptainer`, `singularity`, `docker`,
  `podman`), `version`, `path`, `usable` and `note`. Apptainer, then
  Singularity, then Docker if this account may use it without `sudo`;
  Podman is noticed, never used. Sandhill installs none.
- `tools` is sandhill-nextflow's `ReadsToolsPlan` (Nextflow 26.10.7 and
  Java 21), installed by the run itself when not `ready`.
- `pipeline` has `name`, `release`, `commit`, `nextflow_minimum`,
  `plugins`, `star_version`, `salmon_version`, `settings` ("nf-core's
  default settings"), `images` (`steps`, `tools`, `bytes`, `ready`),
  `image_bytes` (7.36 GB measured), `image_download_bytes`,
  `images_folder` (null with Docker), `fetched` and `scratch_bytes`:
  Apptainer's cache and working files while it converts Docker-address
  images, kept beside the images and counted on their disk (1.6 times
  the images not yet there; 0 with Docker). The run clears them when it
  ends, unless another run sharing the images folder still holds it
  (`.in-use` beside them); that run clears them when it ends.
- `reference` has `reference` (organism, release, genome, origin),
  `folder` (the release folder), `files` (genome FASTA and GTF, with
  `ready`), `download_bytes`, `copy_bytes`, `gencode` and `star_index`:
  `state` (`kept`, `built_by_this_run`, `building_elsewhere`), `folder`,
  `star_version`, `bytes`, `built_on`, `build_bytes`, `build_seconds` and
  `builder`, the analysis whose run is building it, while one is.
- `space` has one row per disk as for the quick count, with purposes
  "Results with alignments", "Work folder", "Reference and STAR index",
  "Tools' images" and "Nextflow and Java".
- `problems` are `{kind, text}` with kinds `system`, `cores`, `memory`,
  `disk`, `containers`, `tools`, `reference`, `samples` and `other`,
  ready to show; offer Use the Quick Count beside them.
- `files` are the four files behind Show the Files (`path`, `text`):
  `pipeline/samplesheet.csv`, `pipeline/params.yaml`,
  `pipeline/sandhill.config` (the limits file) and
  `pipeline/run-pipeline.sh`. nf-core refuses a sheet, genome or GTF
  path with any space: when the analysis's path has one, `params.yaml`
  names a link without spaces in Sandhill's folder; a reference folder
  with a space is a `reference` problem (choose another with Change…).

Sizes and times are estimates until a real run measures them.
`start_pipeline` needs the review's token, refuses when the files, tools
or downloads changed, writes the four files and starts the job.

**Progress.** `PipelineRunState` has `stage` (`not_started`,
`installing_nextflow`, `downloading_genome`, `waiting_for_star_index`,
`starting`, `running`, `handing_over`, `done`, `stopped`, `failed`),
`terminal` (Show Log), `terminal_running` (present while the worker is
still running, including after it writes its final stage), `started_at`,
`elapsed_seconds`,
`estimated_remaining_seconds` (only once samples finished),
`completed_samples`, `samples`, `study`, `setup`, `message`, `failures`,
`can_continue`, `reused_steps`, `counts`, `counts_in_use`,
`missing_samples`, `multiqc_report`, `alignments`, `work_folder`,
`left_out`, `star_index`, `star_builder` (while waiting for another
run's STAR index, the analysis building it), `star_built_on` and
`star_build_seconds` (when this run built the kept STAR index, and how
long STAR took), `assignment_samples` and
`assignments_wait_for_counts` (as the quick count's: name groups in Your
samples while the pipeline runs; once counted, the table's columns).
- A sample row has `name`, `stage` (`waiting`, `checking`, `trimming`,
  `aligning`, `counting`, `measuring_quality`, `done`, `failed`),
  `retrying` (nf-core is trying a step again with more memory), `paired`,
  `reads`, `percent_aligned`, `reused_steps` and `message`.
- `study` rows have `step` (`adding_up_counts`, `comparing_samples`,
  `making_report`) and `state` (`waiting`, `running`, `done`, `failed`).
- `setup` lines, only those that apply, have `step`
  (`installing_nextflow`, `downloading_genome`, `waiting_for_star_index`,
  `fetching_pipeline`, `getting_images`, `preparing_reference`,
  `building_star_index`, `keeping_star_index`), `state`, and `bytes` and
  `total_bytes` for downloads and images.
- `failures` have `kind` (`memory`, `disk`, `damaged_fastq`,
  `step_failed`, `low_mapping`, `containers`, `network`, `tools`,
  `restarted`, `reference`, `other`), nullable `sample`, `step` and
  `tool`, `message`, `advice`, `actions` (`use_quick_count`,
  `other_server`, `free_space`, `continue`, `replace_fastq`, `leave_out`,
  `show_step_log`, `change_organism`, `go_on`, `try_again`,
  `repair_tools`, `show_log`, `ask_administrator`,
  `change_reference_folder`, `continue_without_group_tracks`,
  `download_and_send`), `step_log`, the failed step's own log,
  and where Sandhill can tell: `file` (a damaged FASTQ file, as the sheet
  names it, or a reference file the server couldn't download),
  `reason` (`truncated`, `damaged`, `not_fastq`,
  `pair_names`, `pair_lengths`, `registry_timeout`,
  `registry_unreachable`, `registry_refused`) and `image` (the tool's
  image that couldn't be fetched; `tool` names the tool).
- `alignments` has `folder`, `files` (`path`, `sample`, `kind`:
  `alignment`, `alignment_index`, `coverage`; `bytes`) and `bytes`.
- `work_folder` has `path`, `bytes` (null while running or deleting),
  `inside_analysis` and `deleting`.

Continue Counting (`continue_pipeline`) runs the same line with
`-resume`: finished steps are reused. When the disk with the work folder
reaches the settled reserve, the run stops (`stopped` with a `disk`
failure) so it can continue later. `leave_out_pipeline_sample` takes a
sample out of the sheet after a stop or failure.

**Deletes.** Show `plan_pipeline_delete`'s `paths`, `bytes` and
`consequence` in the row, then pass its `review` to
`delete_pipeline_files`. The alignments go at once; the work folder (and
Nextflow's record of it) by a job titled "Delete the pipeline's work
folder", with `work_folder.deleting` true meanwhile. Continue Counting
isn't possible after.

**Counts and Read quality.** Done hands nf-core's
`star_salmon/salmon.merged.gene_counts_length_scaled.tsv`, rounded, over
as `results/pipeline/gene_counts.tsv` (`gene_id`, `gene_name`, a column
per sample). The record's `reads.counts` names the count table the
analysis uses, and `GuidedAnalysis::reads_counts()` returns it once it is
the `counts` input (check it, not the quick count's path, to know whether
an analysis is counted): the first way's table; a second count waits
beside it until Use These Counts, with `counts_in_use` false (see Both
counts below). `reads.pipeline` is the run's record (release,
commit, Nextflow and Java versions, container, reference, STAR index,
`counts`, `samples`) for the methods. `ReadsQuality` gains `route`
(`quick` or `pipeline`); a pipeline row has `percent_aligned` (STAR's
uniquely aligned share, in place of `percent_counted`),
`percent_multimapped`, `library_type_confirmed` (RSeQC's check),
`percent_exonic`, `percent_intronic`, `percent_intergenic` and
`coverage_bias`, and checks gain kinds `aligned` and `intergenic`. Its
four figures are `results/figures/pipeline-read-pairs-per-sample.png`,
`pipeline-ribosomal-rna.png`, `pipeline-where-reads-fall.png` and
`pipeline-coverage-along-genes.png`, drawn in base R with the analysis's R, else
Sandhill's counting R, else an `Rscript` on the server; a figure that
can't be drawn is named in `figure_notes`. The table is
`results/pipeline/read_quality.tsv` and the coverage profile
`results/pipeline/coverage_along_genes.tsv`. The pipeline's MultiQC
report is `results/pipeline/multiqc/star_salmon/multiqc_report.html`.

**Storage and notices.** `PipelineStorage` has `star_indexes`
(`reference`, `folder`, `star_version`, `pipeline`, `bytes`, `built_on`,
`in_use`, `analyses`), `images` and `pipelines` (`folder`, `bytes`,
`files`, `in_use`, `analyses`: the analyses whose full pipeline ran with
them), `work_folders` on another disk (`folder`,
`project`, `name`, `bytes`, `in_use`) and `gene_files`, the Signal tab's
gene file of each managed release (`folder`: `<release>/signal-genes`,
`label` "GENCODE 50" from its receipt's annotation, `bytes`, `built_on`,
`making` while its build lock is held, `analyses`: the Bulk ATAC-seq
analyses whose run's annotation it is made from). Removing a work folder
whose analysis is there starts the same delete job as its page. Removing
a gene file (`gene_file`) takes only `genes.tsv` and its receipt
`genes.json` from a managed release's `signal-genes` (then the folder,
once empty), refuses while it is being made, and forgets the copy read
into memory; the next `signal_genes` or `signal_find_gene` makes it
again. The app keeps Remove from it while a window on this Mac shows the
Signal tab of one of its `analyses`. The full pipeline's jobs report
through `reads_notices` like the quick count's: for Bulk ATAC-seq the
title says "peaks ready, 6 samples" (or "peaks found in 4 of 6 samples",
"Missing from the region counts: …") and the body "The full pipeline
(nf-core/atacseq …) found the peaks in 5h 20m."; the job is titled "Find
the peaks".

**Both counts (phase 4b).** The first way to count is the analysis's
counts: its table is the one `counts` input and `reads.counts` names it.
A second count, the full pipeline after a quick count or the quick count
after the full pipeline, lands beside it in its own folder; its hand-over
leaves the record alone, and its state says `counts_in_use` false (the
quick count's `ReadsRunState` has `counts_in_use` too). Its Read quality
is read beside: `read_quality` or `pipeline_quality`.
- `use_reads_counts` makes that way's finished table the analysis's
  counts: the other table stays, Count the reads and Read quality show
  the chosen way's sentence, left-out samples and measurements, and the
  steps after Read quality that had run go out of date. It refuses while
  either way counts or the changed genes are compared, and a way whose
  count isn't made ("These counts aren't ready yet.").
- `reads_comparison` is null until both ways have counted. A
  `ReadsComparison` has the two cards, `quick` and `pipeline` (`route`,
  `elapsed_seconds`, `genes`, `samples`, `in_use`); `samples`, one row per
  sample both ways (`reads`, `kept_quick`, `kept_pipeline`,
  `counted_quick`, `aligned_pipeline`, `library_quick`,
  `library_pipeline`, and `correlation`: Pearson's correlation of the two
  counts' log2(count + 1) over the genes either way counts); `genes`
  (`quick`, `pipeline`, `both`, `only_quick`, `only_quick_off_genome`:
  those on sequences the full pipeline's genome lacks, null without the
  annotation; `only_pipeline`, `correlation_low`, `correlation_high` and
  `floor`, 100); `figure` (each gene's mean count both ways, drawn in base
  R) or `figure_note`; `differ`, up to 20 genes that differ most among
  genes with a mean of at least `floor` either way (`gene_id`,
  `gene_name`, `quick_mean`, `pipeline_mean`, `reason`: `{kind: copies,
  chromosome}` when the quick count shares the gene's reads with its
  copies on alternative versions of a chromosome); `only_pipeline_samples`
  and `only_quick_samples`; the tools (`quick_index`, `quick_fastp`,
  `quick_salmon`, `pipeline_release`, `pipeline_salmon`, `reference`);
  `changed_state` and `changed`; `files`; and `in_report`. The numbers are
  kept until either table changes.
- `changed_state` is `waiting_for_settings` (Find changed genes hasn't
  run: no groups and settings to use), `ready`, `running` (with
  `started_at`), `done` or `failed` (with `message`). `start_reads_compare`
  runs Find changed genes' last recorded request on both tables, with the
  same groups and settings and the samples in both, in a job titled
  "Comparing the changed genes" with the analysis's R. `changed` then has
  `comparisons` (per output: `name`, `label` such as "KO against WT",
  `both`, `only_quick`, `only_pipeline`, `near_cutoff`: found one way
  only, with an adjusted p under twice the cut-off and a fold change
  above three quarters of it the other way; and
  `fold_change_correlation`), `samples` and `method`. It is kept for the
  same tables and settings.
- Files go to `results/compare/`: `genes.tsv`, `samples.tsv`,
  `genes-that-differ-most.tsv`, `counts-both-ways.png` and, once
  compared, `changed-genes.tsv` (each way's results are in
  `results/compare/changed/quick` and `.../pipeline`).
- `set_reads_compare_report` sets the record's
  `reads.compare_in_report`; the report then adds a paragraph on the
  comparison after the counting's methods.

### Find the peaks (nf-core/atacseq)

Bulk ATAC-seq from FASTQ runs on the Intel or AMD Linux server that holds
the reads. Its `bulk-atacseq` record has Your reads, Find the peaks and
Read quality. The next phase adds the analysis of the regions. The pinned
pipeline is nf-core/atacseq 2.2.0dev at
`73155d2b59d37f521e3f00228d559031d2e7847f`, with BWA and narrow peaks.

| Method | Parameters | Result |
|---|---|---|
| `find_reads` | `folder` | `ReadsFound`, with lanes, pairs and files set aside |
| `read_atac_sheet` | `path` | `{sheet, assignments}` |
| `suggest_atac_groups` | `samples`, optional `sample_sheet` | List of `{sample, group, replicate}` to show and confirm |
| `create_atac_reads` | `parent`, `name`, `selection`, `assignments`, optional `needs_confirmation` (default `false`) | Trusted project path |
| `save_atac_reads` | `project`, `selection`, confirmed `assignments` | Updated `GuidedAnalysis` |
| `plan_pipeline` | `project`, optional `options` with `cores` and `pipeline: "nf-core/atacseq"` | `PipelinePlan` with `atac` |
| `start_pipeline` | `project`, `review`, optional `allow_scheduler_node` | `PipelineRunState` |
| `pipeline_state`, `stop_pipeline`, `continue_pipeline` | `project` | `PipelineRunState` |
| `leave_out_pipeline_sample` | `project`, `sample` | `PipelineRunState` |
| `continue_pipeline_without_group_tracks` | `project` | `PipelineRunState` |
| `plan_pipeline_delete`, `delete_pipeline_files` | Same as for RNA-seq | `PipelineDeletePlan`, then `PipelineRunState` |
| `atac_quality` | `project` | `AtacQuality` or null |

The pipeline comes from the analysis kind. If a caller specifies
`options.pipeline`, it must match that kind. The review token and project
then bind Start and Continue to that pipeline.

**Your reads.** One assignment per included library, saved in
`reads.atac.assignments`. Use the entered group and replicate in Your reads.
`reads.atac.needs_confirmation` keeps guesses across reopening. Save them
with `save_atac_reads` before asking for a pipeline review.
The daemon suggests numbers from names like `WT_1` and `WT_2`, or groups
from the first condition in a Sandhill sample sheet. In an nf-core sheet,
`sample` means the group and repeated rows with the same group and replicate
are lanes or runs. Number each group's replicates from 1 and use the same
layout within a group. A group of one can run. The review warns about it
and about the missing fragment-size check for single-end reads. File names
and paths must meet the pinned workflow's rules. Checks use the first pair
of each lane and verify any matching facility checksums before Nextflow.
The sample table is fixed after Start.

**Review.** Use the shared server, container, sandhill-nextflow, disk,
download, and four-file fields. `atac` has `samples`, `bwa_index`,
`reference_files`, `read_length`, `macs_gsize`, `mito_name` and
`warnings`. Each sample has its entered assignment and the name and
number used in nf-core (`pipeline_group`, `pipeline_replicate`). The run
script takes nf-core's pin and uses Nextflow's v2 parser. The
parameters use the assembly-filtered GTF, problem regions when available,
gene starts for human and mouse, narrow peaks, and `save_reference: true`.
They pass the kept `bwa_index` when available. The effective size is selected from the read
length for GENCODE or filled in from the genome before Start for another
reference. The BWA preview gives its state, folder, version, byte and time
estimates, and the name of another analysis building it. Use `atac.bwa_index`
for the index line. New build records also carry `built_by` or the active
builder's `builder_started_at` (Unix seconds). The 8-core, 32-GB, and
200-GB typical study figures are
provisional until the lab run. The review reserves disk for the actual
input size, the work folder and the reference. See
[the phase 1 plan](design/atacseq-plan.md#1-where-it-runs) for estimates.

**Progress and failures.** The job is titled **Find the peaks**. The
shared state has the log, elapsed time, optional time left, sample and
study rows, setup, failures, the work folder and the count table once
ready. ATAC adds `waiting_for_bwa_index`, `building_bwa_index` and
`keeping_bwa_index` setup lines, and the `filtering` and `finding_peaks`
sample states. Each sample's `atac` gives its group, replicate, usable
fragments and peak count when known. The study rows are **One track per
group**, **Consensus regions and counts**, **Comparing the samples** and
**Making the report**. `state.atac` has the group-track rows, kept BWA
index and build details, skipped-track flag, and handed-over files when
ready. Use the failure's `message`, `advice`, `actions` and optional step
log. New kinds are `too_few_reads`, `no_peaks` and `group_track_memory`.
**Continue Finding Peaks** reuses cached work. **Continue Without Group
Tracks** is available after a group-track memory failure and keeps group
peaks enabled. Leaving a sample out keeps the entered replicate numbers
in the record. The remaining numbers sent to nf-core close up as
required. Published files from the prior attempt move beside the results
before the pipeline republishes them, so a reassigned filename cannot
pick up a prior sample's result. After a finished run, leaving out a sample
removes just its column from the region counts and updates the analysis's
counts input. The consensus regions, peaks, tracks and original quality
measurements are kept.

**Hand-over and Delete the Work Folder.** `reads.pipeline.atac` records
the reference files and their checksums, the BWA index, effective genome
size, sample map and outputs. `results/peaks/region_counts.tsv` becomes
the counts input. It has `region_id` followed by the person's sample names
and whole-number counts. `results/peaks/regions.bed` has BED coordinates,
one-based range IDs such as `chr1:10001-10100`, and the strongest summit as
the BED thick interval when present. `results/peaks/library_sizes.tsv`
gives the usable fragments. If only one sample has peaks, its peaks and
quality can be viewed and the consensus count-table field is null. Kept
alignments have sizes, and `atac.outputs` names sample and group peaks,
tracks, and the genome copy when present. **Delete the Work Folder** uses
the same two calls as RNA-seq. It removes Nextflow's work and resume
record and keeps the results and the reference.

**Read quality and Viewer.** `atac_quality` has per-sample numbers and
checks, study notes, the TSV path, and two report paths. Fractions are
0–1, with null when a measurement is unavailable.

- Read pairs or reads, reads left after trimming, alignment rate, usable
  fragments, the ataqv high-quality autosomal share, mitochondrial share,
  autosomal duplicate share and TSS enrichment are separate fields. The
  ataqv paired high-quality share and fragment-size bins are unavailable
  for single-end reads. Use ataqv's mitochondrial share, nonduplicates
  and TSS enrichment when measured. The unfiltered alignment index can
  supply the single-end mitochondrial share when it names the mitochondrial
  chromosome.
- `frip` uses featureCounts' assigned fragments divided by all reported
  fragments from the consensus count summary. A fragment touching several
  regions can contribute to several count-table rows. It contributes once
  to this fraction.
- Each sample provides fragment-size bins and a signal series at gene
  starts for the figures. The checks carry plain text and a `pass`,
  `warning` or `fail` outcome. Study-level `checks` summarize passes by
  measure and keep individual warnings and failures. The plan records
  the ENCODE bands and Sandhill's proposed cutoffs.
- MultiQC is at `results/pipeline/multiqc/narrow_peak/multiqc_report.html`.
  ataqv opens at
  `results/pipeline/bwa/merged_library/ataqv/narrow_peak/html/index.html`.
  Open the ataqv page with its relative assets in the same folder.

### Find the peaks for ChIP-seq (nf-core/chipseq)

The `chip-cut` Guide (`docs/design/chip-cut-plan.md`) uses the calls and
records of Bulk ATAC-seq above, with the differences below. Its first
phase ends at Read quality. The pinned pipeline is nf-core/chipseq
2.2.0dev at `fa365ecb616c651435211a39d9c4815468e9021f`, with BWA 0.7.19;
`plan_pipeline` takes `pipeline: "nf-core/chipseq"`.

| Method | Parameters | Result |
|---|---|---|
| `reads_ends_differ` | `samples` | `[[sample, sentence]]`: the samples whose files named `_1` and `_2` differ in read length, or in size by 1.5 times with reads as long, with the sentence Your reads says before Read as Two Samples (Bulk RNA-seq and ATAC-seq; ChIP-seq gets it in `suggest_chip_reads`) |
| `suggest_chip_reads` | `samples`, optional `sample_sheet`, `method` (`chip-seq`, `cut-run`, `cut-tag`), optional `antibody` | `ChipSuggestion`: `assignments`, the `antibodies` found, the `choice` (`method`, `antibody`, `target`: `factor`, `sharp-mark` or `broad-mark`), `unticked` (each name with its reason: another antibody, a control no kept sample uses, reads shorter than 30 bases), `read_lengths` (the longest of each file's first 200 reads), `nothing_guessed`, `ends_differ` (each sample whose files named `_1` and `_2` differ in read length, or in size by 1.5 times with reads as long, with the sentence Your reads says before Read as Two Samples) |
| `create_atac_reads`, `save_atac_reads` | as above, with `chip` (the `choice`) | as above; the kind is `chip-cut` for every method |
| `continue_pipeline_with_fragment_length` | `project`, `sample` | `PipelineRunState`: Continue with 200 Bases, MACS3 told this one sample's fragment length |

- **Assignments.** A sample's `AtacAssignment` adds `antibody` and
  `control` (the control's name); a control has `control_kind`
  (`input-dna` or `igg`) and no group, replicate or control. Replicates
  are numbered for each group and antibody apart. A sheet may name
  `antibody`, `control` and `control_replicate` columns, as nf-core's
  does; a row with the antibody column present and empty is a control.
  nf-core's sheet gets a control of other read ends than its
  replicates' its own name (`_PE`).
- **Review.** `atac` carries `chip` and no mitochondrial chromosome or
  gene starts; the reference files are ENCODE's problem regions and the
  annotation, both cut to the genome's own sequences. The BWA index is
  shared with Bulk ATAC-seq, named `bwa-0.7.19`, and ATAC-seq's earlier
  `bwa-0.7.19-atacseq-2.2.0dev` is found too. `narrow_peak` is set unless
  the antibody is against a wide mark; a wide mark has `macs_pvalue:
  0.01` (Q1110) and, when every group has two or more replicates,
  `min_reps_consensus: 2` (Q1167). `skip_plot_profile: true` always
  (Q1107).
- **Progress and failures.** Controls are rows of `samples`, their
  `atac.sample.assignment` naming their kind. New failure kinds are
  `fragment_length` (MACS3 couldn't measure a single-end sample's
  fragment length; the action `continue_with_fragment_length`) and
  `no_reads_aligned` (no read of a sample left after BWA); a damaged
  control's `damaged_fastq` carries `choose_control` in place of leave
  out. `missing_samples` never names a control.
- **Hand-over.** The merged peaks of the antibody become
  `results/peaks/regions.bed` and their counts, for the samples only,
  the counts input; a wide peak's thick interval is its middle. Kept
  tracks and `AtacKeptFile`s of a control carry `control` and the group
  it serves.
- **Read quality.** `atac_quality` adds, per row, `control`, `against`
  (the sample's control), `read_length`, `not_duplicates` (Picard's,
  standing in for ENCODE's NRF), `nsc`, `rsc`, `fragment_length`,
  `cross_correlation` (shift, value) and `fingerprint` (share of bins,
  share of reads). The share aligned comes from MultiQC's samtools data
  when the flagstat before filtering isn't published. A measurement saved
  without the cross-correlation and alignment is measured again once.
  MultiQC is under `results/pipeline/multiqc/narrow_peak/` or
  `broad_peak/`, named `multiqc_report.html` or with the analysis's
  title in front.
- **The Signal and Copy the Tracks** take a ChIP-seq analysis: a control's
  track has `control`. `signal_changed` and `signal_copy` answer `chip:
  true` for it, so the tab says gained and lost (opened and closed for
  ATAC-seq).
- **The steps after Read quality** (phase 2) are Bulk ATAC-seq's on the
  same hand-over, with Motifs only when the antibody is against a
  transcription factor: `save_atac_reads` reshapes the steps when the
  target changes. A paired-end analysis's Quality check and Find changed
  regions also carry `fragments: true`, so the chart, the lines and the
  normalising say usable fragments, as Read quality does. Their requests carry `chip: true` (`QuickSettings`,
  `QuickDeSettings`, `QuickEnrichRegions`, `AtacNearbySettings`,
  `AtacMotifSettings`; left out when false), and R says peaks, gained and
  lost, usable reads and merged peaks in its sentences, figures and
  methods; Motifs against the genome's table names its columns
  `share_of_peaks`, `…_gained` and `…_lost`. A wide mark's Nearby genes
  has `wide: true`: its table gains `genes_covered`, the genes each peak
  covers in whole or in part, and its facts `covering`. The report's
  methods paragraph on the peaks comes from the record: the method,
  pipeline and commit, sharp or wide peaks (the p-value cut-off of 0.01
  for a wide mark), each sample's control, the problem-region list, own
  size, and Read quality's numbers for the samples. A Signal figure's
  `settings.signal.tracks` mark a control with `control`: it is never in
  its group's mean, drawn grey under it, and left out of the scale.

### Find the peaks for CUT&RUN and CUT&Tag (nf-core/cutandrun)

The same `chip-cut` Guide with `choice.method` `cut-run` or `cut-tag`
runs nf-core/cutandrun 3.3.0dev at
`4dbdddb27145752199a0932b6b17d8bb9daeef28`, with Bowtie2 2.4.4
(`docs/design/chip-cut-plan.md`, phase 3); `plan_pipeline` takes
`pipeline: "nf-core/cutandrun"`. Its phase ends at Read quality.

| Method | Parameters | Result |
|---|---|---|
| `find_peaks_by_sample_size` | `project` | `PipelineRunState`: a finished CUT&RUN or CUT&Tag run with *E. coli* DNA named, continued with each sample's own size (`normalisation_mode: CPM`), its alignments reused; the analysis's `choice.spike_in` becomes `none` |

- **Choice.** `ChipChoice` adds `spike_in`: `none` (left out) or
  `e-coli` (Q976).
- **Your reads.** `suggest_chip_reads` with `cut-run` or `cut-tag` keeps
  reads shorter than 30 bases (that line is BWA's); a single-end sample in
  a study with paired ones is unticked with nf-core's sentence; a study
  with none paired is refused in the review. A sample may have no
  control; then every sample must have none.
- **Sheet and settings.** nf-core's five columns
  `group,replicate,fastq_1,fastq_2,control`, each control a group of its
  own (`<group>_<replicate>`, replicate 1), so a sample gets the control
  named for it; nf-core names every step and file `<group>_R<replicate>`.
  `params.yaml` has the filtered annotation, the CUT&RUN suspect list
  (`cutrun-suspects-hg38.on_assembly.bed.gz`), `mito_name`,
  `peakcaller: "seacr"`, `consensus_peak_mode: "all"`,
  `skip_heatmaps: true` (Q1205),
  `normalisation_mode` (`CPM`, or `Spikein` with `spikein_fasta`),
  `use_control: false` without IgG, `dump_scale_factors` and
  `igenomes_ignore`, and the kept index as `bowtie2`. The limits file
  stops nf-core saving the spike-in's Bowtie2 index.
- **Review.** `atac.macs_gsize` is none; the reference files are the
  filtered annotation, the suspect list and, with *E. coli* DNA named,
  `Spike-in genome` (NCBI's RefSeq GCF_000005845.2, fetched once beside
  the releases in `spike-in/ecoli-k12-mg1655/`). `bwa_index` is the
  Bowtie2 index's status, kept as `bowtie2-2.4.4` with `bowtie2.json`.
- **Progress and failures.** New setup steps `waiting_for_bowtie2_index`,
  `building_bowtie2_index`, `keeping_bowtie2_index`, the stage
  `waiting_for_bowtie2_index`, and the study row `counting_fragments`
  (Sandhill's count after nf-core ends). Preseq's failures, which nf-core
  ignores, fail no sample. New failure kind `count_failed` (Sandhill's
  count; its action `count_again` continues the run); a sample with no
  fragment left after filtering is `no_reads_aligned`.
- **Hand-over.** The merged peaks become `results/peaks/regions.bed`, each
  thick interval the middle of SEACR's strongest stretch. Sandhill counts
  the samples' duplicate-marked alignments in them with featureCounts
  (subread 2.1.1, `-F SAF -O --fracOverlap 0.2 -p --countReadPairs`), in
  `results/peaks/fragment_counts/`; `library_sizes.tsv` adds
  `spike_in_reads` with a spike-in. A halved IgG's track has `scale: 2`
  (`AtacKeptFile`, `SignalTrackInfo`, `QuickSignalTrack`): the Signal and
  its figures multiply its values by it (Q1188).
- **Read quality.** Rows add `duplicates`, `under_120` (the share of
  fragments under 120 bases), `spike_in_reads` and `spike_in_share`;
  `mitochondrial` is the share on chrM before the suspect list removes it.
  MultiQC is under `results/pipeline/04_reporting/multiqc/`.
- **Find changed regions** (phase 4). `QuickDeSettings.normalise` gains
  `spike`: each sample's `spike_in_reads` from `library_sizes.tsv` as
  DESeq2's size factors (and edgeR's and limma's library sizes); the app
  starts there when *E. coli* DNA was named (Q1218), and R refuses a
  table without the column or a sample with none.

### Immunofluorescence images

The `immunofluorescence` Guide runs on the daemon that holds the images.
Its step IDs, in order, are `images`, `channels`, `samples`, `image-quality`,
`find-cells`, `check-cells`, `positive-cells`, `positive-areas`, `compare-groups`
and `report`. Use `guided_read`
for the current `GuidedAnalysis` and its `imaging` object on reopening or after
a job. Image edits go through the calls below. A save takes the current
`imaging.revision` and returns the updated `GuidedImaging` with its new
revision. Reload after a stale-revision error.

| Method | Parameters | Result |
|---|---|---|
| `find_images` | `folder` | List of `{source, relative, format, bytes}`, from names and file sizes only |
| `create_imaging` | `parent`, `name`, `folder`, optional `sheet` | Trusted project path with links in `data/` |
| `plan_imaging_tools` | None | `ReadsToolsReview` plus `licences`, `measurement` and optional `scheduler` |
| `run_imaging_tools` | `review` | `QuickInstalling` |
| `read_images` | `project`, optional `allow_scheduler_node` (default false), optional `channel_endings` | `QuickInstalling` for the reader job |
| `save_images` | `project`, `revision`, `assignments`, `projection`, `field_choice`, optional `manual_pixel_um`, optional `without_brightness` | `GuidedImaging` |
| `change_images_folder` | `project`, `revision`, `folder` | `GuidedImaging`, every step not run, ready to read again |
| `save_image_channels` | `project`, `revision`, `markers` | `GuidedImaging` |
| `read_image_sample_sheet` | `path`, optional `worksheet` for Excel | List of `ImageSample` rows from a table on this device |
| `save_image_samples` | `project`, `revision`, `samples` | `GuidedImaging` |
| `check_images` | `project`, optional `allow_scheduler_node` (default false) and `author` | `QuickInstalling` for Image quality |
| `save_image_quality` | `project`, `revision`, `settings_confirmed`, `exclude_autofluorescence` | `GuidedImaging` |
| `set_image_exclusion` | `project`, `revision`, `field`, `reason` (string to leave out, null to restore) | `GuidedImaging` |
| `open_image` | `source` | `ImageOpen` |
| `read_image_tile` | `source`, `layer`, `channel`, `level`, `x`, `y` | `{url: PageUrl, width, height, encoding}` |
| `read_image_pixel` | `source`, `layer`, `x`, `y` | List of raw numbers, in the image view's channel order |
| `image_display_storage` | `project` | `{bytes}` for the project's display cache |
| `delete_image_displays` | `project` | `{bytes}` deleted from the cache after the user's confirmation |

**The tools.** Show the review before the first read or for Check and Repair.
`licences` maps pinned package names to their licence text identifiers.
`measurement` is `{download_bytes, installed_bytes, seconds, estimated}`
for this platform, or null on unsupported platforms. The download bytes in
the installation plan include the package installer if needed. Check is
another `plan_imaging_tools`. It compares the pinned builds and tries the
readers on a small TIFF. A `not_installed` or `needs_repair` plan with no
problems has a token. `run_imaging_tools` uses that token once and records
the install as `sandhill-imaging` when it succeeds. Use the usual job and log
calls to watch or stop it, then review again. Installing alone does not
start a project read. Start `read_images` or call `open_image` again once
the tools are ready. A non-null `scheduler` indicates a Linux node with
scheduler commands. Ask whether the user is allowed to run there before
sending `allow_scheduler_node: true` for a reader or quality job.

**Your images.** `find_images` does not open readers or install tools. The
Guide links the files from their original folders. An optional `sheet` given to
`create_imaging` (a table on the same device) is linked into `data/` as the
`sample_sheet` input, beside the images; Your samples reads it with
`read_image_sample_sheet`. `read_images` records
SHA-256 values, the files and scenes that open, and reasons for setting
others aside. The job log shows which files it is reading. Even if no
fields open and the job fails, use `guided_read` to show the saved reasons
and export instructions. The same project cannot run two image jobs at
once. The jobs continue with the app closed. A job cannot publish over
edits made while it ran.

`imaging` holds `revision`, `sources`, `fields`, `aside`, `channel_map`,
`samples`, `settings`, `ranges`, `table` and `quality`. Each `aside` entry
has `file`, optional `field` ID, `reason` and optional `export` instructions.
The field table is `table: {file, sha256}`, at `results/images/fields.tsv`.
`fields` contain names, sample and role, format, byte count, width, height,
slice and time-point counts, pixel sizes and stage coordinates in µm,
`channels`, `planes`, `serial_settings`, `display_only`, `thumbnail`,
`warnings`, `exclusion`, `sharpest`, `sum_first`, `sum_count` and field
`ranges`. An absent acquisition setting is unknown. Each channel supplies
name, dye, excitation and emission wavelengths in nm, suggested colour,
significant `bit_depth` if known, `stored_bits` and acquisition `settings`.
`planes` give the project-relative source file, zero-based series and channel,
reader version and SHA-256. More than one source file in a field means its
channels were joined by name. Input time series use time point zero.
Files are joined by the end of their names: by default `_w1`, `_ch00` or
`_c1`, even when a long ID follows (Molecular Devices' ImageXpress writes a
GUID right after the channel, as in BBBC006's
`mcf-z-stacks-03212011_a01_s1_w197083f74-b742-4ab9-ae46-d58ae8bfa7b6.tif`).
`read_images` with `channel_endings` first saves the person's own endings
in `settings.channel_endings` (in channel order, each once, at most 12; an
empty list goes back to the usual endings) and then reads with them.
`display_only: true` allows counts and areas. Brightness measures need an
original. When every sample field in use is a picture saved for display,
`save_images` is refused until it is sent `without_brightness: true` (Go On
Without Brightness, kept in `settings.without_brightness`); the methods then
say that only counts and areas were measured. `change_images_folder` replaces
the images with those of another folder on the device: the old links in
`data/` go, other inputs such as the sample sheet stay, every step is not run,
and the analysis waits for `read_images`. `exclusion` contains a reason for an omitted field, including
overlapping tiles set aside at import.

An assignment is `{field, sample, role}`, where `role` is `sample`,
`no_primary`, `isotype` or `single_stained`. Omitted assignments keep
the guesses or the last saved choice. Send `projection` or `sharpest`
as the projection choice. `sharpest` and `sum_first` in a field start at
zero. The sum is over `sum_count` slices from `sum_first`, centred as
closely as possible on the sharpest slice and kept inside the stack. Single-plane fields keep their one slice.
Thickness in µm is `(slices - 1) * z_step_um` when known. The `field_choice`
values are `not_recorded`, `random_or_fixed`, `by_nuclei` and `by_staining`.
On a confirmed Your images, a save that changes only `field_choice` keeps the
later steps as they are (it feeds only the methods); a change of assignments,
projection or the manual pixel size puts them out of date.
If the files lack calibration, send `manual_pixel_um: [x, y]` once. The view
uses it only for missing values. The field table records the effective
calibration, and the record keeps the original unknowns and the manual
entry.

**Channels and samples.** Present one marker row for each channel of the
first usable original sample field (the first usable field if only display
copies are available). A marker is `{marker, use_as, colour, source_channels}`.
The use is `nuclei`, `cell_edge`, `marker` or `not_used`. The optional colour
overrides the suggestion. `source_channels` maps field IDs to zero-based
source channel indices when the name or wavelength cannot match a channel.
Put the same mapping on each field when the user applies it to several.
The daemon does not allow a source channel to be used twice in a field.
A different number of original sample channels is set aside in Your images.

`imaging.samples` holds `unit` (`animal`, `person` or
`independent_experiment`), optional `group_factor` and `batch_factor`,
`rows`, `checks`, and `table`. Each row has `sample`, `fields`,
`usable_fields`, `keep` and `factors` (column name to value). Controls are
in the field table and do not get sample rows. Use the same rows for factor
edits and sample-sheet results. The sheet's `Sample` column identifies the
rows. The daemon recalculates field counts and design checks when saving.
The sample table is `results/images/samples.tsv`.

**Image view.** A `source` is `{"kind":"analysis","project":"…","field":"…"}`
or `{"kind":"file","path":"…","series":0}`. Series are zero-based. The reply
`kind` can be `plain_picture` (use the current preview), `needs_imaging`
(offer Make sandhill-imaging), `unsupported` (show its `reason` and
`export`), or `ready`. A ready reply has `fields`, `ranges`, `projection`,
optional `group` and `tile_size` (256). For a project call, `fields` contains
the selected field. For a standalone file, it contains readable series.
Select another through a new source with its plane's `series`. Use the
reply's channel order for requests. The fields also have their own `ranges`
for Auto. Each range is `{low, high}` in raw units. Display brightness changes
need no daemon call. Analysis ranges are shared across fields with the
matched channels. Maximum projection percentiles use a full histogram for
unsigned images up to 16 bits. Other ranges use a regular sample of the
source pixels. A standalone file starts from the requested field's range.

A `layer` is `{"kind":"finding"}` (maximum or selected sharpest),
`{"kind":"brightness"}` (sum or selected sharpest) or
`{"kind":"slice","z":0}` (original sample values). Tile x and y count tiles,
not pixels. At level zero a tile is at full resolution. At other levels the
sample spacing is `2^level` source pixels. Edge tiles may be smaller.
Each tile has one channel of row-major little-endian 64-bit floats
(`f64le`), with no display stretching. Fetch the signed `PageUrl` through
the existing page server or tunnel. `read_image_pixel` takes full-resolution
pixel coordinates for a precise point read. The original file stays on the
daemon's device. Your images can cache projections for small images under
`results/images/displays`. For large images use the on-demand copy calls
below. The daemon builds zoom tiles
as requested. Both can be regenerated from originals. Deleting them leaves
the analysis record and tables intact.

`check_images`, `find_image_cells` on every field and `compare_image_groups`
add a line to their step's `history` and its `last_run_ms` when they end
well. `author` (the agent, its conversation and model) is who asked for a
run the analyst approved; without it the line says the analyst ran it.

**Image quality.** Confirm the first three steps before `check_images`. Its
log shows fields checked. When complete, `imaging.quality` has
`fields_checked`, `checks`, `settings_by_group`,
`needs_settings_confirmation` and `suggest_exclude_autofluorescence`.
Check rows have `id`, `status` (`passed`, `warning`, `note` or `later`),
`text`, field IDs and `findings`. A finding holds `field`, optional
source `channel`, `value`, `limit`, `example_field` and example pixel
`points` as `[x,y]`. The check IDs are `settings`, `display_copies`,
`saturation`, `dim`, `uneven_light`, `focus`, `background`,
`autofluorescence`, `channel_order`, `balance`, `bleed_through` and,
if pixels could not be checked, `read_error`. Leave Out a Field uses the
field ID. A field exclusion or upstream edit invalidates Image quality.
Uneven light is a warning. The autofluorescence setting is saved for when
cells are found. The bleed-through row describes how to check before controls are assigned.
`settings_by_group` rows have `setting`, optional marker-order `channel`,
`values` (group to value and count) and `differs_by_group`. Only differences
supported by recorded settings mark a comparison as group-linked.

### Cells and markers

The phase 2 calls use the same project, revision, and jobs as the first
four steps. A tool review never starts a job. A cell job never installs
packages or fetches a model. Use `guided_read` after jobs or saves to get
the steps and their `facts`. A save returns the updated `GuidedImaging`
and its revision. Earlier saves can put a later step `out_of_date`. An
outline request only serves a current run or trial.

| Method | Parameters | Result |
|---|---|---|
| `plan_image_cell_tools` | `finder` (`classical`, `instanseg` or `cellpose`) | `ImagingCellToolsReview` with `models` and, when an install is possible, a review token |
| `run_imaging_tools` | `review` (the applicable reader or add-on token) | `QuickInstalling` |
| `download_image_tools_bundle` | `target` from the server's review | `{job, log, path, checksum_file}` on This Mac |
| `receive_image_tools_bundle` | `review`, `size`, `offset`, optional base64 `data` | `{path, received}` on the server |
| `run_imaging_tools_from_file` | `review` (a cell-finder token), `model_file` (absolute path on the device), optional `bundle_sha256` | `QuickInstalling` |
| `image_tools_progress` | None | Current or most recent imaging tools job status, or null |
| `set_image_cell_markers` | `project`, `revision`, `markers` | `GuidedImaging` |
| `find_image_cells` | `project`, `revision`, `settings`, optional `trial`, `replace_fixes` and `allow_scheduler_node` (all false by default) and `author` | `QuickInstalling` |
| `try_other_image_fields` | `project`, `revision`, optional `allow_scheduler_node` (false) | `QuickInstalling` |
| `image_cell_progress` | `project` | Current or most recent find job status, or null |
| `read_image_outlines` | `project`, `field`, `level`, `x`, `y`, optional `trial` and `classical_trial` (false), optional `threshold` and `second_threshold` | `{url: PageUrl, width, height, encoding: "u32le"}` |
| `read_image_nucleus_outlines` | Same as `read_image_outlines` | Same tile format, using nucleus labels |
| `read_image_cell_details` | `project`, `revision`, `field`, `cell`, optional `trial` and `classical_trial` (false) | `{cell, area_um2, nucleus_area_um2, mean, excluded}` or null |
| `read_image_found_cells` | `project`, `revision` | `{cells_table, min_nucleus_um2, nucleus_sizes}` |
| `edit_image_cells` | `project`, `revision`, `field`, `corrections` | `GuidedImaging` |
| `undo_image_cell_fix` | `project`, `revision` | `GuidedImaging` |
| `undo_listed_image_cell_fix` | `project`, `revision`, `field`, `index` (zero-based within the field's active fixes) | `GuidedImaging` |
| `refresh_image_check_patches` | `project`, `revision` | `GuidedImaging` |
| `confirm_image_cells` | `project`, `revision`, optional `hand_counts` (empty by default) | `GuidedImaging` |
| `image_thresholds` | `project`, `revision`, optional `groups_hidden` (true) and `thresholds` (empty) | List of marker suggestions, histograms and examples |
| `save_image_thresholds` | `project`, `revision`, `groups_hidden`, `thresholds`, optional `double_positive` | `GuidedImaging` |
| `read_image_sample_shares` | `project`, `revision` | List of `{sample, measure, numerator, denominator, share}` for saved lines |
| `plan_image_comparison` | `project`, `revision` | Comparison measures with defaults, cautions and required R package names |
| `compare_image_groups` | `project`, `revision`, optional `comparison`, `allow_scheduler_node` and `author` | `QuickInstalling` |
| `report_image_cells` | `project`, `revision`, optional `fields` (empty), optional `allow_scheduler_node` | `QuickInstalling` |
| `report_image_paper` | `project`, `revision`, optional `fields`, `vessel_channel`, and `allow_scheduler_node` | `QuickInstalling` |

**Cell tools.** The classical review adds scikit-image, Shapely and
their dependencies to the reader environment. It returns an empty
`models` list. The InstanSeg review adds PyTorch and its model.
Cellpose is a separate
request after InstanSeg is ready. Show its non-commercial training-data
terms before sending the review token. Each `models` entry has `name`,
`version`, `licence`, `url`, `bytes`, `sha256` (download), and
`weights_sha256` (installed weights). `measurement` is incremental for an
add-on. `plan.download_bytes` and `plan.installed_bytes` describe the
pending make or repair. Check and Repair uses another review for the same
finder. A reader repair may restore previously approved add-ons and then
also lists their models. The model provenance is recorded in the analysis
when it runs.

`image_tools_progress` returns `layer` (`readers`, `classical`,
`instanseg` or `cellpose`) and `state` (`running`, `done`, `failed` or `stopped`).
If present, `failure` has a `message` and a `kind` (`checksum`,
`no_network`, `environment` or `interrupted`). The job log has the
individual package and model steps.

For Download on This Mac and Send, first get the server's cell-finder
review and keep its token. `bundle_target` in the review gives `{platform,
finder}` for the layer being installed or repaired. Platform is `linux-64`
or `osx-arm64`. Pass `bundle_target` as `target` to
`download_image_tools_bundle` on This Mac. The reply includes the usual
job and log and the absolute `path` and `checksum_file`. Wait for exit 0.
Read the checksum file as text and trim the final newline. It contains
the ZIP's SHA-256 in lowercase hex. The ZIP contains the target's pinned
Conda packages, wheels, model archives and a pinned installer. It can
repair the whole reviewed layer even if the server needs to rebuild its
reader prefix.

Get the ZIP's `size` with `read_bytes` (`limit: 0`). On the server, send
`receive_image_tools_bundle` with the same `size` and review token for
every chunk. Read at most 1 MiB from This Mac per chunk and forward its
`offset` and base64 `data`. The server's reply gives the next `received`
offset and the absolute path where it is writing. Omit `data` to check
that offset after an interrupted request. Resume with the same review
token. Once `received == size`, call `run_imaging_tools_from_file` on the
server with its `review`, the received `path` as `model_file`, and the
Mac's checksum as `bundle_sha256`. The server verifies the ZIP, platform,
finder and each file against its own pins before installing offline.
After a successful install, the client can remove the transferred ZIP,
the original ZIP and its checksum file with `delete_path`. For a retry
that needs a new review, an already copied ZIP can be passed to
`run_imaging_tools_from_file` with the new token.

Without `bundle_sha256`, `run_imaging_tools_from_file` accepts a copied
model archive or its exact extracted weights. It verifies the selected
file against a model in that review and fetches any missing software
from the usual package sources.

**What to measure.** After saving the channel map, send the complete
list of marker rows chosen for Positive cells. Each row is
`{channel, compartment}`. `channel` is the zero-based Channels table row,
and `compartment` is `nucleus` or `whole_cell`. An empty list keeps cell
counts and shapes. The list is at `steps[channels].facts.positive_cells`.
Saving the channel map again clears the list so the screen can save the
choices against the new revision.
`facts.suggested_compartments` entries are `{channel, compartment, guess}`.
The `guess: true` entry is a recognized nuclear marker. Initialize its
menu to Nucleus only and show Guess until changed or continued. Send the
chosen rows on Continue. Not measured omits the row.
The list is `CellCompartment::guess` in `sandhill-proto` (Ki67, PCNA,
phospho-histone H3, EdU, BrdU, p53, γH2AX, 53BP1 and common
transcription factors such as FOXP3, SOX2, GATA3, OLIG2, ERG, the
oestrogen, progesterone and androgen receptors and NeuN). Names are
compared by their ASCII letters and digits, lower case. The Mac app
uses the same function on the name being typed, before Channels is
saved.

**Finding.** Omitted members of `settings` use InstanSeg,
`device: "default"`, `preparation: "tissue"`, `nucleus_diameter_um: null`,
`min_nucleus_um2: 10`, and `growth_um: 5`. `finder` is `instanseg`,
`classical` or `cellpose`. `device` can be `default` (Apple GPU on Mac
for the networks, CPU elsewhere) or `cpu`. `preparation` is `tissue` or
`culture`. A culture with a Cell edge channel uses network whole-cell
boundaries where available. Else the nucleus is grown, stopping at the
nearest neighbour. No diameter means estimate it on the first field.
`settings.background` defaults to `{"kind":"per_field"}`, using pixels
outside cells for culture and the darkest tenth of the estimated tissue
for sections. Advanced settings can send
`{"kind":"rolling_ball","radius_um":20}` for local background.
Use the same `allow_scheduler_node` rule as `check_images`. The job log
shows the device and current sample and field. A trial is optional and
selects up to three fields from different samples. For Try on a Few
Fields with a side-by-side comparison, review InstanSeg and send
`finder: "instanseg", trial: true`. That trial also runs the classical
finder on those fields. A classical-only trial uses the classical tools.
`try_other_image_fields` reuses the current trial's settings and prefers
fields it did not use. Use `steps[find_cells].facts.can_try_other_fields`
to enable the action and watch the same progress call. A full run also
measures negative controls.

`image_cell_progress` returns `state` (`running`, `done`, `failed`
or `stopped`), `device`, `finder`, `revision`, `trial`,
`elapsed_seconds` and `fields`. Fields have `field`, `sample`,
`role`, `state` (`waiting`, `running`, `done`, `empty` or
`skipped`) and `cells` when complete. A failure has `kind` and
`message`. Its kinds are `graphics_chip`, `checksum`, `environment`,
`mac_too_old`, `no_network`, `no_cells`, `field_error` and `interrupted`.
An empty field is a `no_cells` warning when other sample fields have
cells. A run with no cells in any sample field fails. On `graphics_chip`,
`failure.devices` offers `cpu` and `default` for a fresh whole run.
A failed run leaves the last published outlines available. Samples
in a new full result are always from one device. After an interruption,
start a new find with the original settings to retry the run.

`steps[find_cells].facts` contains separate `trial` and `full` objects.
Each has `settings`, `device` (`mps` or `cpu`), `version` (finder),
`runtime_version`, optional `model: {name, version, sha256}` and `fields`.
Each field has its ID, result `folder`, number of `cells`,
`autofluorescence` candidates, per-channel `background` and `diameter_um`.
An InstanSeg trial also has `classical_trial` and optional
`trial_agreement: {matched, reference, share, suggest_classical}`.
Matches are one-to-one by overlap of at least half (IoU 0.5). The trial
suggests the classical way at 95% of the InstanSeg nuclei.
Saving a full run clears the trial and sets up Check the cells.

`read_image_found_cells` works as soon as a full run is ready. It
returns a project-relative `cells_table` CSV with a row per detected
cell, including controls and excluded cells. Columns include `field`,
`sample`, `role`, `cell`, centre `x` and `y`, `area_um2`,
`nucleus_area_um2`, `roundness`, `edge`, `excluded`, `autofluorescent`,
`display_only`, and `mean_<channel>` and `median_<channel>` for the
zero-based Channels rows. Empty measurements are blank. The table
includes the current cell fixes and autofluorescence exclusions. A
CSV already returned stays a snapshot. Open the path using the usual
file calls. While group names are hidden, hide identifying columns in
the table as in the image strip.

The same reply has `nucleus_sizes`, one `{field, edges_um2, counts}`
histogram per found field. There are 56 equal-width bins starting at
zero. Each field has its own upper edge, so use its supplied edges.
The final bin includes its upper edge. Excluded cells, edge-touching
cells and cells without a nucleus do not enter the histogram. Draw
the dashed line at `min_nucleus_um2` in the reply.

An analysis can be opened through a folder shortcut. Saved result
paths stay project-relative and are checked under the resolved
analysis directory.

**Outlines.** Use the same zoom levels and tile positions as
`read_image_tile`. Each pixel is an unsigned little-endian 32-bit word.
The high 28 bits are a cell ID, zero for plain background. Bit 3 marks
an outline pixel. The remaining low bits are 1 for an eligible cell
(negative when the request includes a threshold), 2 for positive, 4
for left out, and 0 for a cell without a measurement under the supplied
threshold. With two thresholds, 2 marks the first marker, 3 the
second, and 5 both. The cell ID is present on interior pixels for click
selection. Use `trial: true, classical_trial: true` for the other
outlines from an InstanSeg trial.
Use the current revision and trial choice to invalidate the screen's
tile cache. In Outlines by, send `threshold` alone for either marker or
both threshold objects for Both. Use white for flag 5 in Both.

`read_image_nucleus_outlines` uses the same flags, IDs and thresholds.
Only pixels belonging to each nucleus carry the cell's ID. A drawn cell
without a nucleus has no pixels in this layer. Include the layer in the
screen's tile cache key.

For the pointer readout, take the ID from the high 28 bits of either
outline tile and pass it as `cell` to `read_image_cell_details`. The
reply includes whole-cell area, optional nucleus area, and `mean`, an
object from zero-based marker-channel row to background-corrected mean
brightness in that marker's measured compartment. `excluded` is the
current exclusion reason or null. Missing brightness channels are
omitted. Background and unknown IDs return null. Cache details by
project revision, field, run or trial choice, and cell ID.

**Check the cells.** The step's `facts` has `patches` (up to three per sample),
`manual_patches` (up to three) and `bleed_through`. A patch is
`{field, x, y, width, height}`, in full-resolution pixels. Patch positions
stay selected until New Patches or a new full run. Call
`refresh_image_check_patches` to choose new check sheet patches.
The action keeps the hand-count patches, marks and scores. It returns
an error if the current fields offer no alternative patch. A
bleed-through row gives two zero-based Channels `channels`, their
`markers` names, `correlation`, coefficients `by_sample`, affected `fields` and a
`note`. This warning is carried into the later results.
`used_single_stained: true` means there were single-stained
controls, and the no-control heuristic was skipped. The correction
from those controls belongs to the later phase. The Image quality
autofluorescence setting leaves the matched bright objects out of the
counts and the marker data while keeping their outlines.
Use `save_image_quality` from either step. Changing the switch filters
the saved cells and invalidates Positive cells and later results.
`facts.autofluorescence` records the switch, candidate count and
effective excluded count.

`corrections` is a list of objects tagged with `kind`. Coordinates are
`[x,y]` full-resolution image pixels. Send the edits in order.

| Edit kind | Fields | Effect |
|---|---|---|
| `remove` | `cell` | Marks the selected cell as excluded and keeps its outline |
| `merge` | `cells: [first, second]` | Combines the two cells and their nuclear masks using the first ID |
| `split` | `cell`, `line: [[x0,y0],[x1,y1]]` | Splits the selected cell and its nuclear mask along a straight cut that crosses the whole outline |
| `draw` | `outline`, optional `nucleus` | Adds a cell from the outline polygon and measures a nuclear compartment if a separate inner polygon is supplied |
| `exclude_region` | `outline` | Leaves out cells whose centres fall inside the polygon |

A drawn cell must use unoccupied pixels. Split and Draw allocate new
IDs. Each save recomputes the field measurements and invalidates the
previous check confirmation and later results. Refresh the outlines
and use the returned revision. The daemon keeps fixes by field in
`facts.corrections` with `kind`, the submitted geometry or cell IDs,
`at_ms`, `revision`, and `result_cells` containing the new or
retained IDs. The phase 1 field exclusion call leaves out a whole field.
Region polygons live in `facts.excluded_regions`.

`undo_image_cell_fix` reverses the most recent active cell fix across
the project. `undo_listed_image_cell_fix` selects a fix by its field
and its current index in `facts.corrections[field]` at the supplied
revision. Both recompute the field. A later fix in that field that uses
any of the affected cell IDs is also undone, including fixes that depend on it
in turn. Independent fixes replay with their original cell IDs. Region
and field exclusions stay in place. Each undone entry goes into
`facts.undone_fixes` with its `field`, original `fix`, undo `at_ms`,
undo `revision`, and `reason` (`selected` or `depends_on_undone_fix`).
Read the entries at the returned revision to show what was undone.
Fields with no active fixes have no entry in `facts.corrections`.
Older records with a null field entry are read the same way.
Find Again requires `replace_fixes: true` when there are active fixes.
Its successful result moves them to `facts.dropped_fixes` and keeps
undo history, regions and field exclusions.

Hand counts are `{patch, marks}` using the returned `manual_patches`
and full-resolution nucleus centres. Hide outlines until the final mark
is placed. The score matches each click
inside a found nucleus at most once and records `hand_marked`, `found`,
`matched`, `missed`, `extra`, `merged`, `recall`, and `precision`
under `facts.hand_score`, with counts by patch in `patches`. Either
share is null when its denominator is zero.

**Positive cells.** Each threshold object is `{channel, value, method}`
where `method` is `control`, `otsu` or `manual`. The read call returns
`channel`, `label`, `suggestion` (raw corrected brightness),
`method`, `weak`, `control_cells`, `control_fields` (field ID to count),
`control_level`, `control_histogram`, `histogram`, `groups` and
`examples`. A histogram has `edges` in signed log units
(`sign(x) * log1p(abs(x))`), `counts`, `positive` and `cells`.
`groups` is empty while blinded. Examples have `field`, a blinded
`sample` label while groups are hidden, the `cell`, `x`, `y`, whether
it is `above` the line and its `value`. While blinding is on, the
screen should also hide field and sample names in the image view and strip.
The sample-to-letter mapping used is saved with each line in
`coded_letters`. Each cell has a background-corrected mean and median.
The mean is compared with the line.

Send the full list of selected lines to save. Manual settings use the
supplied value. Automatic settings use the current suggestion. The
99th percentile of negative controls comes first. A weak Otsu
suggestion needs manual confirmation. Display-only fields contribute to
cell counts and shapes without contributing intensities or positivity.
`double_positive` is `{channels: [a,b], denominator}`, where
`denominator` is `first` (default), `second` or `all`. Quadrant
counts are in order neither, first only, second only, both. The step's
`facts` retains thresholds with their sources and blinding, `quadrants`,
sampled `scatter` in the same log units, `double_shares`, `cells_table`
(`cells.csv`), and `fields_table` (`fields.csv`). Both CSVs are in the
run's folder under `results/tables/`. The per-cell CSV preserves the
measured channels and the exclusion reason.
Each `bleed_through` row lists its affected result IDs in `measures`.
Show the named pair beside the relevant marker or double-positive result.
`facts.sample_shares` gives `{sample, measure, numerator, denominator,
share}` for each sample and positive-share measure (`positive_<channel>`
or `double_positive`). Values pool the counts across the sample's kept
fields. Controls are left out. `share` is a fraction from 0 to 1, or
null when the denominator is zero. The double-positive row uses the
chosen denominator. `read_image_sample_shares` also reads these values
from analyses that saved lines before `sample_shares` was recorded.

**Compare groups and report.** The sample group comes from Your samples.
`comparison.test` is `automatic` (Welch for two groups, one-way ANOVA
for more), `paired`, `blocked`, `two_way`, `rank_sum` or `mixed_model`.
`automatic` with `pair_factor` chooses the paired t-test for two
groups or blocked ANOVA followed by Dunnett's test for three or more.
`comparison.reference` optionally names the reference for Dunnett's
test. `comparison.pairs` optionally lists group pairs for Tukey's.
The paired test needs `pair_factor`; the two-way test needs
`second_factor`. `plan_image_comparison.measures` entries give `id`,
`label`, `selected`, `requires_confirmation` and `reason`.
`comparison.measures` selects IDs in display order. The defaults select
the saved positive shares, or cell counts when no markers were selected.
`plan_image_comparison.defaults` gives `adjustment: "holm"`,
`min_fields: 2`, and `min_cells: 100`. Send these same members in
`comparison` to override them. `adjustment` is `holm` (applied across
measures for each test and contrast) or `none`. The two floors are
nonnegative integers. A sample below either floor is warned about and
still counts whenever it has a value. Fields count when they have a
value for that measure. The cell floor uses the denominator for shares
and the contributing cells for other measures. The chosen settings are
returned in `facts.comparison` and written in the report's methods.
When acquisition settings followed the groups, an opted-in brightness
measure also needs its ID in `comparison.test_anyway`. The result keeps
the reason. Group comparisons use ggplot2, PubOmixR, emmeans and multcomp.
The mixed model also needs lme4.
A comparison step returns SuperPlots for its measures in `figures`, plus
`checks` and `outputs`. The exported threshold and quadrant figures are
listed under Positive cells for the report. The comparison's `facts` gives `samples_table`,
`comparisons_table`, package `versions` and `tests` with group means,
effect sizes and confidence intervals when applicable, raw `p_value`
and adjusted `p_holm` (null with `adjustment: "none"`), plus a sentence
for each result. For shares, the sentence uses percentages for group
means and percentage points for differences and confidence intervals.
Numeric results and CSV values still use fractions. The output folder under
`results/tables/` holds `samples.csv`, `comparisons.csv` and one
`prism/<measure>.csv` per measure.
Each test result carries `bleed_through` rows for its own `measure`.

`report_image_cells` writes a Quarto report, a methods file under
`results/`, and full-size PNG, TIFF and PDF paper figures under
`results/figures/`. With no supplied field IDs it picks one kept
field nearest its group's median for the first selected measure.
The median comes from the per-sample values when Compare groups has run.
Otherwise it comes from the available field values. The method and the
measure are recorded. Explicit field IDs are recorded as chosen by eye.
Panels come from full-resolution projections. The report step returns
figure paths and records the methods path and panel settings under
`facts`, along with named `bleed_through` pairs. Use `guided_read` to
get `report_file`. A changed report is kept and a numbered report is
written beside it.

### Areas and vessels

Use the current `imaging.revision` for revisioned calls. A save that returns
`GuidedAnalysis` includes the step facts and the new revision. Reload with
`guided_read` after a job or a save that returns `GuidedImaging`. Use the
usual job log, exit status and Stop action. A cancelled or stale job
leaves the previously saved measurement tables in place.

| Method | Parameters | Result |
|---|---|---|
| `set_image_area_markers` | `project`, `revision`, `markers` | `GuidedAnalysis` |
| `save_image_regions` | `project`, `revision`, `regions` | `GuidedAnalysis` |
| `save_image_vessel_squares` | `project`, `revision`, `channel`, `squares` | `GuidedAnalysis` |
| `read_image_vessel_square_counts` | `project`, `revision`, `channel` | Square counts in placement order for the image view |
| `confirm_image_vessel_squares` | `project`, `revision`, `channel`, `counts` | `GuidedAnalysis` with the hand check |
| `save_image_single_stains` | `project`, `revision`, `single_stains` | `GuidedAnalysis` |
| `calibrate_images` | `project`, `revision`, `settings`, optional `allow_scheduler_node` (false) | `QuickInstalling` for the calibration job |
| `read_image_calibration_tile` | `project`, `revision`, `field`, `layer`, `channel`, `level`, `x`, `y` | `{url: PageUrl, width, height, encoding: "f64le"}` |
| `read_image_bleed_scatter` | `project`, `revision`, `source_channel`, `receiving_channel`, optional `field` | Single-stained control scatter |
| `read_image_bleed_preview_tile` | `project`, `revision`, `field`, `source_channel`, `receiving_channel`, `level`, `x`, `y` | `{url: PageUrl, width, height, encoding: "f64le"}` |
| `plan_image_areas` | `project`, `revision`, optional `groups_hidden` (true), `settings` and `thresholds` (empty) | `{markers, settings, suggestions}` |
| `measure_image_areas` | `project`, `revision`, optional `groups_hidden` (true) and `settings`, `thresholds`, optional `allow_scheduler_node` (false) | `QuickInstalling` for the measurement job |
| `read_image_area_progress` | `project` | Current field's block progress or null |
| `prepare_image_tissue` | `project`, `revision`, optional `settings`, `fields`, and `allow_scheduler_node` | `QuickInstalling` for a tissue-only pass |
| `read_image_tissue_preview_tile` | `project`, `revision`, `field`, `level`, `x`, `y` | `{url: PageUrl, width, height, encoding: "u32le"}` |
| `read_image_area_line_tile` | `project`, `revision`, `field`, `threshold`, `level`, `x`, `y`, optional `settings` | `{url: PageUrl, width, height, encoding: "u32le"}` |
| `read_image_area_overlay` | `project`, `revision`, `field`, `layer`, optional `channel`, `level`, `x`, `y` | `{url: PageUrl, width, height, encoding: "u32le"}` |
| `plan_image_display_pyramid` | `source: ImageSource`, `channel` | Display-copy plan |
| `prepare_image_display_pyramid` | `source: ImageSource`, `channel`, optional `approved` (false) | Display-copy plan with actual values once built |
| `plan_image_qupath_import` | Same parameters as import | `{field, regions, cells, joined, classes}` without saving |
| `import_image_qupath` | `project`, `revision`, `geojson`, optional `field`, `measurements`, `exclude` (false) and `class_regions` ({}) | `{revision, field, import}` |
| `apply_image_qupath` | `project`, `revision`, `field`, optional `use_detections` (false), `complete` (false) and `settings: FindCellSettings` | `GuidedImaging` |
| `undo_image_qupath_region` | `project`, `revision`, `fix` (fix UUID) | `GuidedAnalysis` |
| `plan_image_qupath_export` | `project`, `revision`, `fields`, optional `include` and `into` | Exact export counts and destination, without writing files |
| `export_image_qupath_into` | `project`, `revision`, `fields`, `into`, optional `include` | Same as the batch export, in the selected folder |
| `export_image_qupath_fields` | `project`, `revision`, `fields`, optional `include` | `{fields, cells_table, cells, into}` with a combined cell CSV when cells were written |
| `export_image_qupath` | `project`, `revision`, `field`, optional `include` | `{geojson, measurements, cells_table, cells, regions, exclusions, vessels}` |

**Channels.** The Measure menu combines cell compartment, positive-area,
vessel and coverage choices. Save the channel map, then apply
`set_image_cell_markers` for cell compartments and
`set_image_area_markers` for the pixel choices. An area row is
`{channel, positive_area, vessels, coverage}`. Channels are zero-based
confirmed rows. `positive_area` defaults to true for saved phase 3
rows, `vessels` to false, and `coverage` to null. A non-null
`coverage` is the other marker's channel, on a `vessels: true`
row. A vessel marker and a coverage marker each require a pixel line
even if positive area is off. The daemon includes an omitted coverage
row with `positive_area: false`. Read the selections from
`channels.facts.area_markers`. The name-based guesses are in
`channels.facts.suggested_area_markers` with the same keys and
`guess: true`, alongside the cell guesses. Marker guesses leave out dye suffixes and
recognize endomucin (EMCN) and VE-cadherin (CDH5 or CD144), including
VE-cadherin without its hyphen. Save choices to accept them.
Send an empty list to clear the pixel choices. A changed channel map
resets the saved selections.

**Image quality and regions.** Save the full list under Image quality
before measurements. Each entry is `{id, field, name, exclude, polygons}`.
Keep the same analysis-unique ID when editing. A polygon is
`{rings: [[[x,y], ...], ...]}`, exterior first with any holes after it.
Rings can be open or explicitly closed. Pairs are full-resolution pixels
from the top left. An included region with `polygons: []` represents
the tissue outside the other named regions. Use at most one per field.
An exclusion requires a boundary, and removes pixels from all regions
and the whole tissue. Earlier cell-check exclusions also apply. The
list is at `image-quality.facts.regions`, with a copy under
`positive-areas.facts.regions`. Region edits invalidate Positive cells
and later results. Cell measures use the cell centroid to assign a
region. Tables give whole-tissue rows with blank `region` and
`region_name`, plus separate rows for each measured region. On a large
tiled field, the uneven-light check is skipped and per-block focus is
available at `image-quality.facts.stitched_blocks`.

**Calibration.** Mark controls Single-stained in Your images and save
their stained markers in Your samples with
`single_stains: {field_id: channel, ...}`. The same map is returned in
`samples.facts.single_stains`. Run Image quality, then
`calibrate_images` with `settings: {flat_field, unmix, single_stains,
flat_references}`. Both switches default to false. An omitted or
empty `single_stains` reuses the saved map. The per-channel
`flat_references` map is optional and maps a Channels row to
`{bright, dark}` with absolute paths on the measuring device.
With flat correction on, any channel without a reference uses the
sample fields. A lab reference needs a matching single grayscale
plane. The model records the reference checksums and applies the
correction when reading original pixels.

`image-quality.facts.calibration` contains `settings`, the
`reference_images` provenance and the `model` with its `flat`
surfaces, `dark`, `matrix`, `baselines` and `pairs`. Each pair
has `{channels, markers, fraction, fields, controls, suggest_correction}`.
The first channel stains the control and the second receives leakage.
Each controls entry has its field, fraction, and sampled source and receiver points.
`suggest_correction` is true above 5%. Unmixing acts on those
directions and requires usable controls and an invertible matrix. The `single_stained_bleed` check
summarizes the pairs. Measuring the controls alone updates Image quality
and keeps existing results current. Adding, changing or removing a
correction refreshes brightness for existing cells and keeps their masks
and fixes. Positive cells and subsequent results become stale when the
correction changes. For a before-and-after view, call
`read_image_tile` for the original and
`read_image_calibration_tile` for the correction. Its `channel` is a
confirmed Channels row and its layer is `finding` or `brightness`.
Use `read_image_pixel` for a raw pointer reading.

For a focused scatter use `read_image_bleed_scatter`, supplying the
source and the receiving Channels rows in that order. With a field ID
it returns one control. With no field it returns every available
control for the pair. The response is
`{channels, markers, fraction, suggest_correction, correction_applied, controls}`.
Each control is `{field, fraction, points}`, where `points` holds up
to 256 pairs `[source_intensity, receiving_intensity]` after subtracting
background in each channel, before bleed-through correction.

Call `read_image_bleed_preview_tile` on the measured control for the
Corrected picture. It renders the receiving channel's Finding
projection in the standard tile grid. Before correction it applies the
recorded flat-field and a preview of unmixing, using currently measured
directions above 5%. After correction it uses the saved model. This
call neither saves a correction nor advances the revision. For the
matching original view, read the receiving channel's original plane
with `read_image_tile`.

**Thresholds and masks.** Both area calls use these settings.

| Key | Default |
|---|---:|
| `whole_field` | false (find the tissue from the channels in use) |
| `smoothing_um` | 1 |
| `tissue_smoothing_um` | 10 |
| `tissue_gap_um` | 50 |
| `min_positive_um2` | 5 |
| `close_gap_um` | 1 |
| `fill_hole_um2` | 5 |
| `min_vessel_um2` | 20 |
| `ring_um` | 3 |
| `covered_fraction` | 0.20 |

The area line uses `CellThreshold`'s `{channel, value, method}` shape
and has its own saved settings. `plan_image_areas` suggests the
control-based line from no-primary and isotype controls, then tries
Otsu on sample pixels. A weak Otsu line needs confirmation by eye
with `method: "manual"`. The return includes example fields and
histograms. With groups hidden it sends coded sample letters and an
empty `groups` object. Keep names hidden in the field strip, titles
and previews until thresholds are saved. Full result tables carry
the saved sample names.

`positive-areas.facts` includes `settings`, `thresholds` with
marker names and control fields, `groups_hidden`, `regions`,
`histograms`, `field_count`, `fields` (output directory by field),
`measures`, `bleed_through`, `edge_excluded`, `blocks`,
`areas_table`, `vessels_table` and `comparison_fields_table`.
Paths are relative to the project. Area CSV rows hold `field`,
`sample`, `region`, `region_name`, `channel`, `tissue_um2`,
`positive_um2` and `positive_fraction`. The tissue rows have no
channel. Vessel CSV rows add `coverage_channel`, `vessel`,
`area_um2`, `diameter_um`, `longest_um`, `lumen_um2`,
`ring_um2`, `ring_positive_um2`, `ring_fraction`, `covered`,
`edges`, `counted` and `block`. Top and left contacts count.
Bottom or right contacts get `counted: false`; `edge_excluded`
reports how many are left out. Size summaries use complete profiles.
A missing denominator or lumen is blank. Read layer `tissue` with
no channel or `positive`, `vessels` and `rings` with a Channels
row. Positive overlays mark the boundary; use the marker colour.
Zero is outside an overlay and one marks a binary overlay pixel.
Vessels and rings carry the whole-tissue vessel's profile ID. In an
overlap the tile carries the first ID, while the table describes each
ring.

**Tissue and drag previews.** `prepare_image_tissue` and
`measure_image_areas` briefly wait for a preceding image job or save to
finish. They still reject overlapping work if it keeps running.
For the first Positive areas page, run
`prepare_image_tissue` with current area `settings`. Omit `fields`
to prepare all kept sample fields, or send the visible field IDs.
The job computes tissue and applies exclusions without setting a
marker line or completing the Positive areas step. Reload with
`guided_read` to get `positive-areas.facts.tissue_preview` as
`{revision, settings, fields}`. Each field contains `folder`,
`tissue_pixels`, `tissue_um2` and a `blocks` array with source
coordinates and `tissue_pixels`. Call `read_image_tissue_preview_tile`
with that revision to get a binary tissue tile. Automatic tissue
uses spatial contrast in the active channels, with the same corrections
as the measurement. The picture smoothed by `tissue_smoothing_um` says
where there is tissue, and near its edge the picture smoothed by
`smoothing_um` says where it ends. Dark gaps and holes up to
`tissue_gap_um` wide are tissue. A vessel's open lumen, a dark place that
one vessel's profile closes round, is added when the vessels are
measured, so the saved tissue can be larger than the preview's. One mask
per field serves the preview, the suggested lines, the outlines and the
measurement. It is worked out on bins of about 1 µm. Uniform signal alone
contributes no tissue, nor does a rise of less than a quarter of a grey
level in an image of whole numbers, as between the tiles of a stitched
slide. A result whose `settings` lack `tissue_smoothing_um` was measured by
an older rule and is read as out of date. A later revision requires a
current tissue pass. After measurement, use the saved tissue layer from
`read_image_area_overlay`.

Use `read_image_area_line_tile` while the line is being dragged. Its
`threshold` is `{channel, value, method}`. The preview uses the
submitted numeric value regardless of method. It returns an outline
on the same tile grid, with one at an outline pixel and zero elsewhere.
The preview uses current corrections, tissue and exclusions. Whole
profile processing and the positive-area minimum component size
apply when the line is measured. A drag request saves no threshold.
A completed vessel measure may include `vessel_caution`, an
informational note also included in the methods.

**Vessel hand count.** Save up to five placements for one confirmed
vessel Channels row. A placement is `{id, field, centre, region?}`.
`centre: [x,y]` is in full-resolution pixels and `region` is an optional
included region ID for the table label. Keep the ID when moving a square.
The daemon sizes the square using the field's two calibrated axes, 500 µm
on each side, and requires the whole square inside the image. The saved
rows at `positive-areas.facts.vessel_squares[channel]` add
`bounds: [left, top, right, bottom]` in source pixels and `pixels` as the
half-open integer pixel frame. Placements survive remeasurement.
Measurement omits the fact when there are no placements and omits
markers with empty placement lists.

Use `read_image_vessel_square_counts` once vessels are measured.
It returns rows `{square, field_name, region_name, vessels,
edge_excluded, covered, coverage_measured}`. `square` is the saved
placement record described above. Coverage uses the saved ring
measurement for each whole-field vessel included by the square's
counting frame. `covered` and `coverage_measured` are null when
coverage was not requested for the marker. The latter counts
included vessels with a defined coverage measurement. The reply is
empty if there are no placements for that channel.

Hide the vessel layer and the square comparison during manual counting.
Send all five counts together as `{square, marks: [[x,y], ...]}` after
measuring vessels. An empty marks list records a zero. The result is at
`positive-areas.facts.vessel_hand_counts[channel]` as
`{channel, marker, side_um, squares}`. Each result row provides
`square` (the full placement record), `field_name`, `region_name`,
`marks`, `sandhill`, `by_hand`, `edge_excluded`, `excluded_vessel_ids`, `difference`,
`difference_fraction` and `within_15_percent`. The daemon counts each
label once. A label touching the bottom or right of the square is left
out, including a label that also touches the top or left. The signed
difference is Sandhill minus the hand count, divided by the hand count
for the fraction. The fraction is null for zero by hand, where a zero
Sandhill count passes. The app can then show the existing vessel overlay
with the saved marks. Moving the squares or remeasuring clears the
previous scores. The Report includes the saved per-square differences.

**QuPath.** Pass an explicit field for ambiguous image names. An empty
`field` lets the daemon match the GeoJSON filename to a unique field
or original filename. The input paths are absolute on the daemon's device.
The preview returns proposed regions and per-class `{annotations, cells}` counts.
If a QuPath object ID is already recorded for a different image,
the preview and import name the images and list the repeated IDs.
The table is optional CSV or TSV and joins by Object ID. Coordinates
are full-resolution pixels and polygon holes and MultiPolygon are
supported. `class_regions` maps a QuPath class name to a region name.
Use `"Excluded"` to make a class an exclusion or an empty name
to keep that class out of the region list. The defaults recognize
Tumor as Tumour, Stroma and Ignore-prefixed classes. QuPath's Excluded class or the request's `exclude` flags an
exclusion. The import record provides `folder`, `geojson`,
`measurements`, `cells`, `joined`, `classes`, `field_sha256` and the source
checksums, also available at `positive-areas.facts.qupath[field]`.

Changed and new annotations are saved as individual entries
`{id, source, revision, at_ms, before, after}` in
`image-quality.facts.qupath_region_fixes`. Use
`undo_image_qupath_region` with the entry's ID. Undo newer edits on
the same region first. To use imported detections as the first cell
outlines, call `apply_image_qupath` with `use_detections: true`.
For a field with saved cells call it with the default
`use_detections: false`. UUIDs match current cells. Send
`complete: true` only for a full field of objects whose missing
cells should become removal fixes. New and changed cells appear in
the ordinary cell-fix list with `source: "in QuPath"` and use the
existing Undo methods. Sandhill measures the resulting masks from the
original pixels and uses its own confirmed lines. The positive-cell
CSV keeps QuPath's class and measurements in `QuPath: …` columns.
`positive-cells.facts.qupath_agreement` gives `matched`, `compared`
and `disagreement`. Its `numeric` map gives `{compared, correlation}`
for recognizable QuPath area and channel mean columns. Explicit comparable labels such as
`CD31: Positive` are checked against the corresponding line. A
disagreement over 5% adds a check.

Export accepts `include: {cells, regions, exclusions, vessels,
cells_as_annotations}`. Cells, regions and exclusions default to
on, vessels and cells-as-annotations to off. Vessel outlines are
QuPath annotations with stable IDs. Imported annotation classes keep
their original spelling and colour even if the region was renamed
for use in Sandhill. Cell annotations carry nucleus
geometry in their metadata for reimport. Positive cells uses the
confirmed lines for exported classes. Imported classes are preserved.
Export returns paths relative to a new folder within `results/qupath`
for the requested field, with stable Object IDs, annotations, live
cells, measurement TSV and `cells.csv` when cells were written. Unapplied imports can be
exported before Find. The reply counts cells, included regions, exclusions and vessels separately.
Use the batch call for a list of field IDs, including one ID for This field.
The plan describes the parent `into` folder, `geojson_files`, `cells`,
`regions`, `exclusions`, `vessels`, `writes_cells_table`, and counts per
field in `fields`. Its default folder is `results/qupath`. To use a
different existing folder, pass its project-relative path or absolute
path on the analysis device and use `export_image_qupath_into`.
An export writes into a new subfolder, returned as `into`. It returns
the per-field replies in `fields` and a combined `cells_table` path
or null when zero cells were written. Paths inside the project are
project-relative. Paths outside it are absolute.

**Compare groups and Report.** The same endpoints accept cells, areas
or both. Area measure IDs include `tissue_area`,
`area_fraction_<channel>`, `positive_area_<channel>`,
`vessel_count_<channel>`, `vessel_density_<channel>`,
`vessel_size_<channel>`, `vessel_diameter_<channel>`,
`vessel_width_<channel>`, `vessel_lumen_<channel>`,
`vessels_covered_<channel>` and `ring_coverage_<channel>` when
available. `plan_image_comparison` adds `region_groups`, keyed by
the region name with group-to-usable-sample lists. On
`compare_image_groups`, send `comparison.region_pairs` as pairs of
region names to compare within the same samples. Optional
`comparison.within_regions` names regions for ordinary group
comparisons where every group has a result. Whole-tissue comparisons
are included. Each test has `source_measure`, plus a `measure` ID
unique to its comparison scope. Samples pool tissue denominators for
area share and density. Vessel size and ring coverage pool the vessel
profiles for sample medians. A group-linked gain or exposure marks
the affected threshold-based options and tests with
`acquisition_warning`. The warning is carried in results, the
comparison CSV and report text. Report includes the area tables,
methods, comparisons and available figures. Use `report_image_paper`
to include vessel outlines for a measured `vessel_channel`. It uses
the same field selection as `report_image_cells` and adds PNG,
TIFF and PDF overlays to the Report outputs. Each panel records its
`vessel_channel` or null. After the report job, use
`guided_report {project, render: true}` for Make the HTML. Its
`GuidedReportWritten` gives the editable `file` and the rendered HTML
path in `rendered`. The rendered page includes the figures and hand
counts and keeps the picture files in the Report outputs.

**Large images.** The tile request is unchanged. Native TIFF
sublevels with the matching scale use the source tiles. Call
`plan_image_display_pyramid` for a channel when it comes into use.
The reply is `{needs_copy, requires_approval, estimate, actual,
tiled, native_levels, space}`. The channel is zero-based in the image view's
source. `estimate` is null or `{bytes, seconds, scales}`, and
`actual` is null or `{bytes, seconds, scales}`. When a copy is
needed, `space` is `{free_bytes, reserve_bytes, required_bytes,
can_prepare}`. The reserve is the smaller of 20 GB and one tenth
of the destination filesystem. Preparing the copy checks space
again. A native or previously built pyramid has `space: null`. Prompt
for approval if `requires_approval` is true, then call
`prepare_image_display_pyramid`. The same request prepares a tiled
source's missing coarse levels with no prompt. Prepared copies are
reused per channel. All levels use the same source coordinates.
Area jobs work in 2,048-pixel blocks with 64 µm total overlap for
local processing. Connected vessel profiles are joined across the
block seams. Progress reports `phase` (`planning`, `preparing`, `joining`,
`done`, `stopped`), `field`, `completed`, `total`, `resumed`,
`block_pixels`, `overlap_um`, `peak_memory_bytes`, and `blocks`
with `x`, `y`, `width`, `height`, `tissue_pixels`. Restarting
with unchanged inputs reuses completed mask blocks after Stop.
The final reply has `phase: "done"`, per-field progress under `fields`
and the maximum peak memory under `peak_memory_bytes`. Per-field progress is saved under `positive-areas.facts.blocks`
after publication.

**Optional runtimes.** Use `plan_imaging_addon {addon}` with
`bio_formats` or `nvidia` for an `ImagingCellToolsReview`. It
contains the runtime pins, licences, size, timing and a one-use
token if it can be added or repaired. The NVIDIA review adds
`nvidia: {cards, cuda, cudnn, minimum_driver, minimum_compute_capability}`.
A card entry is `{name, driver, compute_capability, supported}`.
Use `run_imaging_tools {review}` with the token. Progress layers
are `bio_formats` and `nvidia`. Reopen the image or rerun Your images
after adding Bio-Formats. Bio-Formats is an offline fallback and
supports Olympus fluorescence VSI by window; the reader version is
recorded on the planes. Brightfield VSI belongs to the whole-slide
workflow. NVIDIA is offered for InstanSeg on supported Linux x86-64
servers and requested with `settings.device: "nvidia"` for a whole
Find run. The server default is the processor. Area-only jobs use
the existing reader environment.


### RT-qPCR

The `rtqpcr` Guide runs on the daemon that holds the exports
(`docs/design/western-qpcr-plan.md`). Its step IDs, in order, are
`plates`, `targets`, `samples`, `well-checks`, `reference-genes`,
`compare-groups` and `report`. The first five are worked out by the
daemon with the calls below; Compare groups' tests and every figure run
in the project's R session as `quick_run` requests, and the Report is
`guided_report`, as the Bulk Guides'.
Use `guided_read` for the current `GuidedAnalysis` and its `qpcr` object.
A save takes the current `qpcr.revision` and returns the updated
`GuidedQpcr` with its new revision; reload after a stale-revision error.
The person's changes to the plates are kept in `qpcr.edits` and applied
on top of what the readers read, keyed by plate and well: every save of
the plates sends the whole `QpcrEdits`.

| Method | Parameters | Result |
|---|---|---|
| `find_qpcr` | `folder` | `QpcrFound`: the exports with their layout and CFX's melt peaks file, and the files set aside with why |
| `create_qpcr` | `parent`, `name`, `folder` | Trusted project path with the exports read and linked in `data/` |
| `read_qpcr` | `project` | `GuidedQpcr`, the exports read again with the person's changes |
| `add_qpcr_exports` | `project`, `folder` | `GuidedQpcr`: a plan made in Experiment design gets the exports in `folder`, linked into `data/` and read; refused once it has them |
| `save_qpcr_plates` | `project`, `revision`, `edits`, optional `confirm` (default false) | `GuidedQpcr`; with `confirm`, refused while `waiting` is not empty |
| `save_qpcr_targets` | `project`, `revision`, `targets` (each target's kind and efficiency) | `GuidedQpcr` |
| `save_qpcr_samples` | `project`, `revision`, `samples` (`ImageSamples`) | `GuidedQpcr` |
| `save_qpcr_wells` | `project`, `revision`, `left_out` (each with its reason), optional `confirm` | `GuidedQpcr` |
| `save_qpcr_references` | `project`, `revision`, optional `used` (the reference genes ticked; none: the ones chosen before, else every one), optional `confirm` | `GuidedQpcr` with `references`; refused before Replicates and blanks is done, and with `confirm` when none is ticked. Writes `results/qpcr/reference-genes.tsv` and `stability.tsv`, and with `confirm` `samples.tsv` |

`GuidedQpcr.waiting` says in plain words what Continue on Your plates
still waits for (a swap, a table's columns, a replicate question, a
plate's target). `plate_checks` and `checks.checks` are the steps' notes,
warnings first. Every Cq keeps the number the file holds; the app shows
it rounded half up (`qpcr_half_up`), and `results/qpcr/wells.tsv` keeps
every digit.

`GuidedQpcr.calibration` ties each gene's later plates to the first
plate holding it, by two or more samples run on both (Q1161): each entry
has the `target`, the `plate` moved, the plate it is tied to (`against`),
the `shared` samples with their mean Cq on each, the `offset` (their
mean difference, cycles) and the `spread` between them (told above 0.5).
The offsets are taken off those plates' wells of the gene in every sum
behind Reference genes and the fold changes, unless `edits.no_calibration`
switches it off; the wells keep the machine's Cq. Your plates writes
`results/qpcr/calibration.tsv` (each shared sample and the offset).

Phase 5 (`docs/design/western-qpcr-plan.md`): `GuidedQpcr.planned` holds
the plate layout Experiment design wrote (`design/plate-layout.tsv`:
`plate`, `well`, `holds`, `sample`, `target`, `quantity`), read again with
the exports; `from_plan` names the plates named from it (with their
planned number) and `plan_differs` the wells where the export and the
plan differ. `raw_curves` says, for each plate, where its curves were
written as an RDES 1.0 table (`results/qpcr/raw-curves.rdes.tsv`, or one
`raw-curves-plate-N.rdes.tsv` a plate), or that the export had none.
`QpcrCandidate.curves` is a CFX's Amplification Results file.

For a Western blot, `GuidedBlots.planned` holds the loading order
(`design/loading-order.tsv`: `gel`, `lane`, `holds`, `sample`, `group`,
`experiment`, `load_ug`); a lane's `holds` may be `series` (a step of the
dilution series, never compared) and carries `load_ug`.
`BlotNormalise.linear` gives each antibody's points along the series and
its linear range (`low`, `high`, `r2`, the samples' load), written to
`results/blots/linear-range.tsv` and drawn by the plot `blot_linear`.

`GuidedQpcr.references` holds each reference gene's mean Cq, its shift
against the others between each group and `reference_group` (cycles),
geNorm's M (with three or more), whether it is used and whether it
moves (a shift above 0.5), geNorm's V and the checks.
`results/qpcr/samples.tsv` has one row for each kept sample and target
of interest: `sample`, `group`, `block`, `target`, `wells_with_cq`,
`wells`, `mean_cq`, `efficiency` (%) and `relative_log2`, its relative
expression against the reference genes' average on the doubling scale
(empty when it or a reference gene has no Cq).

Compare groups runs, in R, `load` of `results/qpcr/samples.tsv` as
`qpcr_samples`, then `qpcr_compare` (`table`, `settings`: `output`, the
fold changes' R name; `comparison`, the image Guide's `ImageComparison`
with `test` `automatic`, `paired` or `blocked`; `group_levels`). It
writes `results/qpcr/fold-changes.tsv` (each target and comparison:
`doublings` with their 95% interval, `fold_change`, `fold_low`,
`fold_high`, `p`, `p_adjusted` by Holm across every comparison, `test`)
and `results/qpcr/prism/<target>.csv`, and returns `facts.rows`,
`facts.checks`, `facts.methods`, `facts.versions` and the sentence. Its
figures are `plot` requests: `qpcr_reference_cq`, `qpcr_stability`,
`qpcr_by_group` and `qpcr_fold_changes`, with `settings.qpcr`
(`reference`, and `tests`, the fold changes' R name, for the p-values)
and the figure options (`bars` for the targets by group).

### Western blot

The `western-blot` Guide runs on the daemon that holds the pictures
(`docs/design/western-qpcr-plan.md`, phases 3 and 4). Its step IDs, in
order, are `blots`, `lanes`, `samples`, `bands`, `normalise`,
`compare-groups` and `report`. The daemon works out the first five and
the blot for a figure with the calls below, reading the pictures with
sandhill-imaging's Python (a call says to make it when it is missing).
Normalise's two figures and Compare groups run in the project's R
through `quick_run`, and the Report is the Bulk Guides' (`guided_report`).
A `guided_save` of the whole record keeps the daemon's `blots` object,
as it keeps `qpcr`: only these calls change it.
Use `guided_read` for the current `GuidedAnalysis` and its `blots`
object. A save takes the current `blots.revision` and returns the
updated `GuidedBlots` with its new revision; reload after a
stale-revision error. Every coordinate is in the picture's own pixels
(after Straighten…'s turn); a lane's edge on row `y` is its `left` or
`right` plus `slant × y`. Bands, fixes and lanes are named by the lane's
place on its membrane, counted from 0.

| Method | Parameters | Result |
|---|---|---|
| `find_blots` | `folder` | `BlotFound`: the pictures, and the files set aside with why (an imager's own file with how to export it, ImageJ's plots, a second copy of a picture by its SHA-256) |
| `create_blots` | `parent`, `name`, `folder` | Trusted project path with the pictures linked in `data/`; `read_blots` reads them |
| `read_blots` | `project` | `GuidedBlots`, every picture read again: its facts, the pictures shown (`display`, dark bands on light, and `display_saved`, under `.sandhill/blots/display/`), a figure's copy set aside when the imager's own pictures are there, and the person's answers applied. Writes `results/blots/pictures.tsv` |
| `add_blot_pictures` | `project`, `revision`, `folder` | `GuidedBlots` with that folder's pictures linked beside the others (one already there by SHA-256 skipped; a name taken goes under the folder's own name) and every picture read again |
| `save_blots` | `project`, `revision`, `edits` (`BlotEdits`: each picture's protein, role and membrane, `only_picture`, the antibodies), optional `confirm` | `GuidedBlots`; with `confirm`, each membrane's lanes found, refused when no picture is measured |
| `find_blot_lanes` | `project`, `revision`, `membrane`, optional `count` and `ends` (How Many Lanes?: that many even lanes between the two), optional `turn` (degrees, at most 20) | `GuidedBlots` with the membrane's lanes found again on its total-protein picture (else its pictures together), the names typed for lanes still there kept; its bands and hand fixes dropped |
| `save_blot_lanes` | `project`, `revision`, `membrane`, `lanes` (each `left`, `right`, `holds`: `sample`, `marker`, `empty` or `not-used`, and `sample`), optional `marker_sizes` (kDa from the top), optional `confirm` | `GuidedBlots`; with `confirm` (refused while a sample lane has no name) Lanes and Your samples are done, one experiment counted as one sample. A moved edge or a changed `holds` drops the membrane's bands; a lane added or taken away drops its fixes too. Writes `results/blots/lanes.tsv` |
| `save_blot_samples` | `project`, `revision`, `samples` (`ImageSamples`) | `GuidedBlots`; writes `results/blots/sample-groups.tsv` |
| `measure_blot_bands` | `project`, `revision`, `asks` (each `picture`, `band`, `lane`, `row`: a click; optional `whole`: the whole band, its box out to where it falls back to a tenth of its height above the background in every lane, Q1141), `fixes` (each `picture`, `band`, `lane`, `top`, `bottom`), `background` (`under-profile` or `around-box`), optional `confirm` | `GuidedBlots` with each band asked for measured in every sample lane, and each total-protein picture's whole lanes. Writes `results/blots/bands.tsv` and each lane's profile |
| `read_blot_profile` | `project`, `picture`, `lane` | `BlotProfile`: the lane's brightness from the top of the picture to the bottom and the background under it, every `step` rows, and the ball's `radius` |
| `save_blot_normalise` | `project`, `revision`, optional `divide` (`"total"`, `"nothing"` or `{"protein": NAME}`), optional `show` (`fold-of-reference` or `as-measured`), optional `reference` (the group the folds are of), optional `confirm` | `GuidedBlots` with `normalise` worked out (each choice left out stays as it was, else Sandhill's suggestion); refused until Bands is done. Writes `results/blots/normalised.tsv` (each lane and protein), `results/blots/loading.tsv` (each lane's loading control, for the figures) and `results/blots/samples.tsv` (one log2 value for each sample and protein, its `block` and `blot`, what Compare groups tests) |
| `make_blot_figure` | `project`, `revision`, optional `options` (`BlotFigureOptions`: `membrane`, `lanes` shown in order, `proteins` from the top, `markers` for the taller cut) | `GuidedBlots` with `figure`: `results/figures/blot/blot-figure.png`, `.pdf` and `.tif` cut from the original pixels, each strip's rows and one linear display range, the dividing lines (`splits`), and `results/figures/uncropped/uncropped-blots.pdf` with `originals.tsv` (each picture's SHA-256) |

`GuidedBlots.pictures` holds each picture's size, stored and real bit
depth, colour (`grey`, `grey stored as colour` or `colour`), the
brightest pixel, the top value and how many pixels sit on it (65,535,
4,095 or 255; float16's 65,504 and infinities; 0 on a dark-band 8-bit
copy), `software` (the program that saved it, read from the Software
tag, or `ImageJ` and its version when ImageJ saved it), `display_copy`
with why when it was saved for a figure (a JPEG, colour, 8 bits beside
16-bit pictures, or a 16-bit file ImageJ saved with pixels at 65,535 or
beside the imager's own pictures, Q1142), and what
was guessed from its name (`protein`, `role`, `exposure`; `guessed`
until the person answers). `picture_checks`, `lane_checks` and
`band_checks` are the steps' notes, warnings first. Each band keeps its
`volume` (its light above the background, added up over the box), `raw`,
`background`, `pixels`, its size from the marker (`kda`), the
`saturated` pixels in it, and `faint` with which part of the rule
(`below_noise`: under three times the lane's noise; `below_tenth`: under
a tenth of the same band in its strongest lane; Q1046, settled by
Q1140), and `joined_above` or `joined_below` when a second peak beside
its box is joined to it by a dip above a tenth of its height (in more
than half of the lanes that aren't faint, on one side, Bands then points
at the whole band; Q1141, Q1156). The tables keep
every digit; the app shows the numbers in thousands.

A picture's `protein` may name its bands from the top, separated by
commas (`"HSP90, PTEN"`): each band then takes its own name, and a
housekeeping protein's name makes it a loading control. `normalise`
holds the choice (`divide`), Sandhill's `suggested` one and `why`,
`show`, the loading controls `offered`, the `reference` group, the
`proteins` compared, each lane's row (`volume`, `loading`, `ratio`,
`fold`, `divided_by`: total protein, a housekeeping protein, or a
modified protein's own total), each lane's loading control, `blocks`
(`experiment` or `membrane`) and `several` blots, and the checks, every
one within one membrane.

Compare groups is RT-qPCR's `qpcr_compare` with `settings.blots` true:
it reads `results/blots/samples.tsv`, writes
`results/blots/compare.tsv`, and in a blot's words; each blot or
experiment is a block that needs every group, and
`comparison.test: "fixed"` divides each blot by its reference lanes and
tests each group's log ratios against 0. Its figure is `qpcr_by_group`
with `qpcr.measure` (`"Band ÷ total protein"`), which shows each blot
divided by its own average, and `qpcr.fixed`. Normalise's figures are
`blot_loading` and `blot_housekeeping`, drawn from `loading.tsv`.

### A Guide's step, to its end

The daemon carries a run of a step, whether a window follows it or not
(`docs/design/done/guide-background-plan.md`): single-cell's steps, in R and
Python, and the reading of its samples; every step of the Bulk Guides, their
new cutoffs, and figures drawn again or saved from the Signal; and everything
RT-qPCR and Western blot ask R.

| Method | Params | Result |
|---|---|---|
| `guide_session` | `project`, `kernel` | `SessionInfo` of the Guide's own R or Python, started if there is none |
| `start_step_run` | `project`, `run: {session, step?, words, requests, author?, changes?}` | `{run?: StepRun, inputs?}` as soon as the run is written down; `run` is missing when an input is, and nothing started |
| `current_step_run` | `project` | `StepRun` or null: the run going on, or the last one until a window has shown how it ended |
| `stop_step_run` | `project`, `run` | null; one that has ended stays as it is |
| `seen_step_run` | `project`, `run` | null; the run is forgotten, unless its result still waits to be written |
| `drawable_figures` | `project` | the steps whose saved tables lack figures that can be drawn from them now |
| `follow_step_runs` | none | `[StepRunNews]`: every project's run, the ended ones until a window has shown them. From then on this connection is told each change |
| `close_project` | `project` | the sessions that ended with it |

`StepRun` is `{id, session, step?, words, elapsed_ms, stopping?, requests?,
end?}`. `requests` is what was asked for, only in the answer to
`current_step_run`: a window that joins shows those choices. `end` is
`{how, ago_ms, took_ms, error?, problem?, tables?, unwritten?, blot_figure?}` with
`how` one of `finished` (also with a failed check), `failed`, `stopped`,
`kernel_ended` and `unfinished`. `blot_figure` says why the blot for a figure
could not be cut again after a Western blot's Compare groups, which the daemon
does itself. `end` is there once the result is in the
project. `unwritten` says why it can't be put there now: the disk is full, or
the project's drive is gone. The daemon tries again when it starts and when a
window asks for the project's run.

A run whose `work` is `missing` draws the figures that a step's saved tables
lack, because the run that made them ended early (protocol 8). `requests` are
those figures as the step's record has them, and nothing else. It is refused
once a table's bytes, the steps before it, the samples' groups or the cutoffs
aren't those the tables were made with: the step has to run again. The step
keeps what tells this in `undrawn` until the last figure is there, and then has
its line in History, with the time of both runs.

The project's windows get each change as a `step_run` request with the
`StepRun` as its parameters, which needs no answer. The one that started a run
can hear of its end before it has the answer to `start_step_run`.

Recent, the notifications and the device menu tell of runs whose project may
be closed. They follow them all with `follow_step_runs`, which opens no
project, and get each change as a `step_run_news` request that needs no
answer: `{project, run, session?, guide, language?, step?, kind?, words,
started_ms, elapsed_ms, end?, gone?}`. `started_ms` is by the device's clock,
which can differ: it only tells which of two runs is the newer. `end` is `{how, took_ms, ago_ms, left?, why?,
unwritten?}`. `left` says what the run left in the project, which nobody there
has open: `result`; `stale` (its result, out of date at once); `check` (only a
failed check, with its words in `why`); `lost` (it finished, and its result had
no place to go, `why`); `tables` (without all the figures after them); `nothing`;
`earlier` (the results of the run before stand); `out_of_date` (they are there
and count as out of date); `mixed` (an older daemon had R write straight over
its files). `gone` is the last word on a run: a window has shown its end, or its
analysis isn't there. The end of a run whose project is closed comes twice, the
second time once its R or Python has ended.

Immunofluorescence's Image quality, Find the cells and Compare groups are
jobs, and are told the same way without a `session`: until a window opens
their project, and only by the daemon that saw them end.

- One run at a time in a project; a second is refused.
- A start counts from when the daemon reads it: a `close_project` sent after
  it, or the end of the connection, waits until the run is there.
- The run waits up to five seconds for what else runs in its session, and is
  then refused as busy.
- The run file, `state/step-runs/<id>/run.json`, is written before each part.
  R and Python leave every answer in a file beside it, so one that came while
  no daemon listened is there for the next daemon. An empty file named like the
  answer's with `.begun` after it says that R or Python has the request. A
  daemon that finds a request noted as sent and no such file sends it again,
  once.
- The daemon alone writes the step, its line in History, the steps after it
  (out of date), `steps.R` and the card's tables. Each part is there once,
  wherever a daemon ended in between. `written` on a step says which run wrote
  it, and a window that saves an older copy of the record doesn't undo it.
- Nothing limits how long a run takes. `quick_run` keeps its ten minutes. The
  Mac doesn't go to sleep by itself meanwhile.
- `interrupt` on the run's session stops the run, as `stop_step_run` does.
  `stop_resources` stops it first. `prepare_attach` doesn't wait for it.
- `clean_storage` is refused while a result still waits to be written.

### An agent's card, until the analyst answers it

An agent asks for a run with the MCP tool `guide_run`. The daemon keeps the
card, `state/step-runs/asked-<id>.json`, whether the project is open or not,
until Run or Don't Run in a window. Nothing else starts what it asks for.

| Method | Params | Result |
|---|---|---|
| `asked_guide_run` | `project` | `GuideAsked` or null, for a window that opens the project |
| `approve_guide_run` | `project`, `asked`, `rows?`, `plans?`, `forms?` | `GuideApproved`, or null when the Guide changed since the agent asked: the card then says what, and nothing runs. This window may start the first step. `rows` is what the card changes on its page, for History; `plans` (`GuideStepPlan`) is what its steps ask for when they begin with no window there; `forms` (`GuideStepForm`: `{step, form}`) is what their pages held, which only the app reads |
| `decline_guide_run` | `project`, `asked` | null; the agent is told |
| `waiting_guide_cards` | | `[GuideCardNews]`: what waits for the analyst in every project of the device, open or not |

`GuideAsked` is `{id, card, asked_ago_ms, waits, changed?}`: `waits` while the
agent's call still does, and `changed` what is no longer as it was. The window
that shows the card says each choice it names beside what its own page has.

- **Only a window answers.** That is a connection that has the project open and
  is no agent's (`Windows::decides`): it never spoke for one, and none started
  the program at its other end, as far as that one's parents tell
  (`crates/daemon/src/peers.rs`). Anybody else is refused, also with the right
  id. An id that isn't waiting any more is refused too.
- The daemon notes what the Guide held as the agent asked (`GuideHolds`: each
  step's state and last run, the samples, cutoffs, counts and the rest), and
  compares it at Run.
- With the project open the agent's call waits for the answer, and the window is
  first asked whether its Guide takes the request (`guide_run`, answered with
  `answer`). With
  the project closed, or once it closes, the call ends with
  `status: "waiting"`. What comes of the card then goes with the next message
  to that conversation, once.
- A project has one card at most. The same request asked again is the same card;
  another one is refused while it waits, and takes its place once it can't run
  any more.
- The project's windows get each change as a `guide_asked` request with
  `GuideAsked` or null, and the connections of `follow_step_runs` as
  `guide_card_news` with `GuideCardNews`: `{project, card?}`, with who asks, for
  which step, and whether the card is approved and waits for the project to be
  opened. Neither needs an answer.
- `clean_storage` takes waiting cards away. They hold up no update.

### An agent's steps, once the analyst pressed Run

The daemon keeps the card from here on too, so that the agent hears what came
of it also when the project is closed.

| Method | Params | Result |
|---|---|---|
| `approved_guide_run` | `project` | `GuideApproved` or null, for a window that opens the project |
| `approved_choices` | `project`, `approved`, `holds`, `plans?`, `forms?` | a window says the choices made in it since Run, for the steps left, as each is made: `GuideApproved.chosen` with them, or null when they weren't taken. The last ones count, from whichever window. `holds` is what that window knows of the Guide: with anything else in the record the next step waits |
| `take_approved_step` | `project`, `approved`, `step` | true for the one window that may start the next step, until it closes the project |
| `approved_step_ended` | `project`, `approved`, `step`, `why?` | null; the next step can't begin, or isn't to (Stop Kernels and Close), for `why`: from the window that took it, or from any with the project open while none has. The agent is told, and the steps after it are left out |

`GuideApproved` is `{id, card, changes?, runs?, waits?, settled?, forms?,
chosen}`: the step that runs, those after it, whether the first of those goes on
without a window, what the pages of the steps left hold, for a window that shows
others, and how often that has been said, so that a window doesn't take older
ones for its own last. The project's windows get each change as a
`guide_approved` request with it, or null once nothing is left; it needs no
answer.

- The step itself starts as any other, with the card's author
  (`start_step_run`, `check_images`, `find_image_cells`,
  `compare_image_groups`). The daemon knows it by that, and refuses it unless
  the project's approved card has that step next, from that agent, and this
  connection took it. On an agent's connection these four calls are refused,
  with an author or without, and so are `approve_guide_run` and the other calls
  that start a step or go on with one that stopped, with `quick_run` among them
  for a step of the Guide or in a project that has one
  (`Daemon::not_an_agents`). The error says to ask with `guide_run`. How a step
  ends the daemon sees by itself.
- With no window there the daemon starts the next step itself, when Run settled
  what it asks for (`GuidedKind::goes_on_alone`) and the record's choices are
  still those of that moment, or of the last `approved_choices`. It is the same
  R or Python, which it starts if need be, and which stays between such steps
  and ends after the last. Any other step waits for a window.
- With the project open, the agent gets one answer once every step has ended.
  With the project closed, it is told as the last step that goes on ends, with
  `status: "waiting"` and the steps that still wait, if any; they have an answer
  of their own, once a window opens the project.
- An agent that still waits gets the answer to its request. For any other, the
  answer goes with the next message to its conversation. Each is told once.
- A step that the analyst runs by hand first ends the card: what still waited
  is left out, and the agent is told.
- The card is `state/step-runs/card-<id>.json` until its last answer is given.
- A request's number (`AppRequest::id`) starts from the time at which the
  daemon began, so an answer never reaches a request of a later daemon.

## Windows and agents' edits

A project window tells the daemon where the user is with `set_focus`:
`Focus` is `{file?, cell?, line?, selection?, open, page?, behind?, table?, ts_ms}`, the document in
front, its current cell (the chunk with the cursor, or the notebook cell last
in focus), the cursor's line, the selected text, and every document open in
the window. `page` says that the document in front is a Quarto page, and
`behind` lists the Quarto documents in tabs behind it. The daemon keeps the latest place per project, also after the
window has gone (`ts_ms` says when); `get_focus` returns it.

The window sends `table` only while a table viewer is focused, and clears it
when focus leaves the table. Its shape is `{session, path, name, sort,
filters, search?, hidden_columns, selected_column?, selected_cells?, shown_rows,
total_rows}`. Sort/filter values reuse the table request types, and `search`
defaults to empty with the same semantics as table requests; column
positions are always original zero-based indices. Each selected cell is
`{row, column}`, with `row` zero-based in the filtered/sorted view.
`shown_rows` is the full filtered row count, not the current page length.
MCP `view_table` uses this search along with the current filters, sorting
and hidden columns, unless `view: "original"` is requested.
`get_focus` mentions this state even without a document
in front. The daemon supplies `ts_ms`; old clients can omit `table`.

```json
{"id": 23, "method": "set_focus", "params": {"project": "/data/project", "focus": {"open": [], "table": {"session": "s", "path": ["adata", "obs"], "name": "adata.obs", "sort": [{"column": 2, "descending": true}], "filters": [{"column": 1, "op": "=", "values": ["T"]}], "hidden_columns": [0], "selected_column": 2, "selected_cells": [{"row": 0, "column": 2}], "shown_rows": 12, "total_rows": 30}}}}
```

`add_cell` puts code into a document as a new cell after cell `after`, or
after the last cell (the request to a window then has no `after`): a chunk in a `.qmd`/`.Rmd`, a code cell in a notebook,
or code at the end of an `.R`/`.py` script. `edit_cell` replaces a cell's
code. `delete_cell` removes a notebook cell, or a chunk of a Quarto page a
window has open (a window can bring
it back). `by` names the agent asking, for the window to show. The result is `CellEdited`: `{file, cell_id, language, in_window,
kernel?, after?, unsaved?, held?}`; `after` is the cell a new one was put under,
`held` what a deleted notebook cell held (its window says it too), which the
tool's answer gives the agent and the conversation counts.

An unlabelled chunk's id is its place in a `.qmd`/`.Rmd` (`chunk-3`), so an id
can be another chunk's a moment later. There an agent also gives the code it
read: `old_code` of the chunk to change or delete, `after_code` of the one to
add under (a label is enough for that), and `line` when several chunks hold
that code. When the chunk is not that any more, nothing is changed and the
error says what is there now.

`read_chunks` gives a `.qmd`/`.Rmd`'s chunks as they are now: `ChunksNow` is
`{chunks: [{cell_id, language, line, code, run?, ran_ms?}], in_window, unsaved,
caret?, caret_chunk?, selection?}`. The window that has it open answers (asked
as below, with `{file}`), with the text not saved yet; the file on disk is read
only when no window has it. `run` is the run of the chunk's result among
`file_outputs`, whatever id that is kept under.

- When a window has the file open (it is in that connection's `open`), the
  daemon asks the window, which edits the document as the user would (one ⌘Z
  undoes it), saves it, answers, and with `run` then runs the cell as its Run
  button does. A Quarto page is left unsaved, for the user to look first
  (`unsaved`); without `after` its window puts a new chunk where the user is.
  The request carries `mtime_ms`, the file's time on disk, and the window
  refuses when the file changed since it was read. `in_window` is true. The run shows up in `file_outputs` under
  `cell_id` (for a script, the console entry it runs as).
- Otherwise the daemon edits the file itself and leaves running the cell to
  the caller. `kernel` is the kernel the document asks for: a notebook's
  kernelspec, or a Quarto document's `jupyter:`.
- A Quarto document in a tab behind another (`behind`), or open in two
  windows, is refused: its text there may not be saved.
- Either way, the project's place moves to the new cell, so the next one
  goes below it.

The daemon asks a window with

```json
{"type": "request", "request": {"id": 7, "project": "/data/pbmc", "method": "add_cell",
  "params": {"file": "/data/pbmc/analysis.qmd", "code": "dim(seu)", "after": "qc", "run": true}}}
```

sent only to clients that called `set_focus`. The window working on
`project` answers with `answer`: `{id, result: {cell_id, language}}` or
`{id, error}`.

An agent started with `code: "console"` (in `agent.code`, switched with
`tell_terminal` `{kind: "set", code: "console" | null}`) doesn't add cells:
its `add_cell` runs the code in the document's session instead, with `by`
naming the agent, and leaves the document as it is. Its `run_code` always
runs that way.

The message box's choices are kept in `agent` too, from the options an
agent starts with and `tell_terminal` `{kind: "set", pin?, web?, refs?}` for
either agent:

- Each message works in a document: the first notebook or Quarto file it
  names in `refs`, else `pin`; none otherwise, not the one in front of the
  user. It records it as `agent.document` (null when there is none), so a
  working agent keeps the file it started in and the next message starts
  over. `add_cell` writes into the `file` it is given, else
  `agent.document`, else `pin`, else the first of `documents`; with none of
  them it runs the code in the Console. The app no longer sets `pin` or
  `documents`: conversations are about the whole project, and the user names
  a file with @ (and a notebook's cell with #, a `chunk` ref).
- `web: false` turns web search off: each message says so, and for Claude
  Code the hook before each step blocks `WebSearch` and `WebFetch` (a
  `step_failed` entry). Codex is told only.
- `refs` is what the user added to their next message with the @ menu:
  `[{kind: "file" | "chunk" | "variable" | "plot" | "attach", name, path?,
  cell?, session?, language?}]`. The message takes them (`agent.refs`
  becomes null), the agent is told of each, and the chat's `prompt` entry
  lists their names in `place.refs`. Codex's `say` command can carry `refs`
  itself.

## The Viewer: pages and tunnels

An output is a **page** when it has `application/vnd.sandhill.page+json` or
a plotly figure (`application/vnd.plotly.v1+json`), or `text/html` that runs
scripts, says it is `isolated` (IRkernel's metadata), or is kept as a blob.
Other HTML, such as a data frame's table, stays in the Console. The rule is
`outputs::is_page` here and `isPage` in the app; `tests/fixtures/pages.json`
keeps the two in step.

R sessions get a `viewer` option when they start (IRkernel sets none). It
prints the page's file, or a web address, between `ESC ]sandhill-page;` and
`BEL`, to stdout in IRkernel and to stderr in Ark (which holds back stdout
while it prints a value, and printing a `shinyApp()` runs the app); IRkernel
sends a web address as a `display_data` through its display function. The
daemon takes that out of the stream and sends a `display_data` in its place:

```json
{"data": {"application/vnd.sandhill.page+json": {"path": "/tmp/RtmpX/viewhtml1/index.html", "title": "datatables"},
          "text/html": "<!DOCTYPE html>…", "text/plain": "datatables (in the Viewer)"},
 "metadata": {"text/html": {"isolated": true}}}
```

`text/html` is the page with the scripts, styles and pictures beside it put
inside it, so it outlives R's temporary folder; a notebook shows it under
its cell. An address gives `{url, title}` and no HTML.

The `browser` and `shiny.launch.browser` options go the same way, so
`browseURL()` and a Shiny app (`shiny::runApp()`, or a printed
`shinyApp()`) say where they are. An address on the daemon's machine
(`localhost`, `127.0.0.1`), such as an app's, gives `{url, title}`, which the
Viewer opens; any other gives `{url, title, "browser": true}` and the text
"Opening … in the browser", which the app opens in the browser and the
Viewer leaves out. IRkernel sends what R prints only once the code is done,
and an app's code never is, so there R shows an address as a `display_data`
of `{url}` itself, which the daemon completes in the same way. Stopping an
app is interrupting its run.

A page a kernel shows
itself (IRkernel's htmlwidgets, a plotly figure's HTML) gets the type too,
with only its `title`, when it has one.

`serve_page` serves a file and the folder it is in over HTTP on
`127.0.0.1`, at a port the daemon picks: `http://127.0.0.1:{port}{path}`,
where `path` is signed for the folder, so only that folder's files are
served. A folder's address serves its `index.html`. `serve_html` serves HTML
(the text, or the blob holding it) from a folder of the daemon's own, which
keeps the latest 50.

`preview_document` runs `quarto preview <path> --no-browser --port <port>`
in a terminal of kind `preview`, in the document's folder, with the
project's env files' variables and, when the project names a Python kernel,
its Python as `QUARTO_PYTHON`. Quarto renders the document again each time
it is saved, and its page reloads itself. The call answers once the page
answers, with `url` (`http://127.0.0.1:{port}/`, or the page Quarto says to
browse, for a document in a Quarto project) and the terminal, which
`close_terminal` ends; a preview of the same file still running is used
again. It fails with the end of Quarto's output if Quarto stops first, and
says how to install Quarto when it isn't found (on the `PATH`, at
`$QUARTO_PATH`, in a conda environment, or bundled with RStudio or
Positron).

A **tunnel** carries a TCP connection to a port on the daemon's machine over
the client's own connection, as `ssh -L` would, so the app reaches a
server's page server and apps without a second login. The client numbers
each tunnel; `open_tunnel` answers once connected, or with an error when
nothing answers on the port. Bytes go as `tunnel_write` and come back as

```json
{"type": "tunnel", "tunnel": {"id": 3, "data": "SFRUUC8xLjEgMjAw…"}}
{"type": "tunnel", "tunnel": {"id": 3, "closed": true}}
```

in order; `closed` says the daemon's side ended. A tunnel ends with
`close_tunnel`, or with the client's connection.

PDF/image tabs reuse the same page server and tunnel for streamed original
bytes, not full-file base64 RPC. The Mac creates a private temporary cache and
uses system decoders; SVG is rasterized without scripts or external resources.
Document selections persist separately in project state
`documents[absolute_file].kernel`, not in shared notebook metadata.

## Blobs

Binary MIME values (images other than SVG, PDF) and any value over 64 KiB are
stored once, by SHA-256, and replaced in the event with
`{"sandhill_blob": "<hash>", "size": <bytes>}`. Fetch them with `get_blob`.
The data is the original JSON string (base64 for images). A PNG, JPEG or GIF
also has `"pixels": [<width>, <height>]`, so that its place is known before it
is fetched; older daemons, and results they saved, leave it out.

## Files and notebook outputs

Paths are absolute on the daemon's machine (a leading `~` is expanded), so
the app edits files the same way locally and on a server.

- `write_file` replaces the file atomically, making its folder if need be.
  Pass the `mtime_ms` you read to refuse the write, with an error starting
  `conflict:`, if the file changed on disk in the meantime. With
  `base64: true`, `text` is the file's bytes in base64, for a saved plot.
- With `create: true`, `write_file` makes a new file and fails, with an
  error starting `exists:`, if anything is already at `path`. `make_dir`,
  `move_path` and `copy_path` fail the same way rather than replace
  anything, and make the folders `path` or `to` need. `move_path` may change
  only the case of a name. Links are copied as links.
- `save_file_copy` and `quick_save_file` save into an existing folder.
  They publish the completed file in one operation. If the name is taken,
  they return `exists:` unless a replacement was confirmed with the
  existing file's modification time. A changed destination returns
  `conflict:`. An Explore archive must survive closing its session, so
  `quick_save_file` refuses a destination inside a temporary session folder.
- `delete_path` removes a file, or a folder and everything in it. With
  `trash: true` it moves it to the machine's Trash instead: `~/.Trash` on
  macOS, the freedesktop.org trash (`$XDG_DATA_HOME/Trash`, with an `info/`
  file saying where it came from) on Linux, so Finder or the file manager
  can put it back. Names already in the Trash get a number: `notes 2.md`.
- `list_dir` with `sizes: true` gives each folder the sum of its files'
  sizes, for sorting by size. It looks at 200,000 entries at most, so very
  large folders show a partial size.
- `read_bytes` reads a file in parts for downloading it to the Mac; ask
  again from `offset + ` the bytes returned until `size` is reached.
  The client's bounded UTF-8 reader uses this established API rather than a
  separate RPC: metadata first, chunks no larger than 4 MiB, an EOF probe and
  final metadata. Path, offset, size and modification time must agree; short,
  oversized or malformed chunks fail rather than produce partial text.
  Decode UTF-8 after joining bytes, allowing a codepoint across a chunk boundary.
  CSV/TSV text opening allows exactly 5,000,000 bytes and rejects larger files
  before fetching content. It never falls back to an unbounded `read_file`.
  The historical protocol cannot detect a same-size edit that preserves its
  millisecond modification time.
- `signal_read` (the Signal tab, `design/done/genome-browser-plan.md`,
  section 3) reads bigWig `tracks`, paths on the daemon's machine, at most
  64, over `start..end` of `chromosome`, 0-based with the end excluded, in
  `columns` columns, at most 8192. Column `i` covers `start + i * (end -
  start) / columns` up to the next column's start, in whole bases, so the
  columns cover the window with no gap or overlap; a window narrower than
  `columns` gets one column a base, and the answer's `columns` says how
  many. Each track's `mean` is the mean over the bases with data in each
  column (bases without data don't lower it), and `max` the highest value,
  both little-endian 32-bit floats in base64, NaN for a column with no
  data. The daemon reads the file's own summary level whose records are
  no longer than half a column (`level`, in bases a record), else the
  base-by-base data (`level: 0`); a record split between columns counts in
  proportion. These are the rules of UCSC's `bigWigSummaryArray`, which
  rtracklayer's `summary()` runs, so the two give the same numbers.
  `size` and `mtime_ms` are the file's when read: a change means kept
  columns are out of date. A track that can't be read gets `error` ("This
  track's file isn't there any more.", "This file isn't a bigWig track.")
  and the others are answered; a chromosome a track has no data on is all
  NaN. An empty window or too many columns or tracks is an error. Reading
  files is allowed in Restricted Mode.
- `signal_describe` reads the ATAC-seq analysis in `project` (a Bulk
  ATAC-seq record whose peaks were found): `tracks` are the run's bigWigs,
  sample and group tracks, as paths on the daemon's machine, each with its
  `group` and, for a sample's, its `sample`; `chromosomes` come from the
  first track whose header reads, in its order; `regions` is the
  consensus regions' BED (`results/peaks/regions.bed`) when there;
  `genome` is the run's genome without its patch (`GRCh38`); `left_out`
  the samples left out in Read quality; `groups_skipped` when the run went
  on without group tracks. `genes` says whether the gene file is kept:
  `annotation` names it ("GENCODE 50"), `ready` is false until it has
  been made, and `error` says why there can be none.
- The gene file (`design/done/genome-browser-plan.md`, section 4) is kept in
  the reference release folder beside Nearby genes' gene table, in
  `signal-genes/genes.tsv` with a receipt `genes.json` (the annotation's
  name and size, the day and the analysis that made it). The first
  `signal_genes` or `signal_find_gene` makes it from the run's annotation
  (about ten seconds for human), holding the folder's build lock
  (`.signal-genes-build.lock`) so a second analysis waits and then finds
  it made; a receipt for another annotation makes it again. It is read
  into memory once and kept while the file is unchanged.
- `signal_genes` answers the genes overlapping `start..end` (0-based, end
  excluded) in order of start, at most 3000 (`more` when there were more),
  only protein-coding ones with `coding_only`; each has the one transcript
  the gene file draws (MANE Select, else Ensembl canonical, else the
  longest): `exons` along the genome and its `coding` part.
- `signal_find_gene` finds a gene id, with or without its version, or the
  genes whose name starts with `text` in any case, the exact name first,
  then shorter names; at most 12.
- `signal_regions` reads a BED file (chromosome, start, end; `#`, `track`
  and `browser` lines skipped) once into memory and answers the regions
  overlapping the window, regions closer than `(end - start) / columns`
  bases joined into one, at most 5000 after joining; `total` counts the
  file's regions that overlap.
- `signal_changed` (the Signal's list, `design/done/genome-browser-plan.md`,
  phase 2) reads Find changed regions' results table of the Bulk
  ATAC-seq analysis in `project`, its first comparison, once into memory,
  kept while the file and the step's record are unchanged. A row is
  changed as the step counts it (`de_changes` in `quick.R`): an adjusted
  p below the step's `padj` cutoff and a log2 fold change above `lfc` or
  below `-lfc` (0 for an omnibus test); `opened` and `closed` count them.
  The list is `filter` (`all`, `opened`: above zero, `closed`) in `order`
  (`biggest`: the largest `|fold|` first, then the smallest adjusted p;
  `certain`: the smallest adjusted p first, then the largest `|fold|`);
  `total` is its length and `rows` its `limit` rows (at most 1000) from
  `offset`. Each row has the table's region id, its place 0-based with
  the end excluded (the id is 1-based), the log2 `fold`, `padj` (0 where
  R wrote 0) and Nearby genes' `gene` (`nearest_gene`), `place` and
  `distance` (`distance_to_start`) when the table carries them. `found` is
  where the region whose id is `find` is in this list. `ran` is false,
  with the rest empty, until the step has run; `size` and `mtime_ms` are
  the table's, so a change says the step ran again. The fold change and
  adjusted p columns are those the step's figures name, else DESeq2's,
  edgeR's or limma's.
- `signal_changed_in` answers the same changed regions overlapping the
  window, sorted by start, neighbours of one direction closer than
  `(end - start) / columns` bases joined, at most 5000 after joining;
  `total` counts those that overlap.
- `signal_copy` (Copy the Tracks to This Mac, `design/done/genome-browser-plan.md`,
  phase 4) lists what the copy takes from the Bulk ATAC-seq analysis in
  `project`, each file with its size now: every track (`kind: "track"`),
  each group's then its samples', named as the run named them (a name
  already taken gets the sample's or group's name in front); the open
  regions (`open_regions`, named `open-regions.bed`, `regions` its
  regions); and once Find changed regions has run, the opened and closed
  regions (`opened`, `closed`), BED files made from the step's table at
  `results/browser/changed-regions-opened.bed` and `…-closed.bed`:
  chromosome, start (0-based), end and the nearest gene, else the
  region's id, sorted by chromosome and start, their `bytes` those of
  that text. Only with `write: true` (Copy the Tracks pressed) does it
  write them into the analysis first; without it (the review) nothing is
  written. `higher` and
  `lower` are the comparison. A track whose file is gone is an error
  ("K562's track isn't there any more"). The app copies each file with
  `read_bytes` and writes the IGV session itself.
- The Signal's figures (`design/done/genome-browser-plan.md`, section 6) are
  `quick_run` plot requests of Find changed regions (`guided_step:
  "changed"`): `plot: "signal_view"` (Save as Figure) and `plot:
  "signal_top"` (the step's own picture), `table` the comparison's results
  table. `settings.signal` holds `tracks` (`[{group, sample?, path,
  control?}]`,
  relative to the project until the daemon resolves them), `left_out`,
  and for a view `name` ("KLK3", or the place), `place: {chromosome,
  start, end, detail}` (0-based, end excluded, columns of `detail` bases
  from the chromosome's start), `genes` (as `signal_genes` answers them),
  `annotation` and `genome`; for the step's picture `regions` (6). A
  view's figure is named after `name`: `…-signal-<name>-<comparison>.png`,
  labelled "Signal at KLK3"; the step's `…-signal-most-changed-…`. The
  figure options `every_sample` and `scale_limit` join the others in
  `settings.figure`. The result's `facts` give `top`, `highest` and each
  row's name and colour (with `columns_in_facts`, its columns too), or the
  regions drawn.
- To tie a run to a notebook cell, pass `cell: {file, cell_id}` to `execute`.
  For `.ipynb` the cell id is the notebook's own cell `id`. For `.qmd` and
  `.Rmd` it is the chunk label, or `chunk-<n>` (1-based position) for an
  unlabeled chunk. For those two, pass `quarto_text` as well: the document
  as its editor holds it, saved or not. It is kept with the run (as a blob;
  `quarto_source` is its hash), so the run's chunk can be found again after
  the document changed. When `code` is only some of the chunk's lines, pass
  `chunk_lines: [first, last]`, counted from 0 in the chunk's code.
- `file_outputs` returns the latest run of each cell of a file, including
  runs still going: `{cell_id, run, session, language, code, quarto_source?,
  quarto_id?, part?, started_ms, finished_ms?, status?, execution_count?,
  outputs}`, with `outputs` as nbformat 4 output objects, and
  `quarto_sources`, the text of each `quarto_source`. `quarto_id` is the
  chunk's id in that text, when the result has moved to another `cell_id`
  since. `part` is `{lines: [first, last], code}` for a run of some of a
  chunk's lines: `code` is the whole chunk then. Subscribe to each session
  with `since_seq` set to the returned `seq` to continue from exactly that
  point.
- An unlabelled chunk's id is its place, so it changes as chunks are added,
  deleted and moved. `move_cell_outputs` moves results to the new ids in the
  journal and the results folder, all at once, so two can swap; every run of
  a cell moves with its latest. Send it before an `execute` or a
  `clear_cell_outputs` that uses the new ids, and after a save with `saved`:
  the text just saved, and the ids of its chunks that show the result kept
  under them. The daemon keeps that text with those results when the texts
  they ran with would not lead back to the same chunks. A result that no
  move names and that is in the way is set aside under an id of its own.
- A deleted chunk's result moves to an id starting with `deleted-chunk/`,
  so that undoing the deletion can move it back. `let_go_cell_outputs` takes
  such results (it refuses other ids) out of the results folder and of
  `file_outputs`, once the document has closed without their chunks. Their
  runs stay in `session_runs`, and are not marked as cleared. The result of
  a chunk that went as the open document was changed on disk moves to an id
  starting with `away-chunk/`: it is not let go, and opening the document
  shows it again under that same chunk, once it is back.
- `move_path` takes the results along: the runs of the file, or of every
  file in the folder, and a document's results folder; when one of them
  can't go, the file keeps its name and the call fails. A run going on ends
  under the new name, and until the daemon stops the old name means the new
  one wherever no file has it. Results that an earlier file left at `to`
  move to "`name (earlier)`", then "`(earlier 2)`"…, never into the others.
- `file_outputs` also finds a file that another program renamed, by the
  file's number on the disk and the moment it was made, kept from when it
  was last read or written here. Its results go to the new name when
  nothing is at the old one, no window has that open, and the new one has
  none of its own; `renamed_from` says so once.
- When a run from a `.qmd` or `.Rmd` cell finishes, the daemon saves its
  outputs next to the document, whether or not a client is connected:

  ```
  analysis.qmd
  .analysis.qmd.out/
    index.json      {"sandhill_outputs": 1, "document", "cells": {cell_id: {code, quarto_source,
                     quarto_id, part, language, kernel, run, started_ms, finished_ms, status,
                     execution_count, outputs}}}
    blobs/<sha256>  values the outputs refer to as {"sandhill_blob": hash, "size": n,
                     "pixels": [w, h]}
  ```

  `get_blob` with `near` set to the document also looks in its `blobs/`.
- `.ipynb` outputs live in the notebook itself, which only the app writes.
  On opening a notebook, the app takes outputs from `file_outputs` for
  cells whose latest run is newer than the file.
- `read_notebook` reads a `.ipynb` the way the app wants it: output values
  that are binary or over 64 KB are moved to the blob store and replaced by
  blob references, so plots load by URL rather than as base64 text.
- `write_notebook` takes the notebook back with its blob references (and
  those of new outputs from the journal) and writes each referenced value
  into the file, so a save doesn't bring the plots through the app either.
  Send the text as nbformat lays it out (keys sorted, one-space indent);
  values put back are laid out the same way, text split into lines. It
  checks `expected_mtime_ms` like `write_file`, and fails without touching
  the file if a referenced value is missing from the store. With a daemon
  that predates these two calls, the app reads with `read_file` and puts
  the values back itself (with `get_blob`) before `write_file`.

## Guarantees

- Outputs are journaled whether or not a client is connected.
- Kernels run in their own process group and survive a daemon restart; the
  next daemon reconnects with the same ZeroMQ identity, so replies to code
  sent before the restart still arrive.
- Output a kernel prints in the short window while no daemon is running is
  lost. Long jobs should write logs to files as well.
- Terminals run under a small `sandhilld terminal-host` process each, in
  their own process group, so they also survive a daemon restart, and their
  output is kept on disk while no client is connected.
