# Lists every step (Nextflow process) a pinned nf-core pipeline can run, by
# its full name, by reading the release's source: the entry workflow in
# main.nf, each workflow it calls, what each includes and calls, all routes
# and all switches at once (docs/design/metro-map-plan.md, section 6).
#
# Run with: /usr/bin/python3 -I tools/metro-map/pin_steps.py SOURCE COMMIT [PIPELINE] > LIST
#
# SOURCE is the release unpacked (GitHub's tarball of the pinned commit),
# read as data and never run; COMMIT and PIPELINE (nf-core/rnaseq when
# left out) are written into the list. No condition
# is followed, so the list holds every name that can appear, some of which
# can't appear together; it is not what one run does.
import os
import re
import sys

SOURCE = os.path.abspath(sys.argv[1])
COMMIT = sys.argv[2]
PIPELINE = sys.argv[3] if len(sys.argv) > 3 else 'nf-core/rnaseq'

INCLUDE = re.compile(r"include\s*\{(.*?)\}\s*from\s*['\"]([^'\"]+)['\"]", re.S)
DEFINE = re.compile(r"\b(process|workflow)\s+([A-Za-z_][A-Za-z0-9_]*)?\s*\{")
CALL = re.compile(r"(?<![\w.$])([A-Z][A-Z0-9_]*)\s*\(")


def strip_comments(text):
    """The text without // and /* */ comments; strings are kept as they are."""
    out, i, n = [], 0, len(text)
    quote = None
    while i < n:
        c = text[i]
        if quote:
            out.append(c)
            if c == '\\' and i + 1 < n:
                out.append(text[i + 1])
                i += 2
                continue
            if text.startswith(quote, i):
                out.append(text[i + 1:i + len(quote)])
                i += len(quote)
                quote = None
                continue
            i += 1
            continue
        if text.startswith('"""', i) or text.startswith("'''", i):
            quote = text[i:i + 3]
            out.append(quote)
            i += 3
            continue
        if c in '"\'':
            quote = c
            out.append(c)
            i += 1
            continue
        if text.startswith('//', i):
            j = text.find('\n', i)
            i = n if j < 0 else j
            continue
        if text.startswith('/*', i):
            j = text.find('*/', i + 2)
            i = n if j < 0 else j + 2
            continue
        out.append(c)
        i += 1
    return ''.join(out)


def block(text, start):
    """The text between the brace at `start` and its match."""
    depth, i = 0, start
    while i < len(text):
        if text[i] == '{':
            depth += 1
        elif text[i] == '}':
            depth -= 1
            if depth == 0:
                return text[start + 1:i]
        i += 1
    raise SystemExit(f'unbalanced braces at {start}')


def resolve(base, path):
    if path.startswith('plugin/'):
        return None
    p = os.path.normpath(os.path.join(os.path.dirname(base), path))
    for cand in (p, p + '.nf', os.path.join(p, 'main.nf')):
        if os.path.isfile(cand):
            return cand
    raise SystemExit(f'{base}: no file for {path}')


_files = {}


def read(path):
    """A file's includes (name -> (original name, file)) and definitions
    (name -> (kind, body))."""
    if path in _files:
        return _files[path]
    text = strip_comments(open(path, encoding='utf-8').read())
    includes = {}
    for m in INCLUDE.finditer(text):
        target = resolve(path, m.group(2))
        if target is None:
            continue
        for part in re.split(r'[;\n]', m.group(1)):
            part = part.strip()
            if not part:
                continue
            words = part.split()
            name, alias = words[0], words[2] if len(words) == 3 and words[1] == 'as' else words[0]
            includes[alias] = (name, target)
    defs = {}
    for m in DEFINE.finditer(text):
        kind, name = m.group(1), m.group(2) or ''
        body = block(text, m.end() - 1)
        defs[name] = (kind, body)
    _files[path] = (includes, defs)
    return _files[path]


def kind_of(path, name):
    _, defs = read(path)
    if name not in defs:
        raise SystemExit(f'{path}: {name} is not defined there')
    return defs[name]


def walk(path, name, prefix, out, seen_stack):
    """Every process the workflow `name` of `path` can call, under `prefix`."""
    includes, defs = read(path)
    _, body = defs[name]
    for m in CALL.finditer(body):
        alias = m.group(1)
        if alias in includes:
            original, target = includes[alias]
            where, what = target, original
        elif alias in defs and alias != name:
            where, what = path, alias
        else:
            continue
        kind, _ = kind_of(where, what)
        full = f'{prefix}{alias}'
        if kind == 'process':
            out.add(full)
        else:
            key = (where, what)
            if key in seen_stack:
                raise SystemExit(f'a workflow calls itself: {full}')
            walk(where, what, full + ':', out, seen_stack | {key})


def main():
    out = set()
    walk(os.path.join(SOURCE, 'main.nf'), '', '', out, frozenset())
    names = sorted(out)
    print(f'# Every step {PIPELINE} can run at commit {COMMIT}, by its full name,')
    print('# read from the release\'s source by tools/metro-map/pin_steps.py (all routes and')
    print('# switches at once: some of these can\'t happen together). Not a run.')
    print(f'# {len(names)} steps.')
    for n in names:
        print(n)


main()
