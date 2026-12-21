import assert from "node:assert/strict";
import { mkdtemp, readFile, rm, writeFile, access } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import test, { before, after } from "node:test";
import { invokeLinux, unavailable, rv32, wasm } from "./linux-runner.mjs";

const root=fileURLToPath(new URL("../",import.meta.url));
const qemu=process.env.QEMU_SYSTEM_I386??"qemu-system-i386";
const options={timeout:180000,maxBuffer:8*1024*1024};
let workspace, dir, runtime, seed3, core, empty;
let counter=0;
const path=name=>join(dir,name);
const hash=b=>createHash("sha256").update(b).digest("hex");
function checked(result,status=0) {
  assert.ifError(result.error);
  assert.equal(result.status,status,Buffer.concat([result.stderr??Buffer.alloc(0),result.stdout?.subarray(0,512)??Buffer.alloc(0)]).toString());
  return result.stdout;
}
function args(disk,memory="128M") {
  return ["-machine","pc,accel=tcg","-m",memory,"-display","none","-monitor","none",
    "-net","none","-no-reboot","-drive","format=raw,file="+disk];
}
const debug=["-vga","none","-serial","stdio","-device","isa-debug-exit,iobase=0xf4,iosize=4"];
function boot(disk,memory) { return spawnSync(qemu,[...args(disk,memory),...debug],options); }
function build(payload,input,disk,flags="--file",font,rt=runtime) {
  return invokeLinux(path("build"),[rt,payload,input,disk,flags,...(font?[font]:[])],
    {...options,env:{PATH:"/not-present"}});
}
function hex(buf) {
  const text=buf.toString().trim();
  assert.match(text,/^(?:[0-9a-f]{2})+$/u);
  return Buffer.from(text,"hex");
}
async function compile(src,expected=33) {
  const id=counter++, source=path("source-"+id+".burhan"), disk=path("compile-"+id+".img");
  await writeFile(source,src);
  checked(build(seed3,source,disk));
  const output=checked(boot(disk),expected);
  if(expected!==33) return output.toString();
  const payload=path("payload-"+id+".hex");
  assert.equal(hex(output).subarray(0,4).toString(),"BRL1");
  await writeFile(payload,output);
  return payload;
}
async function application(source,input="",expected=33,flags="--file",font) {
  const payload=await compile(source+"\n"), id=counter++;
  const infile=path("input-"+id), disk=path("app-"+id+".img");
  await writeFile(infile,input);
  checked(build(payload,infile,disk,flags,font));
  if(flags==="--serial"||font) return disk;
  return checked(boot(disk),expected).toString();
}

before(async()=>{
  // This is a required target check: missing emulators must fail, never skip.
  assert.equal(unavailable,false);
  assert.equal(rv32||wasm,false);
  assert.equal(spawnSync(qemu,["--version"],{stdio:"ignore"}).status,0,"QEMU system i386 required");
  workspace=await mkdtemp(join(tmpdir(),"burhan-bios-app-"));
  dir=join(workspace,"build");
  checked(spawnSync("sh",[join(root,"bios/i386/apps/bootstrap.sh"),dir],options));
  runtime=path("runtime.hex");
  empty=path("empty"); await writeFile(empty,"");
});
after(async()=>{if(workspace)await rm(workspace,{recursive:true,force:true});});

