# A Guide's step runs to its end in the background

Written on 2026-12-22 for Juanjose, who said "Do it" to a plan first: let a
step finish by itself in the background and write its result down, so that
closing the project or quitting doesn't lose it. Status: **approved by Juanjose
on 2026-12-23**: Q1801 A, Q1802 B, Q1803 A and Q1804 A (section 13), so all six
phases, in order, each shown to him before the next. **All six are built**
(section 9): phases 1 to 4 the same day and the next, with what keeps old
results whole between 3 and 4, and phases 5 and 6 on 2026-12-24. Nothing in it
is open; what it leaves untested is at the end of phase 6. The rules this
changes are in `docs/decisions/`, each with the phase from which it holds.

Drawings, light and dark, in
[`../ui/guide-background/`](../ui/guide-background/), each as `-dark.png` and
`-light.png`, and the page for Juanjose,
[`background-page.html`](../ui/guide-background/background-page.html) (Chinese).
They are pictures of Sandhill itself, a test build with temporary code that
was not kept. The data in them is real and human: six blood samples
(GSE96583) and the airway cells (GSE52778). The projects' names are made up,
and so are the times in Recent, in the notifications and in the footers that
say 22:14. macOS's own question in light was brightened: pictured alone, its
glass comes out grey.

**Tried** marks what was done on 2026-12-22 in a test copy of Sandhill (main
at 9980daff, a home folder of its own, R 4.6.2, no agents) with those two
datasets. **From the code** marks what was only read. Two small fixes merged
since (756dbf05 and caebb220) are worked in: section 7, and Stop in section 4.

**Words used below.**
- **Daemon:** Sandhill's background program (`sandhilld`), on this Mac or on a
  server. It starts R and Python, and they go on without it.
- **Window:** the Sandhill you see. It asks the daemon for everything.
- **Step:** one page of a Guide, such as Quality check. **Run:** one time a
  step is carried out, from Run to its result.
- **Request:** one thing R or Python is asked to do. A run is one request or
  several.
- **Record:** the analysis's own file (`.sandhill/analysis.json`): each step's
  state, choices, results and History.
- **`steps.R`:** the script Sandhill keeps of what ran.
- **Job:** work in a program of its own that goes on without the window and
  without the daemon, as counting reads is.

## In short

1. **Today the window carries a step.** It sends the requests one by one and
   writes the result after the last. With no window, nobody does.
2. **Closing the project or quitting loses the step** (tried): R is stopped,
   nothing is kept, and the Guide shows the step as never run. A crash, a lost
   connection or a restarted daemon leaves R's tables on the disk and nothing
   in the Guide.
3. **The question on closing doesn't say so**, Welcome says the opposite
   ("Kernels keep running after you close a project"), and a notebook's own R
   is stopped with the Guide's.
4. **Chosen (Q1801 A): the daemon carries the whole run**, in the same R
   or Python as today, and writes the result. The window follows, and can join
   in the middle. It borrows most of what Immunofluorescence's jobs already do.
5. **R afterwards (Q1802 B):** it holds 1.3 to 3.6 GB. It ends when its step is
   done and the project is closed or Sandhill has quit, unless you or an agent
   used it.
6. **You are told (Q1803 A)** as when an agent finishes: a notification for a
   step of a minute or more, and a word in Recent.
7. **Six phases, in order (Q1804 A).** The first is small: the question says
   what is true, and closing leaves notebooks alone. From the second on, steps
   really go on.

---

## 1. What happens today

### What was tried

Find changed genes takes 19.6 s on the airway counts (8 samples); Quality
check takes 54 to 58 s on the blood cells (6 samples, 11,694 cells). Left
alone, both end as they should.

| While a step ran | What happened |
|---|---|
| 1. The project was closed (Close) | R stopped about a second later. No table, nothing in `steps.R`, the step "not run", nothing in History. The question had said only "1 kernel is running." (drawing: `close-today`) |
| 2. Keep Running and Quit, three times | The same each time: R stopped about 1.5 s after the app had gone |
| 3. The app was force-quit | R went on and wrote both tables and the line in `steps.R`. No figures; the Guide shows the step as never run |
| 4. The connection to a server was cut (a stand-in server on this Mac) | "connection to the daemon closed". R finished there, tables and line in `steps.R` included; after Reconnect the step is still "not run" |
| 5. The daemon was killed | R wrote its tables; no line in `steps.R`; the step "not run" |
| 6. The app was force-quit during the single-cell Quality check | R finished and saved the filtered cells (14 MB). The step "not run". That R went on holding 3 to 3.6 GB |
| 7. The project was opened again while R was still at it | A red "the session is busy running code; try again once it is idle", and Run could be pressed. After R had finished, the step was still "not run" |
| 8. A newer Sandhill connected | It waited about 50 s without a project window, until R's request had ended |
| 9. A project with a Guide and a notebook was closed | Both R's stopped, the notebook's in the middle of its run. On Keep Running and Quit only the first one did: which ones depends on timing |
| 10. A kept explored table was closed | Its R stopped within a second |
| 11. A step took more than ten minutes (R held still, the window open all the time) | "This took too long; the R session may still be busy", and the step "not run". R then wrote both tables |
| 12. Stop All and Quit during the single-cell Quality check | "Stopping background work…" for 51 s, until the step had ended by itself. After 60 s it would have said that some work could not be stopped (from the code) |
| 13. Opened again after a force-quit, with a newer notebook's R beside the Guide's | The Guide took the **notebook's** R and loaded its tables into it, under a name the notebook was using |
| 14. A finished Find changed genes was run again with another design, and the app force-quit | The older result stayed, and is still right: the new tables lie beside it as `…_2.csv`. `steps.R` has the new run; the Guide says nothing of it |

Not tried: the Mac asleep, the real lab server, Python steps (OmicVerse isn't
installed), Pathways, the steps of ATAC-seq, ChIP-seq, RT-qPCR and Western
blot (they go through the same code), agents' runs, and a step that really
computes for more than ten minutes.

### Which steps, Guide by Guide (from the code)

| Guide | The window carries it, in R or Python | Runs without the window |
|---|---|---|
| Single-cell (R and Python) | Your samples' reading, Quality check, Normalise (Python), Clusters, Marker genes, Name the clusters, Compare conditions, Pathways. **One request each** | Counting |
| Bulk RNA-seq | Quality check (several requests, **one result**). Find changed genes, Pathways (**two parts**: tables first, then figures made from them) | Counting, nf-core |
| ATAC-seq; ChIP-seq, CUT&RUN and CUT&Tag | As Bulk RNA-seq, with Find changed regions; and Nearby genes, Motifs (one result) | nf-core and what follows it |
| RT-qPCR | Reference genes' figures, Compare groups (one result) | The numbers of its first four steps |
| Western blot | Normalise's figures, Compare groups (one result) | The numbers of its first four steps, the blot figure |
| Immunofluorescence | – | All of it, as jobs |
| All | New cutoffs, figures drawn again with other options, Signal figures | Experiment design, where there is one; Report; downloads of references, packages and tools |

### What each kind loses

