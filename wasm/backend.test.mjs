import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { compile, verify } from "./build.mjs";
import { runModule } from "./runtime.mjs";

const seed = await readFile(new URL("./compiler.wasm", import.meta.url));

test("native WASM implements the minimum language and native calls", async () => {
  const source = `اجعل عدد = 0
طالما عدد < 4
    اجعل عدد = عدد + 1
نهاية
إن عدد == 4 و عدد != 3 و عدد > 0
    اطبع_سطر "سيادة"
نهاية
اقفز إلى بقي
اطبع "خطأ"
بقي:
دالة جواب()
    أرجع 42
نهاية
اطبع_سطر جواب()
`;
  const bytes = await compile(seed, source);
  assert.deepEqual([...bytes.slice(0, 8)], [0, 97, 115, 109, 1, 0, 0, 0]);
  const mod = await WebAssembly.compile(bytes);
  assert.deepEqual(WebAssembly.Module.imports(mod), [{ module: "burhan", name: "svc", kind: "function" }]);
  assert.equal(await runModule(mod), "سيادة\n42\n");
});

test("rejects bad label scope and malformed source with Arabic diagnostics", async () => {
  await assert.rejects(compile(seed, "اقفز إلى غائب\n"), /السطر 1.*علامة قفز.*غائب/u);
  await assert.rejects(compile(seed, 'دالة د()\nاقفز إلى عام\nنهاية\nعام:\n'), /ضمن هذا النطاق/u);
  await assert.rejects(compile(seed, 'اطبع "غير مغلق'), /السطر 1.*نص غير مغلق/u);
});

test("observes a fuel limit on Wasm-native loops", async () => {
  const bytes = await compile(seed, "طالما حق\nنهاية\n");
  await assert.rejects(runModule(bytes, "", { fuel: 20 }), /وقود|حد/u);
});

test("Wasm reproduces the same linked compiler, including constant section", async () => {
  assert.equal((await verify(seed)).length, seed.length);
});
