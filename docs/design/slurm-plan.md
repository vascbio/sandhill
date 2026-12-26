# Running the nf-core pipelines on a cluster with Slurm

Written on 2026-12-22 for Juanjose, who chose "write the plan first, no
code". Status: **put off until Juanjose asks for it (2026-12-26)**. Juanjose
answered Q1641–Q1649 the same day (section 14) and has no cluster account
(Q1642), so nothing is built. A small Slurm cluster rented on Google Cloud to
try it on was considered and turned down for now (2026-12-26). Section 15
says what happens once there is an account.

Drawings, light and dark, in [`ui/slurm/`](ui/slurm/): `a-review`,
`a-ended`, `b-review`, `b-queue`, `b-run`, `c-files`, `device`, two `first-…`
for Q1645 and four `mark-…` for Q1649, each as `-light.png` and `-dark.png`;
and the page for Juanjose, [`slurm-page.html`](ui/slurm/slurm-page.html)
(Chinese). They are pictures of Sandhill itself, a test build with temporary
code that was not kept. Every name and number in them is made up: a human
Bulk RNA-seq study of lung fibroblasts, control and TGF-β, four samples each,
on a cluster called "Lab cluster" with a partition `general` and an account
`lab`.

**Read** marks what was read on 2026-12-22, in Sandhill's code, in the
source of the Nextflow release Sandhill pins (26.10.7), or in Slurm's,
Nextflow's, nf-core's, SQLite's and Apptainer's own pages (sources at the
end). **Nothing here was run**: no Slurm, no pipeline, no cluster.

**Words used below.**
- **Cluster:** many machines shared by many people. You sign in to a **login
  node**; the work runs on **compute nodes**.
- **Slurm:** the program that hands out the compute nodes. You give it a
  **job** (a script and what it needs: processors, memory, time) and it
  waits in a queue until there is room.
- **Partition:** one of the cluster's queues, with its own longest time and
  its own machines. **Account:** the project a job is charged to.
- **Step:** one tool run by the pipeline for one sample or for the study.
- **Nextflow's main process:** the program that starts the steps in order
  and lives as long as the whole run.
- **Daemon:** Sandhill's background program (`sandhilld`) on the server.
- **Worker:** the part of `sandhilld` that prepares a run, starts Nextflow
  and writes the run's progress (`sandhilld pipeline-worker`).

## In short

1. **Way B, chosen by Juanjose (2026-12-22, Q1641).** Nextflow and Sandhill's
   worker run in a small, long Slurm job of their own, and each step of the
   pipeline is a job of its own. Nothing of the run has to survive on the
   login node: not a restart, a rule that ends long programs, a lost
   connection, or landing on another login node next time.
2. **Sandhill already fits it.** The worker writes the run's progress into
   the analysis folder, and the page is rebuilt from that file. On a cluster
   the folder is on a disk every node sees, so the worker can run on a
   compute node while the daemon on the login node reads the file (**read**).
3. **The three ways use the same files.** They differ only in who starts the
   run and where. So way C (files you submit yourself) is phase 1, way B is
   phase 2, and way A stays as a choice for clusters that need it.
4. **You fill in little.** Partition and account are picked from lists
   Sandhill reads from the cluster. A one-minute test job finds out the rest:
   internet, shared folders, Apptainer, whether a job can submit jobs.
5. **A cluster is a setting of a server, not a new kind of device.**
6. **Most of it can be checked with stand-ins** for `sbatch` and `squeue`.
   Ten things can't (section 9), so each phase ends with what to try on the
   real cluster.
7. **It waits for a cluster account** to try it on (Q1642). How signing in
   works there (Q1643) and whether the login node lets a program run for hours
   (Q1644) aren't known either; section 15 says how they are found out.

---

## 1. What happens today (**read**)

- On a server the daemon starts the worker as a background job, and the
  worker starts Nextflow, which runs every step on that same machine.
- When the device has `sbatch`, `qsub` or `bsub`, the page says "This looks
  like a cluster's login node… Sandhill can't hand work to the scheduler
  yet" and waits for the tick "I'm allowed to run this here". The whole
  pipeline would then run on the login node.
- Five things would be wrong on a cluster:
  - The limits come from the machine Sandhill is on: all but two of its
    processors, its memory less 8 GB. On a cluster that is the login node.
  - Nextflow says "Submitted process" when it hands a step over, and Sandhill
    shows that as running. On a cluster the step may wait for hours first.
  - The page knows a run lives because its terminal lives on the same
    machine.
  - Heavy work of Sandhill's own runs beside Nextflow: preparing the
    reference, copying a 30 GB STAR index, counting CUT&RUN fragments,
    reading every FASTQ file for its checksum, R's quality figures.
  - The settings file caps Nextflow at the machine's processors and memory
    (`executor.cpus`, `executor.memory`). Since Nextflow 26.10 those two
    also count for Slurm, so left as they are they would hold steps back.

