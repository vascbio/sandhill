#!/usr/bin/python3 -I
"""Times the Bulk RNA-seq steps' R work through a test sandhilld.

    /usr/bin/python3 -I tools/perf/bulk_steps.py SOCKET KERNEL COUNTS SAMPLES GENE FACTOR HIGHER LOWER [ROUNDS]

COUNTS is a count table (genes in rows, the GENE column naming them) and
SAMPLES a sample sheet whose `sample` column names the count columns and
whose FACTOR column holds HIGHER and LOWER. The requests are the ones the
app sends (`quick_run`): load, quality, the quality plots, differential
(DESeq2) and its plots. Round 1 is a new R session (packages not yet
loaded); later rounds repeat in the same session. Prints milliseconds.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def main():
    sock, kernel, counts, samples_file, gene, factor, higher, lower = sys.argv[1:9]
    rounds = int(sys.argv[9]) if len(sys.argv) > 9 else 3
    d = Daemon(sock)
    folder, ms, _ = d.call("quick_start", {"tables": [counts, samples_file]})
    print(f"quick_start {ms:.0f}")
    info, ms, _ = d.call("start_session", {"kernel": kernel, "cwd": folder, "project": folder})
    print(f"start_session {ms:.0f}")
    session = info["id"]

    def run(label, request):
        try:
            result, ms, size = d.call(
                "quick_run", {"session": session, "project": folder, "request": request})
        except RuntimeError as err:
            print(f"  {label}: FAILED {str(err)[:300]}")
            return None
        print(f"  {label}: {ms:.0f} ms")
        return result

    for round_ in range(1, rounds + 1):
        print(f"round {round_}" + (" (new R session)" if round_ == 1 else " (same session)"))
        run("load counts", {"action": "load", "file": os.path.basename(counts), "name": "counts"})
        run("load samples", {"action": "load", "file": os.path.basename(samples_file), "name": "samples"})
        got = run("factors", {"action": "factors", "table": "samples", "key": "sample"})
        factors = got["factors"]
        chosen = next(f for f in factors if f["name"] == factor)
        names = [a[0] for a in chosen["assignments"]]
        plot = {"samples": names, "gene": gene, "values": "counts",
                "groups": chosen["assignments"], "group_levels": chosen["levels"],
                "group_name": factor}
        run("quality checks", {"action": "quality", "table": "counts", "settings": {"samples": names, "gene": gene}})
        for p in ("library_sizes", "count_distribution", "pca", "correlation"):
            run(f"plot {p}", {"action": "plot", "plot": p, "table": "counts", "settings": plot})
        settings = {
            "method": "deseq2",
            "design": {"formula": f"~ {factor}", "factors": factors},
            "batch": {"mode": "none"},
            "gene": gene,
            "samples": names,
            "cutoffs": {"padj": 0.05, "lfc": 1.0},
            "outputs": [{
                "name": "changed",
                "comparison": {"higher": higher, "lower": lower},
                "contrast": {"kind": "levels", "factor": factor, "higher": higher, "lower": lower},
            }],
            "normalized": "changed_normalized",
            "directory": "results",
        }
        run("differential (DESeq2)", {"action": "differential", "table": "counts", "settings": settings})
        shrunk = dict(settings, shrink=True)
        run("differential (DESeq2, apeglm shrink)", {"action": "differential", "table": "counts", "settings": shrunk})
        for p in ("volcano", "ma"):
            run(f"plot {p}", {"action": "plot", "plot": p, "table": "changed", "settings": {
                "gene": gene, "fc": "log2FoldChange", "padj": "padj", "mean": "baseMean",
                "comparison": {"higher": higher, "lower": lower},
                "cutoffs": {"padj": 0.05, "lfc": 1.0}}})
        run("plot results_heatmap", {"action": "plot", "plot": "results_heatmap", "table": "changed", "settings": {
            "gene": gene, "fc": "log2FoldChange", "padj": "padj", "samples": names,
            "expression_table": "changed_normalized", "values": "logged",
            "groups": chosen["assignments"], "group_levels": chosen["levels"], "group_name": factor,
            "comparison": {"higher": higher, "lower": lower},
            "cutoffs": {"padj": 0.05, "lfc": 1.0}}})
    d.call("shutdown", {"session": session})


if __name__ == "__main__":
    main()
