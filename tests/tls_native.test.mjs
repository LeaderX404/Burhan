// Independent Node/OpenSSL test peers only; neither is in the Burhan TLS runtime.
import assert from "node:assert/strict";
import { createHash, createHmac, hkdfSync, createCipheriv, createPrivateKey, createPublicKey, diffieHellman, generateKeyPairSync, sign, constants, X509Certificate } from "node:crypto";
import { spawn, spawnSync } from "node:child_process";
import { createServer, connect } from "node:net";
import { once } from "node:events";
import { mkdtempSync, writeFileSync, rmSync, readFileSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { before, after, test } from "node:test";
const root=fileURLToPath(new URL("../",import.meta.url));
const seed=join(root,"linux/x86_64/seed1");
const dir=mkdtempSync(join(tmpdir(),"burhan-tls-"));
const psk="0123456789abcdef".repeat(4); // public fixture ONLY; not a production key.
const env={PATH:"/not-present"};
const secretFile=join(dir,"psk"),wrongFile=join(dir,"wrong");
writeFileSync(secretFile,psk,{mode:0o600});writeFileSync(wrongFile,"ff".repeat(32),{mode:0o600});
let serial=0,client,server;
function checked(file,args,input) {
  const r=spawnSync(file,args,{env,encoding:"utf8",timeout:120000,input});
  assert.ifError(r.error);assert.equal(r.status,0,r.stderr);return r.stdout;
}
function build(src,isInline=false) {
  const dst=join(dir,"exe"+serial++);
  let file=join(root,src);
  if(isInline){file=dst+".burhan";writeFileSync(file,src);}
  checked(seed,[file,"-o",dst]);return dst;
}
before(()=>{
  const r=spawnSync("openssl",["version"],{encoding:"utf8"});assert.equal(r.status,0,"OpenSSL independent oracle is mandatory for TLS tests");
  client=build("packages/tls/demo-client.burhan");server=build("packages/tls/demo-server.burhan");
});
after(()=>rmSync(dir,{recursive:true,force:true}));
const list=b=>"["+Array.from(b).join("،")+"]";
const hex=s=>Buffer.from(s,"hex");
const hash=b=>createHash("sha256").update(b).digest();
function nativeTest(lines) {
  const program='استورد "برهان/tls"\nدالة يلزم(شرط،اسم)\n    إن ليس شرط\n        ارفض(اسم)\n    نهاية\nنهاية\n'+lines.join("\n")+'\nاطبع_سطر "KAT OK"\n';
  assert.equal(checked(build(program,true),[]),"KAT OK\n");
}
test("SHA256, HMAC, HKDF label, AES-GCM and X25519 differential and known answers",()=>{
  const lines=[];
  for(const b of [Buffer.alloc(0),Buffer.from("abc"),Buffer.alloc(55,0x61),Buffer.alloc(56,0xaa),Buffer.alloc(64,0xbb),Buffer.alloc(129,0x81)])
    lines.push(`يلزم(تشفير_تساوي(تشفير_SHA256(${list(b)})،${list(hash(b))})،"SHA ${b.length}")`);
  const key=Buffer.alloc(20,0x0b),msg=Buffer.from("Hi There");
  lines.push(`يلزم(تشفير_تساوي(TLS_HMAC(${list(key)}،${list(msg)})،${list(hex("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"))})،"RFC4231")`);
  const secret=hash(Buffer.from("fixture")),context=hash(Buffer.from("transcript")),label=Buffer.from("tls13 key");
  const info=Buffer.concat([Buffer.from([0,16,label.length]),label,Buffer.from([context.length]),context,Buffer.from([1])]);
  const expected=createHmac("sha256",secret).update(info).digest().subarray(0,16);
  lines.push(`يلزم(تشفير_تساوي(TLS_وسع(${list(secret)}،"key"،${list(context)}،16)،${list(expected)})،"HKDF label")`);
  for(const [i,n] of [0,1,16,17,63,4097,16385].entries()){
    const k=hash(Buffer.from("key"+i)).subarray(0,16),iv=hash(Buffer.from("iv"+i)).subarray(0,12),aad=hash(Buffer.from("aad"+i)).subarray(0,i+1);
    const plain=Buffer.alloc(n,i);
    const cipher=createCipheriv("aes-128-gcm",k,iv);cipher.setAAD(aad);
    const enc=Buffer.concat([cipher.update(plain),cipher.final(),cipher.getAuthTag()]);
    // Avoid exceeding source length for maximum-length test; construct input and compare hash.
    const data=n>100? `TLS_أصفار(${n})`:list(plain);
    if(n>100) {
      lines.push(`اجعل بيانات${i} = ${data}\nلكل ي في مدى(0،${n})\n    اجعل بيانات${i}[ي] = ${i}\nنهاية`);
    }
    const ref=n>100?`بيانات${i}`:data;
    lines.push(`اجعل غ${i} = تشفير_غلف(${list(k)}،${list(iv)}،${list(aad)}،${ref})`);
    lines.push(`يلزم(غ${i}!=لاشيء و تشفير_تساوي(تشفير_SHA256(غ${i})،${list(hash(enc))})،"GCM ${n}")`);
    lines.push(`يلزم(تشفير_تساوي(تشفير_فك(${list(k)}،${list(iv)}،${list(aad)}،غ${i})،${ref})،"GCM decrypt ${n}")`);
    lines.push(`اجعل غ${i}[طول(غ${i})-1] = (غ${i}[طول(غ${i})-1]+1)%256\nيلزم(تشفير_فك(${list(k)}،${list(iv)}،${list(aad)}،غ${i})==لاشيء،"GCM tamper ${n}")`);
  }
  for(let i=0;i<8;i++){
    const priv=hash(Buffer.from("alice"+i)),other=hash(Buffer.from("bob"+i));
    const from=b=>createPrivateKey({key:Buffer.concat([hex("302e020100300506032b656e04220420"),b]),format:"der",type:"pkcs8"});
    const pub=b=>createPublicKey(from(b)).export({format:"der",type:"spki"}).subarray(-32);
    lines.push(`يلزم(تشفير_تساوي(TLS_مفتاح_عام(${list(priv)})،${list(pub(priv))})،"X25519 public ${i}")`);
    const shared=diffieHellman({privateKey:from(priv),publicKey:createPublicKey(from(other))});
    lines.push(`يلزم(تشفير_تساوي(تشفير_X25519(${list(priv)}،${list(pub(other))})،${list(shared)})،"X25519 shared ${i}")`);
  }
  lines.push('يلزم(تشفير_تساوي(تشفير_X25519(TLS_أصفار(32)،TLS_أصفار(32))،TLS_أصفار(32))،"low-order output")');
  lines.push('يلزم(تشفير_غلف([1]،TLS_أصفار(12)،[]،[])==لاشيء،"bad key length")');
  lines.push('اجعل ع = تشفير_عشوائي(32)\nاجعل ب = تشفير_عشوائي(32)\nيلزم(طول(ع)==32 و طول(ب)==32 و ليس تشفير_تساوي(ع،ب)،"getrandom")');
  nativeTest(lines);
});
async function port() {
  const s=createServer();s.listen(0,"127.0.0.1");await once(s,"listening");const n=s.address().port;await new Promise(r=>s.close(r));return String(n);
}
function processFor(t,file,args,options={}) {
  const child=spawn(file,args,{env:options.oracle?process.env:env,stdio:["pipe","pipe","pipe"]});
  let out="",err="";
  child.stdout.setEncoding("utf8").on("data",s=>out+=s);
  child.stderr.setEncoding("utf8").on("data",s=>err+=s);
  const done=once(child,"close").then(([code,signal])=>({code,signal,out,err}));
  t.after(()=>child.kill());
  child.stdin.on("error",()=>{});
  if(options.input!==undefined)child.stdin.end(options.input);
  async function ready(pattern) {
    const end=Date.now()+4000;
    while(Date.now()<end){
      if(pattern.test(out+err))return;
      if(child.exitCode!==null)break;
      await new Promise(r=>setTimeout(r,15));
    }
    assert.fail("child not ready: "+out+err);
  }
  return {child,done,ready};
}
async function nativeServer(t,portNumber){
  const s=processFor(t,server,[portNumber,secretFile]);await s.ready(/READY/);return s;
}
function success(r){assert.equal(r.code,0,r.out+r.err);assert.match(r.out,/AUTHENTICATED[\s\S]*TLS OK/);}
const opensslArgs=["-tls1_3","-psk",psk,"-psk_identity","burhan-test","-ciphersuites","TLS_AES_128_GCM_SHA256","-groups","X25519"];
test("Burhan TLS authenticates both sides and echoes encrypted application data",{timeout:15000},async t=>{
  const p=await port(),s=await nativeServer(t,p),c=processFor(t,client,[p,secretFile]);
  const [sr,cr]=await Promise.all([s.done,c.done]);success(sr);success(cr);
  assert.match(cr.out,/104، 101، 108، 108، 111، 32، 84، 76، 83، 10/);
});
test("Burhan client interoperates with independent OpenSSL TLS1.3 (including tickets)",{timeout:15000},async t=>{
  const p=await port(),s=processFor(t,"openssl",["s_server","-accept","127.0.0.1:"+p,"-nocert",...opensslArgs,"-rev","-naccept","1"],{oracle:true});
  await s.ready(/ACCEPT/);
  const c=processFor(t,client,[p,secretFile]);const cr=await c.done;success(cr);
  assert.match(cr.out,/83، 76، 84، 32، 111، 108، 108، 101، 104، 10/);
  const sr=await s.done;assert.equal(sr.code,0,sr.err);assert.match(sr.out+sr.err,/TLSv1\.3/);assert.match(sr.out+sr.err,/X25519/i);
});
test("Burhan server interoperates with independent OpenSSL TLS1.3 client",{timeout:15000},async t=>{
  const p=await port(),s=await nativeServer(t,p);
  const c=processFor(t,"openssl",["s_client","-connect","127.0.0.1:"+p,...opensslArgs,"-quiet","-ign_eof"],{oracle:true,input:"openssl peer\n"});
  const [sr,cr]=await Promise.all([s.done,c.done]);success(sr);assert.equal(cr.code,0,cr.err);assert.match(cr.out,/openssl peer/);
});
test("wrong PSK never reaches authenticated application state",{timeout:15000},async t=>{
  const p=await port(),s=await nativeServer(t,p),c=processFor(t,client,[p,wrongFile]);
  const [sr,cr]=await Promise.all([s.done,c.done]);assert.notEqual(sr.code,0);assert.notEqual(cr.code,0);assert.doesNotMatch(sr.out+cr.out,/AUTHENTICATED/);
});
test("tampered AEAD application record is rejected without echo",{timeout:15000},async t=>{
  const p=await port(),s=await nativeServer(t,p);
  let records=0,tampered=false;const sockets=[];
  const proxy=createServer(a=>{
    const b=connect(Number(p),"127.0.0.1");sockets.push(a,b);
    a.on("error",()=>b.destroy());b.on("error",()=>a.destroy());a.on("close",()=>b.destroy());b.on("close",()=>a.destroy());
    let pending=Buffer.alloc(0);
    a.on("data",chunk=>{
      pending=Buffer.concat([pending,chunk]);
      while(pending.length>=5){
        const n=5+pending.readUInt16BE(3);if(pending.length<n)break;
        const record=Buffer.from(pending.subarray(0,n));pending=pending.subarray(n);
        if(record[0]===23&&++records===2){record[record.length-1]^=1;tampered=true;}
        b.write(record);
      }
    });
    b.on("data",chunk=>a.write(chunk));
  });
  proxy.listen(0,"127.0.0.1");await once(proxy,"listening");t.after(()=>{for(const s of sockets)s.destroy();proxy.close();});
  const c=processFor(t,client,[String(proxy.address().port),secretFile]);
  const [sr,cr]=await Promise.all([s.done,c.done]);assert(tampered);assert.match(sr.out,/AUTHENTICATED/);assert.notEqual(sr.code,0);assert.notEqual(cr.code,0);assert.doesNotMatch(cr.out,/104، 101، 108، 108، 111/);
});

test("KeyUpdate derives the next independent traffic key and clears the old direct buffers",()=>{
  const secret=hash(Buffer.from("traffic fixture")),label=Buffer.from("tls13 traffic upd");
  const next=createHmac("sha256",secret).update(Buffer.concat([Buffer.from([0,32,label.length]),label,Buffer.from([0,1])])).digest();
  nativeTest([
    `اجعل قديم = TLS_مفتاح(${list(secret)})`,
    'اجعل قديم[2] = 42',
    'اجعل تال = TLS_مفتاح_تال(قديم)',
    `يلزم(تشفير_تساوي(تال[3]،${list(next)}) و تال[2]==0 و تال[4]==1،"traffic upd")`,
    'يلزم(تشفير_تساوي(قديم[0]،TLS_أصفار(16)) و تشفير_تساوي(قديم[1]،TLS_أصفار(12)) و تشفير_تساوي(قديم[3]،TLS_أصفار(32))،"old key buffers")'
  ]);
});
const demoImport='استورد "برهان/tls"\n';
const rekeyClient=demoImport+`اجعل منفذ = حاول_عد(لينكس_وسيط(1))
اجعل مفتاح = TLS_سداسي(لينكس_اقرأ_ملف(لينكس_وسيط(2)))
اجعل م = TLS_اتصل_IPv4([127،0،0،1]،منفذ،TLS_نص_بايتات("burhan-test")،مفتاح)
إن م<0
    ارفض("handshake")
نهاية
اطبع_سطر "AUTHENTICATED"
إن ليس TLS_جدد(م،1) أو TLS_جدد(م،1)
    ارفض("rekey request")
نهاية
اجعل متن = TLS_نص_بايتات("hello TLS\\n")
إن ليس TLS_أرسل(م،متن)
    ارفض("send")
نهاية
اجعل رد = TLS_اقرأ(م)
إن رد["نوع"]!="بيانات" أو TLS_جلسة(م)["قراءة"][4]<1 أو TLS_جلسة(م)["كتابة"][4]<1
    ارفض("peer rekey")
نهاية
اطبع_سطر رد["بايتات"]
TLS_أغلق(م)
اطبع_سطر "TLS OK"
`;
test("native client requests KeyUpdate and interoperates with OpenSSL's rekey response",{timeout:15000},async t=>{
  const exe=build(rekeyClient,true),p=await port();
  const s=processFor(t,"openssl",["s_server","-accept","127.0.0.1:"+p,"-nocert",...opensslArgs,"-rev","-naccept","1"],{oracle:true});
  await s.ready(/ACCEPT/);
  const c=processFor(t,exe,[p,secretFile]);const cr=await c.done;success(cr);
  assert.match(cr.out,/83، 76، 84، 32، 111، 108، 108، 101، 104، 10/);
  assert.equal((await s.done).code,0);
});
test("native peer authenticates KeyUpdate and rejects an invalid request flag",{timeout:25000},async t=>{
  const good=build(rekeyClient,true);
  const bad=build(rekeyClient.replace('إن ليس TLS_جدد(م،1) أو TLS_جدد(م،1)','إن ليس TLS_سجل_اكتب(م،TLS_جلسة(م)["كتابة"]،22،TLS_رسالة(24،[2]))'),true);
  for (const [exe,ok] of [[good,true],[bad,false]]) {
    const p=await port(),s=await nativeServer(t,p),c=processFor(t,exe,[p,secretFile]);
    const [sr,cr]=await Promise.all([s.done,c.done]);
    if(ok){success(sr);success(cr);assert.match(cr.out,/104، 101، 108، 108، 111/);}
    else {assert.notEqual(sr.code,0);assert.notEqual(cr.code,0);assert.doesNotMatch(cr.out,/TLS OK/);}
  }
});

test("RSA-2048 PSS SHA256 signature verification is differential and rejects malformed signatures",{timeout:15000},()=>{
  copyFileSync(join(root,"packages/tls/pinned-client.burhan"),join(dir,"pinned-client.burhan"));
  const {privateKey,publicKey}=generateKeyPairSync("rsa",{modulusLength:2048,publicExponent:65537});
  const modulus=Buffer.from(publicKey.export({format:"jwk"}).n,"base64url");
  const message=Buffer.from("independent RSA PSS fixture");
  const signature=sign("sha256",message,{key:privateKey,padding:constants.RSA_PKCS1_PSS_PADDING,saltLength:32});
  const wrongSalt=sign("sha256",message,{key:privateKey,padding:constants.RSA_PKCS1_PSS_PADDING,saltLength:20});
  const bad=Buffer.from(signature);bad[0]^=1;
  const eq=(sig,msg)=>`CERT_PSS(${list(modulus)}،${list(sig)}،${list(msg)})`;
  const src='استورد "pinned-client.burhan"\nدالة يلزم(شرط،اسم)\n    إن ليس شرط\n        ارفض(اسم)\n    نهاية\nنهاية\n'+[
    `يلزم(${eq(signature,message)}،"valid signature")`,
    `يلزم(ليس ${eq(signature,Buffer.from("changed"))}،"changed transcript")`,
    `يلزم(ليس ${eq(wrongSalt,message)}،"wrong salt length")`,
    `يلزم(ليس ${eq(bad,message)}،"modified signature")`,
    `يلزم(تشفير_RSA2048_عام(${list(modulus)}،${list(modulus)})==لاشيء،"signature >= modulus")`,
    `يلزم(تشفير_RSA2048_عام(${list(modulus)}،[1])==لاشيء،"short signature")`,
    'يلزم(CERT_زمن(TLS_نص_بايتات("20240229010203Z")،باطل)==20240229010203،"leap date")',
    'يلزم(CERT_زمن(TLS_نص_بايتات("20230229010203Z")،باطل)==لاشيء،"invalid leap date")',
    'يلزم(CERT_زمن(TLS_نص_بايتات("20261301000000Z")،باطل)==لاشيء،"invalid month")',
    'اطبع_سطر "PSS OK"'
  ].join("\n")+"\n";
  assert.equal(checked(build(src,true),[]),"PSS OK\n");
});

test("pinned certificate TLS client authenticates independent OpenSSL, rejects mismatched identity and expiry",{timeout:30000},async t=>{
  const exe=build("packages/tls/demo-pinned-client.burhan");
  const key=join(dir,"cert-key.pem"),cert=join(dir,"cert.pem");
  const args=["req","-x509","-newkey","rsa:2048","-nodes","-sha256","-days","2","-keyout",key,"-out",cert,"-subj","/CN=wrong-cn.test","-addext","subjectAltName=DNS:example.test","-addext","basicConstraints=critical,CA:FALSE","-addext","keyUsage=critical,digitalSignature","-addext","extendedKeyUsage=serverAuth"];
  const r=spawnSync("openssl",args,{encoding:"utf8",timeout:10000});assert.equal(r.status,0,r.stderr);
  const fingerprint=hash(new X509Certificate(readFileSync(cert)).raw).toString("hex");
  const now=new Date().toISOString().slice(0,19).replace(/[-:T]/g,"")+"Z";
  for(const [name,pin,time,ok] of [
    ["EXAMPLE.TEST",fingerprint,now,true],
    ["wrong-cn.test",fingerprint,now,false],
    ["example.test","00".repeat(32),now,false],
    ["example.test",fingerprint,"19500101000000Z",false],
    ["example.test",fingerprint,"20990101000000Z",false]
  ]) {
    const p=await port();
    const s=processFor(t,"openssl",["s_server","-accept","127.0.0.1:"+p,"-cert",cert,"-key",key,"-tls1_3","-ciphersuites","TLS_AES_128_GCM_SHA256","-groups","X25519","-rev","-naccept","1"],{oracle:true});
    await s.ready(/ACCEPT/);
    const c=processFor(t,exe,[p,name,pin,time]);const result=await c.done;
    if(ok){success(result);assert.match(result.out,/83، 76، 84، 32، 111، 108، 108، 101، 104، 10/);}
    else {assert.notEqual(result.code,0);assert.doesNotMatch(result.out,/AUTHENTICATED/);}
    await s.done;
  }
});
