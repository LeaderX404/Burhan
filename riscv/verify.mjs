// Native acceptance gate. This deliberately never calls the hosted compiler.
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { linkedCompiler } from "./link.mjs";

function nativeElf(bytes, name) {
  if (bytes.length < 52 ||
      bytes.subarray(0, 7).toString("hex") !== "7f454c46010101" ||
      bytes.readUInt16LE(16) !== 2 || bytes.readUInt16LE(18) !== 243) {
    throw new Error(`${name}: المخرج ليس ELF32 RV32 قابلًا للتنفيذ.`);
  }
  return bytes;
}

export async function verify(seed, linkedSource, { qemu = "qemu-riscv32", outputDirectory } = {}) {
  nativeElf(seed, "Seed-1");
  if (linkedSource.length === 0) throw new Error("المصدر المربوط فارغ.");
  const dir = await mkdtemp(join(tmpdir(), "burhan-rv-fixed-"));
  const execute = async (image, filename, input) => {
    const file = join(dir, filename);
    await writeFile(file, image, { mode: 0o700 });
    const result = spawnSync(qemu, [file], { input, timeout: 120000, maxBuffer: 16 * 1024 * 1024 });
    if (result.error) throw result.error;
    if (result.status !== 0) {
      throw new Error(`${filename}: exit=${result.status ?? result.signal}; ${result.stderr.toString("utf8").trim()}`);
    }
    return result.stdout;
  };
  try {
    const second = nativeElf(await execute(seed, "Seed-1", linkedSource), "Seed-2");
    const third = nativeElf(await execute(second, "Seed-2", linkedSource), "Seed-3");
    if (!seed.equals(second) || !second.equals(third)) throw new Error("بذور RV32I لا تتطابق بايتًا ببايت.");

    // Distinguish a compiler reading stdin from a binary merely copying itself.
    for (const [i, text] of ["سيادة", "برهان"].entries()) {
      const program = Buffer.from(`اطبع_سطر "${text}"\n`);
      const compiled = nativeElf(await execute(third, `Seed-3-${i}`, program), `probe-${i}`);
      const printed = await execute(compiled, `probe-${i}`, Buffer.alloc(0));
      if (!printed.equals(Buffer.from(text + "\n"))) throw new Error(`probe-${i}: ناتج البرنامج غير مطابق.`);
    }
    if (outputDirectory) {
      await mkdir(outputDirectory, { recursive: true });
      await writeFile(join(outputDirectory, "Seed-1.riscv"), seed, { mode: 0o755 });
      await writeFile(join(outputDirectory, "Seed-2.riscv"), second, { mode: 0o755 });
      await writeFile(join(outputDirectory, "Seed-3.riscv"), third, { mode: 0o755 });
    }
    return { size: third.length, sha256: createHash("sha256").update(third).digest("hex") };
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const args = process.argv.slice(2);
    const pinned = !args.length || args[0] === "--pinned";
    if (pinned && args.length > 2 || !pinned && (args.length < 2 || args.length > 3)) {
      throw new Error("node riscv/verify.mjs [--pinned [OUTPUT_DIRECTORY] | SEED LINKED_SOURCE [OUTPUT_DIRECTORY]]");
    }
    const seed = await readFile(pinned ? new URL("./compiler.riscv", import.meta.url) : args[0]);
    const source = pinned ? Buffer.from(await linkedCompiler()) : await readFile(args[1]);
    const result = await verify(seed, source, { qemu: process.env.QEMU_RISCV32,
      outputDirectory: args[pinned ? 1 : 2] });
    console.log(`RV32I Seed-1 = Seed-2 = Seed-3: ${result.size} bytes; sha256=${result.sha256}`);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
