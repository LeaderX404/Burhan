// Historical compatibility entry point. The native driver owns all commands.
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
const driver = fileURLToPath(new URL("./burhan", import.meta.url));
const result = spawnSync(driver, process.argv.slice(2), { stdio: "inherit" });
if (result.error) console.error(result.error.message);
process.exitCode = result.status ?? 1;
