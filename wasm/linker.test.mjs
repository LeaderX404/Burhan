import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { compile } from "./build.mjs";
import { linkProgram } from "./linker.mjs";
import { runModule } from "./runtime.mjs";

test("bundled proof runs in native WASM, with no duplicate import or network resolution", async () => {
  const source = await readFile(new URL("../apps/qiyas.burhan", import.meta.url), "utf8");
  const compiler = await readFile(new URL("./compiler.wasm", import.meta.url));
  const loaded = [];
  const load = name => {
    loaded.push(name);
    return readFile(new URL(`../apps/lib/${name}`, import.meta.url), "utf8");
  };
  const linked = await linkProgram('استورد "برهان@0.1.0/نصوص"\n' + source, load);
  const wasm = await compile(compiler, linked.source);
  const stdout = await runModule(wasm, "كل إنسان فان\nسقراط إنسان\n");
  assert.match(stdout, /^النتيجة: سقراط فان/u);
  assert.deepEqual(loaded, ["text.burhan", "istidlal.burhan"]);

  await assert.rejects(linkProgram('استورد "برهان/../دفتر"', load), /استورد وحدة/u);
  await assert.rejects(linkProgram('استورد "برهان@9.1.0/نصوص"', load), /نسخة المكتبة/u);
  assert.deepEqual(loaded, ["text.burhan", "istidlal.burhan"]);
});
