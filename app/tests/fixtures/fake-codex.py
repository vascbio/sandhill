"""Local Codex stand-in. It only uses the test daemon's own tools."""
import itertools
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import threading
import time

THREAD = "019546a0-0000-7000-8000-000000000001"
# The thread this app-server has open: THREAD for the first conversation in
# the test's folder, then one of its own for each other start and each fork
# (docs/design/ai-branches-plan.md).
CURRENT = [THREAD]
# A 4 × 4 PNG, standing in for a plot.
PIXEL = ("iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAAFUlEQVR4nGP8z8DAwMDAxMDAwMAAAB8AAQX0"
         "M7cAAAAASUVORK5CYII=")
MODEL = "test-model"
# What the Guide's Ask AI writes in the message box (app/src/quick/guided/ai.rs).
GUIDE_QUESTIONS = (
    "Is this a problem for my analysis, and what can I do about it?",
    "Explain this step's result in plain words.",
    "What does this step do, and are its choices right for my samples?",
    "What does this figure show for my samples?",
    "What does this check tell me about my samples?",
    "Why did this stop, and how do I fix it?",
)
# The AI pane after KokonutUI (docs/design/ai-pane-kokonut-plan.md): a turn
# with a to-do list updated as it goes, a read, a fit, and a shrink that
# fails for want of apeglm, its R error six lines. GEO's GSE52778, airway
# smooth muscle cells from four human donors.
TODO_TURN = "Fit DESeq2 and shrink the fold changes"
TODO_STEPS = ("Fit DESeq2 with the donor in the model", "Shrink the fold changes with apeglm",
              "Draw the volcano plot", "Write up the genes that change")
SHRINK_ERROR = (
    "using 'apeglm' for LFC shrinkage. If used in published research, please cite:\n"
    "    Zhu, A., Ibrahim, J.G., Love, M.I. (2018) Heavy-tailed prior distributions for\n"
    "    sequence count data: removing the noise and preserving large differences.\n"
    "Error in loadNamespace(x) : there is no package called ‘apeglm’\n"
    "Calls: lfcShrink ... loadNamespace -> withRestarts -> withOneRestart -> doWithOneRestart\n"
    "Execution halted\n")
# The project notes (docs/design/rho-ideas-plan.md): a section suggested
# through Sandhill's own notes_suggest, and a new conversation that reads
# the notes first with notes_read. GEO's GSE52778, airway smooth muscle
# cells from four human donors, treated with dexamethasone.
NOTES_TURNS = ("Note the dexamethasone comparison", "Where did we leave the airway analysis?")
NOTES_SECTION = {
    "title": "Dexamethasone against untreated",
    "found": ["1,163 genes change within each donor's cells (DESeq2, ~ cell_line + dex, "
              "adjusted p below 0.05), in results/deseq2_dex.csv",
              "FKBP5, TSC22D3 and DUSP1 are among the genes that go up"],
    "decided": ["Keep cell_line in the model: each donor gave one untreated and one treated sample"],
    "files": ["analysis.qmd", "results/deseq2_dex.csv"],
    "still_open": ["Run pathways on the genes that go up",
                   "Draw the volcano plot with the top 20 genes named"],
}


SENDING = threading.Lock()
# Servers of Guide runs given up, which live on with Codex.
LEFT = []
# How many reports of tokens went out: the stream's and the turns' own.
REPORTS = [0]


def send(value):
    """Sends `value`; how many reports of tokens went out with it."""
    # The report stream writes from its own thread.
    with SENDING:
        if value.get("method") == "thread/tokenUsage/updated":
            REPORTS[0] += 1
        print(json.dumps(value), flush=True)
        return REPORTS[0]


def wait_for_test_file(path):
    deadline = time.monotonic() + 90
    while not path.is_file():
        if time.monotonic() >= deadline:
            raise TimeoutError(f"The test did not write {path.name}")
        time.sleep(0.01)