| | A step the window carries | One call to the daemon (Report, RT-qPCR's numbers) | A job (counting, nf-core, Immunofluorescence, downloads) |
|---|---|---|---|
| Project closed | **all of it** (tried) | nothing | nothing |
| Keep Running and Quit | **all of it** (tried) | nothing | nothing |
| App crashed or force-quit | **its place in the Guide**, and every request after the one R was at (tried) | nothing | nothing |
| Connection to a server lost | the same (tried) | nothing; the page has it after Reconnect | nothing |
| Daemon stopped by a fault | the same, and its line in `steps.R` (tried) | the call; Report must be made again | nothing |
| A newer Sandhill connects | as a crash, after a wait (only the wait was tried) | it is waited for | nothing |
| This Mac asleep | nothing: R stops where it is and goes on at waking. Nothing keeps the Mac awake for it | the same | it is kept awake; closing the lid still puts it to sleep |
| Mac asleep, R on a server | as a lost connection | nothing | nothing |

The last two columns are from the code and from those plans' own tests, and
the rows on sleep are from the code; none of these were tried again.

### Why

- Each request goes from the window to the daemon, and the answer back
  (`guided_run`). After the last one the window makes the step's result and
  has the record saved. The daemon runs each request without knowing which
  run it belongs to.
- Closing a project with a Guide stops every R and Python of that project
  (`quick_end_session`, `app/src/quick/session.rs`). The rule comes from
  Explore's own window (2026-11-19: "Closing the window ends the session's
  R"). The Guides took it over two days later, against `window.md`, which
  says that kernels keep running. That window is gone since.
- Quitting does the same and leaves without waiting for an answer.

## 2. Three ways (Q1801: A)

### A. The daemon carries the run, in the same R (chosen)

Drawing: `back-running`.

- **How:** the window works out the requests and hands them all over at once.
  The daemon sends them to R one by one and writes the result.
- **Good:** nothing is lost by closing, quitting, a crash, a lost connection
  or an update. R, the Console and `steps.R` stay as they are, so after a step
  you can go on with its objects. It fits every Guide.
- **Costs:** the largest change. The code that makes a step's result out of
  R's answers moves from the app to the daemon, Guide by Guide.

### B. Each step is a job with an R of its own

Drawing: `job`.

- **How:** as counting: a program of its own, listed under Jobs.
- **Good:** goes on even without the daemon, with what is there already.
- **Costs:** each step starts an R, loads its packages and reads the data
  again. Two R's are in memory at once: 2.9 GB for this step in the drawing,
  beside the project's own. What a step made isn't in the Console afterwards.
  The result still has to be written by someone other than the window, so the
  move in A is needed as well.

### C. Sandhill stays open, hidden, until the step is done

Drawing: `quit-when-done`.

- **How:** closing or quitting hides the windows; the app leaves by itself
  when the step has ended.
- **Good:** small. The step's code stays where it is.
- **Costs:** "quit" no longer means quit, and the app can't be updated
  meanwhile. A crash, a force-quit, a lost connection and a restarted daemon
  lose the step as today, and the ten-minute limit stays.

**Why A.** C still loses the step in a crash, a lost connection, a stopped
daemon and an update. B needs the largest part of A anyway, someone other than
the window to write the result, and gives up the project's own R for it. A is
also what `devices.md` already asks for output: "Never make output delivery
depend on a client being connected."

## 3. How A works

### The run file

When you press Run, the window works out the requests from its forms, checks
that the inputs are there, and hands the whole run to the daemon. Before
anything goes to R, the daemon writes a **run file**:
- the project, the step, when it began, and in which R or Python;
- who asked (you, or which agent, with its model and conversation) and who
  approved it; for an agent's, the whole card, with its later steps and what
  the finished ones gave;
- the requests in order, and the choices the figures need after the tables
  (colours, text size, cutoffs);
- how far it has got, and whether you pressed Stop.

It lies with the daemon's own files on that device, not in the project: a
project can be copied to another machine in the middle of a run.

### R's answers, on the disk

R prints its answer and the daemon picks it up. What R prints while the daemon
is away is lost (try 5). So R and Python also write each answer to a small
**answer file** beside the run file. Where it goes is told in the hidden part
of the call, so the Console and `steps.R` look as they do today.

### One writer

The daemon writes the result, holding the record's lock that is there
already, and only what the run owns:
- the step itself, with its line in History (finished or stopped), who asked,
  and how long it took;
- the steps after it, which are now out of date;
- `steps.R`, and the new tables in the project's list (`quick.json`).

The run file says how far the writing has got, so a daemon stopped in the
middle of it goes on from there. A counter in the record goes up with each
write. A window that saves the whole record without having seen the run can't
wipe it out; counting's steps are protected that way today
(`keep_reads_steps`).

The code that turns R's answers into a step's result moves into the daemon's
crate, and the app uses it from there, as it does for cell outputs
(`outputs.rs`) and Quarto (`qmd.rs`).

### The window follows

It is told that something changed and reads again, as Immunofluorescence does
(`images_follow`). It can join at any time. On opening a project it asks for
runs first and loads tables into R after; the other way round is what fails in
try 7. The daemon sends how long a run has taken, because a server's clock may
differ from the Mac's.

### Restarts and updates

A daemon that starts reads the run files and takes R back, as it does today.
It waits for the request R is at, reads the answer file, and sends the next,
unless you had pressed Stop. A run doesn't count as a request under way, so an
update replaces the daemon at once (try 8), and Stop All ends the step instead
of waiting for it (try 12). It still counts as work in use, until its result is
written. Without the answer files every update would lose the run it
interrupts, so the two are built together.

If the daemon isn't started again until you open Sandhill, R finishes the
request it is at, and the others wait until then.

### No ten-minute limit, and the Mac stays awake

- A run has no limit (try 11). Stop is always there. Quick looks and Explore
  keep theirs.
- The Mac doesn't go to sleep by itself while a run is on, as for jobs;
  closing the lid still puts it to sleep. R goes on living after its step, so
  this is tied to the daemon and ended with the run. Tied to R, it could keep
  the Mac awake for days.

### What stays in the window, and why

- **Working out the requests:** they come from the forms, and the forms are
  there. Once handed over they don't change.
- **Showing** the run, its figures and its tables.
- **Looks that are written down nowhere:** Draw the Plot, opening a table,
  SCSA's suggestion for the clusters' names.
- **Explore a Table's own runs** (section 6).

## 4. The awkward cases

| Case | What happens |
|---|---|
| Stop | One Stop for the whole run, written into the run file: no request is sent after it, and the one R is at is interrupted until it ends, as the daemon does for a single request today (section 7). The step says "Stopped after 1m 12s. Run it again to continue.", and has its line in History. A result it had goes on showing, and the step stays done (Q1807; out of date until then) |
| Stop right after the start | The run is written down before R is asked anything: before the first request it simply ends. A Stop that reaches the daemon before the run does is sent again until the run has ended, as today |
| Stop between the tables and the figures | The figures aren't drawn; the tables stay, the step is out of date, as today |
| The same step, or another, while one runs | One run per project. The second is refused in plain words, as image jobs are today. No queue: the next step usually needs you to look at this one first |
| A choice changed while it runs | The Guide's own forms are locked meanwhile, as today, also when you come back in the middle. A choice changed another way (the sample sheet as a file, another Mac): the result is kept, and the step is out of date at once |
| An earlier step changed while it runs | The same |
| Two windows (two Macs on one server) | Both show the same run; either can stop it; both are told how it ended |
| A window and an agent | The agent is told that a run is on, as today. It has no way to stop one |
| R stops | The settled words: "R stopped before this step finished. Nothing already saved was changed…". Kept until you have seen them or run the step again |
| The Mac or the server restarts, or you sign out | R is gone. The next daemon sees it, and the step says so with the same words |
| The daemon restarts | Section 3: it goes on |
| After a restart R is idle, and there is no answer file (R was interrupted meanwhile, or the disk was full) | The step says that it didn't finish, and is run again. Nothing is guessed from the tables on the disk |
| Clean Up or Uninstall while one runs | Clean Up refuses while anything runs, as today; a run counts until its result is written. Uninstall stops it first, as it stops everything |
| The result can't be written (disk full, drive unplugged) | The answers stay beside the run file; the Guide says why, and tries again when the project is opened |
| A late result | An older run never replaces the result of a newer one |
| Analyses from older versions | Open as before; the record keeps its version, the new parts are optional |
| An older Sandhill opens a newer analysis | It ignores what it doesn't know and drops it when it saves. Only the counter is lost, and starts again |
| A newer app, an older daemon on the server | The app puts its own daemon there on connecting, as today. One installed by hand gives the settled update message |
| An older app, a newer daemon | It puts its older daemon back, as today. R finishes; the answer waits, and the next newer daemon writes it, unless the step has been run again since |

## 5. What you see

| When | What it says | Drawing |
|---|---|---|
| Closing while a step runs | "Quality check is running and goes on after you close. Its result will be here when you open PBMC again." Close (default), Stop Kernels and Close, Cancel | `close-goes-on`, `airway-goes-on` |
| The same, before a Guide's steps can go on | "Quality check is running. Closing stops it, and it will need to run again." | `close-stops`, `airway-stops` |
| Quitting | One more short sentence in the card: "Quality check in PBMC goes on too." Before it can: "Quality check in PBMC can't: it stops, and will need to run again." | `quit-goes-on`, `quit-stops` |
| Recent, while it runs | "Checking cell quality · 2m 10s", in the Running group | `recent` |
| Recent, afterwards | "Find changed genes finished", or "Quality check didn't finish" with the waiting dot, until the project is opened | `recent` |
| Coming back while it runs | The step's page as if you had never left: the running mark, the time, Stop | `back-running` |
| Coming back after it finished | Its results, and "Finished at 22:14, while this project was closed." in the footer until you do something else | `back-finished` |
| Coming back after it failed | "R stopped at 22:14, so this step didn't finish.", and the settled red words | `back-failed` |
| A notification | "PBMC: quality check finished", "Ran on This Mac in 2m 10s." Or "PBMC: quality check didn't finish", "R stopped after 1m 12s. Nothing already saved was changed." | `notice-one`, `notice-failed` |

A step that failed while you were away says so in the Guide from phase 2 on;
Recent and the notifications come in phase 5.

## 6. R after closing: the Guide, Explore a Table and notebooks

**Notebooks and scripts.** Their R and Python stay when a project is closed,
as `window.md` says; today a Guide in the same project stops them (try 9). The
daemon already keeps what their cells print, so their runs go on and nothing
else is needed. The Guide stops taking their R when a project is opened again
(try 13): its own R gets a mark. If that R is gone, the Guide starts one.

**The Guide's R, and a kept explored table's (Q1802).** After a step, R sits
there with its data: 1.3 to 1.5 GB for the airway counts, 3 to 3.6 GB for the
blood cells. The next step doesn't need it: each reads its input from the disk
again (from the code).

- **A. It stays until you stop it.** The rule as it is written. You can go on
  in the Console. The memory stays taken for each project you close, and
  every closing asks, because a kernel runs. Drawing: `recent-r-stays`.
- **B. It ends when there is nothing left to do** (chosen): the project is
  closed or Sandhill has quit, no run is on, and nobody but Sandhill has run
  anything in it. If you or an agent did, it stays, because there may be
  something of yours in it.
  With an idle R of this kind, closing no longer asks (unsaved files still
  do). Drawing: `recent-r-ends`.
- **C. It stays for a day**, then ends. Drawing: `recent-r-day`.

**Quitting counts as closing**, also with Keep Running and Quit: an idle R ends
after it too. A crash or a lost connection doesn't count: R stays.

**Closed** means closed in every window: another Mac may have the project open
on the same server. The window says so as it closes, and a run that goes on
keeps it in its run file; without that, closing would look like a crash. After
a step that went on past closing or quitting, the daemon ends R once the result
is written, unless the project is open again by then.

**Used or not:** the journal keeps who ran each line: Sandhill, an agent, or
nobody named, which is you. A step an agent asked for is Sandhill's line, so it
doesn't count as use. What Sandhill looks up quietly, such as the Variables
list, names nobody either, but is marked as quiet and doesn't count.

**Explore a Table.** A kept table's R follows Q1802. One that isn't kept ends
with its own question, "Keep the plots and steps from…?", as today. Its runs
stay with the window: most take seconds, and there is no step page or History
to write them into. Closing during one stops it, and the question says so from
phase 1 on.

## 7. The AI

**Today (from the code, main at 57e1de11).** An agent's request shows as a card
in the window, which waits for your Run in every mode (Q1324). The window then
starts the step, starts the ones the card names after it, and answers the
agent, which waits up to 12 minutes. An answer the agent no longer waits for is
kept in its conversation's own folder and goes with the next message there,
once. Closing the project answers what is open: a card as "not answered", a run
as "closed". A request made with the project closed is told "Open this analysis
in Sandhill first."

**From phase 2 on,** a step you approved is carried like your own: close the
project, and it finishes and is in History with the agent's name. The steps
after it wait until the project is open, and the agent is told so. Closing
empties the window's own list, so the run file keeps the whole card.

**Phase 6** moves the rest to the daemon:
- **The request.** Asked with the project closed, it waits, and the card is
  there when you open the project. The agent is told that it waits for you.
  Only your Run in the window starts it, never the agent's own call.
- **The steps after it.** Your one Run approved them, so they go on without the
  window where the record alone says what to ask R. Where the window's form is
  needed, they wait. (As built, a card keeps what those forms held: section 9.)
- **The result.** It is kept and told as today; that part is there already.

### What the phases build on

Two small fixes in today's code were merged on 2026-12-22.

**A result the agent stopped waiting for**
(`crates/daemon/src/terminal/late.rs`). The daemon decides: an agent that still
waits gets the result, else it is kept on the disk, so it outlives the agent,
the window and the daemon. Making the answer and sending it is still the
window's part.
- **Phase 1:** an app that quits may be gone before it has sent the answer (the
  fix leaves this to this plan). Quitting waits for the daemon then, and for
  this too.
- **Phase 2:** when a step the daemon carries ends and no window is there, the
  daemon makes the answer itself and gives it to the same code
  (`guide_run_answer`). The answer says how the step ended and names the steps
  that still wait; those go on once the project is open, and get an answer of
  their own. The run file notes what was told, so each step is told once.
  Closing the project then no longer answers such a run as "closed", and the
  agent's wait no longer ends when the window goes. Immunofluorescence's steps
  get the same: they are jobs and go on already, but closing answers them as
  "closed" too. After a restart nobody waits any more: the result is kept for
  the conversation the run file names, not for the request's number, since a
  new daemon counts from 1 again.
- **Phase 6:** closing no longer answers a card as "not answered": it waits in
  the daemon.

**Stop at any moment** (`crates/daemon/src/server/step_stop.rs`). The daemon
keeps a Stop for one request, in its memory, looks at it between the request's
parts, and interrupts the code until it ends (`SessionHandle::stop_run`). The
window sends Stop again every half second until the run has ended, and writes
the line in History.
- **Phase 1:** Stop All asks for this Stop before anything else, and the daemon
  does so itself as the call arrives (`StopResources`). Once that call waits to
  have the daemon to itself, a Stop queues behind it and isn't heard until the
  step has ended (from the code); one sent by the window could land behind it,
  and the quit card doesn't know of a step started from another Mac.
- **Phase 2:** a carried run has one such Stop from its start until its result
  is written, also between two requests, and it is in the run file too: a
  daemon that starts again doesn't go on with a run you stopped. The daemon
  writes the line in History. A Stop that ends R itself still counts as a stop,
  as today. The interrupting is used as it is.
- **Until phase 4,** the steps the window still carries keep today's Stop.
- **Phase 6** needs nothing more: an agent can't stop a step.

## 8. What the Slurm plan takes from this

- **The writer:** one piece of code that writes a run's result under the lock,
  and only its own steps.
- **The start:** a daemon that starts reads the run files again. On a cluster
  the daemon may be ended often.
- **Who asked and who approved,** kept with the run.
- **The window's side:** following, joining, Recent and the notification.
- **Later R steps as Slurm jobs** (its phase 5): the run file holds every
  request, so it can be handed to a job instead of to the project's R. That is
  way B for one kind of machine, with the same writer.

Not shared: the queue, the time limits and going on after an interruption.
nf-core's runs keep their own worker and progress file. Each machine has its
own state folder there, and run files lie in it.

## 9. Phases (Q1804 A: all six, in order)

Each ends with the usual checks, pictures light and dark, and a page for
Juanjose. Human data only. The phases that change a Guide do section 1's tries
again in a test copy.

### Phase 1: closing and quitting do what they say (small)

- **Changes.**
  - The R that a Guide or an explored table starts gets a mark. Closing and
    quitting end only that one, as Q1802 B says; notebooks' and scripts' stay.
    The Guide takes only its own back.
  - The question and the card name the step that runs and say that it stops.
    The step is then interrupted, so nothing half-made is written after you
    have left.
  - Quitting waits for the daemon's answer, also for what an agent that asked
    is told (section 7). Stop All interrupts the step first.
  - Welcome's line "Kernels keep running after you close a project. Reopening
    it reattaches to them and restores your tabs." is untrue today for a
    project with a Guide. It will say what Q1802 B makes true.
- **Checked with a real R:** a project with a Guide and a notebook that is
  running a cell. Closing and quitting leave the notebook's run going to its
  end. Opened again, the Guide has its own R and the notebook its variables.
  Stop All during a long step ends in seconds. A property test: whatever
  sessions there are, one without the Guide's mark is never ended.
- **What could go wrong:** a Guide and a notebook that shared one R after
  opening have two now, which takes more memory. An R started by an older
  version has no mark: it stays until you stop it, and the Guide starts its
  own.

**Built on 2026-12-23.** The page for Juanjose is
[`phase-1/index.html`](../ui/guide-background/phase-1/index.html) (Chinese), with
the questions before and after. The tests are
`crates/daemon/tests/close_project.rs` and `app/tests/guide_closing.rs`, and
the property test is in `crates/daemon/src/server/guide_sessions.rs`. What the
later phases build on, and what came out differently:
- **One place decides when R ends:** `ending` in `guide_sessions.rs`, asked by
  the call `CloseProject`. Phase 2 adds a run that is carried there: R stays
  while it goes on, and ends after it.
- **Who has a project open** is known from each connection's focus
  (`server/windows.rs`). A connection that is lost closes nothing.
- **Stop** (`server/step_stop.rs`) keeps one entry a request, with the
  connection it came on; closing stops those of its own connection. A carried
  run's must not belong to a window's.
- **"Stop queues behind Stop All" was tried** and is so: on the old program the
  Stop was heard only when the step had ended by itself, 21 s later. Stop All
  now stops the steps as it arrives and takes about 2 s. An Interrupt is also
  heard while a clean-up waits.
  It still waits for a report that is being written, which no Stop reaches.
- **R that ignores Stop for 4 s** is given up on: it is asked to shut down, and
  ends once it hears that.
- **Quitting** waits for everything registered with `quit::waits_for`, 15 s at
  most.
- **The words** come from `AtWork::closing` (the question) and `quit::stops`
  (the card), which phase 2 turns into "goes on".
- **The Guide has only its own R.** It no longer follows the one the Console
  shows, and neither does an explored table.
- **Not named in the question:** the Report step and Immunofluorescence's jobs,
  which go on; and, in RT-qPCR and Western blot, a run pressed in the seconds
  while R still starts.

### Phase 2: the daemon carries a step; single-cell, R and Python (large)

- **Why this Guide first:** its steps are the longest, and each is one request
  with one result.
- **Changes:** everything in section 3; Stop, joining, the words after a
  failure and "Finished at…" in the Guide; the answer to an agent whose step it
  was, also for Immunofluorescence's jobs (section 7); and R's end after a step
  that went on (section 6). The question has two wordings for a while: "goes
  on" for these steps, "stops" for the others.
- **Checked with a real R:**
  - The main rule: the same step run with the window open and with it closed
    leaves the same record, `steps.R` and files, times aside.
  - The daemon killed before the first request, during it, after R's answer and
    while writing: the same result each time, written once.
  - A daemon of another build connects during a step: it is there at once, and
    the step goes on.
  - Stop before, during and after a request, and just before the daemon is
    killed; R killed; a second run refused; a whole-record save from a window
    that hasn't seen the run; a step longer than the old limit (made short for
    the test).
  - A step a stand-in agent asked for, with a later one on its card, and the
    project closed before the first ends: the agent is told how that one ended;
    the later one runs once the project is open; each is told once.
  - A property test: in any order of answers, stops, restarts and saves, a run
    has one outcome, and an older one never replaces a newer.
  - Python: the carrying is tested with the tests' own Python. The steps
    themselves need OmicVerse, in a throwaway environment, if Juanjose allows
    one then.
