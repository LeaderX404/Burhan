import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync, symlinkSync, existsSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";

const root=fileURLToPath(new URL("../",import.meta.url));
const seed=process.env.BURHAN_PACKAGE_SEED??join(root,"linux/x86_64/seed1");
const dir=mkdtempSync(join(tmpdir(),"burhan-package-x64-"));
let serial=0;
const path=name=>join(dir,name);
after(()=>rmSync(dir,{recursive:true,force:true}));
const call=(args,input="")=>spawnSync(seed,args,{input,encoding:"utf8",env:{PATH:"/not-present"},timeout:120000});
function okay(r){assert.ifError(r.error);assert.equal(r.status,0,r.stderr);return r.stdout;}
function reject(r,pattern){assert.ifError(r.error);assert.equal(r.status,1,r.stderr);assert.match(r.stderr,pattern);}
function pack(source) {
  const src=path("source"+serial+".burhan"), out=path("app"+serial++ +".brh");
  writeFileSync(src,source+"\n");okay(call(["--package",src,out]));rmSync(src);return out;
}
const run=(file,input="",disk)=>call(["--run-package",file,...(disk?["--bfs",disk]:[])],input);
const flat=(...parts)=>Buffer.concat(parts);
function u32(n){const b=Buffer.alloc(4);b.writeUInt32LE(n>>>0);return b;}
const svc=n=>flat(Buffer.from([0xb8]),u32(n),Buffer.from([0xcd,0x31]));
const stop=Buffer.from("cd20","hex");
const fixture=(code,...values)=>flat(Buffer.from("BRHAPP1\n"),u32(code.length),code,...values);
function str(s){const b=Buffer.from(s);return flat(Buffer.from([1]),u32(b.length),b);}
function int(n){const b=Buffer.alloc(9);b[0]=2;b.writeBigInt64LE(n,1);return b;}
function real(n){const b=Buffer.alloc(9);b[0]=3;b.writeDoubleLE(n,1);return b;}
const branch=(opcode,delta)=>flat(Buffer.from([opcode]),u32(delta));
const diskSize=10485760;
function record(name,text,sum){
  const b=Buffer.alloc(512);b.write("BFS1");
  [1,sum,[...name].length,[...text].length].forEach((v,i)=>b.writeUInt32LE(v,4+i*4));
  [...name,...text].forEach((c,i)=>b.writeUInt32LE(c.codePointAt(0),20+i*4));return b;
}
function put(image,abjad,entry){entry.copy(image,(4096+abjad)*512);}

