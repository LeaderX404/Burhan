import assert from "node:assert/strict";
import { mkdtemp, readFile, writeFile, rm, access } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import test,{before,after} from "node:test";
import {invokeLinux,unavailable,wasm,rv32,x64,qemu as userQemu} from "./linux-runner.mjs";
import {bootstrapWasm} from "./reference/wasm/build.mjs";

const root=fileURLToPath(new URL("../", import.meta.url));
const qemu=process.env.QEMU_SYSTEM_I386??"qemu-system-i386";
const hasBiosRunner=spawnSync(qemu,["--version"],{stdio:"ignore"}).status===0;
const seed=join(root,"src/bin/bootstrap_compiler.bin");
const opts={timeout:180000,maxBuffer:16*1024*1024};
let dir,emu,count=0,seed3;
const path=n=>join(dir,n);
function checked(r,status=0){
  assert.ifError(r.error);
  assert.equal(r.status,status,r.stderr?.toString());
  return r.stdout;
}
function run(...args){return invokeLinux(emu,args,{...opts,env:{PATH:"/not-present"}});}
const bytes=(...xs)=>Buffer.from(xs);
const word=n=>{const b=Buffer.alloc(4);b.writeUInt32LE(n>>>0);return b;};
const cat=(...xs)=>Buffer.concat(xs);
const stop=bytes(0xcd,0x20);
const base=0x100000,srcBase=0x40000,outBase=0x70000,recordBase=0x1af000;
const mov=(r,v)=>cat(bytes(0xb8+r),word(v));
const store=(a,v)=>cat(bytes(0xc7,5),word(a),word(v));
const port=(p,v)=>cat(mov(2,p),bytes(0xb0,v,0xee));
async function file(b,s="bin"){const p=path("fixture-"+count++ +"."+s);await writeFile(p,b);return p;}
async function snapshot(code,source="-",limit="2000000",scan="-",disk){
  const bin=await file(code);
  const b=checked(run("state",bin,source,String(limit),scan,...(disk?[disk]:[])));
  assert.equal(b.subarray(0,8).toString(),"X86EMU1!");
  const state=Array.from({length:33},(_,i)=>b.readUInt32LE(8+i*4));
  const hasDisk=b.readUInt32LE(140);
  const ram=b.subarray(144,144+2097152);
  const console=b.subarray(144+2097152,144+2097152+state[18]);
  const diskBytes=b.subarray(144+2097152+state[18]);
  assert.equal(diskBytes.length,hasDisk?10485760:0);
  return {state,ram,console,disk:diskBytes};
}
before(async()=>{
  assert.equal(unavailable,false);assert.equal(wasm||rv32,false);
  dir=await mkdtemp(join(tmpdir(),"burhan-x86emu-"));
  const build=path("built");
  checked(spawnSync(join(root,"tools/burhan"),x64?["build-emulator",build]:["build-emulator-i386",userQemu??"native",build],opts));
  emu=join(build,"x86emu");
});
after(async()=>{if(dir)await rm(dir,{recursive:true,force:true});});

test("Stage-1 host: Seed-1/2/3 exact inside the Burhan x86 emulator",async t=>{
  const second=path("seed2.bin");seed3=path("seed3.bin");
  checked(run("compile",seed,join(root,"compiler.burhan"),second));
  checked(run("compile",second,join(root,"compiler.burhan"),seed3));
  const old=await readFile(seed),a=await readFile(second),b=await readFile(seed3);
  assert.deepEqual(a,old);assert.deepEqual(b,a);
  t.diagnostic("Seed-1 = Seed-2 = Seed-3: "+b.length+" bytes; SHA-256 "+createHash("sha256").update(b).digest("hex")+"; cmp = 0");
});

