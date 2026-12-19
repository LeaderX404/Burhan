import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { build } from "../riscv/build.mjs";
import { buildVirt } from "../riscv/virt.mjs";

const hello = await readFile(new URL("../riscv/hello.burhan", import.meta.url));
const stdout = Buffer.from("سيادة\n");
const mainImage = buildVirt(hello);

test("bare-metal RV32I ELF carries a single RX segment at virt DRAM entry, no ECALL", async () => {
  const elf = await mainImage;
  assert.equal(elf.subarray(0, 7).toString("hex"), "7f454c46010101"); // ELF32 LE
  assert.equal(elf.readUInt16LE(16), 2); // ET_EXEC
  assert.equal(elf.readUInt16LE(18), 243); // EM_RISCV
  assert.equal(elf.readUInt32LE(24), 0x80000000);
  assert.equal(elf.readUInt16LE(44), 1);
  assert.deepEqual(Array.from({ length: 8 }, (_, i) => elf.readUInt32LE(52 + i * 4)),
    [1, 0x1000, 0x80000000, 0x80000000, 103, 103, 5, 0x1000]);
  assert.deepEqual(elf.subarray(-stdout.length), stdout);
  for (let pc = 0x1000; pc < elf.length - stdout.length; pc += 4) {
    assert.notEqual(elf.readUInt32LE(pc) & 0x7f, 0x73);
  }
  assert.deepEqual(await buildVirt(hello), elf, "deterministic ELF");
  await assert.rejects(buildVirt(Buffer.from('اطبع "أ"\nاطبع "ب"\n')), /سطر اطبع واحد/u);
});

test("shared literal parser leaves the Linux RV32I PoC byte-for-byte intact", async () => {
  const elf = await build(hello);
  assert.equal(elf.length, 4143);
  assert.equal(createHash("sha256").update(elf).digest("hex"), "4c2e3b9760be25d2fbf734da1f56d41882196cd976653143610e34b36dff5cb0");
});

test("QEMU virt/no BIOS transmits UTF-8 bytes over UART and exits through SiFive Test", { timeout: 30000 }, async t => {
  const qemu = process.env.QEMU_SYSTEM_RISCV32 || "qemu-system-riscv32";
  const version = spawnSync(qemu, ["--version"], { timeout: 5000 });
  if (!process.env.QEMU_SYSTEM_RISCV32 && version.error?.code === "ENOENT") {
    t.skip("qemu-system-riscv32 is not on PATH; UART/device integration was not run");
    return;
  }
  assert.ifError(version.error);
  assert.equal(version.status, 0, version.stderr.toString());
  const dir = await mkdtemp(join(tmpdir(), "burhan-virt-test-"));
  try {
    const image = join(dir, "app.elf");
    for (const [elf, expected] of [
      [await mainImage, stdout],
      [await buildVirt(Buffer.from('اطبع "أهلاً بالعالم!"\n')), Buffer.from("أهلاً بالعالم!\n")],
    ]) {
      await writeFile(image, elf);
      const result = spawnSync(qemu, [
        "-M", "virt,accel=tcg", "-cpu", "rv32", "-m", "32M", "-smp", "1",
        "-bios", "none", "-kernel", image, "-display", "none", "-serial", "stdio",
        "-monitor", "none", "-nic", "none", "-no-reboot",
      ], { timeout: 10000 });
      assert.ifError(result.error);
      assert.equal(result.status, 0, result.stderr.toString());
      assert.equal(result.stderr.length, 0, result.stderr.toString());
      assert.deepEqual(result.stdout, expected);
    }
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
