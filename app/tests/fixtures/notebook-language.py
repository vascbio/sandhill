"""A test attach relay that answers language calls without a kernel."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading

real = os.environ["SANDHILL_NOTEBOOK_TEST_DAEMON"]
root = Path(os.environ["SANDHILL_NOTEBOOK_TEST_ROOT"])
if "attach" not in sys.argv[1:]:
    os.execv(real, [real, *sys.argv[1:]])

child = subprocess.Popen([real, *sys.argv[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
lock = threading.Lock()


def send(data):
    with lock:
        sys.stdout.buffer.write(data)
        sys.stdout.buffer.flush()


def emit(**message):
    send((json.dumps(message) + "\n").encode())


def event(**message):
    emit(type="lsp_message", lsp="notebook-test", message=dict(jsonrpc="2.0", **message))


def publish(document):
    diagnostics = []
    for number, line in enumerate(document["text"].splitlines()):
        if not re.fullmatch(r"sample_\d\d", line):
            continue
        diagnostics.append(dict(message=f"Check {line}", severity=2, range={
            "start": dict(line=number, character=0),
            "end": dict(line=number, character=len(line)),
        }))
    event(method="textDocument/publishDiagnostics", params=dict(
        uri=document["uri"], version=document["version"], diagnostics=diagnostics,
    ))


def requests():
    with (root / "language.jsonl").open("a", buffering=1) as log, child.stdin:
        for line in sys.stdin.buffer:
            call = json.loads(line)
            method = call.get("method", "")
            if not method.startswith("lsp_"):
                child.stdin.write(line)
                child.stdin.flush()
                continue
            log.write(json.dumps(call) + "\n")
            response = dict(type="response", id=call["id"])
            if method == "lsp_start":
                if (root / "language-ready").exists():
                    emit(**response, result=dict(lsp="notebook-test", capabilities={}))
                else:
                    emit(**response, error="The test language server is unavailable")
            else:
                emit(**response, result={})
                message = call["params"].get("message", {})
                if message.get("method") == "textDocument/didOpen":
                    publish(message["params"]["textDocument"])
                elif message.get("method") == "textDocument/completion":
                    event(id=message["id"], result=[dict(label="sample_00_checked")])


threading.Thread(target=requests, daemon=True).start()
for line in child.stdout:
    send(line)
sys.exit(child.wait())
