#!/usr/bin/python3 -I
"""Times the data explorer's reads of a table through a test sandhilld.

    /usr/bin/python3 -I tools/perf/tables.py SOCKET CWD COUNTS_TSV

Loads COUNTS_TSV (genes in rows) into an R session as `counts`, and as
`long` with one row per gene and sample, then times what the explorer
asks for: a page of rows, a page far down, a sorted page, a searched
page, and the column summaries. Ten calls each; prints the median.
"""
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def main():
    sock, cwd, counts = sys.argv[1:4]
    d = Daemon(sock)
    info, _, _ = d.call("start_session", {"kernel": "ark", "cwd": cwd})
    s = info["id"]
    d.call("subscribe", {"session": s})
    r = d.run(s, f'''counts <- read.delim({counts!r}, check.names = FALSE)
long <- data.frame(gene = rep(counts[[1]], times = ncol(counts) - 1L),
                   sample = rep(names(counts)[-1], each = nrow(counts)),
                   count = unlist(counts[-1], use.names = FALSE))
cat(nrow(counts), ncol(counts), nrow(long), ncol(long))''')
    print("rows and columns (counts, long):", r["text"], f"; loaded in {r['end_ms']:.0f} ms")
    for table, rows in (("counts", 39376), ("long", 315008)):
        base = {"session": s, "path": [table]}
        cases = [
            ("first page (200 rows)", {"offset": 0, "limit": 200}),
            ("a page far down", {"offset": rows - 400, "limit": 200}),
            ("the explorer's page (160 + 80 rows)", {"offset": 1000, "limit": 240}),
            ("sorted by a number column", {"offset": 0, "limit": 200, "sort": [{"column": 2, "descending": True}]}),
            ("search for 'GSM1275866' or a gene id", {"offset": 0, "limit": 200, "search": "7157"}),
        ]
        for label, extra in cases:
            times, size = [], 0
            for _ in range(10):
                try:
                    _, ms, size = d.call("table_rows", dict(base, **extra))
                except RuntimeError as err:
                    print(f"  {table}: {label}: FAILED {str(err)[:200]}")
                    break
                times.append(ms)
            if times:
                print(f"  {table}: {label}: median {statistics.median(times):.0f} ms "
                      f"(fastest {min(times):.0f}, slowest {max(times):.0f}); answer {size} bytes")
        times = []
        for _ in range(5):
            try:
                _, ms, size = d.call("table_summary", dict(base, column_offset=0, column_limit=40))
            except RuntimeError as err:
                print(f"  {table}: summaries: FAILED {str(err)[:200]}")
                break
            times.append(ms)
        if times:
            print(f"  {table}: column summaries: median {statistics.median(times):.0f} ms; answer {size} bytes")
    d.call("shutdown", {"session": s})


if __name__ == "__main__":
    main()
