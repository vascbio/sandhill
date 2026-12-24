"""Stand-ins for `ty server` and `ruff server`, by the name they run under.

ty offers NAME_checked for a name being completed, says what a name is where
the pointer rests, and knows the arguments of every call. ruff finds a problem
in each `undefined_gene`. What they were asked goes to NAME.jsonl beside them.
"""

import json
from pathlib import Path
import re
import sys

name = Path(sys.argv[0]).stem
log = Path(sys.argv[0]).with_suffix(".jsonl").open("a", buffering=1)
documents = {}


def send(**message):
    data = json.dumps(dict(jsonrpc="2.0", **message)).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(data) + data)
    sys.stdout.buffer.flush()


def receive():
    length = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            sys.exit()
        if not line.strip():
            break
        field, _, value = line.decode().partition(":")
        if field.lower() == "content-length":
            length = int(value)
    return json.loads(sys.stdin.buffer.read(length))


def span(line, start, end):
    return {
        "start": dict(line=line, character=start),
        "end": dict(line=line, character=end),
    }


def problems(uri, version):
    found = [
        dict(
            range=span(row, word.start(), word.end()),
            severity=2,
            message="Undefined name in Python",
        )
        for row, line in enumerate(documents[uri].split("\n"))
        for word in re.finditer("undefined_gene", line)
    ]
    send(
        method="textDocument/publishDiagnostics",
        params=dict(uri=uri, version=version, diagnostics=found),
    )


def answer(method, params):
    line = documents[params["textDocument"]["uri"]].split("\n")[
        params["position"]["line"]
    ]
    at, row = params["position"]["character"], params["position"]["line"]
    if method == "textDocument/completion":
        start = re.search(r"\w*$", line[:at]).start()
        checked = line[start:at] + "_checked"
        edit = dict(range=span(row, start, at), newText=checked)
        return [dict(label=checked, kind=6, textEdit=edit)]
    if method == "textDocument/hover":
        words = re.finditer(r"\w+", line)
        word = next((w[0] for w in words if w.start() <= at <= w.end()), None)
        return word and dict(contents=dict(kind="markdown", value=f"{word} is made up"))
    if method == "textDocument/signatureHelp":
        parameters = [dict(label="gene"), dict(label="depth")]
        label = "made_up(gene, depth)"
        return dict(
            signatures=[dict(label=label, parameters=parameters)],
            activeSignature=0,
            activeParameter=line[:at].rpartition("(")[2].count(","),
        )
    return None


while True:
    message = receive()
    method, params = message.get("method", ""), message.get("params", {})
    log.write(json.dumps(message) + "\n")
    if method == "initialize":
        send(id=message["id"], result=dict(capabilities={}))
    elif method in ("textDocument/didOpen", "textDocument/didChange"):
        document = params["textDocument"]
        changes = params.get("contentChanges", [document])
        documents[document["uri"]] = changes[-1]["text"]
        if name == "ruff":
            problems(document["uri"], document["version"])
    elif method == "exit":
        break
    elif "id" in message:
        send(id=message["id"], result=answer(method, params) if name == "ty" else None)
