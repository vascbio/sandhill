"""Receive the same startup arguments and tool handshake as Claude Code or Codex."""
import json
import os
import pathlib
import subprocess
import sys

if "--help" in sys.argv:
    print("--append-system-prompt --mcp-config app-server")
    sys.exit()

args = sys.argv[1:]
if "--mcp-config" in args:
    tool = json.loads(args[args.index("--mcp-config") + 1])["mcpServers"]["sandhill"]
    conversation = args[args.index("--append-system-prompt") + 1]
else:
    overrides = dict(arg.split("=", 1) for arg in args if "=" in arg)
    tool = {key: json.loads(overrides["mcp_servers.sandhill." + key])
            for key in ("command", "args")}
    for line in sys.stdin:
        request = json.loads(line)
        if request.get("method") == "thread/start":
            conversation = request["params"]["developerInstructions"]
            break
        if "id" in request:
            print(json.dumps({"id": request["id"], "result": {}}), flush=True)

hello = {"jsonrpc": "2.0", "method": "initialize", "id": 1, "params": {}}
reply = subprocess.run([tool["command"], *tool["args"]], input=json.dumps(hello) + "\n",
                       text=True, capture_output=True, check=True, timeout=10)
instructions = json.loads(reply.stdout)["result"]["instructions"]
target = pathlib.Path(os.environ["SANDHILL_TERMINAL"]) / "received.json"
part = target.with_suffix(".part")
part.write_text(json.dumps([conversation, instructions]))
part.replace(target)
