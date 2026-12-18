import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test, { after } from "node:test";
import { compileApplication, emit } from "../riscv/build.mjs";
import { linkedCompiler, linkProgram } from "../riscv/link.mjs";
import { emulateElf } from "../riscv/run.mjs";
import { verify } from "../riscv/verify.mjs";
import { compile, runModule } from "../wasm/build.mjs";

const read = name => readFile(new URL("../" + name, import.meta.url), "utf8");

test("RV32I compiler links the shared parser and emits native code for the compiler itself", async () => {
  const linked = await linkedCompiler();
  const a = await emit(linked);
  const b = await emit(linked);
  assert.equal(a, b);
  const [flag, code, ...records] = a.split("\n");
  assert.equal(flag, "1");
  assert.match(code, /^(?:[0-9a-f]{8})+$/u);
  assert.match(code, /^130101ff23261100/u); // RV32I stack frame, not a WASM header.
  assert.ok(records.includes('"@burhan-rv-compiler-v1"'));
  await assert.rejects(emit("اقفز إلى غير_موجود\n"), /علامة قفز.*غير_موجود/u);
});

test("RV32I compiler links stock applications without changes to their sources", async () => {
  for (const path of ["apps/qiyas.burhan", "apps/muadalat.burhan"]) {
    const source = await linkProgram(await read(path));
    assert.doesNotMatch(source, /^استورد\s/mu);
    assert.match(await emit(source), /^0\n(?:[0-9a-f]{8})+\n/u);
  }
  await assert.rejects(linkProgram('استورد "برهان/ملفات"'), /وحدة غير مدعومة/u);
});

const python = process.env.PYTHON || "python3";
const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
const exists = command => spawnSync(command, ["--version"], { timeout: 5000, stdio: "ignore" }).status === 0;
const available = [
  process.env.RV_CC || "riscv64-unknown-elf-gcc",
  process.env.RV_LD || "riscv64-unknown-elf-ld",
  process.env.RV_OBJCOPY || "riscv64-unknown-elf-objcopy",
  python,
].every(exists);
const builtinTemplate = process.env.BURHAN_RV_TEMPLATE;
const skipNative = !builtinTemplate && !available;
const skipMessage = skipNative ? "RV32I cross-toolchain unavailable" : false;
let dir;
let template;
async function prepare() {
  template ??= (async () => {
    dir = await mkdtemp(join(tmpdir(), "burhan-rv-apps-"));
    if (builtinTemplate) return builtinTemplate;
    const runtime = join(dir, "runtime.bin"), output = join(dir, "template.bin");
    const local = name => fileURLToPath(new URL("../riscv/native/" + name, import.meta.url));
    const compileRuntime = spawnSync("sh", [local("build-runtime.sh"), runtime], { encoding: "utf8" });
    assert.equal(compileRuntime.status, 0, compileRuntime.stderr ?? String(compileRuntime.error));
    const pack = spawnSync(python, [local("pack.py"), "template", runtime, output], { encoding: "utf8" });
    assert.equal(pack.status, 0, pack.stderr ?? String(pack.error));
    return output;
  })();
  return template;
}
after(async () => { if (dir) await rm(dir, { recursive: true, force: true }); });

const applications = [
  {
    path: "qiyas", input: "كل إنسان فان\nسقراط إنسان\n",
    out: "النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n",
  },
  { path: "muadalat", input: "2س + 3 = 7\n", out: "الحل: س = 2\n" },
];

for (const fixture of applications) {
  test(`WASM and Burhan RV32I emulator agree on ${fixture.path}`, { skip: skipMessage }, async () => {
    const header = await prepare();
    const source = await read(`apps/${fixture.path}.burhan`);
    const app = join(dir, `${fixture.path}.riscv`);
    await compileApplication(source, header, app);
    const wasmSeed = await readFile(new URL("../wasm/compiler.wasm", import.meta.url));
    const wasm = await compile(wasmSeed, await linkProgram(source));
    const wasmOutput = await runModule(wasm, fixture.input);
    assert.equal(wasmOutput, fixture.out);
    const rv = await emulateElf(await readFile(app), Buffer.from(fixture.input));
    assert.equal(rv.status, 0, rv.stderr.toString("utf8"));
    assert.equal(rv.stdout.toString("utf8"), wasmOutput);
    if (exists(qemu)) {
      const native = spawnSync(qemu, [app], { input: fixture.input, encoding: "utf8", timeout: 10000 });
      assert.equal(native.status, 0, native.stderr);
      assert.equal(native.stdout, wasmOutput);
    }
  });
}

test("native RV32I recursion, else, branches and collection aliases agree with WASM",
  { skip: skipMessage }, async () => {
    const header = await prepare();
    const source = `دالة مضروب(ن)
    إن ن <= 1
        أرجع 1
    وإلا
        أرجع ن * مضروب(ن - 1)
    نهاية
نهاية
اجعل قيم = [1، 2]
اجعل نسخة = قيم
أضف(نسخة، مضروب(5))
اجعل جدول = {"قيم": قيم}
اجعل مؤشر = 0
طالما مؤشر < طول(جدول["قيم"])
    إن مؤشر != 1 و مؤشر >= 0
        اطبع_سطر جدول["قيم"][مؤشر]
    نهاية
    اجعل مؤشر = مؤشر + 1
نهاية
`;
    const app = join(dir, "control.riscv");
    await compileApplication(source, header, app);
    const rv = await emulateElf(await readFile(app), Buffer.alloc(0));
    assert.equal(rv.status, 0, rv.stderr.toString("utf8"));
    assert.equal(rv.stdout.toString("utf8"), "1\n120\n");
    if (exists(qemu)) {
      const native = spawnSync(qemu, [app], { encoding: "utf8", timeout: 10000 });
      assert.equal(native.status, 0, native.stderr);
      assert.equal(native.stdout, "1\n120\n");
    }
  },
);

test("RV32I compiler reproduces itself while running as native RV32I (independent QEMU)",
  { skip: skipMessage || (!exists(qemu) && "qemu-riscv32 unavailable") }, async () => {
    const header = await prepare();
    const source = await linkedCompiler();
    const seed = join(dir, "seed.riscv");
    await compileApplication(source, header, seed); // Create Seed-1 only; verify runs on RV32I.
    const { size, sha256 } = await verify(await readFile(seed), Buffer.from(source), { qemu });
    assert.ok(size > 0x20000);
    assert.match(sha256, /^[0-9a-f]{64}$/u);
    console.log(`RV32I Seed-1 = Seed-2 = Seed-3: ${size} bytes; sha256=${sha256}`);
  },
);
