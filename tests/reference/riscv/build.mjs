import { chmod, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { compile, runModule } from "../wasm/build.mjs";
import { linkedCompiler } from "./link.mjs";

const here = name => new URL(name, new URL("../../../riscv/", import.meta.url));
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
  const source = (await readBurhan("encoder.burhan")) + "\n" + await readBurhan("poc.burhan");
  const hex = (await runBurhan(source, input.toString("hex"))).trim();
  if (!/^7f454c46(?:[0-9a-f]{2})+$/u.test(hex)) throw new Error("خرج RV32I غير صالح.");
  return Buffer.from(hex, "hex");
}

let guestBackend;
export async function emit(source) {
  guestBackend ??= (async () => WebAssembly.compile(await compile(await seed(), await linkedCompiler())))();
  return runModule(await guestBackend, source);
}

function checked(command, args, options = {}) {
  const r = spawnSync(command, args, { ...options, stdio: "inherit" });
  if (r.status !== 0) throw r.error ?? new Error(`${command}: exit=${r.status ?? r.signal}`);
}

// The shipped RV32I seed compiles and packages ELF by itself. Node is an
// optional convenience launcher; neither it nor a template is part of codegen.
export function compileFile(sourcePath, output) {
  const seedPath = fileURLToPath(here("rv32i/seed1"));
  const native = process.env.BURHAN_NATIVE_RV32 === "1";
  checked(native ? seedPath : process.env.QEMU_RISCV32 ?? "qemu-riscv32",
    native ? [sourcePath, output] : ["-cpu", "rv32i", seedPath, sourcePath, output]);
}

export async function compileApplication(source, output) {
  const dir = await mkdtemp(join(tmpdir(), "burhan-rv-build-"));
  try {
    const path = join(dir, "application.burhan");
    await writeFile(path, source);
    compileFile(path, output);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, ...args] = process.argv.slice(2);
  try {
    if (command === "compile" && args.length === 2) {
      compileFile(...args);
    } else if (command === "linked" && args.length === 1) {
      await writeFile(args[0], await linkedCompiler());
    } else if (!["compile", "bootstrap", "linked"].includes(command) && args.length <= 1) {
      const output = args[0] ?? "hello.riscv";
      const elf = await build(await readFile(command ?? here("hello.burhan")));
      await writeFile(output, elf, { mode: 0o755 });
      await chmod(output, 0o755);
    } else {
      throw new Error("node riscv/build.mjs compile SOURCE ELF | linked OUT | [HELLO_SOURCE HELLO_ELF]");
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
