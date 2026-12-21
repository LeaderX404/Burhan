import assert from "node:assert/strict";
import { spawnSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, writeFileSync, rmSync, existsSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { before, after, test } from "node:test";
import { once } from "node:events";
const root=fileURLToPath(new URL("../",import.meta.url)),env={PATH:"/not-present"};
const dir=mkdtempSync(join(tmpdir(),"burhan-isolation-"));
const driver=join(root,"tools/burhan"),runner=join(root,"wasm/runner/wasm-run"),seed=join(root,"wasm/sovereign/seed1.wasm");
const hello=join(dir,"hello.wasm"),reader=join(dir,"reader.wasm"),writer=join(dir,"writer.wasm"),loop=join(dir,"loop.wasm"),secret=join(dir,"secret.txt");
const hash=p=>createHash("sha256").update(readFileSync(p)).digest("hex");
const pins=()=>[hash(join(root,"Agent.md")),hash(runner)];
function run(bin,args,opts={}) {return spawnSync(bin,args,{env,encoding:"utf8",timeout:45000,...opts});}
function compile(src,out){const r=run(runner,[seed,src,out]);assert.equal(r.status,0,r.stderr);}
before(()=>{
  writeFileSync(secret,"PRIVATE_FILE_SENTINEL");
  compile(join(root,"examples/wasm_hello.burhan"),hello);
  compile(join(root,"tests/native/wasm-isolated-file.burhan"),reader);
  compile(join(root,"tests/native/wasm-isolated-write.burhan"),writer);
  const src=join(dir,"loop.burhan");writeFileSync(src,'طالما حق\n    اجعل ص = 1\nنهاية\n');compile(src,loop);
});
after(()=>rmSync(dir,{recursive:true,force:true}));
const isolated=(path,out,args=[],override=pins(),pin=hash(path))=>run(driver,["run-wasm-isolated",...override,pin,path,out,...args]);
test("isolation supervises real execution, records pins and output digests",()=>{
  const out=join(dir,"audit"),r=isolated(hello,out);
  assert.equal(r.status,0,r.stderr);assert.equal(readFileSync(join(out,"stdout"),"utf8"),"سيادة");
  const intent=readFileSync(join(out,"intent.log"),"utf8"),result=readFileSync(join(out,"result.log"),"utf8");
  for(const pin of [...pins(),hash(hello)])assert(intent.includes(pin));
  assert.match(result,/exit_status=000/);assert(result.includes(hash(join(out,"stdout"))));
  assert.notEqual(isolated(hello,out).status,0,"cannot overwrite journal");
});
test("supervisor rejects incorrect constitution, runner and module digests",()=>{
  const [c,r]=pins();
  for(const [i,p,m] of [[1,["0".repeat(64),r],hash(hello)],[2,[c,"0".repeat(64)],hash(hello)],[3,[c,r,"0".repeat(64)]]]){
    const out=join(dir,"invalid"+i),result=isolated(hello,out,[],p,m);
    assert.notEqual(result.status,0);assert(!existsSync(join(out,"intent.log")));
  }
  const link=join(dir,"link.wasm");symlinkSync(hello,link);
  assert.notEqual(isolated(link,join(dir,"symlink")).status,0);
});
test("untrusted Wasm cannot read a host file, while unisolated legacy ABI can",()=>{
  const normal=run(runner,[reader,secret]);
  assert.equal(normal.status,0,normal.stderr);assert.match(normal.stdout,/PRIVATE_FILE_SENTINEL/);
  const out=join(dir,"denied"),r=isolated(reader,out,[secret]);
  assert.notEqual(readFileSync(join(out,"stdout"),"utf8"),normal.stdout);
  assert.doesNotMatch(readFileSync(join(out,"stdout"),"utf8")+readFileSync(join(out,"stderr"),"utf8"),/PRIVATE_FILE_SENTINEL/);
  assert.equal(readFileSync(secret,"utf8"),"PRIVATE_FILE_SENTINEL");
  assert(existsSync(join(out,"result.log")));
});
test("bounded infinite loop terminates with nonzero status and captured result",{timeout:45000},()=>{
  const out=join(dir,"fuel"),r=isolated(loop,out);
  assert.notEqual(r.status,0);assert.match(readFileSync(join(out,"result.log"),"utf8"),/exit_status=(?!000)\d{3}/);
});
test("external controller can terminate an isolated child independently",{timeout:10000},async t=>{
  const p=spawn(runner,["--isolated",loop],{env,stdio:"ignore"});
  t.after(()=>p.kill("SIGKILL"));
  await new Promise(r=>setTimeout(r,100));
  p.kill("SIGKILL");
  const [code,signal]=await once(p,"close");
  assert.equal(code,null);assert.equal(signal,"SIGKILL");
});

test("isolated guest cannot create or overwrite host files",()=>{
  const target=join(dir,"normal-write.txt");
  const normal=run(runner,[writer,target]);
  assert.equal(normal.status,0,normal.stderr);assert.equal(readFileSync(target,"utf8"),"MODIFIED");
  const denied=join(dir,"new-denied.txt");
  isolated(writer,join(dir,"write-denied"),[denied]);
  assert(!existsSync(denied));
  isolated(writer,join(dir,"overwrite-denied"),[secret]);
  assert.equal(readFileSync(secret,"utf8"),"PRIVATE_FILE_SENTINEL");
});