## 2. Three ways

Five pieces of work are the same for all three ("the shared five" below): the
cluster's settings, the files, fetching everything first, telling "in the
queue" from "running", and the words for a job the cluster ended.

### A. Nextflow on the login node, each step a Slurm job

Drawings: `a-review`, `a-ended`.

- **How:** as today, with a settings file that hands each step to Slurm.
- **Good:** the smallest change. Works where compute nodes can't submit jobs.
  Nextflow starts at once; only the steps wait in the queue.
- **Costs:**
  - Many clusters end long programs on the login node or forbid them. The
    sites' own pages in nf-core's list are split: some say to start Nextflow
    on a login node, others say never to (**read**).
  - A restart of the login node ends the run. Steps already handed over keep
    running with nobody watching them, until Sandhill cancels them.
  - Sandhill's own heavy work stays on the login node (section 1).
- **Changes:** the shared five, and new words beside the tick.

### B. Nextflow in a small job of its own, each step a Slurm job (chosen)

Drawings: `b-review`, `b-queue`, `b-run`.

- **How:** Sandhill submits one job of 2 processors and 8 GB for as long as
  the partition allows. In it runs the worker, which starts Nextflow, which
  submits each step.
- **Good:**
  - Nothing long or heavy is on the login node.
  - The run goes on through a lost connection, a closed Mac and a restart of
    the login node.
  - Each step asks for what it needs, so many samples run side by side on
    several machines, and a step tried again can go to a bigger one.
  - The worker moves as it is: it already writes its progress to the
    analysis folder.
- **Costs:**
  - One more wait in the queue before the first step can be handed over.
  - The main job has a time limit too (section 6 says what happens then).
  - Compute nodes often have no internet, so everything is fetched first, on
    the login node. That splits the worker into a part that fetches and a
    part that runs.
  - If the main job is ended outright, its steps stay in the queue. Sandhill
    has to find and cancel them.
  - A few clusters don't let a job submit jobs. There the choice is A, or
    **one large job**: the whole run inside a single big job, exactly as it
    runs on a server today. It waits longer for its place, and can't use more
    than one machine.
- **Changes:** the shared five, plus submitting, following, stopping and
  continuing a run by its job number instead of its terminal.

### C. Files only: you submit them, Sandhill reads the results

Drawing: `c-files`.

- **How:** Sandhill writes the samples sheet, the settings and
  `submit-to-slurm.sh`, and shows the one command to type. The script starts
  the same worker, so once the job runs its progress shows on the page.
- **Good:** the least that can go wrong on a cluster nobody has tried. You
  see every line before it runs. It works even where Sandhill may not submit.
