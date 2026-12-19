import assert from "node:assert/strict";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { parseTap, runProgramTests } from "../tools/test-program.mjs";
import { compile, runModule } from "../wasm/build.mjs";

test("TAP parser refuses false passes, duplicate points, and incomplete plans", () => {
  assert.deepEqual(parseTap("TAP version 14\nok 1 - جمع\nnot ok 2 - ناقص\nok 3 - اختياري # SKIP السبب\n1..3\n"),
    { count: 3, passed: 1, failed: 1, skipped: 1 });
  for (const malformed of [
    "ok 1 - بلا إصدار\n1..1\n",
    "TAP version 14\nok 1 - ناقص\n1..2\n",
    "TAP version 14\nok 1 - س\nok 1 - ص\n1..2\n",
    "TAP version 14\nnot ok 1 - خطأ # SKIP مزوّر\n1..1\n",
    "TAP version 14\n1..1\nok 1 - س\n1..1\n",
  ]) assert.throws(() => parseTap(malformed));
});

test("A project written in Burhan reports valid TAP for its CSV and collections", async () => {
  const path = fileURLToPath(new URL("../apps/test_suite.burhan", import.meta.url));
  const { report, summary } = await runProgramTests(path, "wasm");
  assert.deepEqual(summary, { count: 5, passed: 4, failed: 0, skipped: 1 });
  assert.match(report, /ok 3 - جدول CSV متعدد الأسطر/u);
});

test("A failed Burhan assertion rejects CI; an injected test label cannot add lines", async t => {
  const library = await readFile(new URL("../apps/lib/اختبارات.burhan", import.meta.url), "utf8");
  const sample = library + `
اجعل جلسة = خت_ابدأ()
خت_ساو(جلسة، "خطأ\\n1..0 # SKIP مضلل"، 41، 42)
اطبع خت_أنه(جلسة)["نص"]
`;
  const wasm = await compile(await readFile(new URL("../wasm/compiler.wasm", import.meta.url)), sample);
  const report = await runModule(wasm);
  assert.deepEqual(parseTap(report), { count: 1, passed: 0, failed: 1, skipped: 0 });
  assert.match(report, /^TAP version 14\nnot ok 1/mu);
  const dir = await mkdtemp(join(tmpdir(), "burhan-failing-suite-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const path = join(dir, "failure.burhan");
  await writeFile(path, sample);
  const cli = fileURLToPath(new URL("../tools/test-program.mjs", import.meta.url));
  const result = spawnSync(process.execPath, [cli, path, "wasm"], { encoding: "utf8" });
  assert.equal(result.status, 1, result.stderr);
  assert.equal(result.stdout, report);
});
