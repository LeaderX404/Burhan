"""Independently calculate earliest/latest timing by enumerating whole paths."""
import csv
from graphlib import TopologicalSorter
import io
import json
import random

HEADER = ["المهمة", "المدة", "بعد"]
digits = str.maketrans("0123456789", "٠١٢٣٤٥٦٧٨٩")


def fixture(rows, crlf=False, no_final=False, reference=None):
    eol = "\r\n" if crlf else "\n"
    b = io.StringIO(newline="")
    writer = csv.writer(b, lineterminator=eol)
    writer.writerow(HEADER)
    for i, (name, duration, deps) in enumerate(rows):
        writer.writerow((name, str(duration).translate(digits) if i % 3 else duration, ";".join(deps)))
    data = b.getvalue()
    if no_final:
        data = data[:-len(eol)]
    ref = reference
    if ref is None:
        previous = {n: p for n, _, p in rows}
        durations = {n: d for n, d, _ in rows}
        assert set(TopologicalSorter(previous).static_order()) == set(previous)
        following = {n: [m for m, p in previous.items() if n in p] for n in previous}

        def paths(node, edges):
            if not edges[node]:
                return [(node,)]
            return [(node, *suffix) for m in edges[node] for suffix in paths(m, edges)]

        full = [(sum(durations[n] for n in path), path) for n, p in previous.items()
                if not p for path in paths(n, following)]
        horizon = max(d for d, _ in full)
        table = []
        for n, d, _ in rows:
            finish = max(sum(durations[m] for m in path) for path in paths(n, previous))
            remaining = max(sum(durations[m] for m in path) for path in paths(n, following))
            table.append([n, finish - d, finish, horizon - remaining - (finish - d)])
        ref = {"horizon":horizon, "paths":[p for d, p in full if d == horizon], "table":table}
    return {"input":data, **ref}


rng = random.Random(1195)
case_group = [
    [("أ", 0, ()), ("ب", 0, ("أ",)), ("ج", 0, ())],
    [("نهاية", 1, ("مهمة ب", "مهمة أ")), ("مهمة أ", 5, ()), ("مهمة ب", 5, ())],
    [("منفرد", 1000000000, ())],
]
for k in range(20):
    names = [f"مهمة {c} 🧪" for c in range(1, 4 + k % 6)]
    rows = [(name, rng.randrange(0, 21),
             tuple(x for x in names[:i] if rng.random() < .45)) for i, name in enumerate(names)]
    rng.shuffle(rows)
    case_group.append(rows)
outputs = [fixture(rows, i % 2 == 1, i % 3 == 1) for i, rows in enumerate(case_group)]

# Closed-form oracle: a long chain with reverse-ordered CSV rows tests stack
# independence and graph sizing, without making the small-graph oracle recursive here.
N = 1500
name = lambda a: f"مهمة {a}"
large = [(name(i), 1, (name(i-1),) if i else ()) for i in reversed(range(N))]
outputs.append(fixture(large, reference={
    "horizon":N, "paths":[[name(i) for i in range(N)]],
    "table":[[name(i), i, i+1, 0] for i in reversed(range(N))],
}))
print(json.dumps(outputs, ensure_ascii=False))