def stream_reports(stop):
    """Token reports a few milliseconds apart, as a busy Codex sends
    them, until `stop`, however slow the machine: each changes how full the
    conversation is. Each waits until Sandhill has the one before: where
    files are slow to write, hundreds would wait in the pipe, and the answer
    to Stop behind them. A turn's own report can come right after and take
    its place in the record before it is seen there: that one ends the wait
    too, or no report would ever come again."""
    n = 0
    prefix = "mcp_servers.sandhill.env.SANDHILL_TERMINAL="
    folder = next(arg for arg in sys.argv if arg.startswith(prefix))
    kept = Path(json.loads(folder[len(prefix):])) / "agent.json"

    def taken(used):
        """Whether Sandhill's record of the conversation has this report."""
        try:
            return json.loads(kept.read_text())["status"]["last"]["input"] == used
        except (OSError, ValueError, KeyError, TypeError):
            return False

    while not stop.is_set():
        n += 1
        # 5% full, then 0.1% more with each report, round again past 94%.
        used = 400 + 8 * (n % 900)
        tokens = {"inputTokens": used, "cachedInputTokens": 0, "outputTokens": 0,
                  "reasoningOutputTokens": 0, "totalTokens": used}
        sent = send({"method": "thread/tokenUsage/updated", "params": {
            "threadId": CURRENT[0], "turnId": "stream",
            "tokenUsage": {"modelContextWindow": 8000, "last": tokens, "total": tokens}}})
        time.sleep(0.004)
        while REPORTS[0] == sent and not taken(used) and not stop.is_set():
            time.sleep(0.001)


def counted(name):
    """The next number of a count kept beside the stand-in, so every
    stand-in in the test's folder numbers its turns and threads on from
    the others, as Codex's own ids never repeat."""
    path = Path(__file__).parent / name
    number = int(path.read_text()) + 1 if path.is_file() else 1
    path.write_text(str(number))
    return number


def new_thread():
    """A thread of its own: THREAD for the first in the test's folder."""
    return f"019546a0-0000-7000-8000-{counted('threads.count'):012d}"


def made_turns(thread):
    """The turns each thread was given here, oldest first: its own and
    those a fork copied into it, with their ids."""
    path = Path(__file__).parent / "turns.jsonl"
    lines = path.read_text().splitlines() if path.is_file() else []
    return [t for t in map(json.loads, lines) if t["thread"] == thread]


def note_turn(thread, turn, text):
    with (Path(__file__).parent / "turns.jsonl").open("a") as out:
        out.write(json.dumps({"thread": thread, "turn": turn, "text": text}) + "\n")
    record(thread, {"type": "turn", "id": turn, "text": text})


def record(thread, line=None):
    """Codex's own record of a thread, where Codex keeps it:
    CODEX_HOME/sessions/<year>/<month>/<day>/rollout-<time>-<thread>.jsonl,
    which the daemon finds before it makes a version or resumes. Only in
    the test's own CODEX_HOME, never in a real one."""
    home = os.environ.get("CODEX_HOME")
    if not home:
        return
    sessions = Path(home) / "sessions"
    found = next(sessions.glob(f"*/*/*/rollout-*-{thread}.jsonl"), None)
    if found is None:
        now = time.gmtime()
        found = sessions / time.strftime("%Y/%m/%d", now) / (
            f"rollout-{time.strftime('%Y-%m-%dT%H-%M-%S', now)}-{thread}.jsonl")
        found.parent.mkdir(parents=True, exist_ok=True)
        with found.open("a") as out:
            out.write(json.dumps({"type": "session_meta",
                                  "payload": {"id": thread, "cwd": os.getcwd()}}) + "\n")
    if line is not None:
        with found.open("a") as out:
            out.write(json.dumps(line) + "\n")


def as_turns(made):
    return [{"id": t["turn"], "status": "completed", "items": []} for t in made]


def finish(turn, answer):
    item = {"type": "agentMessage", "id": "reply-" + turn["id"], "text": answer}
    send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
    tokens = {"inputTokens": 3200, "cachedInputTokens": 1250,
              "outputTokens": 450, "reasoningOutputTokens": 100, "totalTokens": 3650}
    send({"method": "thread/tokenUsage/updated", "params": {
        "threadId": CURRENT[0], "turnId": turn["id"],
        "tokenUsage": {"modelContextWindow": 8000, "last": tokens, "total": tokens}}})
    turn["status"] = "completed"
    send({"method": "turn/completed", "params": {"turn": turn}})


