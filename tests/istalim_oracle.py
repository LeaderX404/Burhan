"""Generate fixed-seed CSV workloads and reference rows using SQLite, not Burhan."""
import csv
import io
import json
import random
import sqlite3
import sys

HEADER = ["القناة", "الكمية", "الحالة"]
DIGITS = [
    str.maketrans("0123456789", "٠١٢٣٤٥٦٧٨٩"),
    str.maketrans("0123456789", "۰۱۲۳۴۵۶۷۸۹"),
]


def fixture(rows, total, where=None, eol="\n", mark=False, omit_final=False):
    with sqlite3.connect(":memory:") as db:
        db.execute("CREATE TABLE input (label TEXT, quantity INTEGER, state TEXT)")
        db.executemany("INSERT INTO input VALUES (?,?,?)", rows)
        query = "SELECT label, count(*)" + (", sum(quantity)" if total else "") + " FROM input"
        args = []
        if where is not None:
            query += " WHERE state = ?"
            args = [where]
        query += " GROUP BY label COLLATE BINARY ORDER BY min(rowid)"
        expected = [[HEADER[0], "السجلات", *(["المجموع"] if total else [])]]
        expected += [[str(value) for value in row] for row in db.execute(query, args)]

    instruction = ["اجمع", HEADER[1], "حسب", HEADER[0]] if total else ["عد", "حسب", HEADER[0]]
    if where is not None:
        instruction += ["حيث", HEADER[2], where]
    buff = io.StringIO(newline="")
    w = csv.writer(buff, lineterminator=eol)
    w.writerow(instruction)
    if mark:
        buff.write("\ufeff")
    w.writerow(HEADER)
    for i, (label, quantity, state) in enumerate(rows):
        w.writerow([label, str(quantity).translate(DIGITS[i % 2]) if i % 3 else str(quantity), state])
    value = buff.getvalue()
    if omit_final:
        value = value[:-len(eol)]
    return {"input":value, "expected":expected}


def make():
    rng = random.Random(42)
    labels = ["", "قناة", "قناة ", "🧪", "نقطة,أ", 'طلب "خاص"', "فرع\nآخر", "ﭐ"]
    states = ["تم", "انتظار", "معًا,اليوم", ""]
    collection = []
    for i in range(15):
        rows = [(rng.choice(labels), rng.randint(-999, 1200), rng.choice(states))
                for _ in range(15 + i * 3)]
        collection.append(fixture(rows, i % 3 != 0, (states + [None, "غائب"])[i % 6],
                                  "\r\n" if i % 2 else "\n", i % 4 == 0, i % 5 == 0))
    collection += [
        fixture([], True),
        fixture([("حد+", 9223372036854775807, ""), ("حد-", -9223372036854775808, "")], True),
        fixture([(f"منطقة {i % 31}", 4 * i - 180, "تم" if i % 5 else "انتظار")
                 for i in range(1999)], True, "تم"),
    ]
    return collection

if len(sys.argv) == 1:
    print(json.dumps(make(), ensure_ascii=False))
elif sys.argv[1:] == ["decode"]:
    values = json.load(sys.stdin)
    print(json.dumps([list(csv.reader(io.StringIO(text, newline=""), strict=True))
                      for text in values], ensure_ascii=False))
else:
    raise SystemExit(2)
