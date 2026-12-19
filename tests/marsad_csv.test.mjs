import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { compile, runModule } from "../wasm/build.mjs";

const source = await readFile(new URL("../apps/lib/marsad_csv.burhan", import.meta.url), "utf8");
const compiled = await WebAssembly.compile(await compile(await readFile(new URL("../wasm/compiler.wasm", import.meta.url)), source + `
اجعل خرج_جدول = مر_اقرأ_جدول(اقرأ_الكل())
اطبع_سطر طول(خرج_جدول)
لكل صف_جدول في خرج_جدول
    اطبع_سطر طول(صف_جدول)
    لكل خلية_جدول في صف_جدول
        اطبع طول(خلية_جدول)، ":"
        اطبع_سطر خلية_جدول
    نهاية
نهاية
`));

function decode(wire) {
  const chars = Array.from(wire);
  let p = 0;
  function count(delimiter) {
    let n = "";
    while (p < chars.length && chars[p] !== delimiter) n += chars[p++];
    assert.equal(chars[p++], delimiter);
    assert.match(n, /^\d+$/);
    return Number(n);
  }
  const rows = [];
  for (let i = count("\n"); i > 0; --i) {
    const row = [];
    for (let j = count("\n"); j > 0; --j) {
      const n = count(":");
      row.push(chars.slice(p, p += n).join(""));
      assert.equal(chars[p++], "\n");
    }
    rows.push(row);
  }
  assert.equal(p, chars.length);
  return rows;
}

const samples = [
  "أ".repeat(130000),
  "", "\ufeff", "\ufeffاسم,قيمة\r\nأ,1\r\n", "أ,ب,\n", ",,\r\n", ",,",
  "\n", "س\n\nص\n", "\r\n\r\n", '""\n', '""""', '"""أ"""',
  'اسم,"ملاحظة, أولى",قيمة\r\n"س🌙","سطر\r\nثانٍ ""مقتبس""",١٢',
  '"سط\rر","x\ny"\n', '"\ufeff",\ufeff\n', "  أ  ,\tب ", "\ufeff\ufeffأ",
  ", ".repeat(31), "أ\n".repeat(2000),
];

// Deterministic, quote every generated field, mixing Unicode and newlines.
const alphabet = ["أ", "🌙", "\r", "\n", '"', "\u2001", ",", "ب", "1", "\ufeff"];
const quote = field => '"' + field.replaceAll('"', '""') + '"';
let state = 0x42;
const random = bound => ((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) >>> 12) % bound;
for (let i = 0; i < 32; ++i) {
  const sep = random(2) ? "\n" : "\r\n";
  const rows = Array.from({ length: random(6) + 1 }, () =>
    Array.from({ length: random(6) + 1 }, () =>
      quote(Array.from({ length: random(18) }, () => alphabet[random(alphabet.length)]).join(""))).join(","),
  );
  samples.push(rows.join(sep) + (random(2) ? sep : ""));
}

// Python CSV dialect: comma, quote ", doubled quotes, no skipped spaces,
// strict, newline="" (preserve embedded CRLF). Normalize only the oracle's
// representation of an empty physical record (Python [] vs RFC one field).
const pythonPath = process.env.PYTHON || "python3";
test("Marsad CSV agrees with the independent CPython oracle on 52 cases", {
  skip: spawnSync(pythonPath, ["--version"], { stdio: "ignore" }).status !== 0,
}, async () => {
const python = spawnSync(pythonPath, ["-c", `
import csv, io, json, sys
samples = json.load(sys.stdin)
json.dump([[row or [""] for row in csv.reader(io.StringIO(s.removeprefix("\\ufeff"), newline=""),
    delimiter=",", quotechar='"', doublequote=True, strict=True)] for s in samples],
    sys.stdout, ensure_ascii=False)
`], { input: JSON.stringify(samples), encoding: "utf8" });
assert.equal(python.status, 0, python.stderr);
const expected = JSON.parse(python.stdout);
for (const [i, sample] of samples.entries()) {
  assert.deepEqual(decode(await runModule(compiled, sample)), expected[i], `valid fixture ${i}`);
}

});

const bad = [
  ['a"b', /السجل 1، الحقل 1، السطر 1، العمود 2.*اقتباس/],
  ['"أ"x', /السجل 1، الحقل 1، السطر 1، العمود 4.*فاصلة/],
  ['خط,أ\r\nخ,"س\r\nغير مغلق', /السجل 2، الحقل 2، السطر 2، العمود 3.*غير مغلق/],
  ['ق,أ\rب', /السجل 1، الحقل 2، السطر 1، العمود 4.*CR منفرد/],
  ['"أ\r\nب"x', /السجل 1، الحقل 1، السطر 2، العمود 3.*فاصلة/],
  [",".repeat(32), /الحقل 33.*32/],
  ["أ\n".repeat(2001), /السجل 2001.*2000/],
  ["أ".repeat(130001), /130000/],
];
test("Marsad CSV rejects malformed records with precise Arabic diagnostics", async () => {
  for (const [sample, error] of bad) await assert.rejects(runModule(compiled, sample), error);
});
