import assert from "node:assert/strict";
import { readFile, writeFile, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync, spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";
import { createHash } from "node:crypto";
import test from "node:test";
import { invokeLinux, unavailable, x64, arm64, rv32, wasm } from "./linux-runner.mjs";

const root=fileURLToPath(new URL("../",import.meta.url));
const qemu=process.env.QEMU_SYSTEM_I386??"/usr/bin/qemu-system-i386";
const systemAvailable=spawnSync(qemu,["--version"],{stdio:"ignore"}).status===0;
const skip=unavailable || (!systemAvailable?"QEMU system i386 unavailable":false);
if (arm64 || rv32 || wasm) throw new Error("BIOS host requires i386 or x86-64");
const seed=join(root,x64?"linux/x86_64/seed1":"seed1");
function okay(result){
  assert.equal(result.status,0,result.stderr?.toString());
  return result.stdout;
}
function run(exe,args=[],input){
  return invokeLinux(exe,args,{input,env:{PATH:"/not-present"},maxBuffer:8*1024*1024,timeout:180000});
}
function bootArgs(disk){
  return ["-machine","pc,accel=tcg","-m","16M","-display","none","-monitor","none",
    "-net","none","-no-reboot","-drive","format=raw,file="+disk];
}
function boot(disk){
  return spawnSync(qemu,[...bootArgs(disk),"-vga","none","-serial","stdio","-device","isa-debug-exit,iobase=0xf4,iosize=4"],{
    timeout:60000,maxBuffer:8*1024*1024});
}
async function framebuffer(disk,dir){
  const rom=process.env.BIOS_VGA_ROM;
  const vga=rom?["-vga","none","-device","VGA,romfile="+rom]:["-vga","std"];
  const p=spawn(qemu,[...bootArgs(disk),...vga,"-serial","file:"+join(dir,"vga.serial"),"-qmp","stdio"]);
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
      const word=await cmd("human-monitor-command",{"command-line":"xp /wx 0x1af000"});
      if(word.includes("50594c47")){ready=true;break;}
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
test("BIOS: Burhan-built disk loader, three identical Stage-1 generations and real Arabic VGA pixels",{
  skip,timeout:240000,
},async t=>{
  const dir=await mkdtemp(join(tmpdir(),"burhan-bios-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const builder=join(dir,"build");
  okay(run(seed,[join(root,"bios/i386/build.burhan"),builder]));
  const original=await readFile(join(root,"src/bin/bootstrap_compiler.bin"));
  const g1=join(dir,"g1.hex"),g2=join(dir,"g2.hex"),g3=join(dir,"g3.hex");
  await writeFile(g1,original.toString("hex"));
  const src=join(root,"compiler.burhan");
  for(const [n,from,to] of [[1,g1,g2],[2,g2,g3]]){
    const disk=join(dir,"gen"+n+".img");
    okay(run(builder,[from,src,disk]));
    const b=boot(disk);
    assert.equal(b.status,33,b.stderr.toString());
    assert.match(b.stdout.toString(),/^[0-9a-f]+\n$/u);
    assert.deepEqual(Buffer.from(b.stdout.toString().trim(),"hex"),original);
    await writeFile(to,b.stdout);
  }
  assert.deepEqual(await readFile(g2),await readFile(g3));
  t.diagnostic("Stage-1 sha256 "+createHash("sha256").update(original).digest("hex")+"; cmp = 0");
  const sovereign=join(root,"examples/sovereign.burhan");
  const app=join(dir,"app.img");
  okay(run(builder,[g3,sovereign,app,"--run"]));
  const result=boot(app);
  assert.equal(result.status,33,result.stderr.toString());
  assert.equal(result.stdout.toString(),"سيادةسيادةسيادة");
  const a20Expected=join(dir,"a20.expected");
  await writeFile(a20Expected,result.stdout,{flag:"wx"});
  okay(spawnSync(join(root,"tools/burhan"),["verify-bios-a20",qemu,app,a20Expected,"16M",join(dir,"a20-proof")],
    {env:{PATH:"/not-present"},timeout:125000,maxBuffer:8*1024*1024}));

  // Generate the VGA renderer from its Burhan source, not a prebuilt blob.
  const linkCore=join(dir,"link-core"),coreSource=join(dir,"core.burhan"),core=join(dir,"core");
  okay(run(seed,[join(root,"linux/x86/link_core.burhan"),linkCore]));
  await writeFile(coreSource,okay(run(linkCore,[root])));
  okay(run(seed,[coreSource,core]));
  const vgaSource=Buffer.concat(await Promise.all(["font.burhan","vga.burhan"].map(
    name=>readFile(join(root,"bios/i386",name)))));
  const renderer=join(dir,"vga.hex");
  await writeFile(renderer,okay(run(core,[],vgaSource)));
  const vgaDisk=join(dir,"vga.img");
  okay(run(builder,[g3,sovereign,vgaDisk,"--vga",renderer]));
  const pixels=await framebuffer(vgaDisk,dir);
  assert.equal((await readFile(join(dir,"vga.serial"))).toString(),"سيادةسيادةسيادة");
  // Independently frozen presentation-form glyph rows from GNU Unifont.
  const forms=["00000000000000022A2AFC0000000000","00000000000000080804FB0028000000",
    "000000202020202020201F0000000000","000000000000080402427C0000000000","000000002400101824243C0000000000"];
  const expected=Buffer.alloc(64000);
  for(let i=0;i<15;i++){
    const rows=Buffer.from(forms[i%5],"hex");
    for(let y=0;y<16;y++)for(let x=0;x<8;x++)
      expected[y*320+312-i*8+x]=(rows[y]&(128>>x))?15:0;
  }
  assert.deepEqual(pixels,expected);
  assert.ok((await readFile(join(dir,"screen.ppm"))).length>64000);
  t.diagnostic("64000 VGA framebuffer bytes matched; 180 lit pixels");
});