test("Stage-1: explicitly supplied Seed-3 and relocated source reproduce Seed-4 without fallback",async t=>{
  const relocated=await file(await readFile(join(root,"compiler.burhan")),"burhan");
  const dest=path("seed4.bin");
  checked(run("compile",seed3,path("missing-source.burhan"),dest),1);
  await assert.rejects(access(dest));
  checked(run("compile",await file(stop),relocated,dest),1);
  await assert.rejects(access(dest));
  checked(run("compile",seed3,relocated,dest));
  assert.deepEqual(await readFile(dest),await readFile(seed3));
});
test("Stage-1 host: original four programs compile, execute, output exactly",async()=>{
  for(const [name,expected] of [["stage1_variable",""],["sovereign","سيادةسيادةسيادة"],["stage1_control_flow","مسأبنصثطس"],["first_release","دوردوردوردوردوراكتمل"]]){
    const bin=path(name+".bin");
    checked(run("compile",seed3,join(root,"examples",name+".burhan"),bin));
    assert.equal(checked(run("run",bin)).toString(),expected);
  }
});
test("Stage-1 assembler CLI: raw bytes and previous textual output, no Cargo",async()=>{
  const source=await file("احمل 5 في المسجل_الأول","burhan");
  const expected=cat(mov(0,5),stop);
  assert.deepEqual(checked(run("asm",seed3,source)),expected);
  assert.equal(checked(run("asm-text",seed3,source)).toString(),"B8 05 00 00 00 CD 20\n");
  checked(run("check",seed3,source));
});
test("Stage-1 host: Arabic syntax location, source bounds, no NUL and exclusive output",async()=>{
  const invalid=await file("اطبع \"تم\"\nمجهول\n","burhan"),dest=path("rejected.bin");
  let r=run("compile",seed3,invalid,dest);checked(r,1);
  assert.match(r.stderr.toString(),/السطر 2.*العمود.*مجهول/u);
  await assert.rejects(access(dest));
  for(const [source,error] of [[Buffer.from([0]),/NUL/u],[Buffer.alloc(196608,32),/يتجاوز الحد/u]]){
    r=run("compile",seed3,await file(source),dest);checked(r,1);
    assert.match(r.stderr.toString(),error);await assert.rejects(access(dest));
  }
  await writeFile(dest,"preserve");
  const valid=await file("اطبع \"تم\"\n","burhan");
  r=run("compile",seed3,valid,dest);checked(r,1);
  assert.equal((await readFile(dest)).toString(),"preserve");
});
test("Stage-1 diagnostics preserve line, offending token, alternatives and example",async()=>{
  for(const [source,token,expected,example] of [
    ["مجهول","مجهول","اجعل","مثال: اطبع"],
    ['اطبع "نص',"نص","اقتباس","مثال: اطبع"],
    ["احمل قرد في المسجل_الأول","قرد","عددا","مثال: احمل"],
    ["اقفز إلى غائب","غائب","علامة","مثال: بداية"],
    ["اجعل عدد = 2147483648","2147483648","32","مثال: اجعل"],
  ]){
    const input=await file("# السطر الأول\n"+source+"\n","burhan");
    const out=path("diagnostic-"+count+".bin");
    const r=run("compile",seed3,input,out); checked(r,1);
    const message=r.stderr.toString().normalize("NFD").replace(/\p{M}/gu,"");
    for(const f of ["السطر 2",token,expected,example]) assert.ok(message.includes(f.normalize("NFD").replace(/\p{M}/gu,"")),message);
    await assert.rejects(access(out));
  }
});
test("Stage-1 host rejects forged BRH1 headers, EDI, end marker and error fields",async()=>{
  const source=await file("اطبع \"تم\"\n","burhan"),out=path("forged.bin");
  const fixture=(magic,status,len,offset,code,edi,tail)=>cat(
    store(recordBase,magic),store(recordBase+4,status),store(recordBase+8,len),
    store(recordBase+12,offset),store(recordBase+16,code),store(outBase,tail),
    mov(7,edi),stop);
  for(const [p,error] of [
    [fixture(0,1,2,-1,0,outBase,0x20cd),/BRH1/u],
    [fixture(0x31485242,1,1,-1,0,outBase,0x20cd),/طول خرج/u],
    [fixture(0x31485242,1,2,0,1,outBase,0x20cd),/بيانات خطأ/u],
    [fixture(0x31485242,1,2,-1,0,outBase+1,0x20cd),/EDI/u],
    [fixture(0x31485242,1,2,-1,0,outBase,0x9090),/INT 20h/u],
    [fixture(0x31485242,2,0,65535,1,outBase,0x20cd),/إزاحة خطأ/u],
  ]){
    const r=run("compile",await file(p),source,out);checked(r,1);
    assert.match(r.stderr.toString(),error);await assert.rejects(access(out));
  }
});
test("x86: ALU overflow, carry, zero, sign, INC carry preservation",async()=>{
  let result=await snapshot(cat(mov(0,0x7fffffff),bytes(0x83,0xc0,1),stop));
  assert.equal(result.state[0],0x80000000);
  assert.deepEqual(result.state.slice(9,13),[0,0,1,1]);
  result=await snapshot(cat(mov(0,-1),bytes(0x83,0xc0,1,0x40),stop));
  assert.equal(result.state[0],1);assert.deepEqual(result.state.slice(9,13),[0,1,0,0]);
  result=await snapshot(cat(mov(0,0),bytes(0x83,0xe8,1),stop));
  assert.equal(result.state[0],0xffffffff);assert.deepEqual(result.state.slice(9,13),[0,1,1,0]);
});
test("x86: ModRM SIB scale, signed displacement, AH/AL and memory bounds",async()=>{
  const result=await snapshot(cat(mov(3,0x1200),mov(1,4),mov(0,0xdeadbeef),
    bytes(0x89,0x44,0x8b,0xfc), // [ebx+ecx*4-4]
    mov(0,0),bytes(0x8b,0x44,0x8b,0xfc,0xb4,0x12,0xb0,0x34),stop));
  assert.equal(result.ram.readUInt32LE(0x120c),0xdeadbeef);
  assert.equal(result.state[0],0xdead1234);
  for(const address of [0xffffffff,2097150]){
    const bad=await snapshot(cat(mov(3,address),bytes(0x8b,3),stop));
    assert.equal(bad.state[16],5);assert.equal(bad.state[17],address);
  }
});
test("x86: calls, stack restoration, branches, REP MOVSB and VGA writes",async()=>{
  const p=cat(mov(0,7),bytes(0xe8,7,0,0,0),bytes(0x83,0xf8,8,0x75,2),stop,bytes(0x40,0xc3));
  const r=await snapshot(p);
  assert.equal(r.state[0],8);assert.equal(r.state[4],2097136);assert.equal(r.state[16],1);
  const data=await file("abcd","txt");
  const s=await snapshot(cat(mov(6,srcBase),mov(7,0xa0000),mov(1,4),bytes(0xfc,0xf3,0xa4),stop),data);
  assert.equal(s.ram.subarray(0xa0000,0xa0004).toString(),"abcd");
  assert.equal(s.state[1],0);assert.equal(s.state[6],srcBase+4);
});
test("x86: stop reasons, non-executable guest INT 80 and exact budget",async()=>{
  for(const [code,status,detail] of [[bytes(0xf4),2,0],[bytes(0xeb,0xfe),3,0],[bytes(0x0f,0xff),4,255],[bytes(0xcd,0x31),4,49],[bytes(0x66,0xb8),4,184]]){
    const r=await snapshot(code,"-",3);
    assert.equal(r.state[16],status);assert.equal(r.state[17],detail);
    if(status==3)assert.equal(r.state[15],3);
  }
  // INT 80 is inert in the fully virtual guest, not a Linux syscall.
  const r=await snapshot(cat(mov(0,1),mov(3,99),bytes(0xcd,0x80),stop));
  assert.equal(r.state[16],1);
});
test("x86: synthetic IRQ1/Set-1 scan input, IRET and terminal byte output",async()=>{
  const main=cat(bytes(0x0f,1,0x1d),word(0x900),bytes(0xfb,0xf4),stop);
  const handler=bytes(0xe4,0x60,0x88,0xc2,0xcd,0x30,0xcf);
  // Build IDT pseudo descriptor at 0x900 and vector 0x21 gate at 0x1000+264.
  const target=base+main.length+40;
  const prep=cat(store(0x900,0x1000*65536+0x7ff),store(0x904,0),
    store(0x1108,0x00080000+(target&0xffff)),store(0x110c,(target&0xffff0000)|0x8e00));
  assert.equal(prep.length,40);
  const r=await snapshot(cat(prep,main,handler),"-","1000",await file(bytes(0x1e)));
  assert.equal(r.console[0],0x1e);assert.equal(r.state[16],1);
  assert.equal(r.state[4],2097136);assert.equal(r.state[21],1);
});
test("x86: ATA PIO writes, reads and latches one virtual BFS sector",async()=>{
  const zero=Buffer.alloc(10485760);
  const disk=await file(zero,"img"),lba=4097;
  const command=v=>cat(port(498,1),port(499,lba&255),port(500,lba>>>8),port(501,0),port(502,224),port(503,v));
  const r=await snapshot(cat(mov(7,0x4000),mov(0,0x31534642),mov(1,128),bytes(0xfc,0xf3,0xab),
    command(0x30),mov(2,496),mov(6,0x4000),mov(1,256),bytes(0x66,0xf3,0x6f),
    command(0x20),mov(2,496),mov(7,0x5000),mov(1,256),bytes(0x66,0xf3,0x6d),stop),
    "-","10000","-",disk);
  assert.equal(r.state[16],1);assert.equal(r.state[23],64);
  const expected=Buffer.alloc(512);for(let i=0;i<512;i+=4)expected.write("BFS1",i);
  expected.copy(zero,lba*512);
  assert.deepEqual(r.disk,zero);assert.deepEqual(r.ram.subarray(0x5000,0x5200),expected);
  assert.deepEqual(await readFile(disk),Buffer.alloc(10485760),"host source disk is read-only");
});
test("x86 emulator results match real BIOS Stage-1 output bytes independently",{skip:!hasBiosRunner && process.env.BURHAN_REQUIRE_BIOS!=="1"},async()=>{
  assert.equal(spawnSync(qemu,["--version"],{stdio:"ignore"}).status,0);
  const builder=path("bios-builder"),hex=path("seed.hex");
  checked(invokeLinux(join(root,x64?"linux/x86_64/seed1":"seed1"),[join(root,"bios/i386/build.burhan"),builder],opts));
  await writeFile(hex,(await readFile(seed)).toString("hex"));
  for(const name of ["sovereign","stage1_control_flow"]){
    const disk=path("compare-"+name+".img"),source=join(root,"examples",name+".burhan");
    checked(invokeLinux(builder,[hex,source,disk],opts));
    const r=spawnSync(qemu,["-machine","pc,accel=tcg","-m","16M","-display","none","-monitor","none",
      "-net","none","-no-reboot","-drive","format=raw,file="+disk,"-vga","none","-serial","stdio",
      "-device","isa-debug-exit,iobase=0xf4,iosize=4"],opts);
    const output=checked(r,33).toString().trim();
    assert.match(output,/^(?:[0-9a-f]{2})+$/u);
    assert.deepEqual(Buffer.from(output,"hex"),checked(run("asm",seed3,source)));
  }
});


test("Cargo-free cross-bootstrap reproduces the pinned legacy WASM compiler",async()=>{
  const binary=await bootstrapWasm();
  assert.deepEqual(Buffer.from(binary),await readFile(join(root,"wasm/compiler.wasm")));
});
test("Cargo-free BIOS image command preserves geometry and exclusive output",async()=>{
  const disk=path("native.img");
  const args=["bios-image",join(root,"examples/sovereign.burhan"),disk,"--vga"];
  checked(spawnSync(join(root,"tools/burhan"),args,opts));
  const image=await readFile(disk);
  assert.equal(image.length,10485760);
  assert.equal(image.readUInt16LE(510),0xaa55);
  checked(spawnSync(join(root,"tools/burhan"),args,opts),1);
  assert.deepEqual(await readFile(disk),image);
});
