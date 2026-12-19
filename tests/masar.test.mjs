import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { linkProjectFile } from "../tools/source-linker.mjs";
import { buildPackage, verifyPackage } from "../tools/package-app.mjs";
import { compile, runModule } from "../wasm/build.mjs";

const locate = path => fileURLToPath(new URL(path, import.meta.url));
const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
const x86 = process.env.BURHAN_X86;
const cargo = process.env.CARGO || "cargo";
const python = process.env.PYTHON || "python3";
const exists = cmd => spawnSync(cmd, ["--version"], { stdio:"ignore", timeout:5000 }).status === 0;
const run = (cmd, args, input) => spawnSync(cmd, args, {
  input, encoding:"utf8", timeout:120000, maxBuffer:8 * 1024 * 1024,
});
const wasm = await compile(await readFile(locate("../wasm/compiler.wasm")),
  await linkProjectFile(locate("../apps/masar.burhan")));
const demo = await readFile(locate("../examples/data/masar.csv"), "utf8");
const expected = await readFile(locate("../examples/data/masar.expected.txt"), "utf8");
const header = "المهمة,المدة,بعد\n";
const invalid = [
  [header + "أ,1,ب\nب,1,أ\nتابع,2,أ\nحر,1,", /دورة/u],
  [header + "أ,1,غيرها", /اعتماد مفقود/u],
  [header + "أ,1,أ", /تعتمد على نفسها/u],
  [header + "أ,1,\nب,1,أ;أ", /اعتماد مكرر/u],
  [header + "أ,1,\nأ,3,", /اسم مهمة مكرر/u],
  [header + "أ,-1,", /عددًا صحيحًا/u],
  [header + "أ,1000000001,", /عددًا صحيحًا/u],
  [header + '"أ,ب",1,', /اسم مهمة غير صالح/u],
  [header + "أ,1", /ثلاثة حقول/u],
  ["المهمة,كم,بعد\nأ,1,", /صف الرأس/u],
];

test("Masar reports deterministic minimum duration, a critical path and slack", async () => {
  assert.equal(await runModule(wasm, demo), expected);
  const tie = header + "نهاية,1,ب;أ\nأ,5,\nب,5,";
  assert.match(await runModule(wasm, tie), /^المدة الدنيا: 6\nمسار حرج: أ → نهاية\n/u);
});

test("Masar rejects malformed, missing, duplicate and cyclic dependencies", async () => {
  for (const [input, error] of invalid) await assert.rejects(runModule(wasm, input), error);
});

test("24 project networks match independent path enumeration across x86, WASM and RV32I", {
  skip: !exists(qemu) || (!x86 && !exists(cargo)) || !exists(python),
}, async t => {
  const oracle = run(python, [locate("./masar_oracle.py")]);
  assert.equal(oracle.status, 0, oracle.stderr);
  const fixtures = JSON.parse(oracle.stdout);
  assert.equal(fixtures.length, 24);
  const temp = await mkdtemp(join(tmpdir(), "burhan-masar-test-"));
  t.after(() => rm(temp, {recursive:true, force:true}));
  const pack = await verifyPackage(await buildPackage(locate("../apps/masar.package.json"), {qemu, x86, cargo}));
  const rv = join(temp, "masar.riscv"), brh = join(temp, "masar.brh");
  await writeFile(rv, pack.bytes.get("riscv"), {mode:0o700});
  await writeFile(brh, pack.bytes.get("x86"));
  const native = input => run(qemu, [rv], input);
  const host = input => run(x86 ?? cargo, x86 ? ["exec",brh] : [
    "run", "--offline", "--quiet", "--bin", "burhan_logic_engine", "--", "exec", brh], input);
  for (const {input, horizon, paths, table} of fixtures) {
    const output = await runModule(pack.bytes.get("wasm"), input);
    const [length, selected, tableHeader, ...lines] = output.trimEnd().split("\n");
    assert.equal(length, "المدة الدنيا: " + horizon);
    assert(selected.startsWith("مسار حرج: "));
    assert(paths.some(p => p.join(" → ") === selected.slice("مسار حرج: ".length)));
    assert.equal(tableHeader, "المهمة,بدء,انتهاء,هامش");
    assert.deepEqual(lines.map(line => {
      const [key, ...nums] = line.split(",");
      return [key, ...nums.map(Number)];
    }), table);
    for (const execute of [native, host]) {
      const result = execute(input);
      assert.equal(result.status, 0, result.stderr);
      assert.equal(result.stdout, output);
    }
  }
  for (const [input, reason] of invalid.slice(0, 5)) {
    for (const execute of [native, host]) {
      const result = execute(input);
      assert.notEqual(result.status, 0);
      assert.equal(result.stdout, "");
      assert.match(result.stderr, reason);
    }
  }
});
