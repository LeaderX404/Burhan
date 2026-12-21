import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { root, seedPath, buildRunner, execute, requireHalt, compileStage1, readSource, reproduce, biosImage } from "../x86/run.mjs";

const directory = mkdtempSync(join(tmpdir(), "burhan-x86-tests-"));
let runner, seed;
before(() => {
  runner = buildRunner(directory);
  seed = readFileSync(seedPath);
});
after(() => rmSync(directory, { recursive: true, force: true }));
const code = hex => Buffer.from(hex.replaceAll(/\s/g, ""), "hex");
const run = hex => requireHalt(execute(runner, code(hex)));
test("native Burhan CPU uses little-endian registers, wraparound and arithmetic flags", () => {
  const r = run("b8ffffff7f 0501000000 cd20");
  assert.equal(r.registers.eax, 0x80000000);
  assert.deepEqual(r.flags, [0, 1, 0, 1]);
  const carry = run("b8ffffffff 0501000000 cd20");
  assert.equal(carry.registers.eax, 0);
  assert.deepEqual(carry.flags, [1, 0, 1, 0]);
  const inc = run("b8ffffffff 0501000000 40 cd20");
  assert.equal(inc.registers.eax, 1);
  assert.equal(inc.flags[2], 1);
});
test("ModRM/SIB, byte lanes, writes and memory load", () => {
  const r = run("bb00080100 b902000000 b878563412 89448b08 b4ab 884314 8b548b08 cd20");
  assert.equal(r.registers.eax, 0x1234ab78);
  assert.equal(r.registers.edx, 0x12345678);
  assert.equal(r.ram.readUInt32LE(0x10810), 0x12345678);
  assert.equal(r.ram[0x10814], 0x78);
});
test("call, stack, ret, conditional and signed overflow branches", () => {
  const r = run("b8ffffff7f 0501000000 7002 0f0b e803000000 cd20 90 40 c3");
  assert.equal(r.registers.eax, 0x80000001);
  assert.equal(r.registers.esp, 0x1ffff0);
  // CALL r/m32 to the payload's final INC/RET.
  assert.equal(run("b80d001000 ffd0 cd20 90909090 41 c3").registers.ecx, 1);
});
test("unsupported opcodes, memory faults and fuel exhaustion fail closed", () => {
  assert.equal(execute(runner, code("0f0b")).reason, "unsupported-opcode");
  assert.equal(execute(runner, code("cd80")).reason, "unsupported-opcode");
  assert.equal(execute(runner, code("b8ffffffff a3ffffff7f")).reason, "memory-fault");
  assert.equal(execute(runner, code("b8ffffffff 8900")).reason, "memory-fault");
  assert.equal(execute(runner, code("a1feff1f00")).reason, "memory-fault"); // word crosses RAM end
  assert.equal(execute(runner, code("ebfe"), Buffer.alloc(0), 30).reason, "step-limit");
  assert.throws(() => execute(runner, code("cd20"), Buffer.alloc(0), 0), /bounds/);
});
test("pinned Stage-1 compiles and executes an Arabic program; stable bytes", () => {
  const payload = compileStage1(runner, Buffer.from('اطبع "مرحبا"\n'), seed);
  assert.equal(payload.toString("hex"), Buffer.from([...Buffer.from("مرحبا")].flatMap(b => [0xb2, b, 0xcd, 0x30]).concat([0xcd, 0x20])).toString("hex"));
  assert.equal(requireHalt(execute(runner, payload)).console.toString("utf8"), "مرحبا");
});
test("BRH1 rejects malformed source, NUL, fake halt and forged success", () => {
  assert.throws(() => compileStage1(runner, Buffer.from('كلمة_غير_معروفة\n'), seed), /rejected source/);
  assert.throws(() => compileStage1(runner, Buffer.from([0]), seed), /NUL/);
  assert.throws(() => compileStage1(runner, Buffer.from(""), code("cd20")), /BRH1/);
  assert.throws(() => compileStage1(runner, Buffer.from(""), code("b842524831 a300f01a00 b801000000 a304f01a00 cd20")), /Inconsistent/);
});
test("existing Stage-1 acceptance fixtures preserve stdout and exact counter values", () => {
  const fixtures = [
    ["stage1_variable.burhan", "", 3],
    ["sovereign.burhan", "سيادةسيادةسيادة", 3],
    ["stage1_control_flow.burhan", "مسأبنصثطس", 1],
    ["first_release.burhan", "دوردوردوردوردوراكتمل", 5],
  ];
  for (const [file, expected, counter] of fixtures) {
    const bytes = compileStage1(runner, readSource(join(root, "examples", file)), seed);
    const result = requireHalt(execute(runner, bytes));
    assert.equal(result.console.toString("utf8"), expected, file);
    assert.equal(result.ram.readUInt32LE(0x1f0000), counter, file);
  }
});
test("four generations of the real compiler are byte-identical", {timeout: 120_000}, () => {
  assert.deepEqual(reproduce(runner), seed);
});
test("existing sovereign BIOS tool generates a deterministic signed disk", {timeout: 120_000}, () => {
  const source = join(root, "examples/sovereign.burhan");
  const first = join(directory, "a.img"), second = join(directory, "b.img");
  biosImage(directory, source, first, true);
  const alternate = join(directory, "alternate");
  mkdirSync(alternate);
  biosImage(alternate, source, second, true);
  const bytes = readFileSync(first);
  assert.equal(bytes.length, 1048576);
  assert.equal(bytes.subarray(510, 512).toString("hex"), "55aa");
  assert(bytes.includes(seed));
  assert.deepEqual(bytes, readFileSync(second));
});
test("malformed or truncated raw request is rejected by the native binary itself", () => {
  const result = spawnSync(runner, [], {input: Buffer.alloc(4), maxBuffer: 3 * 1024 * 1024});
  assert.equal(result.status, 0);
  assert.equal(result.stdout.toString("ascii", 0, 4), "BXM1");
  assert.equal(result.stdout.readUInt32LE(4), 5);
});
test("public CLI exercises the migrated Stage-1 assembler and hosted applications", {timeout: 120_000}, () => {
  const cli = join(root, "tools/burhan.mjs");
  const r = spawnSync(process.execPath, [cli, "run", join(root, "apps/asm.burhan")], {
    input: "احمل 5 في المسجل_الأول\n", encoding: "utf8", timeout: 120_000,
  });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout.trim(), "B8 05 00 00 00 CD 20");
  const logic = spawnSync(process.execPath, [cli, "run", join(root, "apps/qiyas.burhan")], {
    input: "كل إنسان فان\nسقراط إنسان\n", encoding: "utf8", timeout: 120_000,
  });
  assert.equal(logic.status, 0, logic.stderr);
  assert.match(logic.stdout, /النتيجة: سقراط فان/);
});