test("BIOS application compiler: three identical native generations and regenerated runtime",{timeout:240000},async t=>{
  const compiler=path("compiler.burhan"), seed1=path("seed1.hex");
  const baseline=hex(await readFile(seed1));
  assert.deepEqual(baseline,await readFile(join(root,"bios/i386/apps/seed1.bin")));
  let previous=seed1;
  for(const [n,next] of [[1,"seed2.hex"],[2,"seed3.hex"]]) {
    const disk=path("gen"+n+".img");
    checked(build(previous,compiler,disk));
    const output=checked(boot(disk),33);
    assert.deepEqual(hex(output),baseline);
    await writeFile(path(next),output);
    previous=path(next);
  }
  seed3=previous;
  assert.deepEqual(await readFile(path("seed2.hex")),await readFile(seed3));
  t.diagnostic("Seed-1 = Seed-2 = Seed-3: "+baseline.length+" bytes, SHA-256 "+hash(baseline)+"; byte comparison = 0");
  // Full application compiler emits the raw-kernel compiler, which itself
  // executes on bare metal and recreates the actual BIOS runtime bytes.
  core=await compile(await readFile(path("core.burhan"),"utf8"));
  const disk=path("runtime-rebuild.img");
  checked(build(core,path("runtime.burhan"),disk));
  const regenerated=checked(boot(disk),33);
  assert.deepEqual(regenerated,await readFile(runtime));
  runtime=path("runtime-gen.hex"); await writeFile(runtime,regenerated);
  t.diagnostic("Runtime "+hex(regenerated).length+" bytes, SHA-256 "+hash(hex(regenerated))+"; byte comparison = 0");
});

for (const [feature,source,expected,input] of [
  ["recursion, frames, globals and short-circuiting", `
اجعل أساس = 1
دالة مضروب(ن)
    إن ن <= 1
        أرجع أساس
    نهاية
    أرجع ن * مضروب(ن - 1)
نهاية
اطبع_سطر مضروب(20)
اطبع_سطر باطل و 1 // 0
اطبع_سطر حق أو 1 // 0`, "2432902008176640000\nباطل\nحق\n"],
  ["exact i64, remainder and mixed comparisons", `
اطبع_سطر 9223372036854775807
اطبع_سطر -9223372036854775807 - 1
اطبع_سطر -19 // 4
اطبع_سطر -19 % 4
اطبع_سطر 9007199254740993 > 9007199254740992.0
اطبع_سطر 9223372036854775807 // 3`, "9223372036854775807\n-9223372036854775808\n-4\n-3\nحق\n3074457345618258602\n"],
  ["decimal syntax, numeric builtins and Arabic digits", `
اطبع_سطر عدد("  ١٢٫٥  ") + 0.25
اطبع_سطر عدد("1.25e-2")
اطبع_سطر جذر(81)
اطبع_سطر مطلق(-3)
اطبع_سطر قرب(-2.5)
اطبع_سطر حاول_عد("3x")
اطبع_سطر 7 / 2`, "12.75\n0.0125\n9\n3\n-3\nلاشيء\n3.5\n"],
  ["Unicode slicing, replacement, splitting and joining", `
اجعل عبارة = "أب🌍ج"
اطبع_سطر طول(عبارة)
اطبع_سطر عبارة[2]
اطبع_سطر جزء(عبارة، 1، 3)
اطبع_سطر بدل("بج"، ""، "-")
اطبع_سطر صل(قسم("س:ص:"، ":")، "/")
اطبع_سطر تنظيف("  لفظ  ")`, "4\n🌍\nب🌍\n-ب-ج-\nس/ص/\nلفظ\n"],
  ["map/list mutation, deletion, sort and range", `
اجعل ق = {"ب": 1، "أ": 2}
اجعل ق["ج"] = 7
اطبع_سطر مفاتيح(ق)
اطبع_سطر احذف(ق، "ب")
اطبع_سطر ق
اجعل س = [7، 3، 5]
اجعل س[1] = 2
أضف(س، 0)
اطبع_سطر احذف(س، 2)
اطبع_سطر رتب(س)
اطبع_سطر س
اطبع_سطر مدى(-2، 2)`, "[أ، ب، ج]\n1\n{أ: 2، ج: 7}\n5\n[0، 2، 7]\n[7، 2، 0]\n[-2، -1، 0، 1]\n"],
  ["streaming input, CRLF, rest and EOF", `
اطبع_سطر اقرأ()
اطبع_سطر اقرأ_الكل()
اطبع_سطر اقرأ()`, "مدخل\nباقي\nلاشيء\n","مدخل\r\nباقي"],
]) test("BIOS application: "+feature,async()=>{
  assert.equal(await application(source,input??""),expected);
});

