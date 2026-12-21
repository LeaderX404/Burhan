// Native hosted tools and the Stage-1 runner. Never fall back to a Rust parser.
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { root, main as stage1 } from "../x86/run.mjs";
const [command, ...args] = process.argv.slice(2);
const seed = join(root, "linux/x86_64/seed1");
function runProgram(file, parameters = [], stdio = "inherit") {
  const run = spawnSync(file, parameters, { stdio });
  if (run.error) throw run.error;
  if (run.status !== 0) throw new Error(`Process failed: ${run.status ?? run.signal}`);
}
function hosted(source, parameters) {
  const temporary = mkdtempSync(join(tmpdir(), "burhan-hosted-"));
  try {
    const exe = join(temporary, "program");
    runProgram(seed, [resolve(source), "-o", exe], ["ignore", "ignore", "inherit"]);
    runProgram(exe, parameters);
  } finally { rmSync(temporary, {recursive: true, force: true}); }
}
try {
  if (process.platform !== "linux" || process.arch !== "x64")
    throw new Error("This native tool entry point currently requires Linux x86-64");
  if (command === "check" && args.length === 1) runProgram(seed, ["--check", resolve(args[0])]);
  else if (command === "compile" && args.length === 2) runProgram(seed, [resolve(args[0]), "-o", resolve(args[1])]);
  else if (command === "package" && args.length === 2)
    runProgram(seed, ["--package", resolve(args[0]), resolve(args[1])]);
  else if (command === "run-package" && (args.length === 1 || (args.length === 3 && args[1] === "--bfs")))
    runProgram(seed, ["--run-package", resolve(args[0]), ...(args.length === 3 ? ["--bfs", resolve(args[2])] : [])]);
  else if (command === "run" && args.length >= 1) {
    hosted(args[0], args.slice(1));
  } else if (["--run-stage1", "--emit-stage1", "--self-host", "--reproduce-from", "--bios-image"].includes(command)) {
    stage1([command, ...args]);
  } else {
    throw new Error("Usage: node tools/burhan.mjs check SOURCE | compile SOURCE ELF | package SOURCE OUTPUT.brh | run-package PACKAGE [--bfs IMAGE] | run SOURCE [ARGS...] | --emit-stage1 SOURCE OUTPUT | --run-stage1 SOURCE | --self-host [OUTPUT] | --bios-image SOURCE IMAGE [--run]");
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
