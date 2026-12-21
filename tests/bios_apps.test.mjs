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

// BFS1 disk fixtures deliberately use an independent encoder, not the Burhan
// implementation under test. All application writes happen through ATA PIO.
const bfsSize=20480*512;
const record=(name,text,sum)=>{
  const fields=[...Array.from(name),...Array.from(text)];
  const b=Buffer.alloc(512);
  b.write("BFS1");
  b.writeUInt32LE(1,4); b.writeUInt32LE(sum,8);
  b.writeUInt32LE(Array.from(name).length,12);b.writeUInt32LE(Array.from(text).length,16);
  fields.forEach((c,i)=>b.writeUInt32LE(c.codePointAt(0),20+4*i));
  return b;
};
function sector(image,abjad){return image.subarray((4096+abjad)*512,(4097+abjad)*512);}
async function dataDisk(name,image=Buffer.alloc(bfsSize)) {
  const p=path(name+".data.img"); await writeFile(p,image);return p;
}
let bfsProgram;
async function bfsBoot(data,input,status=33,flags="--bfs-file",payload=bfsProgram) {
  const id=counter++, infile=path("bfs-in-"+id), disk=path("bfs-boot-"+id+".img");
  await writeFile(infile,input);checked(build(payload,infile,disk,flags));
  const before=await readFile(disk);
  const b=spawnSync(qemu,[...args(disk),...(data?["-drive","if=ide,index=1,format=raw,file="+data]:[]),...debug],options);
  const output=checked(b,status).toString();
  assert.deepEqual(await readFile(disk),before,"BFS must not modify the boot disk");
  return output;
}
test("BFS1: native save, exists, full UTF-32LE record and reopen across cold boots",{timeout:120000},async()=>{
  bfsProgram=await compile(`اجعل أمر = اقرأ()
اجعل اسم = اقرأ()
إن أمر == "حفظ"
    اطبع_سطر احفظ(اسم،اقرأ_الكل())
وإلا إن أمر == "فتح"
    اطبع_سطر افتح(اسم)
وإلا إن أمر == "موجود"
    اطبع_سطر موجود(اسم)
وإلا
    ارفض("أمر غير معروف")
نهاية
`);
  const data=await dataDisk("bfs-persistence");
  const text="مرحباً 🌍\nنص عربي\r\n";
  // Separate QEMU processes: no guest RAM survives between these boots.
  assert.equal(await bfsBoot(data,"موجود\nأحمد\n"),"باطل\n");
  assert.equal(await bfsBoot(data,"حفظ\nأحمد\n"+text),"لاشيء\n");
  const expected=Buffer.alloc(bfsSize);
  record("أحمد",text,53).copy(expected,(4096+53)*512);
  assert.deepEqual(await readFile(data),expected);
  assert.equal(await bfsBoot(data,"موجود\nأحمد\n"),"حق\n");
  assert.equal(await bfsBoot(data,"فتح\nأحمد\n"),text+"\n");
  assert.equal(await bfsBoot(data,"حفظ\nأحمد\n"),"لاشيء\n");
  record("أحمد","",53).copy(expected,(4096+53)*512);
  assert.deepEqual(await readFile(data),expected);
  assert.equal(await bfsBoot(data,"فتح\nأحمد\n"),"\n");
});
test("BFS1: cross-read independently encoded legacy sector, then overwrite only that sector",async()=>{
  const original=Buffer.alloc(bfsSize);
  record("كتاب","نص سابق 🌟",423).copy(original,(4096+423)*512);
  original.fill(0xa5,512,1024); // reserved region must remain untouched.
  const data=await dataDisk("bfs-legacy",original);
  assert.equal(await bfsBoot(data,"فتح\nكتاب\n"),"نص سابق 🌟\n");
  assert.equal(await bfsBoot(data,"حفظ\nكتاب\nجديد"),"لاشيء\n");
  record("كتاب","جديد",423).copy(original,(4096+423)*512);
  assert.deepEqual(await readFile(data),original);
});
test("BFS1: Abjad collisions reject save/open/exists without data loss",async()=>{
  const initial=Buffer.alloc(bfsSize);
  record("أب","الأول",3).copy(initial,(4096+3)*512);
  const data=await dataDisk("bfs-collision",initial);
  for(const command of ["حفظ","فتح","موجود"]){
    assert.match(await bfsBoot(data,command+"\nج\nالثاني",35),/تصادم جُمّل/u);
    assert.deepEqual(await readFile(data),initial);
  }
  assert.equal(await bfsBoot(data,"فتح\nأب\n"),"الأول\n");
});
test("BFS1: exact sector capacity, invalid names and out-of-range Abjad",async()=>{
  const initial=Buffer.alloc(bfsSize),data=await dataDisk("bfs-limits",initial);
  const text="🌍".repeat(122);
  assert.equal(await bfsBoot(data,"حفظ\nأ\n"+text),"لاشيء\n");
  record("أ",text,1).copy(initial,(4096+1)*512);
  assert.deepEqual(await readFile(data),initial);
  assert.match(await bfsBoot(data,"حفظ\nأ\n"+text+"س",35),/أكبر من سعة القطاع/u);
  for(const name of ["", "ملف ١", "ا".repeat(33), "أَ"]){
    assert.match(await bfsBoot(data,"حفظ\n"+name+"\nنص",35),/اسم الملف/u);
  }
  assert.match(await bfsBoot(data,"حفظ\n"+"غ".repeat(17)+"\nنص",35),/خارج مساحة قطاعات BFS/u);
  assert.deepEqual(await readFile(data),initial);
});
test("BFS1: missing file, corrupt metadata and UTF-32 scalar are not silent",async()=>{
  const initial=Buffer.alloc(bfsSize);
  // Foreign data, truncated-length claim, and invalid Unicode scalar.
  sector(initial,3).fill(0xa5);
  const badLength=record("د","نص",4);badLength.writeUInt32LE(0xffffffff,16);badLength.copy(sector(initial,4));
  const badScalar=record("ه","ن",5);badScalar.writeUInt32LE(0xd800,24);badScalar.copy(sector(initial,5));
  const badSum=record("و","ن",6);badSum.writeUInt32LE(7,8);badSum.copy(sector(initial,6));
  const data=await dataDisk("bfs-corrupt",initial);
  assert.match(await bfsBoot(data,"فتح\nز\n",35),/الملف غير موجود/u);
  for(const name of ["ج","د","ه","و"]){
    assert.match(await bfsBoot(data,"موجود\n"+name+"\n",35),/سجل BFS تالف/u);
    assert.match(await bfsBoot(data,"حفظ\n"+name+"\nنص",35),/مشغول بسجل/u);
  }
  assert.deepEqual(await readFile(data),initial);
});
test("BFS1: no access without opt-in, missing slave or wrong geometry",async()=>{
  const initial=Buffer.alloc(bfsSize),data=await dataDisk("bfs-disabled",initial);
  assert.match(await bfsBoot(data,"حفظ\nأ\nنص",35,"--file"),/BFS غير مفعّل/u);
  assert.deepEqual(await readFile(data),initial);
  assert.match(await bfsBoot(null,"حفظ\nأ\nنص",35),/ATA/u);
  const small=Buffer.alloc(512*8192),wrong=await dataDisk("bfs-wrong-geometry",small);
  assert.match(await bfsBoot(wrong,"حفظ\nأ\nنص",35),/20480 قطاعا/u);
  assert.deepEqual(await readFile(wrong),small);
});
test("BFS1: complete daftar application persists Arabic notes across reboot",async()=>{
  const payload=await compile(await readFile(join(root,"apps/daftar.burhan"),"utf8"));
  const data=await dataDisk("bfs-daftar");
  const first=await bfsBoot(data,'أضف "سيادة برهان"\nأضف "🌍 اختبار"\nاحفظ\nخروج\n',33,"--bfs-file",payload);
  assert.match(first,/حُفظ الدفتر/u);
  const second=await bfsBoot(data,"افتح\nاعرض\nخروج\n",33,"--bfs-file",payload);
  assert.match(second,/فُتح الدفتر/u);
  assert.match(second,/سيادة برهان/u);
  assert.match(second,/🌍 اختبار/u);
  const image=await readFile(data);
  // دفتر = 4 + 80 + 400 + 200 = 684; دفتر + ا = 685.
  assert.deepEqual(sector(image,684),record("دفتر","2",684));
  assert.deepEqual(sector(image,685),record("دفترا","سيادة برهان",685));
  assert.deepEqual(sector(image,686),record("دفترب","🌍 اختبار",686));
});
test("BFS1: all 28 Abjad letters map to distinct exact sectors",async()=>{
  const letters="ابجدهوزحطيكلمنسعفصقرشتثخذضظغ";
  const payload=await compile(`لكل اسم في حروف("${letters}")
    احفظ(اسم،اسم)
    إن افتح(اسم) != اسم
        ارفض("عدم تطابق النص")
    نهاية
نهاية
اطبع_سطر "تم"
`);
  const expected=Buffer.alloc(bfsSize),data=await dataDisk("bfs-alphabet");
  assert.equal(await bfsBoot(data,"",33,"--bfs-file",payload),"تم\n");
  Array.from(letters).forEach((c,i)=>{
    const sum=i<9?i+1:i<18?(i-8)*10:(i-17)*100;
    record(c,c,sum).copy(sector(expected,sum));
  });
  assert.deepEqual(await readFile(data),expected);
});
test("BFS1: live COM1 serial input persists on the ATA data disk",{timeout:90000},async()=>{
  const payload=await compile(`اطبع_سطر "جاهز"
اجعل اسم = اقرأ()
اجعل متن = اقرأ_الكل()
احفظ(اسم،متن)
اطبع_سطر افتح(اسم)
`);
  const data=await dataDisk("bfs-live"),disk=path("bfs-live.img");
  checked(build(payload,empty,disk,"--bfs-serial"));
  const expectedBoot=await readFile(disk);
  const p=spawn(qemu,[...args(disk),"-drive","if=ide,index=1,format=raw,file="+data,...debug]);
  let sent=false; const chunks=[],errs=[];
  p.stdout.on("data",b=>{
    chunks.push(b);
    if(!sent&&Buffer.concat(chunks).toString().includes("جاهز\n")){
      sent=true;p.stdin.write("أحمد\r\nسيادة🌍\x04");
    }
  });
  p.stderr.on("data",b=>errs.push(b));
  const timeout=setTimeout(()=>p.kill("SIGKILL"),45000);
  try {
    const status=await new Promise((resolve,reject)=>{p.on("error",reject);p.on("close",resolve);});
    assert.equal(status,33,Buffer.concat(errs).toString());
    assert.equal(Buffer.concat(chunks).toString(),"جاهز\nسيادة🌍\n");
    const expected=Buffer.alloc(bfsSize);
    record("أحمد","سيادة🌍",53).copy(sector(expected,53));
    assert.deepEqual(await readFile(data),expected);
    assert.deepEqual(await readFile(disk),expectedBoot);
  }finally{clearTimeout(timeout);p.kill();p.stdin.destroy();}
});
