#!/usr/bin/python3 -I
"""Stands in for sandhilld so the app's messages can be timed.

Point the test app's SANDHILL_DAEMON at this file, with

    SANDHILL_PERF_REAL  the real sandhilld
    SANDHILL_PERF_TAP   a folder for the record

The app starts `sandhilld attach ...` and talks JSON lines over its input
and output. For `attach`, this starts the real one, passes every byte
through unchanged, and writes one line per message to
`<tap folder>/tap-<pid>.tsv`:

    epoch_ms  direction  id  what  bytes  answer_ms

direction is `>` (app to daemon) or `<`; what is the call's method, or
`response`, or the event's type; answer_ms is the time since the request
with that id. Any other command runs the real sandhilld in its place.
This adds a Python start (about 30 ms) to each connection, so use it
for the order and the waits between messages, not for the start's total.
"""
import os
import re
import subprocess
import sys
import threading
import time

REAL = os.environ["SANDHILL_PERF_REAL"]
# The app runs `sandhilld --socket PATH attach --start --confirm-exit`.
if "attach" not in sys.argv[1:]:
    os.execv(REAL, [REAL] + sys.argv[1:])

folder = os.environ["SANDHILL_PERF_TAP"]
log = open(os.path.join(folder, f"tap-{os.getpid()}.tsv"), "w", buffering=1)
lock = threading.Lock()
sent = {}
HEAD = 4096
ID = re.compile(rb'"id":(\d+)')
METHOD = re.compile(rb'"method":"([a-z_]+)"')
TYPE = re.compile(rb'"type":"([a-z_]+)"')
MSG = re.compile(rb'"msg_type":"([a-z_.]+)"')


def note(direction, line):
    now = time.time() * 1000
    head = line[:HEAD]
    found = ID.search(head)
    ident = found.group(1).decode() if found else ""
    answer = ""
    if direction == ">":
        found = METHOD.search(head)
        what = found.group(1).decode() if found else "?"
        sent[ident] = (now, what)
    else:
        found = TYPE.search(head)
        what = found.group(1).decode() if found else "?"
        if what == "response" and ident in sent:
            at, method = sent.pop(ident)
            answer = f"{now - at:.1f}"
            what = f"response:{method}"
        elif what == "event":
            found = MSG.search(head)
            what = "event:" + (found.group(1).decode() if found else "?")
            ident = ""
    with lock:
        log.write(f"{now:.1f}\t{direction}\t{ident}\t{what}\t{len(line)}\t{answer}\n")


child = subprocess.Popen([REAL] + sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
with lock:
    log.write(f"{time.time() * 1000:.1f}\t.\t\tattach started\t0\t\n")


def pump(source, sink, direction):
    for line in source:
        note(direction, line)
        try:
            sink.write(line)
            sink.flush()
        except (BrokenPipeError, ValueError):
            break
    try:
        sink.close()
    except (BrokenPipeError, ValueError):
        pass


up = threading.Thread(target=pump, args=(sys.stdin.buffer, child.stdin, ">"), daemon=True)
up.start()
pump(child.stdout, sys.stdout.buffer, "<")
sys.exit(child.wait())
