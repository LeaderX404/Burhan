// Run portable pure-Burhan tests and compare complete TAP reports across targets.
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { compile, runModule } from "../wasm/build.mjs";
import { linkProjectFile } from "./source-linker.mjs";

const root = new URL("../", import.meta.url);
const levels = ["x86", "wasm", "riscv"];

export function parseTap(report) {
  if (typeof report !== "string" || Buffer.byteLength(report) > 4 * 1024 * 1024) {
    throw new Error("تقرير TAP خارج الحد.");
  }
  const lines = report.split(/\r?\n/u);
  if (lines.at(-1) === "") lines.pop();
  if (lines.shift() !== "TAP version 14") throw new Error("توقعت TAP version 14.");
  const planPattern = /^1\.\.(0|[1-9][0-9]*)(?: # SKIP [^\p{C}]+)?$/u;
  let plan = null, failed = 0, skipped = 0, count = 0;
  for (const [i, line] of lines.entries()) {
    const planMatch = planPattern.exec(line);
    if (planMatch) {
      if (plan !== null || (i !== 0 && i !== lines.length - 1) ||
          (line.includes(" # SKIP ") && planMatch[1] !== "0")) {
        throw new Error("خطة TAP غير صالحة أو مكررة.");
      }
      plan = Number(planMatch[1]);
      continue;
    }
    const match = /^(ok|not ok) ([1-9][0-9]*) - ([^#\p{C}]+?)(?: # SKIP ([^\p{C}]+))?$/u.exec(line);
    if (!match || Number(match[2]) !== ++count || (match[1] === "not ok" && match[4])) {
      throw new Error(`سطر TAP غير صالح عند النتيجة ${count}.`);
    }
    if (match[4]) skipped++;
    else if (match[1] === "not ok") failed++;
  }
  if (plan !== count) throw new Error("عدد نتائج TAP لا يطابق الخطة.");
  return { count, passed: count - failed - skipped, failed, skipped };
}

function processOutput(command, args, input, name) {
  const r = spawnSync(command, args, { input, cwd: root, timeout: 180000, maxBuffer: 16 * 1024 * 1024 });
  if (r.error) throw r.error;
  if (r.status !== 0) throw new Error(`${name}: ${r.stderr.toString("utf8").trim() || r.status || r.signal}`);
  return r.stdout;
}

export async function runPortableSource(path, selected = "all", input = "") {
  if (typeof input !== "string") throw new TypeError("مدخل برهان يجب أن يكون نصًا.");
  if (selected !== "all" && !levels.includes(selected)) throw new Error("هدف اختبار غير معروف.");
  const source = await linkProjectFile(path);
  const selectedLevels = selected === "all" ? levels : [selected];
  const reports = new Map();
  for (const level of selectedLevels) {
    if (level === "x86") {
      const executable = process.env.BURHAN_X86;
      const cliArgs = ["run", resolve(path)];
      const output = executable
        ? processOutput(executable, cliArgs, input, level)
        : processOutput(process.env.CARGO || "cargo", ["run", "--quiet", "--bin", "burhan_logic_engine", "--", ...cliArgs], input, level);
      reports.set(level, new TextDecoder("utf-8", { fatal: true }).decode(output));
    } else if (level === "wasm") {
      const seed = await readFile(new URL("wasm/compiler.wasm", root));
      reports.set(level, await runModule(await compile(seed, source), input));
    } else {
      const dir = await mkdtemp(join(tmpdir(), "burhan-test-program-"));
      try {
        const qemu = process.env.QEMU_RISCV32 || "qemu-riscv32";
        const seed = fileURLToPath(new URL("riscv/compiler.riscv", root));
        const elf = processOutput(qemu, [seed], Buffer.from(source), "RV32I compiler");
        if (elf.length < 52 || elf.subarray(0, 4).toString("hex") !== "7f454c46" ||
            elf.readUInt16LE(18) !== 243) throw new Error("خرج المترجم ليس ELF لـ RV32I.");
        const file = join(dir, "test.riscv");
        await writeFile(file, elf, { mode: 0o700 });
        reports.set(level, new TextDecoder("utf-8", { fatal: true }).decode(processOutput(qemu, [file], input, level)));
      } finally {
        await rm(dir, { recursive: true, force: true });
      }
    }
  }
  return reports;
}

export async function runProgramTests(path, selected = "all") {
  const reports = await runPortableSource(path, selected);
  const selectedLevels = [...reports.keys()];
  const first = reports.get(selectedLevels[0]);
  const summary = parseTap(first);
  for (const [level, output] of reports) {
    parseTap(output);
    if (output !== first) throw new Error(`تقرير TAP على ${level} يختلف عن ${selectedLevels[0]}.`);
  }
  return { report: first, summary, targets: selectedLevels };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [file, target = "all", ...extra] = process.argv.slice(2);
  try {
    if (!file || extra.length) throw new Error("node tools/test-program.mjs TEST.burhan [all|x86|wasm|riscv]");
    const { report, summary } = await runProgramTests(file, target);
    process.stdout.write(report);
    if (summary.failed) process.exitCode = 1;
  } catch (error) {
    console.error(error.message);
    process.exitCode = 2;
  }
}