for(const [name,source,error] of [
  ["overflow","اطبع_سطر 9223372036854775807 + 1",/مجال العدد/u],
  ["division by zero","اطبع_سطر 4 // 0",/صفر/u],
  ["invalid index","اطبع_سطر \"ع\"[1]",/الحدود/u],
  ["missing key",'اطبع_سطر {}["اسم"]',/مفتاح غير موجود «اسم»/u],
  ["cyclic structure","اجعل س = []\nأضف(س، س)\nاطبع_سطر س",/دورية/u],
  ["recursion limit","دالة عمق()\nأرجع عمق()\nنهاية\nعمق()",/عمق الاستدعاء/u],
]) test("BIOS application rejects "+name,async()=>{
  assert.match(await application(source,"",35),error);
});

test("BIOS application: qiyas with two bundled imports",async()=>{
  const src=await readFile(join(root,"apps/qiyas.burhan"),"utf8");
  assert.equal(await application(src,"كل إنسان فان\nسقراط إنسان\n"),
    "النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n");
});
test("BIOS application: muadalat recursive rational equation solver",async()=>{
  assert.equal(await application(await readFile(join(root,"apps/muadalat.burhan"),"utf8"),"3س = 2\n"),"الحل: س = 2/3\n");
});
test("BIOS application: arud poetic meter",async()=>{
  const output=await application(await readFile(join(root,"apps/arud.burhan"),"utf8"),
    "أَلَا أَيُّهَا اللَّيْلُ الطَّوِيلُ أَلَا انْجَلِي | بِصُبْحٍ وَمَا الْإِصْبَاحُ مِنْكَ بِأَمْثَلِ\n");
  assert.match(output,/^البحر: الطويل\n/u);
  assert.match(output,/فعولن/u);
  assert.match(output,/مفاعيلن/u);
});
test("BIOS application: monthly sales, CSV, money and duplicate versioned imports",async()=>{
  const src=(await readFile(join(root,"apps/monthly_sales.burhan"),"utf8"))
    .replace('استورد "برهان/نصوص"','استورد "برهان@0.1.0/نصوص"\nاستورد "برهان/نصوص"')
    .replace('تقرير_شهري("اسأل")','تقرير_شهري("اخصم")');
  const sample=await readFile(join(root,"examples/data/monthly_sales.csv"));
  assert.equal(await application(src,sample),
    "الشهر | المجموع\n2026-01 | 100.30\n2026-02 | 100.00\nصفوف ناقصة متجاهلة: 1\nمرتجعات مستبعدة: 0\n");
});
test("BIOS compiler: invalid source and unbundled import fail in Arabic",async()=>{
  assert.match(await compile('استورد "missing.burhan"\nاطبع_سطر 1\n',35),/للمكتبات المضمنة فقط/u);
  assert.match(await compile('اطبع_سطر (\n',35),/السطر \d+، العمود \d+ — توقعت تعبيرا/u);
});
test("BIOS builder: malformed BRL1 headers and insufficient firmware RAM fail",async()=>{
  const payload=await compile('اطبع_سطر "سيادة"\n');
  const original=(await readFile(payload,"utf8")).trim();
  for(const [n,bad] of ["00000000"+original.slice(8),original.slice(0,8)+"ffffffff"+original.slice(16),original+"00"].entries()){
    const p=path("bad-"+n+".hex"), disk=path("bad-"+n+".img");
    await writeFile(p,bad);
    const failed=build(p,empty,disk);
    checked(failed,1);
    assert.match(failed.stderr.toString(),/حمولة BIOS/u);
    await assert.rejects(access(disk));
  }
  const disk=path("lowmem.img");
  checked(build(payload,empty,disk));
  checked(boot(disk,"64M"),39);
});
test("BIOS application: live COM1 input, UTF-8, CRLF and Ctrl-D",{timeout:60000},async()=>{
  const disk=await application('اطبع_سطر "جاهز"\nاطبع_سطر اقرأ()\nاطبع_سطر اقرأ_الكل()\nاطبع_سطر اقرأ()', "",33,"--serial");
  const p=spawn(qemu,[...args(disk),...debug]);
  const chunks=[],errs=[];
  let sent=false;
  p.stdout.on("data",b=>{
    chunks.push(b);
    if(!sent&&Buffer.concat(chunks).toString().includes("جاهز\n")){
      sent=true;p.stdin.write("مدخل\r\nباقي\x04");
    }
  });
  p.stderr.on("data",b=>errs.push(b));
  const timeout=setTimeout(()=>p.kill("SIGKILL"),45000);
  try{
    const status=await new Promise((resolve,reject)=>{p.on("error",reject);p.on("close",resolve);});
    assert.equal(status,33,Buffer.concat(errs).toString());
    assert.equal(Buffer.concat(chunks).toString(),"جاهز\nمدخل\nباقي\nلاشيء\n");
  }finally{clearTimeout(timeout);p.kill();p.stdin.destroy();}
});

