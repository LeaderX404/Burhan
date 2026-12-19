import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { buildPackage, verifyPackage } from "../tools/package-app.mjs";
import { runModule } from "../wasm/build.mjs";

const manifest = new URL("../apps/marsad.package.json", import.meta.url);
const input = await readFile(new URL("../examples/data/marsad.csv", import.meta.url), "utf8");
const expected = await readFile(new URL("../examples/data/marsad.expected.txt", import.meta.url), "utf8");
const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
const executable = process.env.BURHAN_X86;
const cargo = process.env.CARGO || "cargo";
const exists = cmd => spawnSync(cmd, ["--version"], { timeout: 5000, stdio:"ignore" }).status === 0;

test("A real application package is reproducible and runs from all extracted targets", {
  skip: !exists(qemu) || (!executable && !exists(cargo)),
}, async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-package-test-"));
  t.after(() => rm(dir, { recursive:true, force:true }));
  const args = { qemu, x86: executable, cargo };
  const a = await buildPackage(fileURLToPath(manifest), args);
  const b = await buildPackage(fileURLToPath(manifest), args);
  assert.equal(Buffer.compare(a,b), 0);
  const pack = await verifyPackage(a);
  assert.equal(pack.name, "marsad");
  assert.deepEqual(pack.targets.map(x=>x.target), ["wasm", "riscv", "x86"]);
  assert.equal(await runModule(pack.bytes.get("wasm"), input), expected);
  const elf = join(dir, "marsad.riscv");
  await writeFile(elf, pack.bytes.get("riscv"), { mode:0o700 });
  const rv = spawnSync(qemu, [elf], { input, encoding:"utf8", timeout:90000 });
  assert.equal(rv.status, 0, rv.stderr);
  assert.equal(rv.stdout, expected);
  const brh = join(dir, "marsad.brh");
  await writeFile(brh, pack.bytes.get("x86"));
  const x86 = spawnSync(executable ?? cargo, executable ? ["exec", brh] :
    ["run", "--offline", "--quiet", "--bin", "burhan_logic_engine", "--", "exec", brh],
    { input, encoding:"utf8", timeout:90000 });
  assert.equal(x86.status, 0, x86.stderr);
  assert.equal(x86.stdout, expected);
  // Validate the entire archive before extracting even an earlier valid record.
  const goodHash = pack.targets.at(-1).sha256;
  const body = Buffer.from(a.toString("utf8").replace(goodHash, "0".repeat(64)));
  await assert.rejects(verifyPackage(body));
  const broken = join(dir, "broken.brp"), extracted = join(dir, "source.burhan");
  await writeFile(broken, body);
  const cli = fileURLToPath(new URL("../tools/package-app.mjs", import.meta.url));
  const refused = spawnSync(process.execPath, [cli, "extract", broken, "source", extracted], { encoding:"utf8" });
  assert.notEqual(refused.status, 0);
  await assert.rejects(readFile(extracted), /ENOENT/u);

});

test("Bundle tooling refuses hostile manifest paths and damaged bytes without running them", async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-package-invalid-"));
  t.after(() => rm(dir, { recursive:true, force:true }));
  const m = join(dir, "manifest.json"), p = join(dir, "program.burhan");
  const base = {name:"demo",version:"0.1.0",entry:"program.burhan",targets:["wasm"]};
  await writeFile(p, 'اطبع_سطر "رسالة"\n');
  const data = value => writeFile(m, JSON.stringify(value));
  for (const value of [
    {...base, entry:"../outside.burhan"},
    {...base, targets:["wasm", "wasm"]},
    {...base, install:"unrecognised"},
  ]) {
    await data(value);
    await assert.rejects(buildPackage(m));
  }
  await data(base);
  const built = await buildPackage(m);
  await verifyPackage(built);
  const content = built.toString("utf8");
  const changed = Buffer.from(content.replace("رسالة", "محاولة"));
  assert.notDeepEqual(changed, built);
  await assert.rejects(verifyPackage(changed));
  await assert.rejects(verifyPackage(built.subarray(0, built.length - 2)));
  const file = join(dir, "demo.brp"), out = join(dir, "out.wasm");
  await writeFile(file, built);
  await writeFile(out, "keep");
  const cli = fileURLToPath(new URL("../tools/package-app.mjs", import.meta.url));
  const refused = spawnSync(process.execPath, [cli, "extract", file, "wasm", out], {encoding:"utf8"});
  assert.notEqual(refused.status, 0);
  assert.equal(await readFile(out, "utf8"), "keep");
});
