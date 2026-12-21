// Byte transport only: the Burhan program decides each byte of the ELF.
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
import { compile, runModule } from "../../wasm/build.mjs";

const pathHere = name => fileURLToPath(new URL(name, new URL("../../../../linux/x86/", import.meta.url)));
export async function loadLinuxEmitter() {
  const [seed, source] = await Promise.all([
    readFile(pathHere("../../wasm/compiler.wasm")),
    readFile(pathHere("../../apps/linux_x86.burhan"), "utf8"),
  ]);
  return WebAssembly.compile(await compile(seed, source));
}

export async function linuxElf(emitter, source) {
  if (Buffer.byteLength(source) > 128000) throw new Error("Linux x86: المصدر يتجاوز حد النقل.");
  const hex = (await runModule(emitter, source)).trimEnd();
  if (!/^(?:[0-9a-f]{2})+$/u.test(hex) || !hex.startsWith("7f454c46010101")) {
    throw new Error("Linux x86: خرج المولّد ليس ELF32 سداسيًا صالحًا للنقل.");
  }
  return Buffer.from(hex, "hex");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [, , source, output, ...extra] = process.argv;
    if (!source || !output || extra.length) throw new Error("node linux/x86/build.mjs SOURCE OUTPUT");
    const binary = await linuxElf(await loadLinuxEmitter(), new TextDecoder("utf-8", { fatal: true }).decode(await readFile(source)));
    await writeFile(output, binary, { flag: "wx", mode: 0o755 });
    console.log(`Linux/i386 ELF32: ${binary.length} bytes`);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
