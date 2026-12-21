import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, rm, readFile, writeFile, stat } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const root = fileURLToPath(new URL("../", import.meta.url));
const seed = join(root, "linux/x86_64/seed1");
const native = process.platform === "linux" && process.arch === "x64";
const run = (bin, args=[], options={}) => spawnSync(bin,args,{
  env:{PATH:"/not-present"},timeout:180000,maxBuffer:8*1024*1024,...options
});
function okay(r) {
  assert.equal(r.status,0,r.error?.message ?? r.stderr?.toString() ?? String(r.signal));
  return r.stdout;
}
async function directory(t) {
  const p = await mkdtemp(join(tmpdir(),"burhan-x64-"));
  t.after(()=>rm(p,{recursive:true,force:true}));
  return p;
}
function checkElf(bytes) {
  assert.equal(bytes.subarray(0,7).toString("hex"),"7f454c46020101");
  assert.equal(bytes.readUInt16LE(16),2);
  assert.equal(bytes.readUInt16LE(18),62);
  assert.equal(bytes.readBigUInt64LE(24),0x08049000n);
  assert.equal(bytes.readBigUInt64LE(40),0n);
  const off = Number(bytes.readBigUInt64LE(32));
  const count = bytes.readUInt16LE(56), size=bytes.readUInt16LE(54);
  assert.deepEqual([off,count,size],[64,4,56]);
  const ph = Array.from({length:count},(_,i)=>({
    type:bytes.readUInt32LE(off+i*size),flags:bytes.readUInt32LE(off+i*size+4),
    offset:bytes.readBigUInt64LE(off+i*size+8),addr:bytes.readBigUInt64LE(off+i*size+16),
    filesz:bytes.readBigUInt64LE(off+i*size+32),memsz:bytes.readBigUInt64LE(off+i*size+40)
  }));
  assert.deepEqual(ph.map(p=>[p.type,p.flags]),[[1,5],[1,6],[1,5],[0x6474e551,6]]);
  for(const p of ph) {
    assert(p.filesz<=p.memsz);
    assert(p.offset+p.filesz<=BigInt(bytes.length));
    if(p.type===1)assert.equal(p.offset%4096n,p.addr%4096n);
  }
}
test("native x86-64 pinned compiler is a static ELF64 with W^X and NX stack",async()=>{
  const bytes=await readFile(seed);
  checkElf(bytes);
  assert.equal(await readFile(join(root,"linux/x86_64/SHA256SUMS"),"utf8"),
    createHash("sha256").update(bytes).digest("hex")+"  seed1\n");
});

test("x86-64 standalone seed builds deterministic Arabic applications without PATH", {skip:!native},async t=>{
  const p=await directory(t);
  for(const [name,input,expected] of [
    ["qiyas","كل إنسان فان\nسقراط إنسان\n","النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n"],
    ["muadalat","3س = 2\n","الحل: س = 2/3\n"]
  ]) {
    const src=join(root,"apps",name+".burhan"), exe=join(p,name);
    okay(run(seed,[src,exe]));
    okay(run(seed,[src,exe+".second"]));
    const bytes=await readFile(exe);checkElf(bytes);
    assert.deepEqual(bytes,await readFile(exe+".second"));
    assert.equal(okay(run(exe,[],{input})).toString(),expected);
  }
});

test("x86-64 runtime uses native argv and filesystem, preserves UTF-8 and exits with requested status",{skip:!native},async t=>{
  const p=await directory(t), input=join(p,"أصل 🌍"), output=join(p,"نسخة"), exe=join(p,"copy");
  const bytes=Buffer.from("سيادة☃ 🌍\r\n".repeat(900));
  await writeFile(input,bytes);
  okay(run(seed,[join(root,"examples/linux_files_app.burhan"),exe]));
  assert.equal(okay(run(exe,[input,output])).toString(),"تم حفظ النص.\n");
  assert.deepEqual(await readFile(output),bytes);
  assert.equal((await stat(output)).mode&0o777,0o600);
  await writeFile(input,Buffer.from([0xc0,0xaf]));
  const bad=run(exe,[input,output]);
  assert.equal(bad.status,1);
  assert.match(bad.stderr.toString(),/UTF-8/u);
  assert.deepEqual(await readFile(output),bytes);
  const src=join(p,"exit.burhan"), statusExe=join(p,"exit");
  await writeFile(src,"لينكس_اخرج(37)\n");
  okay(run(seed,[src,statusExe]));
  assert.equal(run(statusExe).status,37);
  // Kernel argv pointers are high 64-bit addresses; the bridge must bound the count.
  assert.equal(run(statusExe,Array(4096).fill("")).status,1);
});

test("x86-64 compiler resolves relative modules and rejects invalid source without output or overwrite",{skip:!native},async t=>{
  const p=await directory(t), src=join(p,"main.burhan"), exe=join(p,"main.x64"), mod=join(p,"module.burhan");
  await writeFile(mod,"دالة عددنا()\nأرجع 42\nنهاية\n");
  await writeFile(src,'استورد "module.burhan"\nاطبع_سطر عددنا()\n');
  okay(run(seed,[src]));
  assert.equal(okay(run(exe)).toString(),"42\n");
  const old=await readFile(exe);
  assert.equal(run(seed,[src]).status,1);
  assert.deepEqual(await readFile(exe),old);
  await writeFile(mod,'استورد "main.burhan"\n');
  assert.equal(run(seed,["--check",src]).status,1);
  await writeFile(src,"اجعل س =\n");
  assert.equal(run(seed,[src,exe+".bad"]).status,1);
  await assert.rejects(readFile(exe+".bad"),{code:"ENOENT"});
});