- **Costs:** you type the commands: to start, to stop (the page shows that
  one with the job's number once the job runs), and to go on after a stop.
  Sandhill can't say why a job waits before it has started.
- **Changes:** the shared five, and the page with the files and the command.

### Why B

| | A | B | C |
|---|---|---|---|
| Login node restarts | the run ends | the run goes on | the run goes on |
| Long programs forbidden on the login node | can't be used | fine | fine |
| A job may not submit jobs | fine | one large job | one large job |
| You type commands | no | no | yes |
| Before the first step runs | one wait in the queue | two: Nextflow's job, then the step's | you submit, then two |
| New parts to build | fewest | most | few |

B is the only one that both respects a strict cluster and needs nothing
typed. Because C uses B's files, building C first tries the settings on the
real cluster before Sandhill submits anything by itself.

They end up as one menu on the device's page, **How a pipeline runs**: Each
step as a job (B, the usual one), All in one large job, Nextflow on the login
node (A), I submit it myself (C). A menu entry appears once it is built.

## 3. Who runs where, in B

| Where | What runs there |
|---|---|
| This Mac | the app |
| Login node | the daemon: reads progress files, submits and stops, asks Slurm about the main job once a minute while its page is open; fetches Nextflow, the pipeline, its images and the reference |
| The main job (2 processors, 8 GB) | the worker and Nextflow (up to 4 GB); FASTQ checksums; preparing the reference; copying the index. For ATAC-seq, ChIP-seq and CUT&RUN also counting fragments and the quality figures, whose memory is measured first (phase 3) |
| A job for each step | nf-core's step, in its container |

**The daemon stays on the login node**, not in an interactive job: such a job
ends with its time limit and takes the connection with it. So in all three
ways one long-running program of Sandhill's is there. How much memory and
processor it uses has not been measured; phase 1 measures it. If the cluster
ends it, the run goes on in B and C, and Sandhill starts the daemon again at
the next connection, as today (`devices.md`). Kernels and terminals opened on
the login node outlive the daemon, but they are long programs there too, so a
cluster that ends those, or a restart, ends them. Section 15 says how Sandhill
notices.

**A run from start to end:**

1. **Review.** Sandhill reads the partition's limits, asks Slurm whether it
   would take the job and when (`sbatch --test-only`, which submits nothing;
   **read**), and shows the answer.
2. **Fetch**, on the login node: Nextflow and Java, the pipeline at its
   pinned commit, its plugins, the images, the reference's files.
3. **Submit** `pipeline/submit-to-slurm.sh` and write the job's number into
   the analysis folder. The script ends with `exec sandhilld
   pipeline-worker …`, so a signal from Slurm reaches the worker itself.
4. **In the queue.** The page says since when, why, and Slurm's guess of when
   it starts.
5. **Running.** The worker claims the run: it creates a file that names its
   job, which is safe on a shared disk where a lock may not be. A second
   worker finds that file, asks Slurm whether that job still lives, and stops
   if it does, or if Slurm gives no answer for ten minutes, so a run can't
   start twice. If the file names the worker's own job, and Slurm has started
   that job again (`SLURM_RESTART_COUNT`, **read**), the worker takes its own
   claim over. It then clears what the login node's session passed on (the
   temporary folder's place, the main job's own `SLURM_` values except
   `SLURM_CONF`) so that no step inherits it, and starts Nextflow without
   internet (`NXF_OFFLINE`).
6. **Steps.** Nextflow writes each step's script and submits it.
7. **End.** The worker hands the counts over, as today.

**What the settings file says on a cluster** (`sandhill.config`): `slurm` as
the executor; the partition and account; the partition's longest time, most
processors and most memory as the ceiling (`resourceLimits`); at most 50 jobs
at a time and 20 submitted a minute; `cache = 'lenient'`, because a shared
disk may report a file's time inconsistently, which would run finished steps
again (**read**). The local caps on processors and memory are left out.

nf-core's own asks stay (**read** at the pinned commits, the same in all
four): 1 to 12 processors, 6 to 72 GB and 4 to 16 hours for most steps, 200
GB for the few large ones, and twice that once when a step is tried again.
Sandhill's own asks for BWA and HOMER stay as settled (Q1279, Q1281).

## 4. What you fill in

| Setting | Where it comes from | You |
|---|---|---|
| Partition | read from the cluster (`sinfo`): names, longest time, processors, memory | pick |
| Account | read (`sacctmgr`), if the cluster uses accounts and shows them | pick, or type it |
| Longest time and most memory | the partition's own | nothing |
| Work folder | a disk every node sees; free space read | choose once |
| Files deleted after… | not readable by a program | type the days, if there is such a rule |
| Reference folder | the lab's shared folder, or yours | choose once |
| How a pipeline runs | each step as a job | only if your cluster needs another way |
| Run first | empty; for example `module load apptainer` (drawings `first-a`, `first-b`) | only if the test job can't find Apptainer |
| Other options for `sbatch` | empty | only if your cluster asks for one |

They are remembered for that cluster, on the device's page (drawing
`device`), and asked for before its first run.

- **Containers or Conda.** Containers only, with Apptainer or Singularity.
  "Never Conda for the pipeline's tools" is settled and stays; Conda also
  makes tens of thousands of small files, which cluster disks limit.
- **Modules.** Many clusters only offer Apptainer after `module load`: 23 of
  the 127 Slurm sites in nf-core's list say so in their own file (**read**).
  Sandhill never asks for modules elsewhere; on a cluster Juanjose allows one
  line, empty by default (**Q1645**). Sandhill runs only the line you typed, at
  the start of the main job and of each step.
- **Scratch and its cleaning.** The work folder may be on scratch. Results
  and the record of the run stay in the analysis folder. When you typed a
  number of days, the run's page says when a week is left, and Continue
  Counting says so when files it needs are gone.
- **Local scratch on each compute node** is left out at first: it is faster
  on some clusters, and fills up on others.
