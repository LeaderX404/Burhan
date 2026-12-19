import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, symlink, writeFile, mkdir } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { linkProjectFile } from "../tools/source-linker.mjs";
import { compile, runModule } from "../wasm/build.mjs";

const source = await linkProjectFile(new URL("../apps/marsad.burhan", import.meta.url));
const input = await readFile(new URL("../examples/data/marsad.csv", import.meta.url), "utf8");
const expected = await readFile(new URL("../examples/data/marsad.expected.txt", import.meta.url), "utf8");
const wasm = await compile(await readFile(new URL("../wasm/compiler.wasm", import.meta.url)), source);

test("Marsad profiles multiline Arabic CSV in WASM and never reports invalid tables as success", async () => {
  assert.equal(await runModule(wasm, input), expected);
  await assert.rejects(runModule(wasm, "اسم,قيمة\nليلى\n"), /متوقع 2 حقول/u);
  await assert.rejects(runModule(wasm, "اسم,اسم\nأ,ب\n"), /عنوان مكرر/u);
  await assert.rejects(runModule(wasm, 'اسم,قيمة\nأ,"غير مغلق'), /غير مغلق/u);
});

test("Marsad WASM profiler handles 1999 operational records", async () => {
  const rows = Array.from({ length: 1999 }, (_, i) => `${i - 1000},فئة${i % 8},`);
  const report = await runModule(wasm, ["كمية,مجموعة,ملاحظة", ...rows].join("\n"));
  assert.match(report, /^الصفوف: 1999\nالأعمدة: 3\n/u);
  assert.match(report, /قيم مختلفة 1999.*أدنى -1000.*أقصى 998/u);
  assert.match(report, /«مجموعة».*قيم مختلفة 8/u);
  assert.match(report, /«ملاحظة».*فارغ 1999/u);
});

const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
test("Pinned native RV32I compiler builds Marsad and agrees byte-for-byte with WASM",
  { skip: spawnSync(qemu, ["--version"], { stdio: "ignore", timeout: 4000 }).status !== 0 }, async t => {
    const dir = await mkdtemp(join(tmpdir(), "marsad-rv-"));
    t.after(() => rm(dir, { recursive: true, force: true }));
    const seed = new URL("../riscv/compiler.riscv", import.meta.url);
    const binary = spawnSync(qemu, [fileURLToPath(seed)], { input: source, timeout: 90000 });
    assert.equal(binary.status, 0, binary.stderr?.toString("utf8"));
    const elf = join(dir, "marsad.riscv");
    await writeFile(elf, binary.stdout, { mode: 0o700 });
    const r = spawnSync(qemu, [elf], { input, encoding: "utf8", timeout: 90000 });
    assert.equal(r.status, 0, r.stderr);
    assert.equal(r.stdout, expected);
  },
);

test("Local imports deduplicate diamond dependencies and reject cycles and escapes", async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-import-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const root = join(dir, "local");
  await mkdir(root);
  const entry = join(root, "app.burhan");
  const body = 'دالة م()\n    أرجع "محلي"\nنهاية\n';
  await writeFile(join(root, "core.burhan"), body);
  await writeFile(join(root, "left.burhan"), 'استورد "core.burhan"\n');
  await writeFile(join(root, "right.burhan"), 'استورد "core.burhan"\n');
  await writeFile(entry, 'استورد "left.burhan"\nاستورد "right.burhan"\nاطبع م()\n');
  const linked = await linkProjectFile(entry);
  assert.equal(linked.split("دالة م()").length - 1, 1);
  assert.match(linked, /اطبع م\(\)/u);
  await writeFile(join(root, "right.burhan"), 'استورد "app.burhan"\n');
  await assert.rejects(linkProjectFile(entry), /دائري/u);
  const outside = join(dir, "external.burhan");
  await writeFile(outside, "اطبع 7\n");
  await writeFile(entry, 'استورد "../external.burhan"\n');
  await assert.rejects(linkProjectFile(entry), /خارج المشروع/u);
  if (process.platform !== "win32") {
    await symlink(outside, join(root, "indirect.burhan"));
    await writeFile(entry, 'استورد "indirect.burhan"\n');
    await assert.rejects(linkProjectFile(entry), /خارج المشروع/u);
  }
});
