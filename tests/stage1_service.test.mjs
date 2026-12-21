import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { root, seedPath } from "../x86/run.mjs";

const dir = mkdtempSync(join(tmpdir(), "burhan-service57-"));
const compiler = join(root, "linux/x86_64/seed1");
const app = join(dir, "asm");
function compile(source, exe) {
  const result = spawnSync(compiler, [source, "-o", exe], {encoding:"utf8"});
  assert.equal(result.status, 0, result.stderr);
}
function run(exe, input = "") {
  return spawnSync(exe, [], {input, encoding:"utf8", env:{PATH:"/not-present"}, timeout:120000});
}
before(() => compile(join(root, "apps/asm.burhan"), app));
after(() => rmSync(dir, {recursive:true, force:true}));

test("service 57 runs inside a standalone ELF, including missing final LF", () => {
  const result = run(app, "احمل 5 في المسجل_الأول");
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, "B8 05 00 00 00 CD 20\n");
});
test("service 57 is independent of application name and resets guest state on every call", () => {
  const source = join(dir, "arbitrary.burhan"), exe = join(dir, "arbitrary");
  writeFileSync(source, 'اجعل أ = بايتات_التجميع("احمل 5 في المسجل_الأول")\nاجعل ب = بايتات_التجميع("احمل 9 في المسجل_الأول")\nاطبع_سطر أ[1]، ب[1]، أ[1]\n');
  compile(source, exe);
  const result = run(exe);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout, "595\n");
});
test("service 57 rejects malformed source, NUL and oversized source", () => {
  for (const input of ["كلمة_غير_معروفة", Buffer.from([0]), " ".repeat(196608)]) {
    const result = run(app, input);
    assert.notEqual(result.status, 0);
    assert.equal(result.stdout, "");
    assert.match(result.stderr, /Stage-1/);
  }
  const rejected = run(app, "كلمة_غير_معروفة");
  assert.match(rejected.stderr, /السطر 1، العمود 1/);
});
test("service 57 reproduces the pinned Stage-1 compiler byte for byte", () => {
  const result = run(app, readFileSync(join(root, "compiler.burhan")));
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(Buffer.from(result.stdout.replace(/\s/g, ""), "hex"), readFileSync(seedPath));
});