- **Settings your institution has registered with nf-core.** nf-core keeps a
  public list of 161 such files, 127 of which mention Slurm. They can't
  simply be switched on (**read**): they are fetched from the internet's
  newest version when a run starts, are not loaded without internet, some
  delete the work folder after a good run, which would break Continue
  Counting, and some change the pipeline's own settings. So they are not used
  for now (**Q1647**).

## 5. In the queue, running, ended by the cluster

### Where the state comes from

| What | From | When |
|---|---|---|
| A step was handed over, its job number and folder | Nextflow's log: `[SLURM] submitted process … > jobId: …; workDir: …` (**read**) | at once |
| It started | `.command.begin` in the step's folder, which the step writes first (**read**) | looked for every 15 seconds; a shared disk may show it a little later |
| It ended, its exit code, which try | Nextflow's trace file | when it ends |
| Why it waits, when it should start | one `squeue` for all the run's jobs together, never one for each step | once a minute: the worker for the steps, the daemon for the main job |
| How the cluster ended it | one `sacct` by job number | once, after it ended without a word |
| The run itself lives | the main job in `squeue`; the worker also writes the time into the progress file | once a minute |

The worker writes all of this into the run's progress file, so it is right
even if the login node was away. It opens and closes that file for every line
already (**read**), which is what lets another machine see the new lines. **A
`squeue` that doesn't answer means "can't ask", never "stopped"**: the page
keeps what it last knew and says since when.

### What the page shows

- **A sample's row** gets one more state: a grey clock and "Aligning · in the
  queue 6m". When some of its steps run and others wait, it shows the one
  that runs. A step handed over again says so: "Trying again with more
  memory · in the queue 12m".
- **The metro map** gets one more station state, "In the queue": a grey
  outline with a grey ring, where a working station has green ones. nf-metro,
  which nf-core's maps are made with, already names the state `queued`, after
  running and before done when a station has several (`metro-map-plan.md`).
  The marks and the map's legend are settled (Q1293, Q1295); Juanjose added
  this one for clusters (**Q1649**).
- **The top line** counts jobs: "3 jobs running, 5 in the queue".
- **Why it waits,** in plain words. Slurm lists about 200 reasons (**read**);
  they fall into three groups, and one Sandhill doesn't know is shown in
  Slurm's own word:

| Slurm's reason | Words | Wait? |
|---|---|---|
| Priority, Resources, limits on jobs at once | "Other jobs go first" or "You have as many jobs as you may run at once" | yes |
| Held; the account's hours used up; partition closed | says who can change it | someone must act |
| Longer than the partition allows, more memory than any node has, account not allowed there | "This job can never start here", with Change… | no: Sandhill cancels it and says so |

### When the cluster ends a step

- **Out of time.** Nextflow asks Slurm for a signal 30 seconds before the
  limit; the step ends with a code nf-core tries again with twice the time
  (**read**).
- **Out of memory.** Usually the same way, with twice the memory.
- **Ended without a word** (the node failed, a more important job took its
  place, a hard memory limit). Nextflow waits 270 seconds, then reports "an
  unknown reason", which nf-core does **not** try again (**read**). Sandhill's
  settings file adds one more try for that, and `sacct` gives the page the
  true reason.
