// Node is an independent test peer only. All product networking runs in native ELF.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { once } from "node:events";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
const root = fileURLToPath(new URL("../", import.meta.url));
const seed = join(root,"linux/x86_64/seed1");
const dir = mkdtempSync(join(tmpdir(),"burhan-network-"));
after(()=>rmSync(dir,{recursive:true,force:true}));
const env={PATH:"/not-present"};
let serial=0;
function call(file,args=[]) {
  const r=spawnSync(file,args,{env,encoding:"utf8",timeout:120000});
  assert.ifError(r.error); assert.equal(r.status,0,r.stderr); return r.stdout;
}
function build(src) {
  const out=join(dir,"app"+serial++);
  call(seed,[join(root,src),"-o",out]); return out;
}
function compile(src) {
  const path=join(dir,"inline"+serial+".burhan"), out=join(dir,"app"+serial++);
  writeFileSync(path,src+"\n"); call(seed,[path,"-o",out]); return out;
}
async function peer(t, handler) {
  const sockets = new Set();
  const server=createServer(socket=>{sockets.add(socket); socket.on("close",()=>sockets.delete(socket)); socket.on("error",()=>{}); handler(socket);});
  server.listen(0,"127.0.0.1"); await once(server,"listening");
  t.after(()=>{for(const socket of sockets) socket.destroy(); server.close();});
  return server;
}
async function processRun(t,exe,args) {
  const child=spawn(exe,args,{env,stdio:["ignore","pipe","pipe"]});
  let stdout="",stderr="";
  child.stdout.setEncoding("utf8").on("data",v=>stdout+=v);
  child.stderr.setEncoding("utf8").on("data",v=>stderr+=v);
  t.after(()=>child.kill());
  const [code,signal]=await once(child,"close");
  assert.equal(code,0,stderr||signal); return stdout;
}
async function demo(t,name,count,pattern) {
  // Compile both programs before starting the server's bounded accept/read
  // deadlines; compiler load must not consume the networking test budget.
  const serverExe=build("packages/http/"+name+"-server.burhan");
  const clientExe=build("packages/http/"+name+"-client.burhan");
  const reserve=createServer();
  reserve.listen(0,"127.0.0.1"); await once(reserve,"listening");
  const port=String(reserve.address().port); await new Promise(resolve=>reserve.close(resolve));
  const server=spawn(serverExe,[port,...count],{env});
  t.after(()=>server.kill());
  let stdout="",stderr="";
  server.stderr.setEncoding("utf8").on("data",v=>stderr+=v);
  const finished=once(server,"close");
  await new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error("server readiness timeout: "+stderr)),5000);
    server.stdout.setEncoding("utf8").on("data",v=>{stdout+=v;if(stdout.includes("جاهز")){clearTimeout(timer); resolve();}});
    server.once("error",e=>{clearTimeout(timer);reject(e);});
    server.once("exit",code=>{clearTimeout(timer);reject(Error("server exited "+code+" "+stderr));});
  });
  assert.match(await processRun(t,clientExe,[port]),pattern);
  assert.equal((await finished)[0],0,stderr);
}
test("existing JSON/statistics/logging/matrix/HTTP checks use the official native seed",()=>{
  for(const [src,pattern] of [
    ["tests/json.burhan",/نجحت فحوص JSON/],
    ["tests/stats.burhan",/نجحت فحوص الإحصاء/],
    ["tests/logging.burhan",/نجحت فحوص السجل والأخطاء/],
    ["حزم/مصفوفة/اختبار_مصفوفة.burhan",/نجح:/],
    ["packages/http/verify.burhan",/نجحت فحوص HTTP/]]) {
    const out=call(build(src)); assert.match(out,pattern); assert.doesNotMatch(out,/فشل:/);
  }
  assert.equal(call(compile('استورد "برهان/http"\nاطبع_سطر HTTP_مسار_صالح("/")')), "حق\n");
});
test("independent binary echo, opaque handles, malformed arguments and stale close",async t=>{
  const payload=Buffer.from([0,1,127,128,255,13,10,0]); let received=Buffer.alloc(0);
  const server=await peer(t,s=>s.on("data",chunk=>{received=Buffer.concat([received,chunk]);s.write(chunk);}));
  const exe=compile(`
دالة يلزم(شرط،تشخيص)
    إن ليس شرط
        ارفض("اختبار الشبكة: "+تشخيص)
    نهاية
نهاية
اجعل منفذ = حاول_عد(لينكس_وسيط(1))
يلزم(شبكة_أغلق(1)<0 و ليس شبكة_أرسل(1،"لا") و شبكة_متن(0،1)==لاشيء،"1")
يلزم(شبكة_اتصل_IPv4([127،0،0،256]،منفذ)<0 و شبكة_اتصل(-1)<0،"2")
يلزم(شبكة_اتصل_IPv4([127،0،0]،منفذ)<0 و شبكة_اتصل(65536)<0،"3")
اجعل م = شبكة_اتصل_IPv4([127،0،0،1]،منفذ)
يلزم(م>=1001 و شبكة_اقبل(م)<0،"4")
يلزم(شبكة_اقرأ_بايتات(م،-1)==لاشيء و شبكة_اقرأ_بايتات(م،65537)==لاشيء،"5")
يلزم(ليس شبكة_اكتب_بايتات(م،[1،256]) و ليس شبكة_اكتب_بايتات(م،[1،"نص"])،"6")
اجعل رسالة = [0،1،127،128،255،13،10،0]
يلزم(شبكة_اكتب_بايتات(م،رسالة)،"7")
اجعل رد = شبكة_اقرأ_بايتات(م،8)
يلزم(رد!=لاشيء و طول(رد)==8،"8-length")
لكل ي في مدى(0،8)
    يلزم(رد[ي]==رسالة[ي]،"8-byte-"+نص(ي))
نهاية
يلزم(شبكة_أغلق(م)==0 و شبكة_أغلق(م)<0،"9")
اجعل ثان = شبكة_اتصل(منفذ)
يلزم(ثان!=م و ثان>=1001 و ليس شبكة_أرسل(م،"لا")،"10")
يلزم(شبكة_أغلق(ثان)==0،"11")
اطبع_سطر "TCP OK"
`);
  assert.equal(await processRun(t,exe,[String(server.address().port)]),"TCP OK\n");
  assert.deepEqual(received,payload);
});
test("read has a total deadline even when partial bytes arrive",async t=>{
  const server=await peer(t,s=>{
    const timer=setInterval(()=>s.write(Buffer.from([1])),350);
    s.on("close",()=>clearInterval(timer));
  });
  const exe=compile(`اجعل م = شبكة_اتصل(حاول_عد(لينكس_وسيط(1)))
إن م<0 أو شبكة_اقرأ_بايتات(م،32)!=لاشيء
    ارفض("مهلة مفقودة")
نهاية
شبكة_أغلق(م)
اطبع_سطر "TIMEOUT"`);
  const start=Date.now();
  assert.equal(await processRun(t,exe,[String(server.address().port)]),"TIMEOUT\n");
  assert(Date.now()-start>=1500 && Date.now()-start<4500);
});
test("native HTTP client/server with UTF-8, HTTP status and HEAD",async t=>demo(t,"demo",["4"],/200.*جاهز[\s\S]*201.*مرحبًا[\s\S]*404[\s\S]*HEAD 200/));
test("native network + JSON + statistics end-to-end",async t=>demo(t,"grades",[],/200[\s\S]*84\.5[\s\S]*400[\s\S]*400/));
