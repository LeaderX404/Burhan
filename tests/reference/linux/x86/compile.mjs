// Optional Node adapter and independent source-linking check.
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
const here = name => fileURLToPath(new URL(name, new URL("../../../../linux/x86/", import.meta.url)));
// Compatibility API. Only the Burhan executable compiles and writes the ELF.
export async function compileLinux(source) {
  const tmp = await mkdtemp(join(tmpdir(), "burhan-app-"));
  try {
    const output = join(tmp, "app.i386");
    const runner = process.env.QEMU_I386 || (process.arch === "ia32" ||
      process.env.BURHAN_NATIVE_I386 === "1" ? null : "qemu-i386");
    const seed = here("seed1");
    const args = [source instanceof URL ? fileURLToPath(source) : source, "-o", output];
    const result = spawnSync(runner ?? seed, runner ? [seed, ...args] : args,
      { encoding: "utf8", timeout: 120000 });
    if (result.status !== 0) throw result.error ?? new Error(result.stderr);
    return await readFile(output);
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

export async function compileLinkedLinux(source) {
  const tmp = await mkdtemp(join(tmpdir(), "burhan-source-"));
  try {
    const input = join(tmp, "program.burhan");
    await writeFile(input, source);
    return await compileLinux(input);
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [, , source, output, ...extra] = process.argv;
    if (!source || !output || extra.length) throw new Error("node linux/x86/compile.mjs SOURCE.burhan OUTPUT");
    const image = await compileLinux(source);
    await writeFile(output,image,{flag:"wx",mode:0o755});
    console.log(`Linux/i386: ${image.length} bytes`);
  } catch (error) { console.error(error.message); process.exitCode=1; }
}
