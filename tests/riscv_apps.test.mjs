import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test, { after } from "node:test";
import { compileApplication, emit } from "./reference/riscv/build.mjs";
import { linkedCompiler, linkProgram } from "./reference/riscv/link.mjs";
import { emulateElf } from "./reference/riscv/run.mjs";
import { compile, runModule } from "./reference/wasm/build.mjs";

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

const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
const exists = command => spawnSync(command, ["--version"], { timeout: 5000, stdio: "ignore" }).status === 0;
const skipMessage = exists(qemu) ? false : "qemu-riscv32 unavailable";
if (process.env.BURHAN_REQUIRE_RV32I === "1" && skipMessage) throw new Error(skipMessage);
const dir = await mkdtemp(join(tmpdir(), "burhan-rv-apps-"));
after(async () => { await rm(dir, { recursive: true, force: true }); });

const applications = [
  {
    path: "qiyas", input: "كل إنسان فان\nسقراط إنسان\n",
    out: "النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n",
  },
  { path: "muadalat", input: "2س + 3 = 7\n", out: "الحل: س = 2\n" },
];

for (const fixture of applications) {
  test(`WASM and strict RV32I QEMU agree on ${fixture.path}`, { skip: skipMessage }, async () => {
    const source = await read(`apps/${fixture.path}.burhan`);
    const app = join(dir, `${fixture.path}.riscv`);
    await compileApplication(source, app);
    const wasmSeed = await readFile(new URL("../wasm/compiler.wasm", import.meta.url));
    const wasm = await compile(wasmSeed, await linkProgram(source));
    const wasmOutput = await runModule(wasm, fixture.input);
    assert.equal(wasmOutput, fixture.out);
    const native = spawnSync(qemu, ["-cpu", "rv32i", app], { input: fixture.input, encoding: "utf8", timeout: 10000 });
    assert.equal(native.status, 0, native.stderr);
    assert.equal(native.stdout, wasmOutput);
  });
}

test("native RV32I recursion, else, branches and collection aliases agree with WASM",
  { skip: skipMessage }, async () => {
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
    await compileApplication(source, app);
    const native = spawnSync(qemu, ["-cpu", "rv32i", app], { encoding: "utf8", timeout: 10000 });
    assert.equal(native.status, 0, native.stderr);
    const wasmSeed = await readFile(new URL("../wasm/compiler.wasm", import.meta.url));
    assert.equal(await runModule(await compile(wasmSeed, source)), "1\n120\n");
    assert.equal(native.stdout, "1\n120\n");
  },
);

test("Burhan's instruction emulator executes the new C-free runtime itself", { skip: skipMessage }, async () => {
  const app = join(dir, "hello.riscv");
  await compileApplication('اطبع_سطر "سيادة"\n', app);
  const result = await emulateElf(await readFile(app));
  assert.equal(result.status, 0, result.stderr.toString());
  assert.equal(result.stdout.toString(), "سيادة\n");
});
