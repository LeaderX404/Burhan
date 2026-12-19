// Resolve QEMU once, before the seed checks remove PATH. Never let execvp
// interpret an unsupported ELF as a shell script on non-i386 hosts.
import { spawnSync } from "node:child_process";
import { resolve, delimiter } from "node:path";

const requested = process.env.QEMU_I386;
const native = process.platform === "linux" &&
  (process.arch === "ia32" || process.env.BURHAN_NATIVE_I386 === "1");
const names = requested ? [requested] : native ? [] : ["qemu-i386", "qemu-i386-static"];
const candidates = names.flatMap(name => name.includes("/") ? [resolve(name)] :
  (process.env.PATH ?? "").split(delimiter).filter(Boolean).map(dir => resolve(dir, name)));
export const qemu = candidates.find(path =>
  spawnSync(path, ["--version"], { timeout: 5000, stdio: "ignore" }).status === 0);
if (requested && !qemu) throw new Error("QEMU_I386 unavailable: " + requested);
export const unavailable = !qemu && !native ?
  "Install qemu-i386 or set BURHAN_NATIVE_I386=1 on Linux with i386 support" : false;

export function invokeLinux(binary, args, options = {}) {
  if (unavailable) throw new Error(unavailable);
  return spawnSync(qemu ?? binary, qemu ? [binary, ...args] : args,
    { timeout: 10000, ...options });
}
