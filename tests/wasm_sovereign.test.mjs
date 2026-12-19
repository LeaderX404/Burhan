import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { runBrowser } from "../wasm/sovereign/browser.mjs";

const root=new URL("../",import.meta.url);
const seed=await readFile(new URL("wasm/sovereign/seed1.wasm",root));
test("self-contained WebAssembly compiler imports only byte I/O",async()=>{
  const module=await WebAssembly.compile(seed);
  assert.deepEqual(WebAssembly.Module.imports(module),[{module:"burhan",name:"syscall",kind:"function"}]);
  assert.deepEqual(WebAssembly.Module.exports(module),[{name:"memory",kind:"memory"},{name:"run",kind:"function"}]);
  const pin=await readFile(new URL("wasm/sovereign/SHA256SUMS",root),"utf8");
  assert.equal(pin,createHash("sha256").update(seed).digest("hex")+"  seed1.wasm\n");
});
test("browser adapter compiles and runs real Arabic programs including local imports",async()=>{
  const files=new Map([["main.burhan",'استورد "module.burhan"\nاطبع_سطر قيمة()\n'],["module.burhan","دالة قيمة()\nأرجع 42\nنهاية\n"]]);
  const built=await runBrowser(seed,{args:["main.burhan"],files});
  assert.equal(built.status,0,built.stderr);
  const app=built.files.get("main.wasm");
  assert.ok(WebAssembly.validate(app));
  const result=await runBrowser(app);
  assert.equal(result.status,0,result.stderr);
  assert.equal(result.stdout,"42\n");
  const reject=await runBrowser(seed,{args:["main.burhan"],files:built.files});
  assert.equal(reject.status,1);
  assert.deepEqual(reject.files.get("main.wasm"),app);
});
test("browser adapter runs qiyas from seed including embedded standard library",async()=>{
  const src=await readFile(new URL("apps/qiyas.burhan",root),"utf8");
  const compiled=await runBrowser(seed,{args:["qiyas.burhan"],files:new Map([["qiyas.burhan",src]])});
  assert.equal(compiled.status,0,compiled.stderr);
  const result=await runBrowser(compiled.files.get("qiyas.wasm"),{input:"كل إنسان فان\nسقراط إنسان\n"});
  assert.equal(result.stdout,"النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n");
});
