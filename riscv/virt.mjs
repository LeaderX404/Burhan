import { readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { readBurhan, runBurhan } from "./build.mjs";

export async function buildVirt(sourceBytes) {
  const input = Buffer.from(sourceBytes);
  if (input.length > 2047) throw new RangeError("مصدر مثال virt يتجاوز 2047 بايت.");
  new TextDecoder("utf-8", { fatal: true }).decode(input);
  const source = (await Promise.all(["encoder.burhan", "literal.burhan", "virt.burhan"].map(readBurhan))).join("\n");
  const hex = (await runBurhan(source, input.toString("hex"))).trim();
  if (!/^7f454c46(?:[0-9a-f]{2})+$/u.test(hex)) throw new Error("خرج virt ليس ELF32 صالحًا.");
  return Buffer.from(hex, "hex");
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    const [source = new URL("./hello.burhan", import.meta.url), output = "hello-virt.elf", ...extra] = process.argv.slice(2);
    if (extra.length) throw new Error("node riscv/virt.mjs [HELLO_SOURCE HELLO_VIRT_ELF]");
    await writeFile(output, await buildVirt(await readFile(source)));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