- **What could go wrong:** two programs write the record (the counter and the
  lock are for that). A run file left behind says "running" for ever, so each
  is checked against its R at every start. The app and the daemon need the
  same version from here on (their protocol number goes up): a daemon
  installed by hand on a server must be updated.

**Built on 2026-12-23.** The page for Juanjose is
[`phase-2/index.html`](../ui/guide-background/phase-2/index.html) (Chinese), with
pictures of closing, quitting and coming back. The tests are
`crates/daemon/tests/step_runs.rs` and `app/tests/step_runs.rs`; the property
tests are in `crates/daemon/src/quick/step_run.rs` (a run cut off anywhere has
one outcome, written once) and `step_result.rs` (a window never puts an older
step back). The calls are in `docs/protocol.md`, "A Guide's step, to its end".

**The main rule, on Kang 2018** (GSE96583, 6 donors, control and stimulated),
in R and in Python with a real OmicVerse 2.4.3 from an environment that was
deleted afterwards (Juanjose, 2026-12-23): with the window open, with it
closed, and with the daemon killed in the middle of the steps, the record,
`quick.json`, `steps.R` and the files are those of the version before, times
aside. What still differs also differs between two runs of the old version, or
between two with the window open: the checksums of the `.rds` and `.h5ad` files
(inside the `.h5ad` only OmicVerse's own log of times) and of three volcano
pictures in Python. `steps.R` has one more `load` line for each opening, as
before. The Python run left out Pathways.

What came out differently from sections 3 and 4:
- **The check of the inputs** is made by the daemon as part of the start, not
  by the window before it: one call, and nothing can change in between.
- **A request can be lost on its way.** A daemon killed as it sent one had
  noted it as sent, and R never got it; the step then said that it hadn't
  finished. R and Python now leave a mark as they begin (`.begun`), and the
  next daemon sends a request without one again, once.
- **Closing in the same moment as Run** could overtake the start, and ended R
  before the run was there. A start now counts from when the daemon reads it.
- **Short work in the same R** (the sample table being put there) made a start
  fail as busy. A carried step waits up to five seconds now; what a window
  sends itself is still refused at once.
- **An error after a restart** is worded as R itself says it, whichever way it
  reached the daemon.
- **An image job that ended with its daemon** is never told to the agent with
  the result of an earlier run: it has no result.
- **An approved card's steps** are kept beside the run files
  (`card-<id>.json`), for Immunofluorescence too, not in the run file: a card
  outlives its first run.
- **The older app and the older daemon:** the protocol number is 3. Each says
  which side to update.

Three old faults were in the way and are mended: after the daemon was started
again in the middle of a step, Stop didn't reach the step; Ark (one of the two
R programs) stayed deaf for good; and IRkernel was given up at once. The
property test also found that a window saving an older copy could bring back
Name the clusters as finished after Quality check had run again; it can't now.

