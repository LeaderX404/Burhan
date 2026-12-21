// Resolve QEMU once, before the seed checks remove PATH. Never let execvp
// interpret an unsupported ELF as a shell script on non-i386 hosts.
import { spawnSync } from "node:child_process";
import { resolve, delimiter } from "node:path";
import { fileURLToPath } from "node:url";
export const wasm = process.env.BURHAN_TEST_WASM === "1";
const adapter = fileURLToPath(new URL("./reference/wasm/sovereign/run.mjs", import.meta.url));

export const arm64 = process.env.BURHAN_TEST_ARM64 === "1";
export const x64 = process.env.BURHAN_TEST_X64 === "1";
export const strictRv32 = process.env.BURHAN_TEST_RV32I === "1";
const extendedRv32 = process.env.BURHAN_TEST_RV32 === "1";
if ([x64,arm64,wasm,strictRv32,extendedRv32].filter(Boolean).length > 1) throw new Error("Select exactly one runtime target");
if (x64 && (process.platform !== "linux" || process.arch !== "x64")) throw new Error("Native Linux x86-64 required");
export const rv32 = strictRv32 || extendedRv32;
const requested = x64 ? undefined : arm64 ? process.env.QEMU_AARCH64 : rv32 ? process.env.QEMU_RISCV32 : process.env.QEMU_I386;
const native = process.platform === "linux" &&
  (x64 || (arm64 ? process.arch === "arm64" : rv32 ? process.env.BURHAN_NATIVE_RV32 === "1" :
    (process.arch === "ia32" || process.env.BURHAN_NATIVE_I386 === "1")));
const names = requested ? [requested] : native ? [] : (arm64 ? ["qemu-aarch64", "qemu-aarch64-static"] : rv32 ? ["qemu-riscv32", "qemu-riscv32-static"] : ["qemu-i386", "qemu-i386-static"]);
const candidates = names.flatMap(name => name.includes("/") ? [resolve(name)] :
  (process.env.PATH ?? "").split(delimiter).filter(Boolean).map(dir => resolve(dir, name)));
export const qemu = candidates.find(path =>
  spawnSync(path, ["--version"], { timeout: 5000, stdio: "ignore" }).status === 0);
if (requested && !qemu) throw new Error("Requested QEMU unavailable: " + requested);
export const unavailable = !wasm && !qemu && !native ?
  (arm64 ? "Install qemu-aarch64 or run on Linux ARM64" : rv32 ? "Install qemu-riscv32 or set BURHAN_NATIVE_RV32=1" : "Install qemu-i386 or set BURHAN_NATIVE_I386=1 on Linux with i386 support") : false;

if (arm64 && unavailable) throw new Error(unavailable);

export function invokeLinux(binary, args, options = {}) {
  if (wasm) return spawnSync(process.execPath,[adapter,binary,...args], {timeout: 10000,...options});
  if (unavailable) throw new Error(unavailable);
  return spawnSync(qemu ?? binary, qemu ? [...(strictRv32 ? ["-cpu","rv32i"] : []), binary, ...args] : args,
    { timeout: 10000, ...options });
}
