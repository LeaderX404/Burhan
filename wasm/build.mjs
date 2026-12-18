import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { packTransport } from "./transport.mjs";
import { runModule } from "./runtime.mjs";

const root = new URL("../", import.meta.url);
const seedPath = new URL("./compiler.wasm", import.meta.url);
const linked = async () => {
  const front = await readFile(new URL("apps/compiler.burhan", root), "utf8");
  const back = await readFile(new URL("./compiler_wasm.burhan", import.meta.url), "utf8");
  const sink = 'اطبع صل(شيفرة, "\\n") + "\\n"';
  assert(front.trimEnd().endsWith(sink), "The shared frontend's output hook changed");
  return back.trimEnd() + "\n\n" + front.trimEnd().slice(0, -sink.length) + "اطبع أصدر_واسم(شيفرة)\n";
};

export async function compile(seed, source) {
  return packTransport(await runModule(seed, source));
}

async function stageZero(path) {
  const tmp = await mkdtemp(join(tmpdir(), "burhan-wasm-"));
  try {
    const input = join(tmp, "compiler.burhan");
    await writeFile(input, await linked());
    const result = spawnSync(process.env.CARGO || "cargo", [
      "run", "--quiet", "--bin", "burhan_bootstrap", "--", "--rebuild-wasm-seed",
      input, fileURLToPath(path),
    ], { cwd: root, stdio: "inherit" });
    if (result.status !== 0) throw result.error ?? new Error("فشل Stage-0.");
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

export async function verify(seed, directory) {
  seed ??= await readFile(seedPath);
  const source = await linked();
  const second = await compile(seed, source);
  const third = await compile(second, source);
  assert.deepEqual(second, Uint8Array.from(seed), "Seed-1 differs from Seed-2");
  assert.deepEqual(third, second, "Seed-2 differs from Seed-3");
  if (directory) {
    await mkdir(directory, { recursive: true });
    await writeFile(join(directory, "compiler_wasm_2.wasm"), second);
    await writeFile(join(directory, "compiler_wasm_3.wasm"), third);
  }
  console.log(`Source: ${Buffer.byteLength(source)} bytes`);
  console.log(`WASM Seed-1 = Seed-2 = Seed-3: ${third.length} bytes; byte-for-byte`);
  return third;
}

const [command, input, output] = process.argv.slice(2);
if (process.argv[1] && import.meta.url === new URL(process.argv[1], "file:").href) {
  if (command === "bootstrap") {
    await stageZero(seedPath);
    await verify();
  } else if (command === "verify" && !output) {
    await verify(undefined, input);
  } else if (command === "compile" && input && output) {
    const binary = await compile(await readFile(seedPath), await readFile(input, "utf8"));
    await writeFile(output, binary);
    console.log(`WASM: ${binary.length} bytes`);
  } else {
    console.error("node wasm/build.mjs bootstrap | verify [OUTPUT_DIRECTORY] | compile SOURCE OUTPUT");
    process.exitCode = 2;
  }
}
