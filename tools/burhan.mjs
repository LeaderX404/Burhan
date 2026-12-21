// Compatibility entry point; the native CLI requires no Node.
import { spawnSync } from "node:child_process";
import { join } from "node:path";
import { root, main as stage1 } from "../x86/run.mjs";
const args = process.argv.slice(2);
try {
  if (["--run-stage1", "--emit-stage1", "--self-host", "--reproduce-from", "--bios-image"].includes(args[0])) {
    stage1(args);
  } else {
    const r = spawnSync(join(root, "tools/burhan"), args, { stdio: "inherit" });
    if (r.error) throw r.error;
    process.exitCode = r.status ?? 1;
  }
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