def tool(name, arguments):
    settings = {}
    for arg in sys.argv[1:]:
        key, sep, value = arg.partition("=")
        if sep and key.startswith("mcp_servers.sandhill."):
            settings[key.removeprefix("mcp_servers.sandhill.")] = json.loads(value)
    if not {"command", "args"} <= settings.keys():
        return None
    request = {
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": arguments},
    }
    env = dict(os.environ)
    terminal = settings.get("env.SANDHILL_TERMINAL")
    if terminal:
        env["SANDHILL_TERMINAL"] = terminal
    server = subprocess.Popen(
        [settings["command"], *settings["args"]], stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, text=True, env=env,
    )
    server.stdin.write(json.dumps(request) + "\n")
    server.stdin.flush()
    # "cancel", "silent" or "quit", written by a test while a Guide run
    # waits: Codex stops waiting for it, telling the server or not, or ends
    # its server.
    give_up = Path(__file__).with_name("give-up")
    deadline = time.monotonic() + 120
    while not select.select([server.stdout], [], [], 0.05)[0]:
        if time.monotonic() > deadline:
            server.kill()
            raise TimeoutError(f"{name} did not answer")
        if give_up.is_file():
            how = give_up.read_text()
            give_up.unlink()
            if how == "quit":
                server.kill()
            elif how == "cancel":
                server.stdin.write(json.dumps({
                    "jsonrpc": "2.0", "method": "notifications/cancelled",
                    "params": {"requestId": 1}}) + "\n")
                server.stdin.flush()
            LEFT.append(server)
            return {"isError": True, "content": [{"type": "text", "text": "I stopped waiting."}]}
    reply = json.loads(server.stdout.readline())["result"]
    server.stdin.close()
    server.wait(timeout=30)
    return reply


if "--version" in sys.argv:
    print("codex-cli 1.0.0")
elif "--help" in sys.argv:
    print("codex app-server")
