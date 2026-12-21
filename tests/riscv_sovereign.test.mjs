import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile, writeFile, mkdtemp, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve, delimiter } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { spawnSync } from "node:child_process";

const root=fileURLToPath(new URL("../",import.meta.url));
const strict=process.env.BURHAN_TEST_RV32I==="1";
const profile=strict?"rv32i":"rv32";
const seed=join(root,"riscv",profile,"seed1");
const requested=process.env.QEMU_RISCV32??"qemu-riscv32";
const candidates=requested.includes("/")?[resolve(requested)]:
  (process.env.PATH??"").split(delimiter).filter(Boolean).map(dir=>resolve(dir,requested));
const runner=candidates.find(path=>spawnSync(path,["--version"],{stdio:"ignore"}).status===0);
if(process.env.QEMU_RISCV32&&!runner)throw new Error("QEMU_RISCV32 unavailable: "+requested);
const available=Boolean(runner);
const skip=available?false:"QEMU RV32 unavailable";
function invoke(exe,args=[],input){
  return spawnSync(runner,[...(strict?["-cpu","rv32i"]:[]),exe,...args],{env:{PATH:"/not-present"},input,timeout:120000});
}
async function directory(t){
  const p=await mkdtemp(join(tmpdir(),"burhan-rv32-"));
  t.after(()=>rm(p,{recursive:true,force:true}));return p;
}
function okay(r){assert.equal(r.status,0,r.stderr?.toString());return r.stdout.toString();}
test((strict?"RV32I":"RV32IMFD")+" pinned seed, ELF32 RISC-V static headers and hash",async()=>{
  const buf=await readFile(seed);
  assert.equal(buf.readUInt16LE(18),243);
  assert.equal(buf.readUInt32LE(36),strict?0:4);
  assert.equal(await readFile(join(root,"riscv",profile,"SHA256SUMS"),"utf8"),createHash("sha256").update(buf).digest("hex")+"  seed1\n");
  const ph=buf.readUInt32LE(28), size=buf.readUInt16LE(42);
  assert.deepEqual(Array.from({length:buf.readUInt16LE(44)},(_,i)=>[buf.readUInt32LE(ph+i*size),buf.readUInt32LE(ph+i*size+24)]),[[1,5],[1,6],[1,5],[0x6474e551,6]]);
});
test("RV32 seed compiles real applications with embedded library imports", {skip},async t=>{
  const p=await directory(t);
  for(const [name,input,expect] of [
    ["qiyas","كل إنسان فان\nسقراط إنسان\n","النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n"],
    ["muadalat","3س = 2\n","الحل: س = 2/3\n"]
  ]){
    const exe=join(p,name);
    okay(invoke(seed,[join(root,"apps",name+".burhan"),exe]));
    assert.equal(okay(invoke(exe,[],input)),expect);
  }
});
test("RV32 seed reads real UTF-8 files and writes bytes without external tools", {skip},async t=>{
  const p=await directory(t),exe=join(p,"copy"),input=join(p,"أصل"),output=join(p,"نسخة");
  const content=Buffer.from("سيادة☃ 🌍\r\n".repeat(900));
  await writeFile(input,content);
  okay(invoke(seed,[join(root,"examples/linux_files_app.burhan"),exe]));
  assert.equal(okay(invoke(exe,[input,output])),"تم حفظ النص.\n");
  assert.deepEqual(await readFile(output),content);
  assert.equal((await stat(output)).mode&0o777,0o600);
});
test("RV32 seed resolves local modules, rejects cycles, never overwrites existing executables",{skip},async t=>{
  const p=await directory(t),src=join(p,"main.burhan"),exe=join(p,"main.riscv");
  await writeFile(join(p,"module.burhan"),"دالة عددنا()\nأرجع 42\nنهاية\n");
  await writeFile(src,'استورد "module.burhan"\nاطبع_سطر عددنا()\n');
  okay(invoke(seed,[src]));
  assert.equal(okay(invoke(exe)),"42\n");
  assert.equal(invoke(seed,[src]).status,1);
  await writeFile(join(p,"module.burhan"),'استورد "main.burhan"\n');
  assert.equal(invoke(seed,["--check",src]).status,1);
});
