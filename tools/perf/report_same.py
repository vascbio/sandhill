#!/usr/bin/python3 -I
"""Says whether two report pages hold the same words, numbers and tables.

    /usr/bin/python3 -I tools/perf/report_same.py BEFORE.html AFTER.html

Reads the text of each page's headings, paragraphs, list items and table
cells, in order. It leaves out what a report that places its saved
figures is meant to change: the folded code and its label, the note near
the top, and the names under the figures. Pictures are not compared
(single_cell_report.py checks those against the saved files).

Prints how many pieces of text and table cells each page has, and every
difference. Ends with 1 when they differ.
"""
import difflib
import sys
from html.parser import HTMLParser

SKIP = {"script", "style", "details", "figcaption", "pre", "nav", "head"}
BLOCKS = {"h1", "h2", "h3", "h4", "h5", "p", "li", "td", "th"}
VOID = {"img", "br", "hr", "meta", "link", "input", "col", "source", "wbr"}


class Words(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.out = []      # (kind, text)
        self.stack = []    # (tag, skipped)
        self.text = None
        self.kind = None

    def skipped(self):
        return any(skip for _, skip in self.stack)

    def handle_starttag(self, tag, attrs):
        if tag in VOID:
            return
        classes = dict(attrs).get("class") or ""
        skip = tag in SKIP or "callout" in classes.split() or any(
            c.startswith("callout-") for c in classes.split())
        self.stack.append((tag, skip))
        if tag in BLOCKS and not self.skipped():
            self.end_block()
            self.text, self.kind = [], tag

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        if tag == self.kind:
            self.end_block()
        while self.stack:
            if self.stack.pop()[0] == tag:
                break

    def handle_data(self, data):
        if self.text is not None and not self.skipped():
            self.text.append(data)

    def end_block(self):
        if self.text is not None:
            text = " ".join("".join(self.text).split())
            if text:
                self.out.append((self.kind, text))
        self.text = self.kind = None


def words(path):
    parser = Words()
    with open(path, encoding="utf-8") as f:
        parser.feed(f.read())
    parser.end_block()
    return parser.out


def main():
    before, after = words(sys.argv[1]), words(sys.argv[2])
    for name, got in (("before", before), ("after", after)):
        cells = sum(kind in ("td", "th") for kind, _ in got)
        print(f"{name}: {len(got) - cells} pieces of text, {cells} table cells")
    a = [f"{kind}: {text}" for kind, text in before]
    b = [f"{kind}: {text}" for kind, text in after]
    changed = [line for line in difflib.unified_diff(a, b, "before", "after", lineterm="", n=0)
               if not line.startswith(("---", "+++", "@@"))]
    if not changed:
        print("the same words, numbers and tables")
        return 0
    print(f"{len(changed)} lines differ:")
    for line in changed[:60]:
        print("  " + line[:300])
    return 1


if __name__ == "__main__":
    sys.exit(main())