**For phases 3 and 4.** The shared part is ready; what a Guide adds:
- **Which steps:** `step_run::carries`. The result: `RunFile::keep` calls
  `step_result::keep_cells_step` for single-cell; each new step's making of a
  result moves from the app to beside it, with History's rows (`changes`) and
  the tables for the project's list (`tables`).
- **Several requests in one run** (a Bulk Quality check) are sent one after
  the other already (`next`), and Stop holds between them. The result is
  written once, after the last. Tables that must stay when the figures are
  stopped (phase 4) need a second place where it is written.
- **In the window:** `guided_carry` starts a run, `guided_follow` and
  `guided_join` follow it, `guided_show_end` tells its end (all in
  `app/src/quick/guided/carried.rs`). The question and the quit card go by the
  run itself (`Work.carried`), so their words turn by themselves for a step
  that starts with `guided_carry`.
- **An agent's card:** `approved::keeps` (gone since phase 3) says for which
  Guides the daemon has it. Until a Guide's every step is carried, a card may mix the two kinds; the
  window must then tell the daemon how a step ended that it carried itself.
- **Run before the sample sheet is read:** in the Bulk Guides, a Run pressed
  in the first second after opening is made with the groups guessed from the
  samples' names. Only the refusal as busy stops it today, and a carried step
  isn't refused: when these steps move, the window must hold Run until the
  sheet is read, as single-cell's does (`sheet_loading`).
  `app/tests/pathways_page.rs` fails without that.
- **The comparison** in the main rule needs the record from before the move,
  so keep a build of the last version first.
- **Phase 6:** a card nobody has answered is still told "not answered" when the
  project closes.

### Phase 3: the other steps with one result (medium)

- **Changes:** Quality check in the Bulk Guides, Nearby genes, Motifs, RT-qPCR
  and Western blot.
- **Checked with a real R:** the main rule for each step, against the record
  the app wrote before the move.
- **What could go wrong:** small differences in a moved step, such as the order
  of its figures or a word in a check. The comparison is there to find them.

**Built on 2026-12-23.** The page for Juanjose is
[`phase-3/index.html`](../ui/guide-background/phase-3/index.html) (Chinese). What
goes on now: Quality check in the Bulk Guides, Nearby genes, Motifs, and
everything RT-qPCR and Western blot ask R (Compare groups, and the figures of
Reference genes and Normalise). The results are made in
`crates/daemon/src/quick/step_kept.rs`. The tests are
`crates/daemon/tests/step_runs/tables.rs` (real Ark and IRkernel; cut off at
every request), `app/tests/guide_closing.rs`, `qpcr_draw_errors.rs`,
`blots_draw_errors.rs` and `blots_control.rs` (ended while the project is
closed), and `guide_sheet_first.rs`.

**The main rule**, against a build of the version before the move, on human
public data: GSE52778 (Bulk), Wang 2020's HCT116 cells (RT-qPCR), Zenodo
19068621 (Western blot) and GSE247591 on the lab server (ATAC-seq's three
steps). With the project open, every record, `quick.json`, `steps.R`, table
and figure is the same, times and the conversation's own id aside. All four were
also closed after Run, and three had the daemon killed in the middle of the
steps: Bulk after 150, 400 and 1500 ms, RT-qPCR after 0, 150, 400, 600 and
1500 ms, Western blot after 0, 150, 400, 700 and 1500 ms (ATAC-seq wasn't
killed). These are the same but for two things. `steps.R` has one more
`load` line for each table at each opening, as before. And a Western blot
compared with another control group while the project is closed has its
comparison, but Normalise's figure isn't drawn again for that control: the
page offers Draw the Figure. That is a second run, which only a window
starts. (Both have changed since: "Old results stay whole", 4 and 5.) Once
each, an agent's model name was missing from its line in History, and the
conversation's own files from `.sandhill`: both depend on when the test's
stand-in agent was cut off, not on the step.

What came out differently:
- **The protocol number is 4.** An older app would send these steps' requests
  itself.
- **The daemon keeps every Guide's approved cards.** `approved::keeps` is
  gone. Of a step that the window still runs itself it hears how it ended with
  `approved_step_ended`; a window that closes, or a daemon that ends, ends
  that step, and the agent is told that the analysis was closed.
- **No step starts before the sample sheet has been read** (`Quick.sheet`,
  `guided_begin`): Run and an agent's card are off until then, Find changed
  genes' and Pathways' too, though they move only in phase 4. With R stopped,
  the request is made after R and the sheet are back (`guided_starts_again`):
  before, Run Again could compare groups guessed from the samples' names.
- **The `samples` table put into R** made the next Run fail as busy. A step
  that a window sends waits up to five seconds for that now, as a carried one
  does.
- **A run that waits for R to start** (RT-qPCR, Western blot, and any Guide
  whose R had stopped) is still only the window's. The question names it and
  says that closing stops it.
- **Stop right after Run** came too late for a short step, such as Reference
  genes' figure: a window that didn't have the run's number yet looked again
  only after half a second. It looks every 20 ms now. This was so for the
  single-cell steps since phase 2. A step shorter than the way to a server
  and back can still finish before its Stop arrives.
- **Why a step failed** went away as soon as the project's new R was ready,
  in the Guides that read no table at the start. It stays now.

**For phase 4.**
- **A second place to write.** `RunFile::write` puts everything in after the
  last request. Find changed genes and Pathways keep their tables when the
  figures are stopped, so the record must be written once after the tables
  and once after the figures, and a daemon killed between the two must know
  which it has done.
- **The figures' choices** are in three places: the figures' options, the
  project's colours, and the Signal views. `guided_figure_options_before` and
  `carry_options` put the first two into the requests in the window. The
  figures' requests depend on the tables' answer (which comparisons have
  changed genes), so that code has to move to the daemon's crate.
- **What the window still sends itself** goes through `guided_run` and
  `guide_run_template`. Once nothing does, these can go: `By::Window`,
  `approved_step_ended` for anything but a step that can't start, the
  "Closing stops it" wording (but not for a run that waits for R), and
  `RUN_TIMEOUT` for the Guides.
- **A follow-up run with no window**, such as Normalise's figure for another
  control, needs a run that has two steps' results. The window does it when
  the project opens.
- **Build a copy of main before starting**: the main rule needs the version
  before the move, and on the lab server both must be built for Linux.
- **Not tested for the sample sheet's rule:** Pathways on an agent's card and
  with Run Again, and ATAC-seq and ChIP-seq, which share the code.
- **An agent's card with R stopped** stays off in the Bulk Guides until the
  step's own Run has started R. It was so before.

### Old results stay whole (between phases 3 and 4)

A review of phase 2 had found three old problems (1 to 3). Juanjose said "Do
it" to 1 and to 5; 2, 3 and 4 were asked for by the thread that coordinates
this work. **Built on 2026-12-23.** The page is
[`whole-results/index.html`](../ui/guide-background/whole-results/index.html)
(Chinese).

**1. Nothing saved changes before the new results are complete**
(`crates/daemon/src/quick/staged.rs`).
- What a run writes goes into a folder of its own in the project,
  `.sandhill/staged/<daemon>-<run>/results/…`. The daemon looks whether every
  file is there and whole, writes the new record there too, and says that it
  is ready. Then each file is renamed into its place, the record last. Whoever
  next takes the record's lock finishes what was stopped in between, so files
  and record never tell of two runs.
- R killed, a full disk, Stop, or a daemon that ends: what was saved is as it
  was. What is left of the run goes at the next start; a daemon clears away
  only folders with its own name.
- Room for the old and the new together is needed meanwhile. When there
  clearly isn't enough, the step says so before it begins, with both numbers.
  A locked file or folder, or a folder that has a figure's name, is said
  before R begins as well.
- An older figure goes as the tables it was drawn from are replaced. If one is
  locked or read-only, or its folder is, everything stays as it was, the page
  names that figure, and the new tables wait until it is free (2026-12-24;
  before, the tables were already in place when it was found). A read-only
  figure counts as a locked one, as a read-only table always did.
- After Stop the page now says "Nothing already saved was changed." The step
  is out of date still, as settled. Where it wouldn't be true (below), it says
  as before that some files may be new.
- **`results` on another disk, or a link to one** (added for phase 4). A file
  can't be renamed onto another disk, so the run's folder is then on that one:
  `.sandhill-staged/<daemon>-<run>/` in the results folder itself. The run's own
  folder in the project says which others there are before they are made, so
  they are cleared away too. A link stays a link. If that disk can't take the
  folder (no right to write there, no room, or the disk is away), the step says
  so before R begins and never writes straight. A disk that goes away while the
  files are put in place holds the record back until it is there again. If
  `results` has been made to lead somewhere else meanwhile, the new results are
  given up and the record stays with the old ones.
  A Guide used to refuse a linked `results` as soon as it drew a figure
  ("Choose a folder for results/figures inside the analysis."), after its table
  had been written over. It takes one now. Links further down, such as
  `results/figures`, are still refused; a disk there is fine.
- **Told when opened** (`mixed.rs`): single-cell cells newer than their record,
  as an older Sandhill could leave them. It is told by the files' times, and
  only where another step's files show that the times are the project's own;
  with one step run it can't be told.

Who wrote straight over a saved file until now: in R, Find changed genes'
table, Pathways' tables and object, every single-cell object and table, the
comparison's archive, Nearby genes, Motifs, the workbook, RT-qPCR's and
Western blot's fold changes and their files for Prism, and Compare Groups on
an explored table; in Python, a Western blot's figure and its uncropped blots.
Already right: every R figure, combined counts, the gene table, downloaded
gene sets, all of Python's single-cell steps, SCSA's suggestions (it saves
nothing), the bulk reads' quality figures, and Immunofluorescence, whose
comparisons get new names. Not changed: the figures of single-cell reads'
quality (`read-quality-cells.R`), which are drawn over the older ones as the
counting job ends.

