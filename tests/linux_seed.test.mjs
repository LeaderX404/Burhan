import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { copyFile, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { linkedSeed } from "../linux/x86/seed.mjs";

const root = new URL("../", import.meta.url);
const seed = fileURLToPath(new URL("linux/x86/seed1",root));
const pinned = await readFile(seed);
const run = (cmd,args,options={}) => spawnSync(cmd,args,{timeout:30000,...options});
const qemuName = process.env.QEMU_I386;
const qemu = (qemuName?[qemuName]:["qemu-i386","qemu-i386-static"])
  .find(command => run(command,["--version"]).status === 0);
if (qemuName) assert(qemu,`Failed QEMU_I386=${qemuName}`);
const exe = qemu && (qemu.includes("/") ? resolve(qemu) :
  run("/bin/sh",["-c",'command -v "$1"',"sh",qemu]).stdout.toString().trim());
const invoke = (binary,args,cwd,input) => exe ?
  run(exe,[binary,...args],{cwd,env:{PATH:"/not-present"},input}) :
  run(binary,args,{cwd,env:{PATH:"/not-present"},input});

test("pinned Linux seed is an immutable static ELF32", async () => {
  const pin=await readFile(new URL("linux/x86/SHA256SUMS",root),"utf8");
  assert.equal(pin,createHash("sha256").update(pinned).digest("hex")+"  seed1\n");
  assert.equal(pinned.readUInt16LE(18),3);
  assert.equal(pinned.readUInt32LE(32),0);
  assert.equal(pinned.readUInt16LE(44),4);
  assert.equal(pinned.readUInt32LE(52+64+8),0x10000000);
});

test("seed1 compiles qiyas with embedded imports and self-hosts three identical generations without host tools", async t => {
  if(!qemu&&process.platform!=="linux") return t.skip("Linux i386 runner unavailable");
  const dir=await mkdtemp(join(tmpdir(),"burhan-linux-seed-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const probe=invoke(seed,["--help"],dir);
  if(!qemu&&probe.error?.code==="ENOEXEC") return t.skip("kernel lacks i386; install QEMU user");
  assert.equal(probe.status,0,probe.stderr?.toString());
  assert.match(probe.stdout.toString(),/\.\/seed1/u);
  await copyFile(new URL("apps/qiyas.burhan",root),join(dir,"قياس.burhan"));
  const build=invoke(seed,["قياس.burhan"],dir);
  assert.equal(build.status,0,build.stderr?.toString());
  const app=invoke(join(dir,"قياس.i386"),[],dir,"كل إنسان فان\nسقراط إنسان\n");
  assert.equal(app.status,0,app.stderr?.toString());
  assert.match(app.stdout.toString(),/^النتيجة: سقراط فان\n/u);
  await writeFile(join(dir,"compiler.burhan"),await linkedSeed());
  const second=invoke(seed,["compiler.burhan","seed2"],dir);
  assert.equal(second.status,0,second.stderr?.toString());
  const third=invoke(join(dir,"seed2"),["compiler.burhan","seed3"],dir);
  assert.equal(third.status,0,third.stderr?.toString());
  for(const name of ["seed2","seed3"]) assert.deepEqual(await readFile(join(dir,name)),pinned);
});

test("CLI rejects bad source and cycles without output, resolves local imports, and never overwrites", async t => {
  if(!qemu&&process.platform!=="linux") return t.skip("Linux i386 runner unavailable");
  const dir=await mkdtemp(join(tmpdir(),"burhan-linux-cli-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const probe=invoke(seed,["--help"],dir);
  if(!qemu&&probe.error?.code==="ENOEXEC") return t.skip("kernel lacks i386; install QEMU user");
  assert.equal(probe.status,0,probe.stderr?.toString());
  await writeFile(join(dir,"بديل.burhan"),'دالة بديل()\nأرجع "سيادة"\nنهاية\n');
  await writeFile(join(dir,"foo.burhan"),'استورد "بديل.burhan"\nاطبع_سطر بديل()\n');
  const success=invoke(seed,["foo.burhan"],dir);
  assert.equal(success.status,0,success.stderr?.toString());
  assert.equal(invoke(join(dir,"foo.i386"),[],dir).stdout.toString(),"سيادة\n");
  const known=await readFile(join(dir,"foo.i386"));
  const again=invoke(seed,["foo.burhan"],dir);
  assert.equal(again.status,1);
  assert.deepEqual(await readFile(join(dir,"foo.i386")),known);
  for(const [name,src,reason] of [
    ["خطأ",'اجعل س =\n',/السطر/u],
    ["دورة",'استورد "دورة.burhan"\n',/دائري/u],
    ["خارج",'استورد "../خارج.burhan"\n',/مسار استيراد/u],
  ]) {
    await writeFile(join(dir,name+".burhan"),src);
    const fail=invoke(seed,[name+".burhan"],dir);
    assert.equal(fail.status,1);
    assert.match(fail.stderr.toString(),reason);
    await assert.rejects(readFile(join(dir,name+".i386")),{code:"ENOENT"});
  }
});
