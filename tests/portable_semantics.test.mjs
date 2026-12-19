import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { runPortableSource } from "../tools/test-program.mjs";

const decimal = fileURLToPath(new URL("../apps/decimal.burhan", import.meta.url));
const maximum = (1n << 63n) - 1n;
const minimum = -(1n << 63n);
const tools = new Map([
  ["wasm", null],
  ["x86", process.env.BURHAN_X86 ? null : process.env.CARGO || "cargo"],
  ["riscv", process.env.QEMU_RISCV32 || "qemu-riscv32"],
]);

// Independent oracle using arbitrary precision. The Burhan implementation
// never constructs the scaled numerator nor takes abs(i64::MIN).
function oracle(a, b, digits) {
  const magnitude = n => n < 0n ? -n : n;
  const divisor = magnitude(b);
  const scaled = magnitude(a) * (10n ** BigInt(digits));
  const q = (2n * scaled + divisor) / (2n * divisor);
  const raw = String(q).padStart(digits + 1, "0");
  const sign = q && ((a < 0n) !== (b < 0n)) ? "-" : "";
  return sign + (digits ? raw.slice(0, -digits) + "." + raw.slice(-digits) : raw);
}

const cases = [
  [1n, 3n, 18], [-1n, 3n, 18], [1999n, 200n, 2], [-1999n, 200n, 2],
  [995n, 100n, 1], [-995n, 100n, 1], [-5n, 2n, 0], [5n, -2n, 0],
  [1n, 200n, 2], [-1n, 200n, 2], [-1n, 201n, 2], [0n, -1n, 3],
  [minimum, -1n, 2], [minimum, 1n, 2], [minimum, minimum, 18],
  [1n, minimum, 18], [minimum, maximum, 18], [maximum, minimum, 18],
  [maximum, maximum, 0], [maximum, 1n, 18], [0n, minimum, 18],
];
let state = 51461n;
function next() {
  state = (state * 6364136223846793005n + 1442695040888963407n) & ((1n << 64n) - 1n);
  return BigInt.asIntN(64, state);
}
for (let i = 0; i < 47; i++) {
  const a = next(), b = i % 3 ? next() : next() % 10000n;
  cases.push([a, b || 1n, i % 19]);
}
const input = cases.map(row => row.join(",")).join("\r\n"); // Last record has no newline.
const expected = cases.map(row => oracle(...row)).join("\n") + "\n";

for (const [target, executable] of tools) {
  const skip = executable ? spawnSync(executable, ["--version"], { stdio:"ignore", timeout:5000 }).status !== 0 : false;
  test(`Portable fixed decimal satisfies 68 independent exact rational cases on ${target}`, {skip}, async () => {
    const report = await runPortableSource(decimal, target, input);
    assert.equal(report.get(target), expected);
  });
}

test("Portable fixed decimal refuses zero denominators, non-integers and excess precision", async () => {
  await assert.rejects(runPortableSource(decimal, "wasm", "5,0,2"), /لا يجوز أن يكون صفرًا/u);
  await assert.rejects(runPortableSource(decimal, "wasm", "0.5,2,2"), /يتطلب أعدادًا صحيحة/u);
  await assert.rejects(runPortableSource(decimal, "wasm", "1,3,19"), /بين 0 و18/u);
});

test("The Unicode scalar and CRLF input contract agrees with a non-language oracle", async t => {
  const folder = await mkdtemp(join(tmpdir(), "burhan-portable-"));
  t.after(() => rm(folder, { recursive: true, force: true }));
  const file = join(folder, "contract.burhan");
  await writeFile(file, `
اجعل متن = اقرأ()
اطبع_سطر طول(متن)
اطبع_سطر جزء(متن، 1، 4)
اطبع_سطر بدل(متن، ""، "|")
اطبع_سطر مفاتيح({"😀":0، "ع":0، "ﭐ":0، "𐍈":0})
اطبع_سطر طول(اقرأ())
اطبع_سطر اقرأ() == لاشيء
`);
  const scalar = Array.from("مُ🧪𐍈!");
  const output = [String(scalar.length), scalar.slice(1, 4).join(""), "|" + scalar.join("|") + "|",
    "[ع، ﭐ، 𐍈، 😀]", "0", "حق"].join("\n") + "\n";
  for (const [target, executable] of tools) {
    if (executable && spawnSync(executable, ["--version"], { stdio:"ignore", timeout:5000 }).status !== 0) {
      t.diagnostic(`Target unavailable: ${target}`);
      continue;
    }
    assert.equal((await runPortableSource(file, target, scalar.join("") + "\r\n\r\n")).get(target), output, target);
  }
});