Still file by file: `steps.R` run by hand writes straight into `results/`.
What a window sent itself (Find changed genes, Pathways, new cutoffs, figures
drawn again, Signal figures) was too, until phase 4. So was a run that an older
daemon began, which has no folder of its own (`StepRunEnd::straight` tells the
window, and the page then doesn't say that nothing was changed).

A power cut wasn't tried. Every file is forced onto the disk before the daemon
says that all is ready, so it should end as a killed daemon does.

**2. One analysis is one analysis, whichever path opened it**
(`projects/names.rs`). A folder has one name in the daemon, the path it was
opened by first. A result that gives way to a newer one says so on the page,
in History ("result not saved: …") and to the agent.

**3. An analysis has a number** (`quick/number.rs`), in
`.sandhill/analysis-number`, made at the first run, card or Guide's R. Where
path and number don't both match, nothing is written, and it is said:

| What happened during the run | What becomes of the result |
|---|---|
| Renamed or moved, then opened there | Lost, said on the page and in History; older results stay; R ends |
| Renamed, and back before anybody opened it elsewhere | Written after all |
| Deleted, and a new analysis made under its name | The new one gets nothing, and an R of its own |
| Copied (Duplicate) | The copy is an analysis of its own, by its path |
| No number: started by an older Sandhill | Known by its path, as before |

`analysis.json` is not touched, and an older Sandhill doesn't mind the file.
Not covered: a copy, which has the same number, moved into the place of the
deleted original while a step runs.

**4. A Western blot's figure of an old control never looks current.** It goes
as the new control is chosen, and is drawn with the new one after the
comparison, now also when the project was closed meanwhile: as it opens.

**5. `steps.R` names each table's reading once** (`quick/readings.rs`), and
again only for another file, new contents, other options, or after a step put
something else in its place. What the script has read is kept in
`.sandhill/steps-tables.json`. Lines that are there stay. A script changed by
hand names its readings once more.

**Compared with phase 3** on the same public human data: Bulk RNA-seq, RT-qPCR
and Western blot, open and closed after Run, and ATAC-seq's three steps on the
lab server, open, with 1 and 2 only. Records, tables and figures are the same;
`steps.R` has fewer repeated lines. Open and closed now leave the same
`steps.R` and the same figure of Normalise's as well. ATAC-seq on the final
code and phase 3's runs with a killed daemon were not repeated; the tests
below kill it. The test folder on the server is deleted.

**Tests.** `crates/daemon/tests/step_runs/` (real Ark, IRkernel and Python: killed
right after saving, killed between two files, a disk image of a few MB that
fills up, results on a disk of their own and behind a link to one; `places.rs` for 2 and 3),
`app/tests/step_runs.rs`, `blots_control.rs`, and `guide_closing.rs`, which
opens a project three times, runs two steps, opens it twice more and has a
fresh R run the whole script: the same tables, byte for byte. Property tests
hold the two rules: all of the old or all of the new wherever the daemon ends,
and a script that reads what R had. The first found that R failing halfway
through one figure's file kept the step's next good figure from being saved; R's own
code never leaves such a file. It is fixed, with a test of its own.

**For phase 4.**
- Staging is there for any run that the daemon carries: `RunFile.staged`, then
  `Stage::publish` with the record. A run that keeps its tables and then its
  figures needs two such moments, each with a record of its own.
- `Stage::publish` is called with the record's lock held and after
  `Stage::check`. `staged::writes` names every request, so the compiler asks
  what a new one writes.
- Every new place that writes for a run goes through `write_step`, which looks
  whether the analysis is still the same (`number::there`). Imaging's jobs and
  what a window saves of its choices do too since phase 4.
- `Adds` carries what `steps.R` has read. Its lines are worked out when the
  answer is there and written before the next request, in that order.
- Whether a stopped step's older results must still count as out of date was a
  question for Juanjose: the reason was that some files could be new. They go
  on showing, and the step stays done (Juanjose, 2026-12-23, Q1807;
  `docs/decisions/window.md`). `RunFile::leaves_whole` says where.

### Phase 4: the steps with tables, then figures (medium to large)

- **Changes:** Find changed genes and regions, Pathways, new cutoffs, figures
  drawn again, Signal figures. The code that works out the figures from the
  tables moves too, with the options, colours and Signal views as they were at
  the start. Afterwards every step goes on, and the question has one wording.
- **Checked with a real R:** the main rule; closed, stopped and restarted
  exactly between the tables and the figures.
- **What could go wrong:** the most code moves here. The figures depend on
  choices kept in three places, and one left out shows only in the picture, so
  the figures are compared as files.

**Built on 2026-12-23 and 24.** The page for Juanjose is
[`phase-4/index.html`](../ui/guide-background/phase-4/index.html) (Chinese). Find
changed genes and regions, Pathways, new cutoffs, figures drawn again after
Options… and figures saved from the Signal go on now. With that every step
does, and closing and quitting have one wording. "Closing stops it" is left for
what a window still runs itself: a run that waits for R to start, a plot that is
only shown, and an explored table's own work.

**Two moments** (`crates/daemon/src/quick/step_run/parts.rs`), each put in place
as one, with the record (`staged.rs`):
1. **The tables.** The step is out of date and the steps after it too, and the
   figures of the older tables go in the same moment, so no figure is ever
   beside tables that it doesn't show.
2. **The figures**, all or none, with the step's status, its one line in
   History and how long it took.

| Cut off | What is there afterwards |
|---|---|
| Before the first moment, by Stop | The older results, and the step stays done (Q1807) |
| Before it, R lost or an error | The older files, whole; the page says why it failed |
| Between the two | The new tables. The page says "Its new tables are saved." and names the figures still to be drawn |
| The daemon ends, at any request | It goes on in the same R once the daemon is back; at a moment, that moment is finished first |

New cutoffs work the same way. Figures drawn again change together, each with the
request it was drawn by, as the run ends or is stopped; those that Stop left in
earlier colours are named on the page. New cutoffs and figures drawn again have
no line in History, as before.

**The choices of the moment Run was pressed.** What figures follow from the
tables (`step_figures.rs`), with their options, the project's colours, the
samples' factors and the Signal's views (`figure_choices.rs`), is worked out in
the daemon's crate. The run carries the choices; a change made on the page
meanwhile is for the next run.

**After Stop** a step that had finished goes on showing what it had
(Q1807, `docs/decisions/window.md`). `RunFile::leaves_whole` says where the older
files are certain to be whole; anywhere else the step is out of date, as before.

**The main rule**, against a build of the version before the move, every file
one by one, on human public data with a real R: GSE52778 (Bulk RNA-seq), and on
the lab server GSE247591 (ATAC-seq, 205,757 regions) and GSE252993 (CUT&RUN of
the androgen receptor, on 4,197 regions made from the authors' own tracks). Ten
to twelve states each: the run, options, new cutoffs, colours and options again
after them, two figures from the Signal, the run once more, Pathways with GO and
as GSEA, and options for its figures. Each Guide was compared three ways: with
the project open, closed right after Run, and with the daemon killed in the
middle of each.
- The same everywhere: the records, the tables, and every figure byte for byte
  but the volcano of regions.
- **The volcano of regions** differs in where its genes' names stand. The version
  before gives another picture at each run too: ggrepel starts from random
  numbers. `quick.R` is the same file in both, and so is each figure's request.
- `steps.R` has the `load` lines of each opening, as before.
- Not covered: CUT&RUN's Pathways found no terms in so small a study, so it drew
  no figures there. limma and edgeR aren't on the server, so ATAC-seq has them
  only in the tests. The server's open and closed rounds ran before Ark was kept
  there (below), the killed ones after.

**Tests.** `crates/daemon/tests/step_runs/figures.rs` (real Ark and IRkernel: the
daemon ended at every request, between the tables and the figures, and between
two figures; R killed there; Stop there; figures drawn again one by one; new
cutoffs), `app/tests/step_runs_figures.rs`, and property tests in
`step_run/tests/parts.rs`: wherever a run ends, no figure is beside tables of
another run.

What came out differently:
- **The protocol number is 5**, and a run's file has version 3. A run that a
  daemon of phase 3 began is still finished.
- **A linked `results`** was refused by every Guide as soon as it drew a figure,
  after its table had been written over. It is taken now ("Old results stay
  whole", 1).
- **An image job and a window's saved choices** keep to the analysis's number
  (`Job::Images`, `images::belongs_to`, and the numbers each window's connection
  opened).
- **Ark on Linux ended with the daemon** (`kernel/keeper.rs`). It asks Linux to be
  told when what started it is gone, and ends R within five seconds. So on a
  server a killed or updated daemon lost the run ("R stopped"), and every other R
  that Ark ran, since long before this plan. Phase 3 didn't kill the daemon there,
  and the Mac, IRkernel and Sandhill's lock don't have it. A small shell stays as
  Ark's parent now, and ends with it, also when a stuck R is forced to
  (`tests/step_runs.rs`). An R that an older daemon started still ends with it, once.
  Without `setsid` on the server nothing changes, and the daemon's log says so.
- **A Signal figure** saved with Save as Figure opened as a file's tab instead of
  in the plot window, because the window looked for the picture before it had
  read it. Found by the comparison and mended within this phase, with a test.

**For phases 5 and 6.**
- **Every end is told in one place:** `StepRunEnd` in the daemon, for each Guide
  and each kind of run. New cutoffs, figures drawn again and Signal figures are
  runs too (`StepRunKind`): whether they deserve a notification is for phase 5
  to say; most take less than the minute.
- **A run can end in the middle:** its tables saved, its figures not. A
  notification and the words for an agent need that third outcome beside done
  and failed. The page has them (`undrawn.rs`).
- **How long it took** is in `StepRunEnd::took_ms` for every end. The project's
  own record has it only for a step that finished.
- **No step is run by a window any more.** Left to it are the look at a plot,
  an explored table, and a run that waits for R to start. An agent's run with
  the project closed (phase 6) needs that last one in the daemon: today the
  window starts R and only then hands the run over.
- **The choices travel with the run**, so a card approved without a window needs
  them too: options, colours and Signal views as they are when Run is pressed,
  not when the agent asked.
- **A window still adds what it knows at the start:** the sample sheet read into
  R, and Normalise's figure for another control as the project opens. Both are
  second runs that only a window begins.
- **Single-cell Guides** put a step out of date as soon as one of its settings
  changes, before Run. After Stop they showed the older results on only when the
  settings were the same; since Q1812 also when they weren't ("Stop after a
  changed setting", below).

**Seen, and left alone:**
- A Signal figure of a wide place (FKBP5, 218 kb) with every sample can fail with
  R's "wrong sign in 'by' argument" (`quick.R`, the arrows along a short gene).
  It did before this phase as well. Nothing saved changes.
- The volcano places its genes' names by chance, so two runs of one step give
  pictures that differ in where the names stand.
- On Linux, `tests/lifecycle.rs` built with musl, as the servers' daemon is,
  crashed with a memory fault in 3 of 6 rounds when its tests ran side by side.
  It did so before this phase as well (also 3 of 6), and each test passes
  alone. Found and fixed on 2026-12-24: "The memory fault on Linux", below.

**The memory fault on Linux** (2026-12-24). It was Sandhill's own fault, and
no server's daemon could have it.
- **Cause:** a daemon without `USER` and `LOGNAME` asks the system for its
  user's name as it opens. It did so with `getpwuid`, whose answer has one
  place for the whole program, and musl also frees that place at the next
  call. The tests open up to six daemons at once in one program, so one read
  what another had just freed. The harm showed later and elsewhere: in SQLite
  as the journal closed, in a lock, in the name itself. A C program of twenty
  lines with six threads fails the same way with musl alone, 10 times of 10.
- **A real server:** its daemon opens once in its program, before anything else
  asks, and nothing else there uses `getpwuid`. It never crashed this way.
- **Fix:** both places that ask now use `getpwuid_r`, with memory of their own
  (`crates/daemon/src/login.rs`), and a unit test asks from 16 threads.
- **Proof,** side by side on a Linux server, crashes of rounds:

  | | as it is | with 4,000 users in the list |
  |---|---|---|
  | before | 1 of 100 | 27 of 60 |
  | before, `USER` set, so it never asks | 0 of 100 | 0 of 60 |
  | now | 0 of 100 | 0 of 60 |

  A longer list makes each answer take longer, so that two meet more often. It
  was given only to the test programs, in a box of their own.

### Phase 5: telling you (small to medium)

- **Changes:** what Q1803 A says: Recent's words, the notification, and the
  step's name beside its R in the device menu.
- **Checked:** with the recorder that counting's notifications are tested with,
  which posts nothing. Each end is told once; one from before Sandhill was
  opened shows in Recent only.
- **What could go wrong:** too many notifications: hence the minute, and the
  switch in General.

**Built on 2026-12-24.** The page for Juanjose is
[`ui/guide-background/phase-5/index.html`](../ui/guide-background/phase-5/index.html)
(Chinese).

**How it hears.** Only a project's own windows were told of its run. Any
connection can now follow a device's runs (`follow_step_runs`, protocol 6): it
gets the list, then each change (`step_run_news`), and doesn't count as a
window of any project. Sandhill's list of devices follows each device it is
connected to, and each project window follows its own device, for when that
list has no connection there. All of it goes into one memory for the whole
app (`app/src/step_news/`), so an end is told once whoever heard it first.

**What a run left** is decided by the daemon as it writes the result
(`crates/daemon/src/quick/step_run/told.rs`) and kept in the run file, because
Recent has no record open to look it up in: its result; only its tables; a
failed check; nothing; the results of the run before it, standing or out of
date; or a result that had no place to go.

**When a notification shows.** The run was seen going by this Sandhill, ended
after a minute or more, and its step isn't on screen: the main window in
front, its project in front, the Guide showing that step. No clock decides it,
so a server's clock that is off changes nothing. One that ended before
Sandhill was opened shows in Recent only. One that ended while the connection
was lost is told once Sandhill is connected again.

**Which runs notify.** A step's own Run, the analyst's or an agent's.
Not these four, which Recent has all the same:

| Run | Why not |
|---|---|
| Reading the samples | Starts by itself; nobody pressed anything |
| New cutoffs | A change made on the page a moment ago, mostly seconds long |
| Figures drawn again (Options…, colours) | The same |
| A figure saved from the Signal | The same |

**The words.**

| How it ended | Recent | Notification |
|---|---|---|
| Result | Quality check finished | PBMC: quality check finished. "Ran on This Mac in 2m 10s." |
| A check failed | ● Quality check didn't finish | …didn't finish. "Ran on… " and the check's words |
| Tables saved, figures not | ● Find changed genes: figures still to be drawn | …didn't finish (or stopped). "Its new tables are saved, but not all of its figures were drawn." |
| Stopped, results from before kept | Quality check stopped, earlier results kept | …stopped. "The results of the run before it are kept." |
| Stopped, nothing from before | Quality check stopped | …stopped. "Nothing already saved was changed." |
| R lost, or its error | ● Quality check didn't finish | …didn't finish. "R stopped after 1m 12s. Nothing already saved was changed.", or "Its earlier results count as out of date until it runs again." |
| Out of date at once | ● Quality check finished, but is out of date | …finished. "Something it was made from changed meanwhile, so it is out of date." |
| Can't be written yet | ● Quality check isn't saved yet | …isn't saved yet, and why |

● is the waiting mark. An end by an older daemon, which didn't write down what
was left, claims nothing about it.

After a project closes, its idle R ends a moment later. Recent, back on screen
by then, went on saying "R running" until its page was shown again; it reads
the device once more now.

**Immunofluorescence's** three steps (Image quality, Find the cells, Compare
groups) are jobs with no run file. The daemon tells of them the same way
(`crates/daemon/src/server/image_runs.rs`), but keeps how one ended only while
it runs itself: a daemon that ended in between leaves nothing in Recent. The
step's page has it as before. "Nothing already saved was changed" holds for
them too: each makes its files under new names and writes the record last.
Compare groups puts its older comparison out of date as it starts, and is told
so.

**Tests.** `app/src/step_news/tests.rs` (each way to end in its words; and a
property: whatever two connections say in whatever order, a run is told once
at most, only if it was seen going, and one that is over never comes back),
`app/tests/step_news.rs` (real R: closed and opened from the notification;
ended while Sandhill was quit; open but out of sight, over a connection that
dropped; and Image quality with the stand-in reader),
`crates/daemon/tests/step_runs/followed.rs` (real R and Python) and
`crates/daemon/tests/imaging.rs`.

**For phase 6.**
- Whatever the daemon starts with no window open is told by this without more
  work: it is a run like any other, and Recent and the notification follow it.
- An agent hears how its step ended in its own conversation, and the analyst
  by the notification. A card of several steps gives one for each step of a
  minute or more. If that is too many with the project closed, tell the card's
  end instead: `notifies` in `app/src/step_news/mod.rs` is the one place.
- An agent that asks while the project is closed waits for Run. That wait has
  to be shown somewhere too. Recent's words put "Codex waiting for you" first
  already, from the agent's own state.
- An agent whose turn ends with the step gives a notification of its own, by
  the rule agents have. Both can show for one run.
- A connection that follows runs has no project open. The approval still
  needs a window: don't take a follower for one (`Windows::open`).

**Seen, and left alone:**
- An R that dies in the moment in which a daemon that starts again takes it up
  stays "running" on the list. Its step is told rightly.

### Seven rarer faults of phase 4 (after phase 5)

A second reading of phase 4 found that nothing is lost silently in normal use,
and seven faults in rarer cases. **Mended on 2026-12-24**, each with a test
that failed before.

| | What went wrong | Now |
|---|---|---|
| 1 | A locked older figure was found only once the new tables were in place | Everything that is put in or taken away is looked at first ("Old results stay whole") |
| 2 | An older Sandhill put a newer one's results in place without knowing all that they were | It leaves them (below) |
| 3 | A window left open on a deleted analysis saved its groups, cutoffs and bench answers into the new one of that name | Every such save looks at the analysis's number first, in one place (`server/places.rs`, `same_analysis`). The page says that it wasn't saved, and to open the analysis again |
| 4 | New cutoffs or tables that couldn't be saved, and then had no place any more, were told as saved. The same cutoffs chosen again did nothing | They are told as lost, and the same choice works |
| 5 | An older Sandhill passed over a newer one's run, cleared its folder away and began steps over it | It leaves them (below) |
| 6 | New cutoffs waiting to be saved were thrown away when a figure was drawn again | Whatever waits stays until it is saved, or the same is asked for once more. The page says what waits and why |
| 7 | A report written between a step's tables and its figures stayed "done" | It is out of date as soon as figures come that it doesn't show, also those drawn again |

**When what waited can be saved in the very moment something else is asked
for** (6), it is saved, and the page asks to look and try again: the window
prepared its request from the record before, so a figure drawn again would
have had the older cutoffs beside the new ones. If it turns out to be lost in
that moment, the page says that instead.

**An older Sandhill after a newer one** (2 and 5), as when an earlier version
is put back.
- It begins nothing in that analysis, ends none of its R or Python, clears
  away neither the run nor its folder, keeps an agent's card for it, and
  doesn't let Clean Up remove them. The page says so as the analysis opens and
  at Run: "A newer Sandhill began a step of this analysis, and this Sandhill
  can't read what it left. Open the analysis with the newer one, or update
  this one. Nothing was changed." Other analyses are free.
- **To keep in every version from here on:** in `run.json` the names
  `version`, `project` and `number`; the run's id as its folder's name and in
  the name of its folder in the project; and `version` in `ready.json`
  (`step_run.rs`, `Newer`; `staged.rs`, `Ready`). Raise that number whenever
  an older Sandhill would do the wrong thing with the file.
- Versions from before 2026-12-24 don't know this. None of those that had run
  files was given out.

**Seen, and left alone** (from the same reading, about Linux):
- A daemon that starts again gives an R five seconds to answer, and otherwise
  counts it as ended though it still runs (`session.rs`, `reattach`). Stopping
  it isn't safe: every kept R goes through there, also one with a notebook's or
  the Console's variables, and on a busy server a late answer is no proof that
  it is dead. Better to go on asking for longer than to stop it.
- A daemon killed in the moment between starting an R and writing down which
  process it is leaves an R that nobody knows (`kernel.rs`, `launch`). To be
  certain which one it is, every process would have to be searched for by its
  connection file, which is no small change.

### Stop after a changed setting, in the single-cell Guides (after phase 5)

Q1807 let a stopped step show its older results on, as long as it was done when
Run was pressed. A single-cell step isn't, once a setting has changed: that puts
it out of date at once. **Juanjose, 2026-12-24, Q1812: show the older results
there too.** Built the same day; the rule is in `docs/decisions/window.md`.

- **What shows before Run stays as it was:** the step is out of date as soon as
  the setting changes. Both hold because the record now says why.
- **Why a step is out of date** is `GuidedStep::untried`: whose settings changed
  without a run since (its own, or those of steps before it), and whether it was
  done or done with a warning. It is there only while nothing else is the
  reason. Stop takes the stopped step out of that list, and a step with nobody
  left in it is what it was (`step_result.rs`, `outdate_choices` and `restore`).
- **Everything else takes the mark away:** an earlier step that ran again, other
  samples or counted reads, a figure added to the report or taken out of it,
  cells newer than their record, and a run whose older files may not be whole. A
  new place that puts a step out of date calls `step_result::outdate`, which does
  so.
- **An older project, or one that an older Sandhill has saved since,** has no mark:
  a step that is out of date there stays so until it runs.
- **After an error, or when R is lost,** the step stays out of date, as before.
  The mark stays too, as the older files are whole: Run and Stop after that give
  the results back.
- **A choice that is put back** while the older results show counts as none: the
  page then says that they are from the run before.
- **Two windows on one project:** when one of them saves an older copy of the
  record, a newer step waits for the choices that wait before it there, and is
  out of date for good when a step before it is (`keep_written`). The property
  test found both cases missing.
- **A suggestion of the AI that was applied** in a Bulk Guide counts the same
  (Juanjose, 2026-12-24, with phase 6): it is the one change there that puts a
  step out of date before Run. Find changed genes has two parts, which no
  single-cell step has: once a run's new tables are in place, the mark is gone,
  and Stop gives nothing back.

### Drawing only the missing figures (after phase 6)

A step with tables and then figures that ended between the two had to run
again whole, though its tables were good. **Juanjose, 2026-12-24: a button that
draws just the figures it lacks.** Built the same day, protocol 8; the rule is
in `docs/decisions/window.md`, and the page for Juanjose is
[`ui/guide-background/missing-figures/index.html`](../ui/guide-background/missing-figures/index.html)
(Chinese).

- **Where:** Find changed genes, or regions, and Pathways: the steps that phase 4
  gave two parts. On the step's page, and on the Report's for the steps before
  it, which said nothing of missing figures until now.
- **What it asks R for** is what the step's record says and the project lacks,
  word for word, so the choices are those of the tables, whatever the page's
  controls show by then.
- **When it can't be offered.** As the tables go into the project, the step notes
  what they were made from: each table's fingerprint, the samples' groups, and
  which steps before it were done (`GuidedStep::undrawn`, `step_undrawn.rs`).
  Whatever puts the step out of date takes the note away. The daemon compares
  before it offers, as Run is pressed, and once more as it saves; the window
  itself sees new groups and new cutoffs at once.
- **A newer run of the step that ends before its own tables** leaves the button
  there: the older tables are as they were.
- **What it leaves** is what one run would have left: figures in the same order,
  the same files, and in `steps.R` each figure's line after its tables' lines.
  The step gets the one line in History that its first run didn't come to, with
  the time of both; a run of missing figures that is stopped has none. Each
  figure drawn by then stays.
- **A figure that R can't draw** doesn't keep the others from being drawn, also
  when it lacks a package.
- **R lost between two requests** was told as "failed", with R's raw words once for
  each figure that was left, because the daemon looks at R's process every two
  seconds. It now looks at once when a request can't be sent. This was so since
  phase 4.
- **Pathways after new cutoffs** no longer comes back to its older result by a Stop:
  new cutoffs count as a changed table, as they should have since Q1812.
- **Tests.** `crates/daemon/tests/step_runs/figures.rs` (real R: cut off by Stop,
  a lost R and an error; the missing figures stopped, lost, closed over, and the
  daemon killed; the end compared with one whole run, file by file; and six
  things that change, each refused), two properties in
  `step_run/tests/parts.rs`, and `app/tests/step_runs_figures.rs` on the screen.

### Phase 6: the AI without the window (medium to large)

- **Changes:** section 7.
- **Checked:** with stand-in agents only: asked with the project closed; closed
  while it waits; an agent that stops waiting, before and after the end; the
  daemon restarted with a card waiting. And from the agent's side: no call
  starts a run without your Run.
- **What could go wrong:** the approval. It stays in the window, and the
  daemon starts an agent's run only with it.

**Built on 2026-12-24.** The page for Juanjose is
[`ui/guide-background/phase-6/index.html`](../ui/guide-background/phase-6/index.html)
(Chinese). Protocol 7: an older app or daemon is told which of the two to update.

**Where Run counts.** The daemon keeps the card (`quick/asked.rs`,
`server/asked.rs`) and takes Run or Don't Run only over a connection that has the
project open and is no agent's. It begins a step in an agent's name only when all
of this holds: the project's approved card has that step next, the
card is that agent's, and the window that took the step sends it
(`server/approvals.rs`).

Through the tools that Sandhill gives an agent, on any connection that has spoken
for one, and since 2026-12-25 on those that an agent opens itself. How an agent
with a command line of its own can still get past it: see "Known and left".

| What an agent tries | What comes of it |
|---|---|
| Asks with the project closed | Told at once that the card waits for the analyst |
| Asks the same again, also after the daemon was restarted or updated | The same card, once |
| Asks for something else while it waits | Refused, until its card is answered or can't run any more |
| Sends Run itself, with the right number, a made-up or an old one | Refused: only the analyst answers it, in a window |
| Opens the project first, as a window does, then sends Run | Refused: an agent's connection is never a window's |
| Starts the step itself, in its own name or in nobody's, as if by hand | Refused, and told to ask with a card |
| Does either with a program of its own (`sandhilld attach`, or straight on the socket) | Refused in the same way |
| Sends other choices for the steps of an approved card | Not taken |
| Asks in one analysis and sends Run for another | Refused |

**An agent's own program** (Juanjose, 2026-12-25, after the merge). As a program
connects, the daemon looks at it and at the programs that started it, up to the
nearest terminal of its own (`crates/daemon/src/peers.rs`). In an agent's
conversation everything is the agent's; in a Terminal tab or a job, what runs
below Claude Code or Codex. So the user's shell in a tab is the user's again once
the agent there has ended. The app's own program is a window wherever it was
opened from, and what the daemon can't tell goes on as before. Such a connection
counts as one that spoke for an agent: it is no window, Run is refused, and so is
every call that starts a step or goes on with one that stopped, the pipelines, the
images, the report and the Guide's own code in R or Python included
(`not_an_agents`). Looking, Explore a Table, and running other code stay as they
were. So does what a page saves, previews or corrects between two runs: the
lanes and bands of a blot, the reference genes, the loading control, the blot's
figure made again, a tissue preview, the images' background correction.
`SANDHILL_TERMINAL` isn't asked: programs inherit it, so an app that an agent
opened could carry it, and the user's own window would be refused.
`step_runs/agents_own.rs` sends the same requests from stand-in agents and from
the user's shell; without the look at the parents, without the agent in a tab, or
without the app's exception it fails.

**A card that no longer fits.** As the agent asks, the daemon notes each step's
state and last run, the samples, the cutoffs, the counts, Pathways' choices, the
spike-in, and the plates, blots or images (`GuideHolds`). When any of it is
another at Run, nothing runs and the card says which ("the cutoffs changed"). The
choices on the page of a step that never ran are in the window alone, so the
window compares those, for every step on the card ("Find changed genes’ choices
changed"). What is typed there and never run still goes as the project closes:
opened again, the card stands for what the page shows then. A suggestion that was
applied and not run is there again since the second reading (2026-12-25), because
History says that it was made: its line there keeps the choices
(`GuideHistory.applied`), and the page starts on them until a run has used them.
Until then it went too, and Run Again would have used the older ones. Applying one
is no run, so the card says that the step "is out of date", not that it "ran".

**What a card says is what runs.** The card names every choice that the agent
named, also one that the page has already ("Method  edgeR"; "Method  DESeq2 →
edgeR" where it changes it), and it is worked out from the page it is shown
beside, as it is at that moment. Until the second reading (2026-12-25) a choice
that the page had already was left out, from the page as it was when the agent
asked: with another method picked since, the card said nothing and Run still used
the agent's. Batches that the page can't take, because their factor is the one
that is compared, keep Run off and are said on the card; they would have run with
another factor. A property test goes through random orders of choices on the page
and Run (`ai_work.rs`, `what_a_card_says_is_what_runs`).

An analysis deleted and made again under the same name doesn't get the card. One
fault was found by asking in every Guide with the project closed: opening a
project reads the organism from the counts, and the card then said "the organism
changed" and couldn't be run. Only another organism counts as a change now.

**The steps after an approved one.** "Where the record alone says what to ask R"
was read as: where your Run settled it. The window makes each step's request from
its form as you press Run and gives it to the daemon with the card
(`GuideStepPlan`), and what the forms held besides (`GuideStepForm`). With the
project closed the daemon starts the next step with it. A window that opens
meanwhile puts the forms back on their pages, so the steps it starts itself are
asked for with the same choices. Change one after Run, and the steps not yet
begun use it, as they always did. Until the second reading (2026-12-25) the
window gave the daemon its last choices as it closed: a connection lost just
before the running step ended left the next one with those from Run. Now each
goes to the daemon as it is made (`approved_choices`), from any window that has
the project open, and the others put it on their pages: a step comes out the same
with the window open, closed, crashed or cut off, and whichever window starts
it. What is changed while the connection is lost can't reach the daemon. It is
kept and sent when the project is open again, if the step still waits; one that
began meanwhile is shown with the choices it ran with. A step waits until you
open the project only when the record holds something that the window which spoke
last didn't know, as after a change in a second window.

Since the second reading the pages say all this. The card: "Then runs Find changed
genes. It begins by itself, with the last choices on its page." That step's page,
until its turn: "Codex asked for this step too. It begins by itself after Quality
check, with the last choices on this page." When it can't begin, as with a
formula half written: "This is the step that Codex's request was waiting for. It
couldn't begin, so nothing more of the request runs.", with the reason.

| Guide | Go on with the project closed | Wait until it is open |
|---|---|---|
| Bulk RNA-seq | Quality check, Find changed genes | Pathways |
| Bulk ATAC-seq; ChIP-seq, CUT&RUN and CUT&Tag | Quality check, Nearby genes, Find changed regions | Motifs, Pathways |
| Single-cell | Quality check, Normalise (Python), Clusters, Marker genes | Compare conditions, Pathways |
| RT-qPCR, Western blot | Compare groups | |
| Immunofluorescence | Find the cells | |

Those that wait are asked for from what a window shows of the results before
them. Every step after one that waits does too. The card says so before Run, and
the agent hears which steps are left.

**The R it starts** is the one that the window would have started, and goes
through the same code: the folder's trust, the project's folders, the kernel's
settings, a session the Guide owns. It stays between steps that go on, and ends
when the next one waits or after the last (Q1802 B). A step that can't begin with
the project closed, as when R doesn't start or the folder isn't trusted any more,
ends the card, and the agent hears why; the page says nothing of it at the next
opening (left as it is). A step whose choices aren't finished, as a formula half
written, has no plan: it waits until the project is open, and its page says so
then. Stop All, and Stop Kernels and Close, also end what was still to begin:
since the second reading (2026-12-25) also a step that waits for a window, which
began at the next opening after Stop All, and one whose turn came between two
steps as the project closed.

**Outside the project.** Recent says "Codex asks to run Quality check" with the
waiting mark, and "Motifs waits until you open it" of an approved step that needs
the project. A card that comes while its project is closed gives one
notification. One found as Sandhill opens is in Recent only. A waiting card
holds up neither an update nor Clean Up, which takes it away and tells its agent
so (2026-12-25), if the conversation is still there. The notification says "Open
the project to press Run or Don't Run."; it said "Nothing runs before you press
Run.", which Sandhill can't promise of an agent with a command line of its own.

**Tests.** `crates/daemon/src/server/approvals/tests.rs` is a property: two
agents, two windows, restarts and changes in any order, over the daemon's own
connections, and nothing begins without Run in a window on the card that waits
now. Each of nine guards taken out by hand makes it fail (the one that keeps an
agent's connection from counting as a window stands in two places, and was taken
out in both), and so does each of the five put in with the forms.
`crates/daemon/tests/step_runs/asked.rs` goes through the agents'
own tool with a daemon that is killed or updated, `alone.rs` there runs the later
steps in real R and Python with no window, and `app/tests/guide_asked.rs` asks in
every Guide while the project is closed.

**Known and left:**
- An agent with a command line of its own, above all in Full Access or Bypass
  permissions, can run any program as you. Since 2026-12-25 its own connections
  are refused Run and the start of a step, which is a hurdle and no wall. The
  daemon knows them by the programs that started them. It can't tell, for
  example, a program left running after the one that started it ended, one given
  the app's name, one that came over ssh, or code sent through R, Python or
  another terminal; nor does it know an agent other than Claude Code and Codex,
  or one outside Sandhill's terminals. Nothing stops an agent that uses the app's
  window as you would, or that runs R itself, without the Guide.
- What is changed on a page after its connection was lost reaches only a step that
  still waits when it is back. The line about the lost connection says that the
  steps go on with the choices made so far.
- After an update of Sandhill in between, a form that the new version doesn't
  read whole isn't used: the step doesn't start, and the agent and the page say
  so.
- A card of several steps gives a notification for each step of a minute or
  more, as Q1803 A says, at most a few for one card.
- When an agent's turn ends with its step, both can notify.

**What the whole plan leaves untested:**
- A real Claude Code or Codex. Every agent was a stand-in, by the rule for tests.
- A notification that macOS really shows. The tests only write down what would be
  posted.
- On a server: phases 3 and 4 ran on the lab server, phases 5 and 6 only on this
  Mac.
- Python's single-cell steps with a real OmicVerse since phase 2; from then on
  with stand-in answers.
- Immunofluorescence with real images: always a stand-in reader.
- ChIP-seq and CUT&Tag with real data (CUT&RUN had it), CUT&RUN's Pathways
  figures (the study had no terms), and an agent's steps after the peaks in that
  Guide, for which this Mac's R lacks ChIPseeker.
- A power cut, a real network disk, and a Mac that goes to sleep in the middle of
  a step.

## 10. Settled rules this touches

Written into `docs/decisions/` on 2026-12-23, each with the phase from which it
holds. A rule that stays as it is has no phase.

| Rule, where | With this plan | From phase |
|---|---|---|
| "Closing a project with… running kernels asks once: Save and Close (default, kernels keep running)…" (`window.md`) | True again for notebooks and scripts. The Guide's own idle R and a kept table's end, and closing doesn't ask about them: **Q1802 B** | 1 |
| The same question while a step runs | It names the step and says whether it stops or goes on: **Q1804 A** | 1; "goes on" from 2 to 4, Guide by Guide |
| "their kernels keep running if Keep Running was chosen" (`window.md`, 2026-11-25) and "Quitting defaults to keeping background work" (`devices.md`, 2026-11-08) | The same idle R ends at quitting: **Q1802 B**. A step that runs is kept too | 1; the step from 2 to 4 |
| The quit card has "one sentence naming the connected devices" (`devices.md`, 2026-11-13) | A second short sentence, only while a step runs: **Q1804 A** | 1 |
| "The Guide keeps the R its tables were read into" (`window.md`, 2026-12-07) | Also after opening again, and only the R it started itself | 1 |
| "Never make output delivery depend on a client being connected" (`devices.md`) | For a step's result too: **Q1801 A** | 2 to 4 |
| "Daemon upgrades retain independent processes" (`devices.md`) | Stays; and the step goes on, not only its R | 2 to 4 |
| "A new connection never waits for work in progress unless it replaces the daemon" (`devices.md`, 2026-12-12) | Stays; replacing no longer waits for a step | 2 to 4 |
| The Mac is kept awake for jobs and while sending files (`devices.md`) | Also for a run. The lid still puts it to sleep | 2 to 4 |
| An agent is told once what came of its run, "also when the analysis was closed first" (`agents.md`, 2026-12-22) | Stays; told how the step ended, not that the analysis was closed. Asking with the analysis closed | 2 to 4 (Immunofluorescence from 2); asking from 6 |
| Agents' notifications: a minute or more, not on screen, once (`agents.md`, 2026-12-13) | The same rule for steps: **Q1803 A** | 5 |
| Every run an agent asks for waits for Run (Q1324, `agents.md`) | Stays | |
| The step's running look, Stop and its words (`window.md`, Q925) | Stay | |
| "Closing the window ends the session's R" (`quick-tools-plan.md`, 2026-11-19) | An old plan's rule for a window that is gone. Only for a table that isn't kept | |

## 11. What I settled myself

Easy to change later, so not asked:
- Close stays the button that Return presses, also while a step runs.
- One run per project, and no queue.
- The choices are those of the moment you pressed Run. For the later steps of an
  agent's card they are the last ones you made in a window before each begins
  (phase 6).
- Run files lie with the daemon, not in the project. They go once the result
  is written and you have seen it.
- Only closing and quitting can end the Guide's R by themselves. It stays while
  another window has the project open; a step an agent asked for, and what
  Sandhill looks up quietly, don't count as use (added with the answers,
  section 6).
- A notebook's R is never ended by closing.
- Explore a Table's runs stay with the window.
- Single-cell comes first.
- An agent that asks with the project closed waits for you (phase 6).
- With phase 6: one card for each project; what Recent and the notification say
  of it; and which later steps go on without the window (section 9).

## 12. Left out

A queue of steps. Going on in the middle of a stopped step: it starts over.
Steps running with the lid closed. Explore a Table's runs without the window.
A step of one project on several machines. R steps as Slurm jobs, which are
the Slurm plan's.

**Seen, and left alone:** in a low bottom pane, the second line of a job's row
in the Jobs tab is cut off at its lower edge (`job`).

## 13. Questions and answers

Asked on a page in Chinese
([`background-page.html`](../ui/guide-background/background-page.html)), each
with choices, a recommendation and why. **Juanjose answered all four on
2026-12-23**, each as recommended.

- **Q1801. Who carries a step to its end?** A: the daemon, in the same R. B: a
  job with its own R for each step. C: Sandhill stays open, hidden, until it is
  done. **Answer: A.**
- **Q1802. What about R once the project is closed and the step is done?** A:
  it stays until you stop it. B: it ends, unless you or an agent used it. C: it
  stays for a day. **Answer: B.** It changes a rule in `window.md` and one in
  `devices.md`: quitting counts as closing.
- **Q1803. How are you told that a step has finished?** A: a notification for a
  step of a minute or more, and Recent. B: only Recent and the Guide. C: a
  notification for every step (drawing: `notice-all`). **Answer: A.**
- **Q1804. How much is built?** A: all six phases in order, each shown to you
  before the next. B: phases 1 and 2, then you decide. C: phase 1 only.
  **Answer: A.** The quit card's second sentence was asked with it.

Asked later, as the phases were built:

- **Q1807. What does a stopped step show that had finished before?** **Answer
  (2026-12-23): its older results, and it stays done.**
- **Q1812. Also a single-cell step whose setting had changed?** **Answer
  (2026-12-24): its older results too.**
