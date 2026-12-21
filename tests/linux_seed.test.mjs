import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { invokeLinux, qemu, unavailable } from "./linux-runner.mjs";
import { copyFile, mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test, { after } from "node:test";

const root = new URL("../", import.meta.url);
const seed = fileURLToPath(new URL("linux/x86/seed1",root));
const pinned = await readFile(seed);
const invoke = (binary,args,cwd,input) =>
  invokeLinux(binary,args,{timeout:90000,cwd,env:{PATH:"/not-present"},input});

// Recompile the native runtime from source. No binary fixture or host compiler.
let fixture;
let coreDir;
after(async () => { if (coreDir) await rm(coreDir,{recursive:true,force:true}); });
async function runtimeFiles() {
  if (fixture) return fixture;
  const dir = await mkdtemp(join(tmpdir(),"burhan-core-"));
  coreDir = dir;
  const src = fileURLToPath(new URL("linux/x86/link_core.burhan",root));
  function checked(program, args, input) {
    const r = invoke(program,args,dir,input);
    assert.equal(r.status,0,r.error?.message ?? r.stderr?.toString());
    return r.stdout;
  }
  checked(seed,[src,"link-core"]);
  await writeFile(join(dir,"core.burhan"), checked("./link-core",[fileURLToPath(root)]));
  checked(seed,["core.burhan","core"]);
  const source = await readFile(new URL("linux/x86/runtime.burhan",root),"utf8");
  const hex = checked("./core",[],source).toString();
  const path = join(dir,"runtime.hex");
  await writeFile(path,hex);
  fixture = {path,source,hex,core:join(dir,"core")};
  return fixture;
}

test("pinned Linux seed is an immutable static ELF32", async () => {
  const pin=await readFile(new URL("linux/x86/SHA256SUMS",root),"utf8");
  assert.equal(pin,createHash("sha256").update(pinned).digest("hex")+"  seed1\n");
  assert.equal(pinned.readUInt16LE(18),3);
  assert.equal(pinned.readUInt32LE(32),0);
  assert.equal(pinned.readUInt16LE(44),4);
  assert.equal(pinned.readUInt32LE(52+64+8),0x10000000);
});

test("seed1 compiles qiyas with embedded imports and self-hosts three identical generations without host tools", async t => {
  if (unavailable) return t.skip(unavailable);
  const dir=await mkdtemp(join(tmpdir(),"burhan-linux-seed-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const probe=invoke(seed,["--help"],dir);
  assert.equal(probe.status,0,probe.stderr?.toString());
  assert.match(probe.stdout.toString(),/\.\/seed1/u);
  await copyFile(new URL("apps/qiyas.burhan",root),join(dir,"قياس.burhan"));
  const build=invoke(seed,["قياس.burhan"],dir);
  assert.equal(build.status,0,build.stderr?.toString());
  const app=invoke(join(dir,"قياس.i386"),[],dir,"كل إنسان فان\nسقراط إنسان\n");
  assert.equal(app.status,0,app.stderr?.toString());
  assert.match(app.stdout.toString(),/^النتيجة: سقراط فان\n/u);
  const link = join(dir, "link-seed");
  const linker = fileURLToPath(new URL("linux/x86/link_seed.burhan", root));
  const built = invoke(seed, [linker, link], dir);
  assert.equal(built.status, 0, built.stderr?.toString());
  const linked = invoke(link, [fileURLToPath(root),(await runtimeFiles()).path], dir);
  assert.equal(linked.status, 0, linked.stderr?.toString());
  // Independent frozen source-linker vector, qualified against the prior JS
  // oracle and the native cross linker byte for byte (P26).
  assert.equal(linked.stdout.length,142368);
  assert.equal(createHash("sha256").update(linked.stdout).digest("hex"),
    "fccbff738ba5fdc34c183e23ab6f1d5f20220628b08b4ad3eded9f97f152823e");
  await writeFile(join(dir,"compiler.burhan"),linked.stdout);
  const second=invoke(seed,["compiler.burhan","seed2"],dir);
  assert.equal(second.status,0,second.stderr?.toString());
  const third=invoke(join(dir,"seed2"),["compiler.burhan","seed3"],dir);
  assert.equal(third.status,0,third.stderr?.toString());
  for(const name of ["seed2","seed3"]) assert.deepEqual(await readFile(join(dir,name)),pinned);

  const rebuilt = invoke(join(dir, "seed3"), [linker, "link-again"], dir);
  assert.equal(rebuilt.status, 0, rebuilt.stderr?.toString());
  assert.deepEqual(await readFile(join(dir, "link-again")), await readFile(link));

  // A fresh program exercises actual file I/O through the last generation.
  await copyFile(new URL("examples/linux_files_app.burhan",root), join(dir,"copy.burhan"));
  const buildCopy = invoke(join(dir,"seed3"), ["copy.burhan"], dir);
  assert.equal(buildCopy.status, 0, buildCopy.stderr?.toString());
  const data = Buffer.from("برهان🌍\n".repeat(1000));
  await writeFile(join(dir,"input"), data);
  const copy = invoke(join(dir,"copy.i386"), ["input","output"], dir);
  assert.equal(copy.status, 0, copy.stderr?.toString());
  assert.deepEqual(await readFile(join(dir,"output")), data);
});

test("CLI rejects bad source and cycles without output, resolves local imports, and never overwrites", async t => {
  if (unavailable) return t.skip(unavailable);
  const dir=await mkdtemp(join(tmpdir(),"burhan-linux-cli-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const probe=invoke(seed,["--help"],dir);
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

test("Burhan linker reads repository sources and rejects broken frontend contracts before output", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-link-"));
  t.after(() => rm(dir, {recursive:true, force:true}));
  const link = join(dir, "link");
  const src = fileURLToPath(new URL("linux/x86/link_seed.burhan", root));
  const built = invoke(seed, [src, link], dir);
  assert.equal(built.status, 0, built.stderr?.toString());
  const tree = join(dir, "مجلد برهان");
  const frontend = join(tree, "apps/compiler.burhan");
  const original = await readFile(new URL("apps/compiler.burhan",root), "utf8");
  for (const folder of ["apps/lib","linux/x86"]) await mkdir(join(tree,folder),{recursive:true});
  for (const path of ["apps/lib/csv.burhan","apps/lib/istidlal.burhan","apps/lib/money.burhan",
      "apps/lib/text.burhan","linux/x86/bindings.burhan","linux/x86/compiler_linux.burhan",
      "linux/x86/seed_cli.burhan"]) {
    await copyFile(new URL(path,root),join(tree,path));
  }
  await writeFile(frontend, "# علامة اختبار\n" + original);
  const changed = invoke(link,[tree,(await runtimeFiles()).path],dir);
  assert.equal(changed.status,0,changed.stderr?.toString());
  assert.match(changed.stdout.toString(),/# علامة اختبار/u);
  for (const broken of [original.replace("حلل(اقرأ_الكل())",""),
      original.replace("اجعل عمليات = {","اجعل عمليات = {\nاجعل عمليات = {"),
      original + "اطبع 1\n"]) {
    await writeFile(frontend,broken);
    const rejected = invoke(link,[tree,(await runtimeFiles()).path],dir);
    assert.equal(rejected.status,1);
    assert.match(rejected.stderr.toString(),/تغيّر عقد/u);
    assert.equal(rejected.stdout.length,0);
  }
});

test("standalone ./seed1 foo.burhan reads only the source and emits a runnable static ELF", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(),"burhan-alone-"));
  t.after(() => rm(dir,{recursive:true,force:true}));
  await copyFile(new URL("seed1",root), join(dir,"seed1"));
  await writeFile(join(dir,"foo.burhan"), 'اطبع_سطر "برهان 🌍"\n');
  assert.deepEqual((await readdir(dir)).sort(), ["foo.burhan","seed1"]);
  const run = qemu ? invoke("-strace",["./seed1","foo.burhan"],dir)
                   : invoke("./seed1",["foo.burhan"],dir);
  assert.equal(run.status,0,run.stderr?.toString());
  if (qemu) {
    const trace = run.stderr.toString();
    assert.doesNotMatch(trace,/\b(execve|execveat|fork|clone|vfork)\(/);
    assert.deepEqual(Array.from(trace.matchAll(/\bopen(?:at)?\([^"]*"([^"]+)"/g), m => m[1]),
      ["foo.burhan","foo.i386"]);
  }
  assert.equal((await stat(join(dir,"foo.i386"))).mode & 0o777,0o700);
  const elf = await readFile(join(dir,"foo.i386"));
  assert.equal(elf.subarray(0,7).toString("hex"),"7f454c46010101");
  assert.equal(elf.readUInt16LE(18),3);
  assert.equal(elf.readUInt32LE(28),52);
  assert.equal(elf.readUInt16LE(44),4);
  const headers = [52,84,116,148];
  assert.deepEqual(headers.map(i=>elf.readUInt32LE(i)),[1,1,1,0x6474e551]);
  assert.deepEqual(headers.map(i=>elf.readUInt32LE(i+24)),[5,6,5,6]);
  const slot = elf.readUInt32LE(120);
  assert.equal(slot%4096,0);
  assert.equal(elf.toString("ascii",slot,slot+4),"BRL1");
  assert.equal(slot+16+elf.readUInt32LE(slot+4)+elf.readUInt32LE(slot+8),elf.length);
  const app=invoke("./foo.i386",[],dir);
  assert.equal(app.status,0,app.stderr?.toString());
  assert.equal(app.stdout.toString(),"برهان 🌍\n");
});

test("Burhan CLI validates arguments, checks without writing, and honors -o", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(),"burhan-options-"));
  t.after(() => rm(dir,{recursive:true,force:true}));
  const src = "ملف تجريبي.burhan";
  await writeFile(join(dir,src),"اطبع_سطر 42\n");
  for (const args of [[],["--help","x"],["--check"],["--check",src,"out"],
    ["--unknown"],[src,"-o"],[src,"-o","out","extra"],[src,""],["foo.txt"],["missing.burhan"]]) {
    const bad=invoke(seed,args,dir);
    assert.equal(bad.status,1,JSON.stringify(args));
    assert.ok(bad.stderr.length);
  }
  assert.equal(invoke(seed,["--check",src],dir).status,0);
  assert.deepEqual(await readdir(dir),[src]);
  const build=invoke(seed,[src,"-o","نتيجة"],dir);
  assert.equal(build.status,0,build.stderr?.toString());
  assert.equal(invoke("./نتيجة",[],dir).stdout.toString(),"42\n");
  await writeFile(join(dir,src),"اجعل س =\n");
  assert.equal(invoke(seed,["--check",src],dir).status,1);
  assert.equal((await readdir(dir)).length,2);
});

test("changing only Burhan source controls CLI naming and ELF program headers", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(),"burhan-changed-"));
  t.after(() => rm(dir,{recursive:true,force:true}));
  const linker=fileURLToPath(new URL("linux/x86/link_seed.burhan",root));
  assert.equal(invoke(seed,[linker,"link"],dir).status,0);
  const linked=invoke("./link",[fileURLToPath(root),(await runtimeFiles()).path],dir);
  assert.equal(linked.status,0,linked.stderr?.toString());
  const variant=linked.stdout.toString()
    .replace(' + ".i386"', ' + ".probe"')
    .replace("1685382481، 0، 0، 0، 0، 6، 4)", "1685382481، 0، 0، 0، 0، 6، 16)");
  await writeFile(join(dir,"variant.burhan"),variant);
  const build=invoke(seed,["variant.burhan","changed"],dir);
  assert.equal(build.status,0,build.stderr?.toString());
  await writeFile(join(dir,"foo.burhan"),"اطبع_سطر 17\n");
  for (const compiler of [seed,"./changed"]) {
    const run=invoke(compiler,["foo.burhan"],dir);
    assert.equal(run.status,0,run.stderr?.toString());
  }
  const original=await readFile(join(dir,"foo.i386"));
  const changed=await readFile(join(dir,"foo.probe"));
  // Fourth program header, p_align. All other bytes must stay identical.
  assert.equal(original.readUInt32LE(176),4);
  assert.equal(changed.readUInt32LE(176),16);
  original.writeUInt32LE(16,176);
  assert.deepEqual(changed,original);
  assert.equal(invoke("./foo.probe",[],dir).stdout.toString(),"17\n");
});

test("binary transport checks mode and all hex digits before exclusive creation", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(),"burhan-bytes-"));
  t.after(() => rm(dir,{recursive:true,force:true}));
  await writeFile(join(dir,"bytes.burhan"),
    'لينكس_أنشئ_ثنائي("data"، لينكس_وسيط(1)، عدد(لينكس_وسيط(2)))\n');
  const build=invoke(seed,["bytes.burhan"],dir);
  assert.equal(build.status,0,build.stderr?.toString());
  for(const args of [["f","384"],["00g0","384"],["00","511"]]) {
    assert.equal(invoke("./bytes.i386",args,dir).status,1);
    await assert.rejects(stat(join(dir,"data")),{code:"ENOENT"});
  }
  const valid=invoke("./bytes.i386",["00ffA0","384"],dir);
  assert.equal(valid.status,0,valid.stderr?.toString());
  assert.equal(invoke("./bytes.i386",["41","384"],dir).status,1);
  assert.deepEqual(await readFile(join(dir,"data")),Buffer.from([0,255,160]));
});

