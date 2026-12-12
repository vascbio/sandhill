"""A small client for a test sandhilld's socket, for the timing scripts.

One JSON line per call ({"id", "method", "params"}); answers come back as
{"type": "response", "id", "result" | "error"}, and a subscribed session's
events as {"type": "event", ...} lines in between.
"""
import json
import socket
import time


class Daemon:
    def __init__(self, sock_path):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(sock_path)
        # Buffered reading: an unbuffered readline asks the system for one
        # byte at a time, which made 5 MB of output look 4 s slow.
        self.r = s.makefile("rb")
        self.w = s.makefile("wb", buffering=0)
        self.next_id = 0
        self.events = []  # (arrival time, message), kept until read

    def call(self, method, params=None):
        """Returns (result, milliseconds, answer bytes)."""
        self.next_id += 1
        msg = {"id": self.next_id, "method": method}
        if params is not None:
            msg["params"] = params
        t = time.monotonic()
        self.w.write((json.dumps(msg) + "\n").encode())
        while True:
            line = self.r.readline()
            if not line:
                raise RuntimeError("the daemon closed the connection")
            got = json.loads(line)
            if got.get("type") == "response" and got.get("id") == self.next_id:
                ms = (time.monotonic() - t) * 1000
                if "error" in got:
                    raise RuntimeError(f"{method}: {got['error']}")
                return got.get("result"), ms, len(line)
            self.events.append((time.monotonic(), got, len(line)))

    def run(self, session, code, quiet=False):
        """Runs code and waits for it to finish.

        Returns a dict: ms to the first output, ms to the end, the number of
        events and their bytes on the wire, and the text printed.
        """
        self.events.clear()
        t = time.monotonic()
        params = {"session": session, "code": code}
        if quiet:
            params["quiet"] = True
        started, _, _ = self.call("execute", params)
        run = started["run"]
        first, count, size, text = None, 0, 0, []
        while True:
            while self.events:
                at, got, n = self.events.pop(0)
                ev = got.get("event", got)
                if ev.get("run") != run:
                    continue
                count += 1
                size += n
                kind = ev.get("msg_type")
                if kind in ("stream", "execute_result", "display_data", "error"):
                    if first is None:
                        first = (at - t) * 1000
                    c = ev.get("content", {})
                    text.append(c.get("text") or str(c.get("data", {}).get("text/plain", "")) or str(c.get("evalue", "")))
                if kind == "sandhill.run_finished":
                    return {
                        "first_ms": first,
                        "end_ms": (at - t) * 1000,
                        "events": count,
                        "bytes": size,
                        "text": "".join(text),
                    }
            line = self.r.readline()
            if not line:
                raise RuntimeError("the daemon closed the connection")
            self.events.append((time.monotonic(), json.loads(line), len(line)))
