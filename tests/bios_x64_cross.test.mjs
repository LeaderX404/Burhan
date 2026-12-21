import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, writeFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import test from "node:test";

const root=fileURLToPath(new URL("../",import.meta.url));
const native=process.platform==="linux"&&process.arch==="x64";
const hash=b=>createHash("sha256").update(b).digest("hex");
const okay=r=>{assert.ifError(r.error);assert.equal(r.status,0,r.stderr?.toString());};
test("x86-64 builds the exact historical BIOS/i386 compiler and runtime and generates a boot disk",{skip:!native},async t=>{
  const dir=await mkdtemp(join(tmpdir(),"burhan-bios-x64-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const out=join(dir,"build");
  okay(spawnSync("sh",[join(root,"bios/i386/apps/bootstrap.sh"),out],{env:{...process.env,BURHAN_TEST_X64:"1"},timeout:180000}));
  const seed=Buffer.from(await readFile(join(out,"seed1.hex"),"utf8"),"hex");
  const runtime=Buffer.from(await readFile(join(out,"runtime.hex"),"utf8"),"hex");
  assert.deepEqual(seed,await readFile(join(root,"bios/i386/apps/seed1.bin")));
  assert.equal(hash(runtime),"60e2504574d9230584b3b3c649362a69b61455b3c17f2a5f7b1c167125f5d2b8");
  const input=join(dir,"hello.burhan");
  await writeFile(input,'اطبع_سطر "سيادة"\n');
  for(const name of ["a.img","b.img"]) {
    const disk=join(dir,name);
    okay(spawnSync(join(out,"build"),[join(out,"runtime.hex"),join(out,"seed1.hex"),input,disk,"--file"],{env:{PATH:"/not-present"},timeout:180000}));
    const bytes=await readFile(disk);
    assert.equal(bytes.length,1048576);
    assert.equal(bytes.subarray(510,512).toString("hex"),"55aa");
    assert(bytes.includes(seed));assert(bytes.includes(runtime));
  }
  assert.deepEqual(await readFile(join(dir,"a.img")),await readFile(join(dir,"b.img")));
  t.diagnostic("Cross-built BIOS image only; QEMU/physical boot is a separate required gate.");
});
