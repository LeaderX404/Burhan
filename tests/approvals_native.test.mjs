import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { generateKeyPairSync, sign, constants, createHash } from "node:crypto";
import { mkdtempSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { before, after, test } from "node:test";
const root=fileURLToPath(new URL("../",import.meta.url)),dir=mkdtempSync(join(tmpdir(),"burhan-approvals-")),bin=join(dir,"verify"),env={PATH:"/not-present"};
const agent=join(root,"Agent.md"),intent=join(dir,"intent");
const hash=b=>createHash("sha256").update(b).digest("hex"),agentPin=hash(readFileSync(agent)),intentBytes=Buffer.from("operation=review-42\nmodule_sha256=fixture\nnonce=test-only-42\n"),intentPin=hash(intentBytes);
const until="20300101000000Z",now="20290101000000Z",roles=["sovereign","technical","boundary"],pairs=[];
function run(ps=pairs,time=now,ip=intentPin) {return spawnSync(bin,[agent,agentPin,intent,ip,until,time,...ps.flat()],{env,encoding:"utf8",timeout:10000});}
before(()=>{
  writeFileSync(intent,intentBytes);
  for(const role of roles){
    const {privateKey,publicKey}=generateKeyPairSync("rsa",{modulusLength:2048,publicExponent:65537});
    const keyPath=join(dir,role+".pub"),sigPath=join(dir,role+".sig");
    const msg=Buffer.from("BRH-APPROVAL-1\nconstitution_sha256="+agentPin+"\nintent_sha256="+intentPin+"\nvalid_until="+until+"\nrole="+role+"\n");
    writeFileSync(keyPath,Buffer.from(publicKey.export({format:"jwk"}).n,"base64url").toString("hex"));
    writeFileSync(sigPath,sign("sha256",msg,{key:privateKey,padding:constants.RSA_PKCS1_PSS_PADDING,saltLength:32}).toString("hex"));
    pairs.push([keyPath,sigPath]);
  }
  const r=spawnSync(join(root,"linux/x86_64/seed1"),[join(root,"packages/control/approvals.burhan"),"-o",bin],{env,encoding:"utf8",timeout:120000});assert.equal(r.status,0,r.stderr);
});
after(()=>rmSync(dir,{recursive:true,force:true}));
test("three distinct role signatures bind exact pinned intent and expiry",()=>{
  const valid=run();assert.equal(valid.status,0,valid.stderr);assert.equal(valid.stdout.trim(),"APPROVED "+intentPin);
  for(const p of [[pairs[0],pairs[0],pairs[2]],[pairs[1],pairs[0],pairs[2]],[pairs[0],pairs[1],[pairs[2][0],pairs[0][1]]]]) {
    const r=run(p);assert.notEqual(r.status,0);assert.doesNotMatch(r.stdout,/APPROVED/);
  }
  assert.notEqual(run(pairs,until).status,0);
  assert.notEqual(run(pairs,now,"00".repeat(32)).status,0);
  writeFileSync(intent,Buffer.concat([intentBytes,Buffer.from("tampered")]));
  assert.notEqual(run().status,0);
});
