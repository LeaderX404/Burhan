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
const python3 = process.env.PYTHON || "python3";
const exists = cmd => spawnSync(cmd, ["--version"], { stdio: "ignore", timeout: 5000 }).status === 0;
const run = (cmd, args, input) => spawnSync(cmd, args, {
  input, encoding: "utf8", timeout: 120000, maxBuffer: 8 * 1024 * 1024,
});
const oracle = (args = [], input) => {
  const p = run(python3, [locate("./istalim_oracle.py"), ...args], input);
  assert.equal(p.status, 0, p.stderr);
  return JSON.parse(p.stdout);
};
const wasm = await compile(await readFile(locate("../wasm/compiler.wasm")),
  await linkProjectFile(locate("../apps/istalim.burhan")));
const demo = await readFile(locate("../examples/data/istalim.csv"), "utf8");
const example = await readFile(locate("../examples/data/istalim.expected.csv"), "utf8");

const invalid = [
  ["اجمع,قيمة,حسب,مجموعة\nمجموعة,قيمة\nأ,9223372036854775807\nأ,1", /تجاوز مجموع/u],
  ["اجمع,قيمة,حسب,مجموعة\nمجموعة,قيمة\nأ,-9223372036854775808\nأ,-1", /تجاوز مجموع/u],
  ["اجمع,قيمة,حسب,مجموعة\nمجموعة,قيمة\nأ,1\nب,1e2", /ليست عددًا صحيحًا/u],
  ["اجمع,قيمة,حسب,مجموعة\nمجموعة,قيمة\nأ,9223372036854775808", /ليست عددًا صحيحًا/u],
  ["عد,حسب,مجموعة\nمجموعة,قيمة\nأ,1\nب", /المتوقع 2/u],
  ["عد,حسب,مجموعة\nمجموعة,مجموعة\nأ,ب", /عنوان مكرر/u],
  ["عد,حسب,ناقص\nمجموعة,قيمة\nأ,1", /لا يوجد عمود/u],
  ["نفذ,مجموعة\nمجموعة\nأ", /استخدم/u],
  ['عد,حسب,مجموعة\nمجموعة,قيمة\n"أ,1', /اقتباس|مقتبس/u],
];

test("Istalim makes deterministic Arabic CSV from mixed rows", async () => {
  assert.equal(await runModule(wasm, demo), example);
  assert.equal(await runModule(wasm, "عد,حسب,مجموعة,حيث,حالة,غائب\nمجموعة,حالة\nأ,تم\n"), "مجموعة,السجلات\n");
  assert.equal(await runModule(wasm, "اجمع,قيمة,حسب,مجموعة,حيث,حالة,تم\nمجموعة,قيمة,حالة\nأ,نص,لا\nب,٣,تم\n"), "مجموعة,السجلات,المجموع\nب,1,3\n");
});

test("Istalim rejects invalid syntax, CSV, columns, integers and overflow", async () => {
  for (const [input, diagnostic] of invalid) await assert.rejects(runModule(wasm, input), diagnostic);
});

test("SQLite and Python CSV independently corroborate 18 queries on x86, WASM and RV32I", {
  skip: !exists(qemu) || (!x86 && !exists(cargo)) || !exists(python3),
}, async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-istalim-test-"));
  t.after(() => rm(dir, {recursive:true, force:true}));
  const pack = await verifyPackage(await buildPackage(locate("../apps/istalim.package.json"), {qemu, x86, cargo}));
  const rv = join(dir, "istalim.riscv"), brh = join(dir, "istalim.brh");
  await writeFile(rv, pack.bytes.get("riscv"), {mode:0o700});
  await writeFile(brh, pack.bytes.get("x86"));
  const fixtures = oracle();
  assert.equal(fixtures.length, 18);
  const all = [];
  for (const [i, {input}] of fixtures.entries()) {
    const expected = await runModule(pack.bytes.get("wasm"), input);
    all.push(expected);
    const native = run(qemu, [rv], input);
    assert.equal(native.status, 0, native.stderr);
    assert.equal(native.stdout, expected, `RV32I query ${i}`);
    const host = run(x86 ?? cargo, x86 ? ["exec", brh] : ["run", "--offline", "--quiet", "--bin", "burhan_logic_engine", "--", "exec", brh], input);
    assert.equal(host.status, 0, host.stderr);
    assert.equal(host.stdout, expected, `x86 query ${i}`);
  }
  assert.deepEqual(oracle(["decode"], JSON.stringify(all)), fixtures.map(c => c.expected));
  for (const [input, diagnostic] of invalid.slice(0, 4)) {
    const native = run(qemu, [rv], input);
    assert.notEqual(native.status, 0);
    assert.equal(native.stdout, "");
    assert.match(native.stderr, diagnostic);
    const host = run(x86 ?? cargo, x86 ? ["exec", brh] : ["run", "--offline", "--quiet", "--bin", "burhan_logic_engine", "--", "exec", brh], input);
    assert.notEqual(host.status, 0);
    assert.equal(host.stdout, "");
    assert.match(host.stderr, diagnostic);
  }
});
