import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { invokeLinux, unavailable } from "./linux-runner.mjs";
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { linkedSeed } from "../linux/x86/seed.mjs";

const root = new URL("../", import.meta.url);
const seed = fileURLToPath(new URL("linux/x86/seed1",root));
const pinned = await readFile(seed);
const invoke = (binary,args,cwd,input) =>
  invokeLinux(binary,args,{timeout:30000,cwd,env:{PATH:"/not-present"},input});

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
  const linked = invoke(link, [fileURLToPath(root)], dir);
  assert.equal(linked.status, 0, linked.stderr?.toString());
  // The independent JS implementation is an oracle only, never a build input.
  assert.deepEqual(linked.stdout, Buffer.from(await linkedSeed()));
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
  const changed = invoke(link,[tree],dir);
  assert.equal(changed.status,0,changed.stderr?.toString());
  assert.match(changed.stdout.toString(),/# علامة اختبار/u);
  for (const broken of [original.replace("حلل(اقرأ_الكل())",""),
      original.replace("اجعل عمليات = {","اجعل عمليات = {\nاجعل عمليات = {"),
      original + "اطبع 1\n"]) {
    await writeFile(frontend,broken);
    const rejected = invoke(link,[tree],dir);
    assert.equal(rejected.status,1);
    assert.match(rejected.stderr.toString(),/تغيّر عقد/u);
    assert.equal(rejected.stdout.length,0);
  }
});