test("BRHAPP1 emitter preserves legacy instruction and typed constant bytes exactly",()=>{
  const text='سيادة🌍\n\t"';
  const src='اطبع_سطر "سيادة🌍\\n\\t\\""\nاطبع_سطر 9223372036854775807\nاطبع_سطر 1.25';
  const file=pack(src), bytes=readFileSync(file);
  const code=flat(...[9000001,1000000,25,26,9000002,2000001,25,26,9000003,2000002,25,26].map(svc),stop);
  assert.deepEqual(bytes,fixture(code,str(text),int(9223372036854775807n),real(1.25)));
  assert.deepEqual(readFileSync(pack(src)),bytes);
  assert.equal(okay(run(file)),text+"\n9223372036854775807\n1.25\n");
});
test("source-free package runs recursion, collection, loop, branch, Unicode input",()=>{
  const file=pack(`دالة مضروب(ن)
    إن ن <= 1
        أرجع 1
    نهاية
    أرجع ن * مضروب(ن-1)
نهاية
اجعل س = []
لكل ن في مدى(1،5)
    أضف(س،مضروب(ن))
نهاية
اجعل ق = {"قائمة":س}
اجعل عداد = 0
طالما عداد < 2
    اجعل عداد = عداد+1
نهاية
إن عداد == 2
    اطبع_سطر ق["قائمة"]
وإلا
    ارفض("فرع خاطئ")
نهاية
اطبع_سطر اقرأ()
اطبع_سطر ١٢٫٥`);
  assert.equal(okay(run(file,"برهان🌍\n")),"[1، 2، 6، 24]\nبرهان🌍\n12.5\n");
});
test("BRHAPP1 supports bundled libraries and the nested Stage-1 service",()=>{
  const file=pack(readFileSync(join(root,"apps/qiyas.burhan"),"utf8"));
  assert.equal(okay(run(file,"كل إنسان فان\nسقراط إنسان\n")),
    "النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n");
  const asm=pack(readFileSync(join(root,"apps/asm.burhan"),"utf8"));
  assert.equal(okay(run(asm,"احمل 5 في المسجل_الأول")),"B8 05 00 00 00 CD 20\n");
  const nested=pack('اجعل أ = بايتات_التجميع("احمل 5 في المسجل_الأول")\nاجعل ب = بايتات_التجميع("احمل 9 في المسجل_الأول")\nاطبع_سطر أ[1]، ب[1]، أ[1]');
  assert.equal(okay(run(nested)),"595\n");
});
test("BRHAPP1 rejects malformed bytes before executing any service",()=>{
  const good=flat(svc(1000000),svc(25),stop);
  const fixtures=[
    Buffer.from("BRHAPP1\n"),flat(Buffer.from("BRHAPP1\n"),u32(100),stop),
    fixture(Buffer.from("90cd20","hex")),fixture(flat(svc(63),stop)),fixture(flat(svc(65),stop)),
    fixture(Buffer.from("b800000000cd30cd20","hex")),fixture(svc(1)),fixture(flat(stop,stop)),
    fixture(good),fixture(good,int(1n)),fixture(flat(svc(1000001),stop),str("س")),
    fixture(good,Buffer.from([1,1,0,0,0,0xff])),fixture(good,Buffer.from([1,1,0,0,0,0xe2])),
    fixture(good,Buffer.from([1,2,0,0,0,0x41])),fixture(good,Buffer.from([1,255,255,255,255])),
    fixture(flat(svc(2000000),stop),real(Infinity)),fixture(flat(svc(1),stop),int(1n)),
    fixture(flat(branch(0xe9,1),svc(1),stop)),fixture(flat(branch(0xe9,100),stop)),
    fixture(flat(branch(0xe8,0),stop)),fixture(flat(svc(7000000),stop)),
    fixture(flat(branch(0xe9,0),svc(7000000),stop)),fixture(flat(svc(8000000),stop)),
    fixture(flat(Buffer.from([0xc3]),stop)),fixture(flat(svc(1000000),svc(25),svc(63),stop),str("لا تطبع"))
  ];
  for(const [i,bytes] of fixtures.entries()){
    const file=path("invalid"+i+".brh");writeFileSync(file,bytes);
    const r=run(file);reject(r,/حزمة تطبيق برهان غير صالحة|UTF-8 غير صالح/u);assert.equal(r.stdout,"");
  }
});
test("package writer rejects invalid source and overwrite",()=>{
  const source=path("invalid.burhan"),out=path("never.brh");
  writeFileSync(source,"اطبع_سطر (\n");reject(call(["--package",source,out]),/توقعت/u);assert(!existsSync(out));
  writeFileSync(source,'اطبع_سطر "س"\n');okay(call(["--package",source,out]));
  const before=readFileSync(out);reject(call(["--package",source,out]),/فتح الملف/u);assert.deepEqual(readFileSync(out),before);
});
test("BFS1 uses exact persisted sectors, reads legacy record, preserves reserved bytes",()=>{
  const image=Buffer.alloc(diskSize);image.write("BurhanAppDisk1\n");image.fill(0xa5,512,1024);
  put(image,423,record("كتاب","قديم 🌟",423));const disk=path("data.img");writeFileSync(disk,image);
  const access=pack('اطبع_سطر موجود("كتاب")\nاطبع_سطر افتح("كتاب")');
  assert.equal(okay(run(access,"",disk)),"حق\nقديم 🌟\n");
  const writer=pack('احفظ("كتاب"،"جديد 🌍")\nاحفظ("أحمد"،"سيادة")');
  assert.equal(okay(run(writer,"",disk)),"");
  put(image,423,record("كتاب","جديد 🌍",423));put(image,53,record("أحمد","سيادة",53));
  assert.deepEqual(readFileSync(disk),image);
  assert.equal(okay(run(access,"",disk)),"حق\nجديد 🌍\n");
});
test("BFS1 rejects missing opt-in, wrong geometry, symlinks, collisions and corruption",()=>{
  const image=Buffer.alloc(diskSize);put(image,3,record("أب","الأول",3));
  const disk=path("collision.img");writeFileSync(disk,image);
  const writer=pack('احفظ("ج"،"الثاني")');
  reject(run(writer),/BFS غير مفعّل/u);
  reject(run(writer,"",disk),/تصادم جُمّل/u);assert.deepEqual(readFileSync(disk),image);
  const short=path("short.img");writeFileSync(short,Buffer.alloc(512));reject(run(writer,"",short),/حجم 10 MiB/u);
  const sym=path("symlink.img");symlinkSync(disk,sym);reject(run(writer,"",sym),/فتح الملف/u);
  image.write("BAD!",4099*512);writeFileSync(disk,image);
  reject(run(writer,"",disk),/تالف/u);assert.deepEqual(readFileSync(disk),image);
});