test("every executable runtime byte comes from runtime.burhan and a source edit changes behavior", {
  skip: unavailable,
}, async t => {
  const {hex,source,core}=await runtimeFiles();
  const dir=await mkdtemp(join(tmpdir(),"burhan-runtime-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const runtime=elf=>elf.subarray(4096,elf.readUInt32LE(52+16)).toString("hex");
  assert.equal(runtime(pinned),hex);
  const edited=source.replace('حرفي("باطل")','حرفي("اختبار")');
  assert.notEqual(edited,source);
  const altered=invoke(core,[],dir,edited);
  assert.equal(altered.status,0,altered.stderr?.toString());
  assert.notEqual(altered.stdout.toString(),hex);
  await writeFile(join(dir,"edited.hex"),altered.stdout);
  const linker=fileURLToPath(new URL("linux/x86/link_seed.burhan",root));
  assert.equal(invoke(seed,[linker,"link"],dir).status,0);
  const linked=invoke("./link",[fileURLToPath(root),"edited.hex"],dir);
  assert.equal(linked.status,0,linked.stderr?.toString());
  await writeFile(join(dir,"changed.burhan"),linked.stdout);
  const build=invoke(seed,["changed.burhan","changed"],dir);
  assert.equal(build.status,0,build.stderr?.toString());
  await writeFile(join(dir,"print.burhan"),"اطبع_سطر باطل\n");
  assert.equal(invoke(seed,["print.burhan","original"],dir).status,0);
  assert.equal(invoke("./changed",["print.burhan","edited"],dir).status,0);
  const original=await readFile(join(dir,"original"));
  const revised=await readFile(join(dir,"edited"));
  assert.equal(runtime(original),hex);
  assert.equal(runtime(revised),altered.stdout.toString());
  // Same application instructions and constants. Only the runtime changed.
  assert.deepEqual(revised.subarray(revised.readUInt32LE(120)),original.subarray(original.readUInt32LE(120)));
  assert.equal(invoke("./original",[],dir).stdout.toString(),"باطل\n");
  assert.equal(invoke("./edited",[],dir).stdout.toString(),"اختبار\n");
});

test("unboxed runtime primitives are unavailable to application programs", {
  skip: unavailable,
}, async t => {
  const dir=await mkdtemp(join(tmpdir(),"burhan-isolation-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  for(const src of ["كلمة(1)", "ضع(1،2)", "نظام(1،0،0،0)", "لينكس_مقاطع_التشغيل()"]) {
    await writeFile(join(dir,"raw.burhan"),src+"\n");
    const result=invoke(seed,["raw.burhan"],dir);
    assert.equal(result.status,1);
    assert.match(result.stderr.toString(),/دالة غير معروفة/u);
  }
});
