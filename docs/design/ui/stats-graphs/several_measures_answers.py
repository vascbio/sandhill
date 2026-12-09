"""Known answers for several measures in one table (docs/design/stats-graphs-plan.md, Q1129-Q1132), written before the engine does it.

Writes tests/fixtures/stats-several-measures.json from two tables worked out
here, in Python, with build.py's own blocked ANOVA and Dunnett's test (an
exact integral by Simpson's rule), independently of the engine (stats.R):

- the approved drawing's table (phase1b.py: IL-6, TNF and IL-1β in the
  medium of THP-1 cells, a human monocyte line, given vehicle, LPS, or LPS
  with dexamethasone, in four experiments; made up), compared as ratios inside
  each experiment, each group with Vehicle, then Holm's across the 6
  comparisons shown, as the drawing shows them;
- a table of ten measures made the same way (made up, seed 11), whose 20
  comparisons are adjusted with Benjamini and Hochberg's instead, as from ten
  measures.

Run it with a plain interpreter: /usr/bin/python3 -I several_measures_answers.py
"""

import importlib.util
import json
import math
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_phase1b', os.path.join(HERE, 'phase1b.py'))
p1b = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(p1b)
b = p1b.b
OUT = os.path.normpath(os.path.join(HERE, '..', '..', '..', '..', 'tests', 'fixtures', 'stats-several-measures.json'))


def holm(ps):
    return p1b.holm(ps)


def bh(ps):
    n = len(ps)
    order = sorted(range(n), key=lambda i: ps[i], reverse=True)
    out, running = [0.0] * n, 1.0
    for rank, i in enumerate(order):
        running = min(running, ps[i] * n / (n - rank))
        out[i] = running
    return out


def case(cid, what, measures, groups, exps, data, adjust):
    rows = []
    for e, exp in enumerate(exps):
        for g_ix, g in enumerate(groups):
            rows.append([exp, g] + [data[m][e][g_ix] for m in measures])
    res = {m: b.blocked(data[m], math.log2) for m in measures}
    within = [c[3] for m in measures for c in res[m]['cmp']]
    across = adjust(within)
    answers = []
    i = 0
    for m in measures:
        for g, (d, lo, hi, p) in zip(groups[1:], res[m]['cmp']):
            answers.append({'measure': m, 'comparison': f'{g} - {groups[0]}', 'ratio': 2 ** d, 'ci_low': 2 ** lo, 'ci_high': 2 ** hi,
                            'p_adjusted': p, 'p_across': across[i]})
            i += 1
    return {
        'id': cid,
        'what': what,
        'columns': ['Experiment', 'Group'] + measures,
        'rows': rows,
        'design': {'group_column': 'Group', 'block_column': 'Experiment', 'measures': measures, 'groups': groups,
                   'control': groups[0], 'one_row_is': 'experiment', 'compare_as': 'ratios'},
        'across': 'holm' if adjust is holm else 'benjamini_hochberg',
        'overall_f': {m: res[m]['F'] for m in measures},
        'answers': answers,
    }


def ten():
    r = random.Random(11)
    measures = [f'M{i}' for i in range(1, 11)]
    groups = ['Vehicle', 'A', 'B']
    data = {}
    for k, m in enumerate(measures):
        base = (10.0, 10.0 * (1 + k * 0.6), 10.0 * (1 + (k % 3) * 0.3))
        rows = []
        for _ in range(4):
            day = math.exp(r.gauss(0, .3))
            rows.append([round(v * day * math.exp(r.gauss(0, .3)), 1) for v in base])
        data[m] = rows
    return measures, groups, data


def main():
    m10, g10, d10 = ten()
    doc = {
        'about': ('Known answers for several measures in one table (statistics phase 1, Q1129-Q1132), written on 2026-12-09 before the engine '
                  'does it, by docs/design/ui/stats-graphs/several_measures_answers.py: each measure compared as ratios (log2) inside each '
                  'experiment, each group with the first, by the blocked ANOVA and Dunnett\'s test of build.py (Simpson\'s rule, so p to about '
                  '1e-4 and the intervals to about 1e-3), then adjusted across every comparison shown: Holm\'s for fewer than ten measures, '
                  'Benjamini and Hochberg\'s from ten. The data is made up; the first table is the approved drawing\'s (p1b-measures-results).'),
        'cases': [
            case('cytokines-holm', 'three measures, Holm\'s across them (the drawing)', p1b.MEASURES, p1b.GROUPS, p1b.EXPS, p1b.DATA, holm),
            case('ten-measures-bh', 'ten measures, Benjamini and Hochberg\'s across them', m10, g10, [f'Exp {i}' for i in range(1, 5)], d10, bh),
        ],
    }
    with open(OUT, 'w', encoding='utf-8') as f:
        json.dump(doc, f, indent=1, ensure_ascii=False)
        f.write('\n')
    print('wrote', OUT)


if __name__ == '__main__':
    main()
