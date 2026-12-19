import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { compile, runModule } from "../wasm/build.mjs";
import { linkProjectFile } from "../tools/source-linker.mjs";

const source = await linkProjectFile(new URL("../apps/kashaf.burhan", import.meta.url));
const input = await readFile(new URL("../examples/data/kashaf.txt", import.meta.url), "utf8");
const expected = await readFile(new URL("../examples/data/kashaf.expected.txt", import.meta.url), "utf8");
const wasm = await compile(await readFile(new URL("../wasm/compiler.wasm", import.meta.url)), source);

test("Kashaf explicitly selects Arabic matching behavior and refuses malformed corpora", async () => {
  assert.equal(await runModule(wasm, input), expected);
  const cases = ["دقيق", "مبسّط"];
  const docs = "أ\tبُرهان\nب\tبرهان\nج\tبـرهان\n";
  assert.match(await runModule(wasm, cases[0] + " برهان\n" + docs), /^المطابقات: 1\n1\. «ب»/u);
  assert.match(await runModule(wasm, cases[1] + " برهان\n" + docs), /^المطابقات: 3\n1\. «أ»/u);
  assert.match(await runModule(wasm, "مبسّط أمل\nأ\tامل\nب\tأَمَل\nج\tأمل\n"), /^المطابقات: 1\n1\. «ب»/u);
  await assert.rejects(runModule(wasm, "برهان\nأ\tبرهان\n"), /دقيق.*مبسّط/u);
  await assert.rejects(runModule(wasm, "دقيق برهان\nأ\tبرهان\nأ\tبرهان\n"), /مكرر/u);
  await assert.rejects(runModule(wasm, "دقيق برهان\nأ برهان\n"), /TAB/u);
});

const python = process.env.PYTHON || "python3";
test("Independent Python oracle agrees with Arabic rank and top-ten limit",
  {skip: spawnSync(python, ["--version"], { stdio: "ignore" }).status !== 0}, async () => {
    const docs = Array.from({ length: 64 }, (_, i) => {
      const words = ["مرجع"];
      words.push(...Array(i % 6).fill(i % 2 ? "بُرهان" : "برهان"));
      words.push(...Array((i * 3) % 7).fill("لغة"));
      return [`وث-${String(i).padStart(2, "0")}`, words.join(" ")];
    }).reverse(); // Input order is intentionally not ranking order.
    const query = "برهان لغة برهان";
    const fixture = ["مبسّط " + query, ...docs.map(([id, body]) => id + "\t" + body)].join("\n") + "\n";
    const report = await runModule(wasm, fixture);
    const oracle = spawnSync(python, ["-c", `
from collections import Counter
import json, sys
d = json.load(sys.stdin)
table = str.maketrans("", "", "ًٌٍَُِّْٰـ")
terms = list(dict.fromkeys(d["query"].translate(table).split()))
counts = [(key, Counter(body.translate(table).split())) for key, body in d["docs"]]
n = len(counts)
weights = {term: 1000 * (n - sum(c[term] > 0 for key, c in counts) + 1) // n for term in terms}
hits = sorted(((key, sum(min(c[term], 4) * weights[term] for term in terms))
               for key, c in counts if all(c[term] for term in terms)), key=lambda pair: (-pair[1], pair[0]))
json.dump([len(hits), hits[:10]], sys.stdout, ensure_ascii=False)
`], {input: JSON.stringify({docs, query}), encoding:"utf8"});
    assert.equal(oracle.status, 0, oracle.stderr);
    const [n, result] = JSON.parse(oracle.stdout);
    assert.match(report, new RegExp(`^المطابقات: ${n}\\n`, "u"));
    assert.deepEqual([...report.matchAll(/^[0-9]+\. «([^»]+)» \| الدرجة: ([0-9]+)/gmu)].map(m => [m[1], Number(m[2])]), result);
  },
);

const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
test("Kashaf report matches byte-for-byte in native RISC-V and WASM",
  { skip: spawnSync(qemu, ["--version"], { stdio: "ignore", timeout: 4000 }).status !== 0 }, async t => {
    const dir = await mkdtemp(join(tmpdir(), "kashaf-rv-"));
    t.after(() => rm(dir, { recursive:true, force:true }));
    const seed = fileURLToPath(new URL("../riscv/compiler.riscv", import.meta.url));
    const native = spawnSync(qemu, [seed], { input: source, timeout: 90000 });
    assert.equal(native.status, 0, native.stderr?.toString("utf8"));
    const elf = join(dir, "kashaf.riscv");
    await writeFile(elf, native.stdout, { mode: 0o700 });
    const result = spawnSync(qemu, [elf], { input, encoding: "utf8", timeout: 90000 });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, expected);
  },
);
