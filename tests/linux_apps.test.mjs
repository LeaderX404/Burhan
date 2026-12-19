import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { compileLinux } from "../linux/x86/compile.mjs";

const run = (cmd,args,options={}) => spawnSync(cmd,args,{timeout:10000,...options});
const cc = process.env.LINUX_I386_CC || "gcc";
const ld = process.env.LINUX_I386_LD || "ld";
const canBuild = run(cc,["-m32","-ffreestanding","-x","c","-S","-o","/dev/null","-"],{input:"int x;\n"}).status === 0 &&
  /elf_i386/u.test(run(ld,["-V"]).stdout?.toString() ?? "");
const qemuName = process.env.QEMU_I386;
const qemu = (qemuName?[qemuName]:["qemu-i386","qemu-i386-static"])
  .find(command => run(command,["--version"]).status===0);
if (qemuName) assert(qemu,`Could not execute QEMU_I386=${qemuName}`);
const source = name => new URL("../"+name,import.meta.url);

test("ordinary Burhan qiyas and muadalat build to deterministic and runnable Linux i386 ELF", {
  skip: canBuild ? false : "needs freestanding GCC -m32 and GNU ld elf_i386",
}, async t => {
  const dir=await mkdtemp(join(tmpdir(),"burhan-linux-apps-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const qiyas=await compileLinux(source("apps/qiyas.burhan"));
  const muadalat=await compileLinux(source("apps/muadalat.burhan"));
  assert.deepEqual(await compileLinux(source("apps/qiyas.burhan")),qiyas);
  assert.equal(qiyas.readUInt16LE(18),3);
  const offset=qiyas.readUInt32LE(28), size=qiyas.readUInt16LE(42);
  const headers=Array.from({length:qiyas.readUInt16LE(44)},(_,i)=>[qiyas.readUInt32LE(offset+i*size),qiyas.readUInt32LE(offset+i*size+24)]);
  assert.deepEqual(headers,[[1,5],[1,6],[0x6474e551,6]]);
  const invoke=(file,input)=>qemu?run(qemu,[file],{input}):run(file,[],{input});
  for(const [name,elf,input,wanted] of [
    ["qiyas",qiyas,"كل إنسان فان\nسقراط إنسان\n","النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n"],
    ["muadalat",muadalat,"3س = 2\n","الحل: س = 2/3\n"],
  ]) {
    const out=join(dir,name);
    await writeFile(out,elf,{mode:0o700});
    const res=invoke(out,input);
    if (!qemu && res.error?.code==="ENOEXEC") return t.skip("CPU runner unavailable; ELF checks passed");
    assert.equal(res.status,0,res.stderr?.toString());
    assert.equal(res.stdout.toString(),wanted);
  }
});

test("high-level Linux calls read and write real UTF-8 files and can choose exit status", {
  skip: canBuild ? false : "needs freestanding GCC -m32 and GNU ld elf_i386",
}, async t => {
  const dir=await mkdtemp(join(tmpdir(),"burhan-linux-files-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const exe=join(dir,"copy"), input=join(dir,"النص الأصلي.txt"), output=join(dir,"النص المنسوخ.txt");
  const content=Buffer.from(("سيادة☃ 🌍\r\n").repeat(900));
  await writeFile(exe,await compileLinux(source("examples/linux_files_app.burhan")),{mode:0o700});
  await writeFile(input,content);
  const invoke=(file,args)=>qemu?run(qemu,[file,...args]):run(file,args);
  const result=invoke(exe,[input,output]);
  if (!qemu&&result.error?.code==="ENOEXEC") return t.skip("CPU runner unavailable; build passed");
  assert.equal(result.status,0,result.stderr?.toString());
  assert.equal(result.stdout.toString(),"تم حفظ النص.\n");
  assert.deepEqual(await readFile(output),content);
  assert.equal((await stat(output)).mode&0o777,0o600);

  await writeFile(input,Buffer.from([0xc0,0xaf]));
  const bad=invoke(exe,[input,output]);
  assert.equal(bad.status,1);
  assert.match(bad.stderr.toString(),/UTF-8/u);
  assert.deepEqual(await readFile(output),content);

  const statusSource=join(dir,"exit.burhan"), statusExe=join(dir,"exit.i386");
  await writeFile(statusSource,'لينكس_اخرج(37)\nاطبع_سطر "ينبغي ألا يظهر"\n');
  await writeFile(statusExe,await compileLinux(statusSource),{mode:0o700});
  const status=invoke(statusExe,[]);
  assert.equal(status.status,37,status.stderr?.toString());
  assert.equal(status.stdout.length,0);
});