test("BFS1 rejects overflowing 32-bit length claims before touching record data",()=>{
  const name="أ", probe=pack('اطبع_سطر موجود("أ")'), writer=pack('احفظ("أ"،"جديد")');
  for (const [n,m] of [[1,0xffffffff],[2,0xfffffffe],[0xffffffff,1],[32,0x7fffffff]]) {
    const image=Buffer.alloc(diskSize), sector=record(name,"نص",1);
    sector.writeUInt32LE(n,12); sector.writeUInt32LE(m,16); put(image,1,sector);
    const disk=path("overflow-"+n+"-"+m+".img");writeFileSync(disk,image);
    reject(run(probe,"",disk),/تالف/u);
    reject(run(writer,"",disk),/مشغول بسجل/u);
    assert.deepEqual(readFileSync(disk),image);
  }
});
test("valid-looking package with an unbalanced value stack is rejected",()=>{
  const file=path("unbalanced.brh");writeFileSync(file,fixture(flat(svc(1),stop)));
  const r=run(file);reject(r,/توقف غير سليم/u);assert.equal(r.stdout,"");
});

test("legacy application disk: ephemeral, initialized on success, rollback on error",()=>{
  const writer=pack('احفظ("كتاب"،"جديد 🌍")\nاطبع_سطر افتح("كتاب")');
  const accessor=pack('اطبع_سطر موجود("كتاب")\nاطبع_سطر افتح("كتاب")');
  const failure=pack('احفظ("كتاب"،"لا تحفظ")\nارفض("فشل مقصود")');
  const disk=path("transaction.bfs"), absent=path("absent.bfs");
  const app=(file,image)=>call(["--run-app",file,...(image?["--disk",image]:[])]);
  assert.equal(okay(app(writer)),"جديد 🌍\n");
  reject(app(failure,absent),/فشل مقصود/u);assert(!existsSync(absent));
  assert.equal(okay(app(writer,disk)),"جديد 🌍\n");
  const bytes=readFileSync(disk);assert.equal(bytes.length,diskSize);assert.equal(bytes.subarray(0,15).toString(),"BurhanAppDisk1\n");
  assert.equal(okay(app(accessor,disk)),"حق\nجديد 🌍\n");
  reject(app(failure,disk),/فشل مقصود/u);assert.deepEqual(readFileSync(disk),bytes);
  const alien=path("alien.bfs");writeFileSync(alien,Buffer.alloc(diskSize));reject(app(writer,alien),/ليس قرص تطبيقات/u);
  assert.deepEqual(readFileSync(alien),Buffer.alloc(diskSize));
  const sym=path("transaction-link.bfs");symlinkSync(disk,sym);reject(app(writer,sym),/تعذر فتح/u);
  assert.deepEqual(readFileSync(disk),bytes);
});
test("native CLI lower and independent IR package reproduction",()=>{
  const file=path("lower.burhan"), ir=path("lower.ir"), a=path("lower.brh"), b=path("repacked.brh");
  writeFileSync(file,'اطبع 42\n');
  writeFileSync(ir,okay(call(["--lower",file])));
  okay(call(["--package",file,a]));okay(call(["--pack-ir",ir,b]));
  assert.deepEqual(readFileSync(a),readFileSync(b));assert.equal(okay(call(["--run-app",b])),"42");
});
