"""Local Claude Code stand-in with 2.1.351's rewind menu, drawn as 2.1.351
draws it (docs/design/ui/agent-stop-edit/rewind/), and its memory: a
rewind holds only while it runs, unless a message is sent after it. A
message with "wait" in it runs a step until Escape, which stops it with no
hook, as 2.1.351 does. It only uses the test daemon's own tools.

Beside it: claude.json (the daemon and its socket), and what it writes for
the test: starts.jsonl (each start's arguments), pid, keys.jsonl (the keys
it read), state.json (what it has in mind and its input line),
memory.json (its conversation file), record.jsonl (its record). An `odd`
file makes its confirmation quote another message."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tty
import uuid

HERE = Path(__file__).resolve().parent
CONFIG = json.loads((HERE / "claude.json").read_text())
MEMORY = HERE / "memory.json"
RECORD = HERE / "record.jsonl"
SESSION = "rewind-test"
RULE = "─" * 100
LABELS = ["Restore conversation", "Summarize from here", "Summarize up to here", "Never mind"]

args = sys.argv[1:]
if args[:1] == ["--version"]:
    print("2.1.351 (Claude Code)")
    sys.exit(0)
if args[:1] == ["--help"]:
    print("Usage: claude [options] [prompt]\n  --mcp-config --settings --append-system-prompt"
          " --model --effort --permission-mode --resume")
    sys.exit(0)
if args[:1] == ["auth"]:
    print(json.dumps({"loggedIn": True, "authMethod": "claude.ai", "email": "stand-in@example.org",
                      "subscriptionType": "team", "orgId": "org-1"}))
    sys.exit(0)

# Claude Code ends on TERM and on a hang-up, as Sandhill's stops expect.
signal.signal(signal.SIGTERM, signal.SIG_DFL)
signal.signal(signal.SIGHUP, signal.SIG_DFL)
with open(HERE / "starts.jsonl", "a") as f:
    f.write(json.dumps(args) + "\n")
(HERE / "pid").write_text(str(os.getpid()))

resumed = "--resume" in args
prompt = args[args.index("--") + 1] if "--" in args[:-1] else None
messages = json.loads(MEMORY.read_text()) if resumed and MEMORY.exists() else []
state = {"mode": "prompt", "input": "", "cursor": 0, "confirm": None, "turn": None,
         "interrupted": False, "chose": [], "escapes_at_prompt": 0}


def write(line):
    with open(RECORD, "a") as f:
        f.write(json.dumps(line) + "\n")


def hook(event, **extra):
    payload = {"hook_event_name": event, "session_id": SESSION, "transcript_path": str(RECORD),
               "permission_mode": "default", **extra}
    subprocess.run([CONFIG["daemon"], "--socket", CONFIG["socket"], "terminal-event", "hook"],
                   input=json.dumps(payload).encode(), stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL, check=False)


def save():
    (HERE / "state.json").write_text(json.dumps({
        "messages": messages, "input": state["input"], "mode": state["mode"],
        "chose": state["chose"], "escapes_at_prompt": state["escapes_at_prompt"]}))


def remember():
    MEMORY.write_text(json.dumps(messages))


def rows(text, width):
    return [text[i:i + width] for i in range(0, len(text), width)] or [""]


def draw():
    mode = state["mode"]
    lines = []
    mark = lambda on: "  ❯ " if on else "    "
    if mode == "list":
        lines += ["▔" * 100, "  Rewind", "", "  Restore the code and/or conversation to the point before…", ""]
        for i, m in enumerate(messages):
            cut = " …" if len(m) > 90 else ""
            lines += [mark(i == state["cursor"]) + m[:90] + cut, "    No code changes", ""]
        lines += [mark(state["cursor"] == len(messages)) + "(current)", "",
                  "  ↑/↓ to navigate · enter to continue · esc to cancel"]
    elif mode == "confirm":
        at, chosen = state["confirm"]
        text = "Something else entirely" if (HERE / "odd").exists() else messages[at]
        lines += ["▔" * 100, "  Rewind", "", "  Restore to the point before you sent this message:", ""]
        quote = rows(text, 90)
        for i, row in enumerate(quote[:3]):
            lines.append("  │ " + row + ("…" if i == 2 and len(quote) > 3 else ""))
        lines += ["  │ (1m ago)", "", "  The conversation goes back to before this message.",
                  "  The code will be unchanged.", ""]
        lines += [f"{mark(i == chosen)}{i + 1}. {label}" for i, label in enumerate(LABELS)]
        lines += ["", "  enter to confirm · esc to go back"]
    else:
        for m in messages[-3:]:
            lines += ["❯ " + m[:96], "", "⏺ Done.", ""]
        if state["interrupted"]:
            lines += ["  ⎿  Interrupted · What should Claude do instead?"]
        lines.append(RULE)
        for i, row in enumerate(rows(state["input"], 96)):
            lines.append(("❯ " if i == 0 else "  ") + row)
        lines += [RULE, "  ⏸ manual mode on" + (" · esc to interrupt" if mode == "busy" else "")]
    os.write(1, ("\x1b[2J\x1b[H" + "\r\n".join(lines)).encode())
    save()


def begin(text):
    messages.append(text)
    remember()
    turn = str(uuid.uuid4())
    state["turn"], state["interrupted"] = turn, False
    write({"type": "user", "promptId": turn, "message": {"role": "user", "content": text}})
    hook("UserPromptSubmit", prompt_id=turn, prompt=text)
    if "wait" in text:
        hook("PreToolUse", prompt_id=turn, tool_use_id="b-" + turn[:8], tool_name="Bash",
             tool_input={"command": "sleep 60", "description": "Wait 60 seconds"})
        state["mode"] = "busy"
    else:
        hook("MessageDisplay", prompt_id=turn, message_id="m-" + turn[:8], index=0, delta="Done.",
             final=True)
        hook("Stop", prompt_id=turn, last_assistant_message="Done.")
        state["mode"] = "prompt"


def keys(chunk):
    i = 0
    while i < len(chunk):
        if chunk.startswith("\x1b[200~", i):
            end = chunk.find("\x1b[201~", i)
            end = len(chunk) if end < 0 else end
            yield ("paste", chunk[i + 6:end].replace("\r", "\n"))
            i = end + 6
        elif chunk.startswith("\x1b[A", i) or chunk.startswith("\x1b[B", i):
            yield ("up" if chunk[i + 2] == "A" else "down", "")
            i += 3
        elif chunk[i] in "\x1b\r\x15\x7f":
            c = chunk[i]
            yield ({"\x1b": "esc", "\r": "enter", "\x15": "clear", "\x7f": "back"}[c], c)
            i += 1
        else:
            # Typed letters, as one run.
            start = i
            while i < len(chunk) and chunk[i] not in "\x1b\r\x15\x7f":
                i += 1
            yield ("char", chunk[start:i])


def press(kind, value):
    mode = state["mode"]
    if mode == "busy":
        if kind == "esc":
            write({"type": "user", "promptId": state["turn"], "message": {"role": "user", "content": [
                {"type": "text", "text": "[Request interrupted by user for tool use]"}]}})
            state["mode"], state["interrupted"] = "prompt", True
    elif mode == "list":
        if kind == "up":
            state["cursor"] = max(0, state["cursor"] - 1)
        elif kind == "down":
            state["cursor"] = min(len(messages), state["cursor"] + 1)
        elif kind == "esc":
            state["mode"] = "prompt"
        elif kind == "enter":
            if state["cursor"] == len(messages):
                state["mode"] = "prompt"
            else:
                state["mode"], state["confirm"] = "confirm", (state["cursor"], 0)
    elif mode == "confirm":
        at, chosen = state["confirm"]
        if kind == "up":
            state["confirm"] = (at, max(0, chosen - 1))
        elif kind == "down":
            state["confirm"] = (at, min(len(LABELS) - 1, chosen + 1))
        elif kind == "esc":
            state["mode"], state["cursor"] = "list", at
        elif kind == "enter":
            label = LABELS[chosen]
            state["chose"].append(label)
            state["mode"] = "prompt"
            if label == "Restore conversation":
                # Only in mind: the conversation file keeps the turn until
                # a message is sent after it.
                state["input"] = messages[at]
                del messages[at:]
                state["interrupted"] = False
    else:
        if kind in ("paste", "char"):
            state["input"] += value
        elif kind == "back":
            state["input"] = state["input"][:-1]
        elif kind == "clear":
            n = len(state["input"])
            state["input"] = state["input"][:(n - 1) // 96 * 96] if n > 96 else ""
        elif kind == "esc":
            state["escapes_at_prompt"] += 1
        elif kind == "enter":
            text, state["input"] = state["input"], ""
            if text == "/rewind":
                state["mode"], state["cursor"] = "list", len(messages)
            elif text.strip():
                begin(text)


tty.setraw(0)
hook("SessionStart", source="resume" if resumed else "startup", model="claude-opus-5-5")
if prompt:
    begin(prompt)
draw()
while True:
    chunk = os.read(0, 4096)
    if not chunk:
        break
    for kind, value in keys(chunk.decode("utf-8", "replace")):
        with open(HERE / "keys.jsonl", "a") as f:
            f.write(json.dumps([kind, value]) + "\n")
        press(kind, value)
    draw()
