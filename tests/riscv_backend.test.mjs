import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { build, readBurhan, runBurhan } from "../riscv/build.mjs";
import { verify } from "../riscv/verify.mjs";

test("RV32I encoder matches golden words across instruction formats", async () => {
  const vectors = [
    ["LUI", 1, 0xabcde, 0, 0xabcde0b7], ["AUIPC", 11, 0, 0, 0x597],
    ["ADDI", 10, 0, -1, 0xfff00513],
    ["ADD", 1, 2, 3, 0x003100b3], ["SUB", 1, 2, 3, 0x403100b3],
    ["AND", 1, 2, 3, 0x003170b3], ["OR", 1, 2, 3, 0x003160b3],
    ["XOR", 1, 2, 3, 0x003140b3], ["SLL", 1, 2, 3, 0x003110b3],
    ["SRL", 1, 2, 3, 0x003150b3], ["SRA", 1, 2, 3, 0x403150b3],
    ["LW", 1, 2, 4, 0x00412083], ["SW", 2, 3, -4, 0xfe312e23],
    ["BEQ", 1, 2, 8, 0x00208463], ["BNE", 1, 2, 8, 0x00209463],
    ["BLT", 1, 2, 8, 0x0020c463], ["BGE", 1, 2, 8, 0x0020d463],
    ["JAL", 1, 8, 0, 0x008000ef], ["JALR", 0, 1, 0, 0x8067],
    ["ECALL", 0, 0, 0, 0x73],
  ];
  const calls = vectors.map(([op, a, b, c]) => `اطبع_سطر ر_شفّر("${op}"، ${a}، ${b}، ${c})`).join("\n");
  const encoder = await readBurhan("encoder.burhan");
  const words = (await runBurhan(encoder + "\n" + calls)).trim().split("\n").map(Number);
  assert.deepEqual(words, vectors.map(v => v[4]));
  await assert.rejects(runBurhan(encoder + '\nاطبع_سطر ر_شفّر("JAL"، 1، 3، 0)'), /زوجية/u);
  await assert.rejects(runBurhan(encoder + '\nاطبع_سطر ر_شفّر("ADDI"، 1، 2، 2048)'), /مجاله/u);
});

test("PoC builds a deterministic ELF32 and accepts different UTF-8 print literals", async () => {
  const hello = Buffer.from(await readBurhan("hello.burhan"));
  const elf = await build(hello);
  assert.deepEqual(elf, await build(hello));
  assert.equal(elf.subarray(0, 7).toString("hex"), "7f454c46010101");
  assert.equal(elf.readUInt16LE(16), 2);
  assert.equal(elf.readUInt16LE(18), 243);
  assert.equal(elf.readUInt32LE(24), 0x11000);
  assert.equal(elf.readUInt32LE(68), elf.length);
  assert.equal(elf.readUInt32LE(4096 + 20), 0x73);
  assert.equal(elf.subarray(4096 + 36).toString("utf8"), "سيادة\n");
  const alternate = await build(Buffer.from('اطبع "برهان 🌍"\n'));
  assert.equal(alternate.subarray(4096 + 36).toString("utf8"), "برهان 🌍\n");
  await assert.rejects(build(Buffer.from("اجعل س = 5\n")), /توقعت اطبع/u);
  await assert.rejects(build(Buffer.from("اطبع سيادة\nاطبع سراب\n")), /سطر اطبع واحد/u);
  await assert.rejects(build(Buffer.from('اطبع "سيادة\n')), /اقتباس/u);
});

const qemu = process.env.QEMU_RISCV32 ?? "qemu-riscv32";
const qemuAvailable = spawnSync(qemu, ["--version"]).status === 0;

test("QEMU independently runs the generated RV32I binary", { skip: !qemuAvailable }, async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-riscv-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
  for (const [i, [source, expected]] of [
    [await readBurhan("hello.burhan"), "سيادة\n"],
    ['اطبع "برهان 🌍"\n', "برهان 🌍\n"],
  ].entries()) {
    const path = join(dir, `run-${i}.riscv`);
    await writeFile(path, await build(Buffer.from(source)), { mode: 0o755 });
    const result = spawnSync(qemu, [path], { encoding: "utf8", timeout: 5000 });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, expected);
  }
});

test("fixed-point gate rejects a non-RISC-V seed before execution", async () => {
  await assert.rejects(verify(Buffer.alloc(52), Buffer.from("source")), /Seed-1/u);
});

test("fixed-point gate must reject the deterministic hello binary", { skip: !qemuAvailable }, async () => {
  const elf = await build(Buffer.from(await readBurhan("hello.burhan")));
  const linked = (await Promise.all(["encoder.burhan", "literal.burhan", "poc.burhan"].map(readBurhan))).join("\n");
  await assert.rejects(verify(elf, Buffer.from(linked), { qemu }), /Seed-2.*ELF32/u);
});
