import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { compile, verify, runModule, bootstrapWasm } from "./reference/wasm/build.mjs";

const seed = await readFile(new URL("../wasm/compiler.wasm", import.meta.url));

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

const readSource = path => readFile(new URL("../" + path, import.meta.url), "utf8");
let dialogueModule;
async function dialogue(action, state = "", raw = "") {
  dialogueModule ??= (async () => {
    const [library, source] = await Promise.all([
      readSource("apps/lib/text.burhan"),
      readSource("apps/na7w.burhan"),
    ]);
    const linked = library.trimEnd() + "\n" + source.replace(/^استورد "برهان\/نصوص"\s*$/mu, "");
    return WebAssembly.compile(await compile(seed, linked));
  })();
  const module = await dialogueModule;
  const event = JSON.parse(await runModule(module, `@burhan-dialog-v1\n${action}\n${state}\n${raw}`));
  assert.equal(typeof event.state, "string");
  assert.doesNotMatch(event.state, /[\r\n]/u);
  assert.equal(typeof event.question, "string");
  assert.equal(typeof event.output, "string");
  assert.equal(typeof event.explicit, "string");
  assert.ok(Array.isArray(event.options));
  if (event.kind !== "done") {
    assert.equal(event.output, "");
    assert.equal(event.explicit, "");
  }
  return event;
}

test("na7w opens deterministic repair; only a confirmed candidate prints", async () => {
  const repair = await dialogue("command", "", "اكتوب مرحبا");
  assert.equal(repair.kind, "repair");
  assert.match(repair.question, /لم أفهم «اكتوب»/u);
  assert.match(repair.options[0].label, /اطبع/u);
  assert.match(repair.options[1].label, /اكتب/u);
  assert.ok(repair.options.some(option => option.id === "3"));
  assert.deepEqual(await dialogue("command", "", "اكتوب مرحبا"), repair);
  assert.notEqual((await dialogue("command", repair.state, "ليكن الاسم مزيف")).kind, "done");
  // Choosing a candidate must not execute or learn it before explicit confirmation.
  const premature = await dialogue("reply", repair.state, "نعم");
  assert.equal(premature.kind, "repair");
  assert.equal(premature.output, "");
  const selection = await dialogue("reply", premature.state, "1");
  assert.equal(selection.kind, "confirm");
  assert.equal(selection.output, "");
  const cancelled = await dialogue("reply", selection.state, "لا");
  assert.notEqual(cancelled.kind, "done");
  assert.equal((await dialogue("command", cancelled.state, "اكتوب جديد")).kind, "repair");
  const approved = await dialogue("reply", selection.state, "نعم");
  assert.equal(approved.kind, "done");
  assert.equal(approved.output.trimEnd(), "مرحبا");
  assert.equal((await runModule(await compile(seed, approved.explicit))).trimEnd(), "مرحبا");
  const alias = await dialogue("command", approved.state, "اكتوب جديد");
  assert.equal(alias.kind, "confirm");
  assert.equal((await dialogue("reply", alias.state, "نعم")).output.trimEnd(), "جديد");
});

test("three rejected rounds expire without printing or retaining the alias", async () => {
  let current = await dialogue("command", "", "اكتوب مرحبا");
  for (let i = 0; i < 3; i++) {
    assert.equal(current.kind, "repair");
    current = await dialogue("reply", current.state, i === 0 ? "3" : "لا");
  }
  assert.notEqual(current.kind, "done");
  assert.equal(current.question, "اعتذر لم أفهم طلبك. يمكنك التواصل مع الدعم");
  assert.equal((await dialogue("command", current.state, "اكتوب جديد")).kind, "repair");
  const open = await dialogue("command", "", "افتح دفتر");
  assert.equal(open.kind, "repair");
  assert.doesNotMatch(open.explicit, /افتح|اقرأ_ملف/u);
  assert.match(open.question, /فتح|تفتحه/u);
  assert.notEqual((await dialogue("reply", open.state, "نعم")).kind, "done");
});

test("the name choice is scoped to one session; a pending assignment never writes", async () => {
  const repair = await dialogue("command", "", "اسمي أحمد");
  assert.match(repair.question, /هل تقصد: \[1\] المتغير «اسم» \[2\] متغير خاص بك أنشئه؟/u);
  const result = await dialogue("reply", repair.state, "1");
  assert.equal(result.kind, "done");
  assert.equal(result.output.trimEnd(), "تم.");
  const pending = await dialogue("command", result.state, "ليكن الاسم دخيل");
  assert.equal(pending.kind, "confirm");
  const cancelled = await dialogue("reply", pending.state, "لا");
  assert.notEqual(cancelled.kind, "done");
  const q = await dialogue("command", cancelled.state, "ما هو الاسم؟");
  assert.equal(q.kind, "confirm");
  assert.equal((await dialogue("reply", q.state, "نعم")).output.trimEnd(), "أحمد");
  assert.equal((await dialogue("command", result.state, "اسمي ليلى")).kind, "confirm");
  const reset = await dialogue("reset", result.state);
  assert.equal(reset.kind, "idle");
  assert.equal((await dialogue("command", reset.state, "اسمي ليلى")).kind, "repair");
});

test("the natural notebook examples agree with their compiled explicit forms", async () => {
  for (const [input, output] of [
    ["احسب 3 + 5", "8"],
    ["كرر 3 مرات: اطبع مرحبا", "مرحبا\nمرحبا\nمرحبا"],
    ["كل إنسان فان. سقراط إنسان.", "سقراط فان"],
    ['اطبع مرحبا "س" \\ هنا', 'مرحبا "س" \\ هنا'],
  ]) {
    const waiting = await dialogue("command", "", input);
    assert.equal(waiting.kind, "confirm", input);
    const result = await dialogue("reply", waiting.state, "نعم");
    assert.equal(result.kind, "done", input);
    assert.equal(result.output.trimEnd(), output, input);
    assert.equal((await runModule(await compile(seed, result.explicit))).trimEnd(), output, input);
  }
});

// Preserve the independent legacy cross-bootstrap check while its ABI remains.
test("native cross-bootstrap reproduces the pinned legacy WASM compiler", async () => {
  assert.deepEqual(Buffer.from(await bootstrapWasm()), seed);
});