async function framebuffer(disk,dir){
  const rom=process.env.BIOS_VGA_ROM;
  const vga=rom?["-vga","none","-device","VGA,romfile="+rom]:["-vga","std"];
  const p=spawn(qemu,[...args(disk),...vga,"-serial","file:"+join(dir,"vga.serial"),"-qmp","stdio"]);
  const lines=createInterface({input:p.stdout})[Symbol.asyncIterator]();
  const timeout=setTimeout(()=>p.kill("SIGKILL"),60000);
  const errs=[];p.stderr.on("data",b=>errs.push(b));
  async function receive(){
    const line=await lines.next();
    assert.equal(line.done,false,Buffer.concat(errs).toString());
    return JSON.parse(line.value);
  }
  async function cmd(execute,args={}){
    p.stdin.write(JSON.stringify({execute,arguments:args})+"\n");
    for(;;){
      const answer=await receive();
      if(answer.error)throw Error(JSON.stringify(answer.error));
      if("return" in answer)return answer.return;
    }
  }
  try{
    assert.ok((await receive()).QMP);
    await cmd("qmp_capabilities");
    let ready=false;
    for(let n=0;n<100;n++){
      const word=await cmd("human-monitor-command",{"command-line":"xp /wx 0x1af004"});
      if(word.includes("42524942")){ready=true;break;}
      await delay(100);
    }
    assert.ok(ready,"VGA renderer did not signal completion");
    await cmd("pmemsave",{val:0xa0000,size:64000,filename:join(dir,"screen.raw")});
    await cmd("screendump",{filename:join(dir,"screen.ppm")});
    await cmd("quit");
    return await readFile(join(dir,"screen.raw"));
  }finally{
    clearTimeout(timeout);p.kill();p.stdin.destroy();
  }
}
test("BIOS application: generate renderer inside BIOS and compare actual Arabic VGA framebuffer",{timeout:120000},async t=>{
  const vgaSource=Buffer.concat(await Promise.all(["font.burhan","vga.burhan"].map(
    name=>readFile(join(root,"bios/i386",name)))));
  const source=path("renderer.burhan"), renderer=path("renderer.hex"), disk=path("renderer-gen.img");
  await writeFile(source,vgaSource);
  checked(build(core,source,disk));
  const generated=checked(boot(disk),33);
  hex(generated);
  await writeFile(renderer,generated);
  const app=await application('اطبع_سطر "سيادة"',"",33,"--file",renderer);
  const pixels=await framebuffer(app,dir);
  assert.equal((await readFile(path("vga.serial"))).toString(),"سيادة\n");
  const forms=["00000000000000022A2AFC0000000000","00000000000000080804FB0028000000",
    "000000202020202020201F0000000000","000000000000080402427C0000000000","000000002400101824243C0000000000"];
  const expected=Buffer.alloc(64000);
  for(let i=0;i<5;i++){
    const rows=Buffer.from(forms[i],"hex");
    for(let y=0;y<16;y++)for(let x=0;x<8;x++)
      expected[y*320+312-i*8+x]=(rows[y]&(128>>x))?15:0;
  }
  assert.deepEqual(pixels,expected);
  assert.ok((await readFile(path("screen.ppm"))).length>64000);
  t.diagnostic("64000 framebuffer bytes matched; "+pixels.filter(b=>b!==0).length+" lit pixels");
});
