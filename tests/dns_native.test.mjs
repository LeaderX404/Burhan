// Independent TCP fixture: no external DNS or Node in the Burhan executable.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:net";
import { once } from "node:events";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { before, after, test } from "node:test";
const dir=mkdtempSync(join(tmpdir(),"burhan-dns-"));
const seed=fileURLToPath(new URL("../linux/x86_64/seed1",import.meta.url));
const exe=join(dir,"dns"),src=exe+".burhan",env={PATH:"/not-present"};
before(()=>{
  writeFileSync(src,`استورد "برهان/dns"
اجعل ن = DNS_حل_IPv4("Example.Test"،[127،0،0،1]،حاول_عد(لينكس_وسيط(1)))
إن ن==لاشيء
    ارفض("DNS rejected")
نهاية
اطبع_سطر ن
`);
  const r=spawnSync(seed,[src,"-o",exe],{env,encoding:"utf8",timeout:120000});
  assert.equal(r.status,0,r.stderr);
});
after(()=>rmSync(dir,{recursive:true,force:true}));
const rr=(ip=[192,0,2,7],owner=[192,12],type=1)=>Buffer.from([...owner,0,type,0,1,0,0,0,30,0,ip.length,...ip]);
const response=(q,records=[rr()],answers=records.length,additional=0)=>Buffer.concat([q.subarray(0,2),Buffer.from([0x81,0x80,0,1,0,answers,0,0,0,additional]),q.subarray(12),...records]);
async function exchange(t,mutate,ok,expected=/192، 0، 2، 7/) {
  let query;const sockets=[];
  const s=createServer(c=>{
    sockets.push(c);let pending=Buffer.alloc(0);
    c.on("error",()=>{});
    c.on("data",d=>{
      pending=Buffer.concat([pending,d]);
      if(pending.length<2||pending.length!==2+pending.readUInt16BE(0))return;
      query=pending.subarray(2);
      const r=mutate(query),size=Buffer.alloc(2);size.writeUInt16BE(r.length);
      // Split length/body across writes to exercise the exact read loop.
      c.write(size.subarray(0,1));c.write(Buffer.concat([size.subarray(1),r]));c.end();
    });
  });
  s.listen(0,"127.0.0.1");await once(s,"listening");
  t.after(()=>{for(const c of sockets)c.destroy();s.close();});
  const p=spawn(exe,[String(s.address().port)],{env});
  t.after(()=>p.kill());
  let out="",err="";p.stdout.on("data",d=>out+=d);p.stderr.on("data",d=>err+=d);
  const [code]=await once(p,"close");
  assert(query,"DNS query produced");
  assert.deepEqual(query.subarray(2),Buffer.from("01000001000000000000076578616d706c6504746573740000010001","hex"));
  if(ok){assert.equal(code,0,err);assert.match(out,expected);}
  else {assert.notEqual(code,0);assert.doesNotMatch(out,/192، 0، 2/);}
}
test("native DNS over TCP resolves a compressed direct A answer",{timeout:10000},t=>exchange(t,q=>response(q),true));
test("native DNS accepts two direct answers",{timeout:10000},t=>exchange(t,q=>response(q,[rr(),rr([192,0,2,8])]),true,/192، 0، 2، 7[\s\S]*192، 0، 2، 8/));
for(const [name,mutate] of [
  ["transaction ID",q=>{const r=response(q);r[0]^=1;return r;}],
  ["question mismatch",q=>{const r=response(q);r[13]=120;return r;}],
  ["compression loop",q=>response(q,[rr([192,0,2,7],[192,q.length])])],
  ["forged owner",q=>response(q,[rr([192,0,2,7],[1,120,0])])],
  ["truncated RDATA",q=>response(q).subarray(0,-1)],
  ["unbound additional answer",q=>response(q,[rr()],0,1)],
  ["CNAME",q=>response(q,[rr([1,120,0],[192,12],5),rr()])],
  ["truncation flag",q=>{const r=response(q);r[2]|=2;return r;}],
]) test("native DNS rejects "+name,{timeout:10000},t=>exchange(t,mutate,false));
