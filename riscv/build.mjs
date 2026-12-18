import { chmod, readFile, writeFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import { compile, runModule } from "../wasm/build.mjs";

const here = name => new URL(name, import.meta.url);
const seed = () => readFile(here("../wasm/compiler.wasm"));

export async function runBurhan(source, input = "") {
  return runModule(await compile(await seed(), source), input);
}

export const readBurhan = name => readFile(here(name), "utf8");

export async function build(sourceBytes) {
  const input = Buffer.from(sourceBytes);
  if (input.length > 2047) throw new RangeError("مصدر PoC يتجاوز 2047 بايت.");
  // Validate, but leave UTF-8 untouched. The guest parses and emits the ELF.
  new TextDecoder("utf-8", { fatal: true }).decode(input);
  const source = (await readBurhan("encoder.burhan")) + "\n" + await readBurhan("compiler_riscv.burhan");
  const hex = (await runBurhan(source, input.toString("hex"))).trim();
  if (!/^7f454c46(?:[0-9a-f]{2})+$/u.test(hex)) throw new Error("خرج RV32I غير صالح.");
  return Buffer.from(hex, "hex");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [input = here("hello.burhan"), output = "hello.riscv", ...extra] = process.argv.slice(2);
  try {
    if (extra.length) throw new Error("node riscv/build.mjs [input.burhan output.riscv]");
    const elf = await build(await readFile(input));
    await writeFile(output, elf, { mode: 0o755 });
    await chmod(output, 0o755);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
