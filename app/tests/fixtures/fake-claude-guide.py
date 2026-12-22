"""Claude Code stand-in that uses the real Sandhill Guide MCP server."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tty

args = sys.argv[1:]
if args == ["--version"]:
    print("2.1.351 (Claude Code)")
    sys.exit(0)
if args == ["--help"]:
    print("--settings --mcp-config --append-system-prompt --permission-mode --resume")
    sys.exit(0)
if args[:2] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai"}')
    sys.exit(0)


def option(flag):
    return args[args.index(flag) + 1]


settings = json.loads(option("--settings"))
hooks = settings["hooks"]
assert os.environ["MCP_TOOL_TIMEOUT"] == "725000"
allowed = settings["permissions"]["allow"]
assert "mcp__sandhill__guide_run" in allowed
assert "mcp__sandhill__guide_notebook" not in allowed
server = json.loads(option("--mcp-config"))["mcpServers"]["sandhill"]
transcript = Path(__file__).with_name("claude-guide-transcript.jsonl")
messages = Path(__file__).with_name("claude-guide-messages.jsonl")
mode = option("--permission-mode")


def hook(event, **data):
    command = hooks[event][0]["hooks"][0]["command"]
    payload = dict(hook_event_name=event, session_id="guide-test",
                   transcript_path=str(transcript), permission_mode=mode, **data)
    return subprocess.check_output(command, shell=True, input=json.dumps(payload).encode()).decode()


with subprocess.Popen([server["command"], *server["args"]],
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as mcp:
    serial = 0

    def request(method, params=None):
        global serial
        serial += 1
        mcp.stdin.write(json.dumps(dict(jsonrpc="2.0", id=serial, method=method, params=params)) + "\n")
        mcp.stdin.flush()
        reply = json.loads(mcp.stdout.readline())
        assert reply["id"] == serial, reply
        return reply["result"]

    def tool(name, arguments):
        details = dict(prompt_id=turn, tool_use_id=f"tool-{turn}",
                       tool_name=f"mcp__sandhill__{name}", tool_input=arguments)
        hook("PreToolUse", **details)
        reply = request("tools/call", dict(name=name, arguments=arguments))
        text = reply["content"][0]["text"]
        if reply.get("isError"):
            hook("PostToolUseFailure", error=text, **details)
        else:
            hook("PostToolUse", tool_response=text, **details)
        return text

    def prompt(text):
        global turn, mode
        turn = f"turn-{serial}"
        context = hook("UserPromptSubmit", prompt_id=turn, prompt=text)
        with messages.open("a") as log:
            log.write(json.dumps(dict(text=text, context=context)) + "\n")
        if text == "Ask to run Quality check in Plan mode":
            # A live hook can report a different mode than the launch setting.
            mode = "plan"
            answer = tool("guide_run", {"step": "quality"})
            mode = "default"
        elif text == "Ask to run Quality check" or text == "Bypass and ask to run Quality check":
            if text.startswith("Bypass"):
                mode = "bypassPermissions"
            answer = tool("guide_run", {"step": "quality"})
        elif text.startswith("Guide tool "):
            # "Guide tool guide_run {json}": the tool, as asked.
            name, arguments = text.removeprefix("Guide tool ").split(" ", 1)
            answer = tool(name, json.loads(arguments))
        elif text == "Make a Guide notebook":
            answer = tool("guide_notebook", {
                "name": "comparison",
                "files": ["results/counts_deseq2_R1881_vs_Vehicle.csv"],
            })
        elif text == "Draw the notebook figure":
            answer = tool("add_cell", {
                "file": "notebooks/comparison.qmd",
                "code": 'table <- guide_results[[1]]\n'
                        'plot(table$baseMean, table$log2FoldChange, xlab="Mean count", '
                        'ylab="Log2 fold change", col="#3778A7", pch=19)',
                "run": True,
            })
        else:
            answer = "Ready."
        hook("MessageDisplay", prompt_id=turn, message_id=f"reply-{turn}", index=0,
             delta=answer, final=True)
        hook("Stop", prompt_id=turn)
        os.write(1, "\r\n❯ ".encode())

    tty.setraw(0)
    hook("SessionStart", source="startup", model="claude-test")
    request("initialize", {"protocolVersion": "2025-06-18"})
    tools = {entry["name"]: entry for entry in request("tools/list")["tools"]}
    assert tools["guide_run"]["annotations"]["readOnlyHint"] is False
    assert "cores" in tools["guide_suggest"]["inputSchema"]["properties"]["changes"]["properties"]
    os.write(1, "❯ ".encode())
    if "--" in args[:-1]:
        prompt(option("--"))
    pending = b""
    while chunk := os.read(0, 4096):
        pending += chunk
        while b"\r" in pending:
            text, pending = pending.split(b"\r", 1)
            text = text.removeprefix(b"\x1b[200~").removesuffix(b"\x1b[201~").decode().strip()
            if text:
                prompt(text)
