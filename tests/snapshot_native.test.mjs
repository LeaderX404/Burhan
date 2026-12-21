import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash, randomBytes, createDecipheriv } from "node:crypto";
import { mkdtempSync, writeFileSync, readFileSync, existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { before, after, test } from "node:test";
const root=fileURLToPath(new URL("../",import.meta.url)),env={PATH:"/not-present"},dir=mkdtempSync(join(tmpdir(),"burhan-snapshot-"));
const bin=join(dir,"snapshot-tool"),key=randomBytes(16),keyFile=join(dir,"key"),wrong=join(dir,"wrong"),agent=join(root,"Agent.md"),state=join(dir,"state");
const digest=b=>createHash("sha256").update(b).digest("hex");
const agentPin=digest(readFileSync(agent)),original=Buffer.from("حالة عربية\nstate version 1\n");
function run(args) {return spawnSync(bin,args,{env,encoding:"utf8",timeout:10000});}
const args=(op,id,keyPath,src,dst,extra=[])=>[op,agent,agentPin,id,keyPath,src,dst,...extra];
before(()=>{
  writeFileSync(keyFile,key.toString("hex"),{mode:0o600});writeFileSync(wrong,randomBytes(16).toString("hex"),{mode:0o600});writeFileSync(state,original);
  const r=spawnSync(join(root,"linux/x86_64/seed1"),[join(root,"packages/control/snapshot.burhan"),"-o",bin],{env,encoding:"utf8",timeout:120000});assert.equal(r.status,0,r.stderr);
});
after(()=>rmSync(dir,{recursive:true,force:true}));
test("sealed snapshot decrypts with independent AES-GCM oracle and restores exact bytes",()=>{
  const snapshot=join(dir,"snapshot"),restored=join(dir,"restored");
  const result=run(args("seal","state-1",keyFile,state,snapshot));assert.equal(result.status,0,result.stderr);
  const encoded=readFileSync(snapshot),parts=encoded.toString().split("\n"),pin=digest(encoded);
  assert.equal(result.stdout.trim(),pin);assert(!encoded.includes(original));
  const combined=Buffer.from(parts[4],"hex"),dec=createDecipheriv("aes-128-gcm",key,Buffer.from(parts[3],"hex"));
  dec.setAAD(Buffer.from(parts.slice(0,4).join("\n")+"\n"));dec.setAuthTag(combined.subarray(-16));
  assert.deepEqual(Buffer.concat([dec.update(combined.subarray(0,-16)),dec.final()]),original);
  const restore=run(args("restore","state-1",keyFile,snapshot,restored,[pin]));assert.equal(restore.status,0,restore.stderr);
  assert.deepEqual(readFileSync(restored),original);assert.equal(restore.stdout.trim(),digest(original));
  assert.notEqual(run(args("restore","state-1",keyFile,snapshot,restored,[pin])).status,0);
  assert.notEqual(run(args("seal","state-1",keyFile,state,snapshot)).status,0);
  for(const [i,id,k,p] of [[0,"state-2",keyFile,pin],[1,"state-1",wrong,pin],[2,"state-1",keyFile,"0".repeat(64)]]){
    const target=join(dir,"rejected"+i);assert.notEqual(run(args("restore",id,k,snapshot,target,[p])).status,0);assert(!existsSync(target));
  }
  const altered=Buffer.from(encoded);altered[altered.length-1]=altered.at(-1)===48?49:48;
  const tampered=join(dir,"tampered");writeFileSync(tampered,altered);
  const target=join(dir,"tamper-rejected");
  assert.notEqual(run(args("restore","state-1",keyFile,tampered,target,[digest(altered)])).status,0);assert(!existsSync(target));
  const other=join(dir,"other");assert.equal(run(args("seal","state-1",keyFile,state,other)).status,0);
  assert.notEqual(readFileSync(other,"utf8").split("\n")[3],parts[3]);
});