elif "app-server" in sys.argv:
    waiting = None
    # "Stream reports": its turn runs until Stop, while reports stream in.
    streaming = None
    stop_stream = threading.Event()
    directory = Path(__file__).parent
    # The conversation's own app-server is given Sandhill's tools; the one
    # asked only for the model menu or skills is not.
    conversation = any(arg.startswith("mcp_servers.sandhill.") for arg in sys.argv)
    # The model list's answer, held back until the first turn ends.
    late_models = None
    held_back = False
    # The conversation's folder, as Sandhill gives it.
    cwd = Path.cwd()
    for line in sys.stdin:
        request = json.loads(line)
        method = request.get("method")
        if "id" not in request:
            continue
        if method == "turn/interrupt" and streaming is not None:
            send({"id": request["id"], "result": {}})
            streaming["status"] = "interrupted"
            send({"method": "turn/completed", "params": {"turn": streaming}})
            streaming = None
            continue
        if request["id"] == "test-approval" and waiting is not None:
            finish(waiting, "Installed apeglm.")
            waiting = None
            continue
        if request["id"] == "test-question" and waiting is not None:
            answers = request["result"]["answers"]["chart"]["answers"]
            finish(waiting, "Got your answer: " + ", ".join(answers))
            waiting = None
            continue
        params = request.get("params", {})
        result = {}
        if method in ("thread/start", "thread/resume") and params.get("cwd"):
            cwd = Path(params["cwd"])
        if method == "thread/revert":
            # Taking turns out (docs/design/agent-stop-edit-plan.md): what
            # Sandhill asked for, for the tests; Codex answers with the thread.
            with (directory / "reverts.jsonl").open("a") as out:
                out.write(json.dumps(params) + "\n")
            send({"id": request["id"], "result": {"thread": {"id": CURRENT[0], "turns": []}}})
            continue
        if method == "thread/fork":
            # A version (docs/design/ai-branches-plan.md): a new thread with
            # the source's turns through lastTurnId, their ids kept, and
            # what Sandhill asked for, for the tests. A turn the source
            # doesn't have is refused, as Codex refuses it.
            with (directory / "forks.jsonl").open("a") as out:
                out.write(json.dumps(params) + "\n")
            made = made_turns(params.get("threadId"))
            through = params.get("lastTurnId")
            ids = [t["turn"] for t in made]
            if through is not None and through not in ids:
                send({"id": request["id"], "error": {"code": -32600,
                                                     "message": f"turn {through} not found"}})
                continue
            if through is not None:
                made = made[:ids.index(through) + 1]
            CURRENT[0] = new_thread()
            record(CURRENT[0])
            for t in made:
                note_turn(CURRENT[0], t["turn"], t["text"])
            result = {"thread": {"id": CURRENT[0], "turns": as_turns(made)},
                      "model": params.get("model") or MODEL,
                      "reasoningEffort": params.get("effort") or "medium"}
        elif method == "thread/turns/list":
            # One page, in the order asked for (newest first unless asked).
            listed = as_turns(made_turns(params.get("threadId")))
            if params.get("sortDirection", "desc") == "desc":
                listed.reverse()
            result = {"data": listed, "nextCursor": None}
        elif method == "thread/archive":
            with (directory / "archives.jsonl").open("a") as out:
                out.write(json.dumps(params) + "\n")
        elif method in ("thread/start", "thread/resume"):
            if method == "thread/resume":
                CURRENT[0] = params.get("threadId") or THREAD
            else:
                # A Codex slow to start: until the test takes the file away.
                held = time.monotonic() + 90
                while (directory / "slow-start").is_file() and time.monotonic() < held:
                    time.sleep(0.01)
                CURRENT[0] = new_thread()
            record(CURRENT[0])
            result = {"thread": {"id": CURRENT[0], "turns": as_turns(made_turns(CURRENT[0]))},
                      "model": params.get("model") or MODEL,
                      "reasoningEffort": params.get("effort") or "medium"}
        elif method == "model/list":
            # A test can give its own list, as Codex's `data` (the model
            # popup's test); else one model with two levels.
            listed = os.environ.get("FAKE_CODEX_MODELS")
            result = {"data": json.loads(listed) if listed else [
                {"id": MODEL, "model": MODEL, "displayName": "Test Model",
                 "isDefault": True, "defaultReasoningEffort": "medium",
                 "supportedReasoningEfforts": [{"reasoningEffort": "low"},
                                               {"reasoningEffort": "medium"}]}]}
            if conversation and not held_back and os.environ.get("FAKE_CODEX_MODELS_AFTER_FIRST_TURN"):
                # A busy Codex answers late: the first turn, and the limits
                # it reports, come before Sandhill asks who is signed in
                # (`account/read` follows this answer).
                held_back = True
                late_models = {"id": request["id"], "result": result}
                continue
        elif method == "account/read":
            result = {"account": None, "requiresOpenaiAuth": False}
        elif method == "turn/start":
            number = counted("turns.count")
            text = params["input"][0]["text"]
            with (directory / "messages.jsonl").open("a") as out:
                out.write(json.dumps(params["input"]) + "\n")
            turn = {"id": f"test-turn-{number}", "status": "inProgress", "items": []}
            note_turn(CURRENT[0], turn["id"], text)
            send({"id": request["id"], "result": {"turn": turn}})
            send({"method": "turn/started", "params": {"turn": turn}})
            if text == "Stream reports":
                # Reports stream in while the turn runs, and after it ends,
                # until "Stop streaming".
                streaming = turn
                stop_stream.clear()
                threading.Thread(target=stream_reports, args=(stop_stream,), daemon=True).start()
                continue
            if text == "Plot the genes that change, with the top 20 labelled":
                # A turn that changes analysis.qmd for real, then keeps
                # writing until Stop (the stop-and-edit drawings' turn).
                qmd = cwd / "analysis.qmd"
                before = "res <- results(dds)\n"
                after = ('res <- results(dds, name = "dex_trt_vs_untrt")\n'
                         "top <- head(res[order(res$padj), ], 20)\n")
                qmd.write_text(qmd.read_text().replace(before, after))
                edit = {"type": "fileChange", "id": "plot-edit", "changes": [
                    {"path": str(qmd), "kind": {"type": "update"},
                     "diff": "@@ -1,3 +1,4 @@\n # Dexamethasone vs untreated\n-" + before
                             + "".join("+" + line + "\n" for line in after.splitlines()) + " plot(res)\n"}]}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": edit}})
                edit["status"] = "completed"
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": edit}})
                send({"method": "item/agentMessage/delta", "params": {
                    "turnId": turn["id"], "itemId": "reply-" + turn["id"],
                    "delta": "I changed analysis.qmd so the results name the comparison, "
                             "dexamethasone against untreated. Next I will draw the volcano plot with"}})
                streaming = turn
                continue
            if text == "Stop streaming":
                stop_stream.set()
                finish(turn, "Quiet now.")
                continue
            if text == "List human marker genes slowly":
                # The scroll test releases another batch after each action.
                markers = ("CD3E marks T cells", "MS4A1 marks B cells",
                           "CD14 marks classical monocytes", "FCGR3A marks non-classical monocytes",
                           "NKG7 marks NK cells", "PPBP marks platelets",
                           "FCER1A marks dendritic cells", "CD8A marks cytotoxic T cells")
                steps = Path(os.environ["FAKE_CODEX_REPLY_STEPS"])
                written = ""
                n = 0
                for step in itertools.count():
                    lines = 1
                    if step > 0:
                        instruction = steps / str(step - 1)
                        wait_for_test_file(instruction)
                        lines = int(instruction.read_text())
                    if lines == 0:
                        break
                    for _ in range(lines):
                        piece = f"Line {n + 1}: {markers[n % len(markers)]} in human blood.\n\n"
                        n += 1
                        written += piece
                        send({"method": "item/agentMessage/delta", "params": {
                            "turnId": turn["id"], "itemId": "reply-" + turn["id"], "delta": piece}})
                finish(turn, written + "End of the list.")
                continue
            if text == "Describe the figures":
                # The pictures' test writes each piece of the reply as it goes
                # on; an empty one ends it. "Said: WORDS" is a message before
                # it, and "Read: FILE" a step.
                written = ""
                for step in itertools.count():
                    instruction = Path(os.environ["FAKE_CODEX_REPLY_STEPS"]) / str(step)
                    wait_for_test_file(instruction)
                    piece = instruction.read_text()
                    if not piece:
                        break
                    what, _, words = piece.partition(": ")
                    if what in ("Said", "Read"):
                        item = {"type": "agentMessage", "id": f"said-{step}", "text": words}
                        if what == "Read":
                            command = "sed -n 1,20p " + words
                            item = {"type": "commandExecution", "id": f"read-{step}", "command": command,
                                    "commandActions": [{"type": "read", "command": command,
                                                        "name": words, "path": words}],
                                    "aggregatedOutput": "", "status": "completed"}
                        send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                        continue
                    written += piece
                    send({"method": "item/agentMessage/delta", "params": {
                        "turnId": turn["id"], "itemId": "reply-" + turn["id"], "delta": piece}})
                finish(turn, written)
                continue
            if text == "Ask me a question":
                waiting = turn
                send({"id": "test-question", "method": "item/tool/requestUserInput", "params": {
                    "threadId": CURRENT[0], "turnId": turn["id"], "itemId": "test-question-item",
                    "questions": [{"id": "chart", "header": "Chart", "question": "Which chart?",
                                   "options": [{"label": "Bar", "description": "Counts"}]}]}})
                continue
            if text == "Check the live kernel":
                reply = tool("run_code", {"language": "python", "code": "print(6 * 7)"})
                answer = "The live kernel printed 42." if "42" in json.dumps(reply) and reply and not reply["isError"] else f"Kernel problem: {reply}"
            elif text == "Compare treated and control":
                # The look refresh's story: two reads, a run that plots, an
                # edit, then the reply.
                for name in ("samples.csv", "counts.csv"):
                    item = {"type": "commandExecution", "id": "read-" + name,
                            "command": "sed -n 1,20p " + name,
                            "commandActions": [{"type": "read", "command": "sed -n 1,20p " + name,
                                                "name": name, "path": name}],
                            "aggregatedOutput": "sample,condition\n"}
                    send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                    item["status"] = "completed"
                    send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                code = ("import numpy as np, matplotlib.pyplot as plt\n"
                        "rng = np.random.default_rng(3)\n"
                        "lfc = rng.normal(0, 1.6, 3000); p = rng.uniform(0, 1, 3000) ** 4\n"
                        "plt.figure(figsize=(4.4, 2.8))\n"
                        "plt.scatter(lfc, -np.log10(p + 1e-12), s=3, c=np.where(abs(lfc) > 1, 'crimson', 'grey'))\n"
                        "plt.xlabel('log2 fold change'); plt.ylabel('-log10 p'); plt.tight_layout(); plt.show()")
                item = {"type": "mcpToolCall", "id": "plot-run", "server": "sandhill",
                        "tool": "run_code", "arguments": {"language": "python", "code": code,
                                                         "description": "Plot the genes that change"}}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                reply = tool("run_code", {"language": "python", "code": code})
                item["status"] = "failed" if not reply or reply["isError"] else "completed"
                item["result"] = reply
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                edit = {"type": "fileChange", "id": "story-edit", "changes": [
                    {"path": "analysis.qmd", "kind": {"type": "update"},
                     "diff": "@@ -1,4 +1,5 @@\n # Treated vs control\n-res <- results(dds)\n+res <- results(dds, name = \"condition_treated_vs_control\")\n+top <- subset(res, padj < 0.05)\n plot(res)"}]}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": edit}})
                edit["status"] = "completed"
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": edit}})
                answer = ("412 genes differ between treated and control (adjusted p below 0.05, "
                          "more than 2-fold): 231 up and 181 down. The volcano plot is in the "
                          "Plots pane.\n<!-- next: Run pathway enrichment | List the top 20 genes -->")
            elif text == "Fail this turn":
                # A turn that fails before any step: its plain sentence and
                # Try again (Juanjose, 2026-12-13, Q1301).
                message = "stream disconnected before completion"
                send({"method": "error", "params": {"turnId": turn["id"], "willRetry": False,
                                                    "error": {"message": message}}})
                turn["status"] = "failed"
                turn["error"] = {"message": message}
                send({"method": "turn/completed", "params": {"turn": turn}})
                continue
            elif text == "Take your time":
                # A step that runs a while, to see the work going on.
                item = {"type": "commandExecution", "id": "slow", "command": "Rscript fit.R",
                        "aggregatedOutput": ""}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                import time
                time.sleep(float(os.environ.get("FAKE_CODEX_SLOW", "1")))
                item["status"] = "completed"
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                answer = "Done after a while."
            elif text == "Install apeglm":
                # An approval: the turn waits for the user.
                ready = os.environ.get("FAKE_CODEX_APPROVAL_READY")
                if ready:
                    wait_for_test_file(Path(ready))
                item = {"type": "commandExecution", "id": "install",
                        "command": "Rscript -e 'BiocManager::install(\"apeglm\")'", "aggregatedOutput": ""}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                send({"id": "test-approval", "method": "item/commandExecution/requestApproval", "params": {
                    "threadId": CURRENT[0], "turnId": turn["id"], "itemId": "install",
                    "command": item["command"], "availableDecisions": ["accept", "acceptForSession", "decline"]}})
                waiting = turn
                continue
            elif text == "Stream a long reply":
                # A reply that streams in as a model writes it, a few words
                # every 50 ms for FAKE_CODEX_REPLY_SECONDS (60), for the AI
                # pane's timing script (tools/perf/ai_pane_marks.sh).
                markers = ("CD3E marks T cells", "MS4A1 marks B cells",
                           "CD14 marks classical monocytes", "NKG7 marks NK cells",
                           "PPBP marks platelets", "FCER1A marks dendritic cells")
                end = time.time() + float(os.environ.get("FAKE_CODEX_REPLY_SECONDS", "60"))
                written = ""
                n = 0
                while time.time() < end:
                    for word in f"{markers[n % len(markers)]} in human blood.".split():
                        piece = word + " "
                        written += piece
                        send({"method": "item/agentMessage/delta", "params": {
                            "turnId": turn["id"], "itemId": "reply-" + turn["id"], "delta": piece}})
                        time.sleep(0.05)
                    n += 1
                    if n % 4 == 0:
                        written += "\n\n"
                        send({"method": "item/agentMessage/delta", "params": {
                            "turnId": turn["id"], "itemId": "reply-" + turn["id"], "delta": "\n\n"}})
                answer = written + "End of the list."
            elif text == TODO_TURN:
                def plan(*states):
                    send({"method": "turn/plan/updated", "params": {
                        "threadId": CURRENT[0], "turnId": turn["id"],
                        "plan": [{"step": s, "status": t} for s, t in zip(TODO_STEPS, states)]}})

                def run(item):
                    send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                    item.setdefault("status", "completed")
                    send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})

                plan("inProgress", "pending", "pending", "pending")
                run({"type": "commandExecution", "id": "todo-read", "command": "sed -n 1,20p samples.csv",
                     "commandActions": [{"type": "read", "command": "sed -n 1,20p samples.csv",
                                         "name": "samples.csv", "path": "samples.csv"}],
                     "aggregatedOutput": "sample,cell,dex\n", "exitCode": 0})
                run({"type": "commandExecution", "id": "todo-fit", "command": "Rscript fit.R",
                     "aggregatedOutput": "1163 genes with adjusted p < 0.05\n", "exitCode": 0,
                     "durationMs": 2200})
                plan("completed", "inProgress", "pending", "pending")
                run({"type": "commandExecution", "id": "todo-shrink", "command": "Rscript shrink.R",
                     "aggregatedOutput": SHRINK_ERROR, "exitCode": 1, "durationMs": 1300,
                     "status": "failed"})
                answer = ("The fit worked: 1,163 genes change within donors. Shrinking the fold "
                          "changes needs apeglm, which isn't installed.")
            elif text == "Make a plot":
                # A small picture shown by the kernel, as a plot would be.
                code = ("import base64; from IPython.display import Image, display; "
                        "display(Image(data=base64.b64decode('" + PIXEL + "')))")
                item = {"type": "mcpToolCall", "id": "plot-call", "server": "sandhill",
                        "tool": "run_code", "arguments": {"language": "python", "code": code}}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                reply = tool("run_code", {"language": "python", "code": code})
                item["status"] = "failed" if not reply or reply["isError"] else "completed"
                item["result"] = reply
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                answer = "Made a plot."
            elif text == "Add to the open notebook":
                reply = tool("add_cell", {"code": "print('from the agent')", "run": True})
                answer = "Added a cell." if reply and reply and not reply["isError"] else f"Notebook problem: {reply}"
            elif text == "Tidy the first cell":
                # Sandhill's edit_cell, for real: the window saves the edit
                # after the step began, so the story must compare with the
                # version kept before it.
                arguments = {"file": "sample.ipynb", "cell": "first",
                             "code": "x = 2\ny = x * 3\nz = y - 1", "run": False}
                item = {"type": "mcpToolCall", "id": "tidy-call", "server": "sandhill",
                        "tool": "edit_cell", "arguments": arguments}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                reply = tool("edit_cell", arguments)
                item["status"] = "failed" if not reply or reply["isError"] else "completed"
                item["result"] = reply
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                answer = "Tidied the first cell." if item["status"] == "completed" else f"Notebook problem: {reply}"
            elif text.startswith(("Guide tool ", "Page tool ")):
                # "Guide tool guide_run {json}": the tool, as asked; the
                # next one after " | ", once the test says so. "Page tool"
                # shows it in the conversation, and logs its answer.
                shown = text.startswith("Page tool ")
                for n, asked in enumerate(text.split(" tool ", 1)[1].split(" | ")):
                    if n:
                        wait_for_test_file(directory / "go-on")
                        (directory / "go-on").unlink()
                    name, arguments = asked.split(" ", 1)
                    arguments = json.loads(arguments)
                    item = {"type": "mcpToolCall", "id": f"page-{number}-{n}", "server": "sandhill",
                            "tool": name, "arguments": arguments}
                    if shown:
                        send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                    reply = tool(name, arguments)
                    if shown:
                        item["status"] = "failed" if reply["isError"] else "completed"
                        item["result"] = reply
                        send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                        said = "\n".join(part.get("text", "") for part in reply["content"])
                        with (directory / "answers.jsonl").open("a") as log:
                            log.write(json.dumps({"tool": name, "text": said,
                                                  "error": bool(reply["isError"])}) + "\n")
                answer = reply["content"][0]["text"]
            elif text == "Ask to run Quality check":
                reply = tool("guide_run", {"step": "quality"})
                answer = reply["content"][0]["text"]
            elif text == "Make a Guide notebook":
                reply = tool("guide_notebook", {
                    "name": "comparison",
                    "files": ["results/counts_deseq2_R1881_vs_Vehicle.csv"],
                })
                answer = reply["content"][0]["text"]
            elif text == "Draw the notebook figure":
                reply = tool("add_cell", {
                    "file": "notebooks/comparison.qmd",
                    "code": 'table <- guide_results[[1]]\nplot(table$baseMean, table$log2FoldChange, xlab="Mean count", ylab="Log2 fold change", col="#3778A7", pch=19)',
                    "run": True,
                })
                answer = "I added the comparison figure." if reply and not reply["isError"] else f"Notebook problem: {reply}"
            elif text in GUIDE_QUESTIONS or text.startswith("Guide:") or "account for" in text:
                # The Guide's tools (docs/design/ai-guide-plan.md): the
                # step the message's chip names is read with guide_state,
                # and the answer is made from what it returned. A warning
                # also gets a suggestion, and "Guide: suggest code" one
                # the step can't take.
                import re
                said = " ".join(part.get("text", "") for part in params["input"][1:])
                named = re.search(r'guide_state with step "([a-z-]+)"', said)
                arguments = {"step": named.group(1)} if named else {}

                def call(name, arguments, key):
                    item = {"type": "mcpToolCall", "id": key, "server": "sandhill",
                            "tool": name, "arguments": arguments}
                    send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                    reply = tool(name, arguments)
                    item["status"] = "failed" if not reply or reply["isError"] else "completed"
                    item["result"] = reply
                    send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                    return reply

                reply = call("guide_state", arguments, f"guide-state-{number}")
                if not reply or reply["isError"]:
                    answer = f"Guide problem: {reply}"
                else:
                    state = json.loads(reply["content"][0]["text"])
                    step = state["step"]
                    warnings = [c["text"] for c in step["checks"] if c["outcome"] != "pass"]
                    answer = f"{step['name']} is {step['status']}. {step['result'] or ''}".strip()
                    if warnings:
                        answer += " Its warning: " + warnings[0]
                    change = None
                    if text == GUIDE_QUESTIONS[0] or "account for" in text:
                        # The batch factor is one the step offers, read
                        # from the Guide like everything else.
                        offered = call("guide_state", {"step": "changed"}, f"guide-changed-{number}")
                        factors = json.loads(offered["content"][0]["text"])["step"]["can_suggest"]["batch_factors"]
                        factor = factors[0] if factors else "batch"
                        change = {"batch": {"mode": "model", "factor": factor}}
                    elif text == "Guide: suggest code":
                        factor = "batch"
                        change = {"code": "dds <- DESeq(dds)"}
                    elif text == "Guide: suggest edgeR":
                        factor = "batch"
                        change = {"method": "edger"}
                    if change is not None:
                        kept = call("guide_suggest", {
                            "step": "changed", "title": f"Compare the groups within each {factor}",
                            "reason": f"On the PCA the samples sit by {factor} as well as by group, and each {factor} has a sample of every group.",
                            "changes": change}, f"guide-suggest-{number}")
                        if kept and not kept["isError"]:
                            answer += (" I put a suggestion in the Guide; nothing changes until you press Apply there."
                                       "\n<!-- next: What would leaving a sample out cost? | Explain PC2 -->")
                        else:
                            answer += " The Guide refused that: " + (kept["content"][0]["text"] if kept else "no answer")
            elif text in NOTES_TURNS:
                suggest = text == NOTES_TURNS[0]
                name, arguments = ("notes_suggest", NOTES_SECTION) if suggest else ("notes_read", {})
                item = {"type": "mcpToolCall", "id": f"notes-{number}", "server": "sandhill",
                        "tool": name, "arguments": arguments}
                send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                reply = tool(name, arguments)
                item["status"] = "failed" if not reply or reply["isError"] else "completed"
                item["result"] = reply
                send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                said = reply["content"][0]["text"] if reply else ""
                if item["status"] != "completed":
                    answer = f"Notes problem: {reply}"
                elif suggest:
                    answer = ("Within each donor's cells, 1,163 genes change between dexamethasone and "
                              "untreated (adjusted p below 0.05). I suggested a section for the project notes.")
                elif "1,163 genes" in said:
                    answer = ("The notes say the dexamethasone comparison is done: 1,163 genes change "
                              "within each donor's cells. Still open: pathways on the genes that go up.")
                    if "May be out of date" in said:
                        answer += " One section may be out of date: results/deseq2_dex.csv changed since."
                else:
                    answer = "This project has no notes yet."
            elif text.startswith("Show me `mean(x)`"):
                steps = [
                    {"type": "commandExecution", "id": "sample-command",
                     "command": "printf 'Sample output\\n'", "aggregatedOutput": "Sample output\n"},
                    {"type": "fileChange", "id": "sample-edit", "changes": [
                        {"path": "analysis.R", "kind": {"type": "update"},
                         "diff": "@@ -1 +1 @@\n-old_value <- 1\n+new_value <- 2"},
                    ]},
                ]
                for item in steps:
                    send({"method": "item/started", "params": {"turnId": turn["id"], "item": item}})
                    item["status"] = "completed"
                    send({"method": "item/completed", "params": {"turnId": turn["id"], "item": item}})
                answer = "Use `mean(x)` to find the average.\n\n```r\nx <- c(1, 2, 3)\nmean(x, trim = 0)\n```"
            else:
                # Codex reports its plan's limits by itself during a run.
                import time
                now = int(time.time())
                send({"method": "account/rateLimits/updated", "params": {"rateLimits": {
                    "primary": {"usedPercent": 31, "windowDurationMins": 300,
                                "resetsAt": now + 2 * 3600 + 40 * 60 + 30},
                    "secondary": {"usedPercent": 12, "windowDurationMins": 10080,
                                  "resetsAt": now + 3 * 86400}}}})
                answer = "Local agent reply."
            finish(turn, answer)
            if late_models is not None:
                send(late_models)
                late_models = None
            continue
        send({"id": request["id"], "result": result})
