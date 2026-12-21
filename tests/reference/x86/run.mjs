// Byte transport and BRH1 validation only. CPU semantics live in emulator/machine.burhan.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../../../", import.meta.url));
export const seedPath = join(root, "src/bin/bootstrap_compiler.bin");
const RAM = 0x200000, HEADER = 72, OUTPUT = 0x70000, RESULT = 0x1af000;
export const DEFAULT_FUEL = 2_000_000, SELF_HOST_FUEL = 100_000_000;
const reasons = ["invalid", "halted", "step-limit", "unsupported-opcode", "memory-fault", "invalid-input", "console-limit"];
const checked = (r, label) => {
  if (r.error) throw r.error;
  if (r.status !== 0) throw new Error(`${label}: exit ${r.status ?? r.signal}: ${r.stderr?.toString() ?? ""}`);
  return r.stdout;
};

export function buildRunner(dir) {
  const out = join(dir, "x86");
  checked(spawnSync(join(root,"tools/burhan"), ["build-emulator", out], { timeout: 180_000 }), "build x86 runner");
  return join(out, "x86emu");
}
export function withRunner(fn) {
  const temp = mkdtempSync(join(tmpdir(), "burhan-guest-"));
  try { return fn(buildRunner(temp), temp); }
  finally { rmSync(temp, { recursive: true, force: true }); }
}
export function execute(runner, payload, source = Buffer.alloc(0), fuel = DEFAULT_FUEL) {
  if (!Buffer.isBuffer(payload) || !payload.length || payload.length > 0x100000 ||
      !Buffer.isBuffer(source) || source.length > 0x2ffff ||
      !Number.isInteger(fuel) || fuel < 1 || fuel > SELF_HOST_FUEL) {
    throw new Error("Guest request exceeds the supported payload/source/fuel bounds");
  }
  const request = Buffer.alloc(12);
  request.writeUInt32LE(payload.length, 0);
  request.writeUInt32LE(source.length, 4);
  request.writeUInt32LE(fuel, 8);
  const response = checked(spawnSync(runner, [], {
    input: Buffer.concat([request, payload, source]),
    maxBuffer: RAM + HEADER + 0x100000,
    timeout: 120_000,
    env: { PATH: "/not-present" },
  }), "execute x86 guest");
  if (response.length < HEADER + RAM || response.toString("ascii", 0, 4) !== "BXM1")
    throw new Error("Invalid x86 guest response");
  const reason = reasons[response.readUInt32LE(4)];
  const length = response.readUInt32LE(20);
  const steps = response.readUInt32LE(8);
  if (!reason || reason === "invalid" || steps > fuel || length > 0x100000 ||
      response.length !== HEADER + RAM + length) throw new Error("Invalid x86 guest response bounds");
  const registers = Object.fromEntries(["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi"]
    .map((name, i) => [name, response.readUInt32LE(24 + i * 4)]));
  return {
    reason, steps, eip: response.readUInt32LE(12), detail: response.readUInt32LE(16),
    registers, flags: ["zf", "sf", "cf", "of"].map((_, i) => response.readUInt32LE(56 + i * 4)),
    ram: response.subarray(HEADER, HEADER + RAM), console: response.subarray(HEADER + RAM),
  };
}
export function requireHalt(result) {
  if (result.reason !== "halted") throw new Error(`Guest stopped: ${result.reason}, EIP=0x${result.eip.toString(16)}, detail=0x${result.detail.toString(16)}`);
  return result;
}
export function compileStage1(runner, source, seed = readFileSync(seedPath), fuel = DEFAULT_FUEL) {
  if (!Buffer.isBuffer(source) || source.includes(0) || source.length > 0x2ffff)
    throw new Error("Invalid Stage-1 source: NUL or size limit");
  const execution = requireHalt(execute(runner, seed, source, fuel));
  const { ram, registers } = execution;
  const field = i => ram.readUInt32LE(RESULT + i * 4);
  if (field(0) !== 0x31485242) throw new Error("Guest did not publish a BRH1 result");
  const status = field(1), length = field(2), offset = field(3), code = field(4);
  if (status !== 1) {
    if (![2, 3].includes(status) || offset > source.length)
      throw new Error("Invalid BRH1 rejection record");
    const prefix = source.subarray(0, offset);
    const line = 1 + prefix.filter(b => b === 10).length;
    const column = 1 + prefix.subarray(prefix.lastIndexOf(10) + 1).filter(b => (b & 0xc0) !== 0x80).length;
    throw new Error(`Stage-1 rejected source (line=${line}, column=${column}, status=${status}, error_code=${code}, source_offset=${offset})`);
  }
  if (offset !== 0xffffffff || code !== 0 || length < 2 || length > 0x30000 ||
      registers.edi !== OUTPUT + length - 2 ||
      ram[OUTPUT + length - 2] !== 0xcd || ram[OUTPUT + length - 1] !== 0x20)
    throw new Error("Inconsistent BRH1 success record");
  return Buffer.from(ram.subarray(OUTPUT, OUTPUT + length));
}
export function readSource(path) {
  const bytes = readFileSync(path);
  return bytes.at(-1) === 10 ? bytes : Buffer.concat([bytes, Buffer.from("\n")]);
}
export function reproduce(runner, seed = readFileSync(seedPath), source = readFileSync(join(root, "compiler.burhan"))) {
  let generation = seed;
  for (let i = 2; i <= 4; i++) {
    const next = compileStage1(runner, source, generation, SELF_HOST_FUEL);
    if (!next.equals(seed)) throw new Error(`Stage-1 Seed-${i} differs from Seed-1`);
    generation = next;
  }
  return generation;
}
export function biosImage(temp, source, output, run = false) {
  // Preserve the existing sovereign BIOS builder, not an alternative disk model.
  const builder = join(temp, "bios-builder");
  checked(spawnSync(join(root, "linux/x86_64/seed1"), [join(root, "bios/i386/build.burhan"), builder], { timeout: 120_000 }), "compile BIOS builder");
  const seedHex = join(temp, "seed.hex");
  writeFileSync(seedHex, readFileSync(seedPath).toString("hex"));
  checked(spawnSync(builder, [seedHex, resolve(source), resolve(output), ...(run ? ["--run"] : [])], {
    timeout: 120_000, env: { PATH: "/not-present" },
  }), "build BIOS image");
}
// Compatibility entry point only; the independent BXM1 functions above remain
// reference helpers for tests, not an alternative production CLI.
export function main(args) {
  const [command, ...rest] = args;
  const valid =
    (command === "--emit-stage1" && rest.length === 2) ||
    (command === "--run-stage1" && rest.length === 1) ||
    (command === "--self-host" && rest.length <= 1) ||
    (command === "--reproduce-from" && rest.length === 3) ||
    (command === "--bios-image" && (rest.length === 2 || (rest.length === 3 && rest[2] === "--run")));
  if (!valid) throw new Error("Use tools/burhan with a Stage-1 command");
  checked(spawnSync(join(root, "tools/burhan"), args, { stdio: "inherit", timeout: 600_000 }), "native Stage-1 CLI");
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try { main(process.argv.slice(2)); }
  catch (error) { console.error(error.message); process.exitCode = 1; }
}
