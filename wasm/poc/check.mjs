import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { runModule } from "./demo.mjs";
import { emitPrint } from "./emit.mjs";

const source = await readFile(new URL("./hello.burhan", import.meta.url), "utf8");
const checked = await readFile(new URL("./hello.wasm", import.meta.url));
assert.deepEqual(emitPrint(source), Uint8Array.from(checked));
for (const [code, expected] of [[source, "سيادة"], ['اطبع "لغة 🌙"', "لغة 🌙"]]) {
  const bytes = emitPrint(code);
  assert.deepEqual([...bytes.slice(0, 8)], [0, 97, 115, 109, 1, 0, 0, 0]);
  assert(WebAssembly.validate(bytes));
  let printed = "";
  await runModule(bytes, part => { printed += part; });
  assert.equal(printed, expected);
  console.log(`WASM validation OK (${bytes.length} bytes): ${printed}`);
}