- **Still failing after that:** the run stops as today, with the reason in
  words. New reasons: out of time, the node was lost, Slurm refused the job
  (with Slurm's own sentence).

## 6. Going on after an interruption

- **The Mac sleeps, or the connection drops:** nothing happens to the run.
- **The login node restarts:** in B the jobs go on. When Sandhill connects
  again, the daemon starts, reads the job's number and the progress file, and
  shows where the run is. In A the run ends (drawing `a-ended`).
- **The main job's time runs out.** Of the 106 sites in nf-core's list that
  name a longest time, 84 name 1 to 14 days (**read**), and a run with many
  samples and long waits can need more. Slurm gives the worker a signal of its
  own ten minutes before (`--signal=B:USR1@600`, **read**); it stops Nextflow,
  which cancels its waiting and running steps. The worker itself then submits
  the next main job, to start after this one, so nothing depends on the login
  node; that one goes on with `-resume`, which keeps finished steps. At most
  three times (**Q1648**). Steps that were running start over.
- **Only that signal leads to a next job.** Stop uses another one (TERM, which
  the worker already takes as "stop", **read**), and neither your own
  `scancel` nor Slurm ending the job sends it. In way C the worker never
  submits a next main job: the page says to submit the same file again.
- **The main job's machine fails.** Slurm starts the same job again by itself,
  under the same number (`--requeue`, **read**). The worker takes its own
  claim over (section 3), cancels the steps left over from the first start,
  and goes on with `-resume`.
- **Stop.** Sandhill signals the main job (`scancel --signal=TERM --batch`)
  and gives Nextflow two minutes to cancel its steps, as today; only then is
  the job cancelled outright. One still in the queue is cancelled at once.
  "Stop All and Quit" does the same; "Keep Running and Quit" leaves the jobs.
- **Continue Counting** first asks Slurm whether a job of this run still
  lives. Jobs left over from it are cancelled **by the numbers Sandhill wrote
  down, never by your name or by the jobs' names**, because you may have your
  own Nextflow runs on the same cluster.
- **What `-resume` needs** is the work folder and Nextflow's own record in
  the analysis folder. If a cleaning rule removed work files, those steps run
  again. That record is a small database with a lock (**read**), so Check This
  Cluster also tries a lock on the analysis folder's disk and says so when it
  has none.

## 7. Results, references and sharing

- **Results stay on the cluster**, in the analysis folder, and Sandhill reads
  them through the daemon as on any server. Nothing new to build.
- **The analysis folder and the FASTQ files** have to be on a disk that every
  node sees. The review says so when they aren't, with the folders that are.
- **Human data under access rules** (dbGaP, EGA) may only go to a cluster
  approved for it. Sandhill can't know that, so it stays with you.
- **The reference and the indexes** go into the reference folder, as on a
  server. The STAR index is about 30 GB and the images up to 7.5 GB for a
  pipeline, while a home folder on a cluster is often small, so on a cluster
  the first review asks for the folder instead of assuming `~/.sandhill`.
  That uses the exception Change… already makes to "One folder".
- **Sharing with the lab.** With the folder in the lab's shared space, others
  who use Sandhill there find the index ready. Sandhill writes it so the
  group can read it, and only the person who made it can remove it.
- **Building an index once.** Two runs must not build the same index at the
  same time. Today that is a file lock, which some shared disks don't pass
  between machines. On a cluster it is a file that names the job, as for the
  run itself (section 3), and the second run waits while that job lives.
- **Images.** Bulk RNA-seq's 27 images are downloaded ready to use. Of the
  others' images, 12 of 25 (ATAC-seq), 21 of 27 (ChIP-seq) and 21 of 24
  (CUT&RUN) have to be converted by Apptainer first, which is real processor
  work and needs internet, two things a cluster often keeps apart. That is
  why RNA-seq comes first (section 10).
- **The later steps** (finding changed genes, pathways) run in R on the login
  node, as today on a server. They take minutes, and they don't ask for the
  tick today (**read**). Running them as jobs is left for later.

## 8. Clusters and devices

**A cluster is a server with Slurm settings**, not a new kind of device. The
connection, the files, trusting folders and the page in Welcome are the same;
when the daemon finds `sbatch`, the device's page shows one more group.

- **Choosing it** works as `device-switch-plan.md` settled: a cluster is one
  more device in the title bar's menu, with its own open projects.
- **Its files** come as `server-files-plan.md` settled: the Mac downloads the
  Linux program once and copies it over. That program is built to need
  nothing of the server's own system (**read**), so an older cluster system
  is no problem.
- **Several login nodes, one home folder.** Common on clusters, and today's
  code would go wrong there (**read**, not tried): the second login node can't
  reach the first one's daemon and starts its own. The lock on the state
  folder then refuses it, or, where the disk doesn't pass locks between
  machines, both write the same history, which SQLite says must not happen
  across machines. So **each machine gets its own state folder inside
  `~/.sandhill`**, in phase 1, whichever way is chosen. A pipeline's run is in
  the analysis folder, so any login node shows it; kernels and terminals stay
  with the login node they were started on, and Sandhill says which one that
  is.
- **Signing in** (**Q1643**, not known yet: section 15). Sandhill uses the
  Mac's own `ssh` and never answers a prompt (**read**). A key works. A
  password or a phone prompt doesn't. There is a way that needs nothing built:
  `ssh` can keep one connection open and share it, a setting in your own `ssh`
  settings file, so you sign in once in Terminal and Sandhill uses that
  connection. Sandhill doesn't switch it off (**read**), but it hasn't been
  tried, and some clusters forbid it. If it doesn't do, a small sign-in window
  is built first.
- **The processor.** Sandhill's server program is for Intel and AMD; clusters
  with ARM nodes stay out, as ARM servers do.

## 9. Checking it without a cluster

Nothing is installed: no Slurm on the Mac or on the lab server.

**Stand-ins.** Six small scripts named `sbatch`, `squeue`, `sacct`,
`scancel`, `sinfo` and `sacctmgr`, in a temporary folder put first on the
test's `PATH`. `sbatch` runs the script it is given as an ordinary program and
gives it a number. A small file tells them which job waits how long, which is
ended and how, which partition refuses it, and when `squeue` doesn't answer.
Nextflow has such a stand-in already
(`tests/fixtures/pipeline/standin/nextflow`).

**They can check:**
1. The files: every line of the script and the settings, for each setting.
2. The run's whole life: queue, running, done, stop, continue.
3. A step or the main job ended for time, for memory, or without a word.
4. The main job's time running out, and the next one going on from there. A
   Stop, or a `scancel` typed by hand, never submits a next one.
5. A login node that restarts: the daemon is ended and started again. A restart
   and a daemon that was ended are told apart (section 15).
6. A job left over from an earlier run is found, and nobody else's is touched.
7. Two starts at once, two login nodes, `squeue` not answering, and a main job
   that Slurm started again, which takes its own claim over.
8. Reading Slurm's answers and `ssh`'s refusals, with property tests (any name,
   any reason).
9. **With the real Nextflow and human data, on the lab server:** the same
   stand-ins, with Nextflow really handing its steps to `sbatch`. They run on
   the server itself, so this checks Nextflow's side of the conversation, not
   Slurm's. In a temporary home, reading the stored human data only.

**They can't check, so these wait for your cluster:**
1. Whether your partition and account accept the jobs.
2. Whether a job may submit jobs there.
3. How your Slurm ends a job that uses too much memory.
4. How soon a file written on one node shows on another, and whether locks
   hold between nodes.
5. Whether Apptainer starts on the compute nodes, and with which module.
6. Whether compute nodes have internet.
7. Whether the login node ends the daemon, and after how long (section 15).
8. Signing in with a password or a phone (section 15).
9. The cleaning of scratch.
10. How long jobs really wait, and so whether many small jobs or one large
    one is better for your studies.

"Check This Cluster" (phase 1) answers 1, 2, 4, 5 and 6 with a one-minute job
of 1 processor and 1 GB, which submits an even smaller one.

## 10. Phases

Each ends with the usual checks (format, warnings, all tests), pictures light
and dark, and a page for Juanjose. Human data only.

**Before phase 1:** a cluster account (Q1642), then the first two steps of
section 15. If the cluster asks for a password or a phone each time, the
shared `ssh` connection is tried first (section 8); if it doesn't do, the
sign-in window comes first, with its own drawing.

**Phase 1: files you submit yourself (way C), Bulk RNA-seq.**
- Builds the shared five (section 2): the Slurm group on the device's page,
  with Check This Cluster; the five files, with the extra try for a step ended
  without a word; fetching everything first; the queue's marks on the rows and
  the map; the words for a step the cluster ended.
- Also: a state folder per machine, with the record of the daemon's life
  (section 15); `ssh`'s refusal said in words; the worker inside a job, FASTQ
  checksums included; the page that waits for the job and then shows its
  progress.
- Checks: stand-ins 1, 3 (for the steps), 7 and 8, and 9 with one small human
  study, so that the real Nextflow has handed its steps to a stand-in before
  you try it; the check job with a stand-in cluster that has no internet, no
  Apptainer, no shared folder, or no locks.
- On your cluster: Check This Cluster, then one small human study submitted
  by hand. This is the first time the settings meet a real Slurm.

**Phase 2: Sandhill submits and follows (way B), Bulk RNA-seq.**
- Builds: Sandhill submits, follows, stops and continues a run by its job's
  number; why a job waits, in words; the next main job when the time runs
  out.
- Checks: stand-ins 2 to 7 as tests with a real daemon; 9 again, stopped once
  and continued.
- On your cluster: the same study from Sandhill; close the Mac during it;
  stop it and continue it. The counts are compared with the lab server's.

**Phase 3: ATAC-seq, ChIP-seq and CUT&RUN.**
- Builds: converting images where there is internet and room for it; the
  Guides' own work after nf-core in the main job.
- Checks: each one's settings file; one stand-in run each.
- On your cluster: one human study each, as you need them.

**Phase 4, only if your cluster needs it:** Nextflow on the login node (way
A), and the whole run in one large job. If Check This Cluster says in phase 1
that a job can't submit jobs, one large job is built before the study at the
end of phase 1: the script you submit hands its steps over from inside a job
too.

**Phase 5, only if wanted:** nf-core's registered settings; the later R steps
as jobs.

## 11. Settled rules this touches

Juanjose decided on 2026-12-22. The five rules that change are written into
`docs/decisions/` (`devices.md`, `look.md`, `window.md`) for clusters only,
and take effect when this is built.

| Rule, where | On a cluster | Decided |
|---|---|---|
| "never asks for… modules" (`devices.md`, the full pipeline's storage, 2026-11-27) | many offer Apptainer only through a module | changes: one line you type, empty by default, **Q1645** |
| "all but two of the server's processors… memory less 8 GB" (`devices.md`, Q1262, Q1263) | the login node's numbers mean nothing | changes: each step's own ask, within the partition's limits, **Q1646** A |
| "The daemon reads the approved files" for checksums (`devices.md`, 2026-12-14) | hours of reading on the login node | changes: the main job reads them, **Q1646** B |
| Four marks told apart by shape, and the map's legend (`look.md`, Q1293, Q1295) | a step in the queue is neither waiting nor running | changes: a fifth mark, a grey clock, and a grey ring on the map, **Q1649** |
| A login node's button waits for its tick (`window.md`) | in B nothing heavy runs there | changes: no tick in B, **Q1646** C; it stays in A, and wherever else it is asked today (the quick count, single-cell counting, immunofluorescence images) |
| Site settings left out (`fastq-nfcore-plan.md`) | nf-core lists many | stays: out for now, **Q1647** |
| Never Conda (`devices.md`) | some clusters suggest it | stays |
| One folder (`devices.md`) | the home folder is small | stays, with the exceptions Change… already makes |

## 12. What I settled myself

Easy to change later, so not asked:
- 2 processors and 8 GB for the main job; the partition's longest time, at
  most 7 days. Nextflow may use 4 GB, as today.
- At most 50 jobs at a time, 20 submitted a minute.
- Slurm is asked at most once a minute, with one question for a whole run.
- Each step as a job of its own is the normal form; one large job is a
  choice for clusters that need it.
- One extra try for a step ended without a word.
- The review's time is the lab server's, with "and the time the jobs wait in
  the queue" after it, until a run on a cluster has been measured.
- A step's half-made files stay in the work folder, as today.
- Slurm only. Nextflow knows other schedulers, but each needs its own words
  and stand-ins.

## 13. Left out

The quick count, single-cell counting and measuring immunofluorescence images
as jobs: on a cluster they stay behind today's tick. Other schedulers (LSF,
SGE, PBS, HTCondor); graphics cards; kernels and the Console in a job; several
clusters under one Slurm; job arrays; each node's local scratch; Conda; ARM
nodes; counting the hours a run cost.

## 14. Questions and answers

Asked on a page in Chinese
([`slurm-page.html`](ui/slurm/slurm-page.html)), each with choices, a
recommendation and why. **Juanjose answered all nine on 2026-12-22.**

- **Q1641. Which way?** A: Nextflow on the login node. B: in a job of its
  own. C: files only. *Recommended: B, with C as its first phase.*
  **Answer: B.**
- **Q1642. Is there a cluster account to try it on?** A: yes, and it is
  Slurm. B: yes, but another scheduler, or not sure. C: not now.
  *Recommended if C: keep this plan and build nothing yet, because ten things
  can only be found out on a real cluster.* **Answer: C.** The plan stays a
  plan until there is an account.
- **Q1643. How do you sign in to it?** A: with a key, nothing to type. B: a
  password or a phone each time. C: don't know. *With B, the shared `ssh`
  connection is tried first, and a sign-in window built if it doesn't do.*
  **Answer: C.** Section 15 says how it is found out.
- **Q1644. May a program run for hours on the login node?** A: no. B: yes.
  C: don't know. *A run in way B doesn't depend on it; it decides whether A is
  ever built. The daemon is there in all three ways (section 3).*
  **Answer: C.** It counts as no until section 15's checks say otherwise.
- **Q1645. May the settings hold one line such as `module load
  apptainer`?** A: yes. B: no, only clusters where Apptainer is simply there.
  *Recommended: A.* **Answer: A**, empty by default.
- **Q1646. Which of three rules made for a server may change on a
  cluster?** Several can be picked. A: each step asks Slurm for what it needs,
  not all but two processors. B: the main job reads the FASTQ files for their
  checksums, not the daemon. C: no "I'm allowed to run this here" in way B.
  D: none. *Recommended: A, B and C.* **Answer: A, B and C**, on a cluster
  only.
- **Q1647. Settings your institution registered with nf-core?** A: not at
  first. B: offered in the list, from a fixed copy, with Sandhill's settings
  after them. C: used as they are. *Recommended: A.* **Answer: A**, not for
  now.
- **Q1648. When the main job's time runs out in way B?** A: go on by itself, at
  most three times. B: stop and wait for Continue Counting. *Recommended: A.*
  **Answer: A.**
- **Q1649. The mark for "in the queue"?** A: a grey clock, and a grey ring on
  the map. B: words only, no new mark. *Recommended: A.* **Answer: A.**

## 15. When there is an account

Juanjose doesn't know how signing in works on a cluster (Q1643) or whether a
login node lets a program run for hours (Q1644), and doesn't have to find out
first. This is how it is found out then.

**Before anything is built**, because signing in decides what is built first:
1. Juanjose signs in once in Terminal, the way the cluster's own help page
   says, and gives that page's address. What may run on the login node is
   usually written there too. Names and addresses stay out of the project's
   files.
2. One line in Terminal then tries what Sandhill does: signing in without being
   asked anything. It installs nothing on the cluster:
   `ssh -o BatchMode=yes <the cluster> true`

**How signing in works (Q1643): Sandhill tries, and reads the answer.** It
connects to a cluster as to any server, without prompts.
- **It connects:** a key is enough, and nothing has to be built for it.
- **It is refused:** `ssh`'s last line names the ways the cluster would still
  take, for example "Permission denied (publickey,keyboard-interactive)"
  (**read**). Today Sandhill shows that line as it is (**read**); phase 1 says
  it in words:
  - `publickey` is still in the list: the cluster accepted no key of this
    Mac's. Add one the way the help page says, and try again.
  - `publickey` isn't in the list, only ways such as `password` or
    `keyboard-interactive` (usually how a phone's code is asked for): the
    cluster asks every time. The shared connection is tried first, then the
    sign-in window (section 8).

**Whether the login node lets a program run for hours (Q1644): Sandhill reads
what the machine says, then watches its own daemon.** Until that is known it
counts as no: way B doesn't need it, and way A isn't built.
- **At once:** whether the login node limits a program's processor time (what
  `ulimit -t` prints), and whether it ends your programs when you sign out
  (`KillUserProcesses` in systemd's settings), both **read** in their manuals.
- **Over time:** the daemon is itself a long program there (section 3). It
  keeps a small record in its state folder: when it started, the number the
  machine gave itself when it was switched on (`boot_id`, which Sandhill
  already reads, **read**), a sign of life every few minutes, and a last line
  when Sandhill stops it. The next daemon compares. Another number: the login
  node restarted. The same number and no last line: the daemon was ended, after
  so long. Once may be a fault of its own; again after about the same time
  counts as the login node's rule.
- **Where it shows:** in the Checked group on the cluster's page, such as "The
  login node ends programs after about 2 hours".
- **What it changes:** where long programs are ended, way A is never offered,
  and a kernel or terminal opened there says that it may be ended. Where they
  aren't, that is no permission, because a rule may only be written down. So
  the tick "I'm allowed to run this here" stays wherever it is asked today,
  except in way B.

## Sources (read on 2026-12-22)

- Sandhill: `crates/daemon/src/quick/reads/pipeline/` (`plan.rs`, `files.rs`,
  `run.rs`, `events.rs`, `state.rs`, `index.rs`), `crates/daemon/src/main.rs`
  and `journal.rs`, `crates/link/src/ssh.rs`, `docs/decisions/`.
- Nextflow 26.10.7's source: `SlurmExecutor`, `AbstractGridExecutor`,
  `GridTaskHandler`, `TaskPollingMonitor`, `Session`, `TaskProcessor`,
  `DefaultCacheStore`, the wrapper `command-run.txt`; its pages on executors,
  the `executor`, `apptainer` and `trace` settings, `resourceLimits`,
  caching and resuming, and environment variables (docs.seqera.io/nextflow).
- nf-core: `conf/base.config` and `nextflow.config` of the four pinned
  pipelines; the README, profiles and pages of github.com/nf-core/configs.
- Slurm (slurm.schedmd.com): `sbatch`, `squeue`, `sacct`, `scancel`, job state
  codes, job reason codes.
- SQLite's page on WAL (sqlite.org/wal.html): "WAL does not work over a
  network filesystem". Apptainer's admin guide on shared disks.
- For section 15: OpenSSH's `ssh_config` manual and its source
  (`sshconnect2.c`); systemd's `logind.conf` manual; Linux's `getrlimit` and
  `random` manuals; Sandhill's `crates/link/src/ssh.rs` and
  `crates/daemon/src/lifecycle/ownership.rs`.
