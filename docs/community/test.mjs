import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import {createHash} from "node:crypto";
import {runInNewContext} from "node:vm";
const read=name=>readFileSync(new URL(name,import.meta.url),"utf8");
const sha=s=>createHash("sha256").update(s).digest("hex");
const html=read("index.html"),evidence=JSON.parse(read("evidence.json"));
const embedded=html.match(/<script type="application\/json" id="cases">([\s\S]*?)<\/script>/)[1];
const data=JSON.parse(embedded);assert.deepEqual(data,evidence.cases);assert.equal(data.length,3);
for(const r of data){assert.equal(read(r.source_file),r.source);assert.equal(read(r.output_file),r.stdout);assert.equal(sha(r.source),r.source_sha256);assert.equal(sha(r.stdout),r.output_sha256)}
function element(){return {events:{},textContent:"",value:"",addEventListener(n,f){this.events[n]=f},focus(){},select(){this.selected=true}}}
const nodes=new Map(),get=id=>{if(!nodes.has(id))nodes.set(id,element());return nodes.get(id)};
get("cases").textContent=embedded;const window=element(),location=new URL("https://example.test/community/#case=1");let copied;
const navigator={clipboard:{async writeText(s){copied=s}}};
runInNewContext(read("viewer.js"),{document:{getElementById:get},window,location,navigator,URL});
for(let i=0;i<3;i++){location.hash="case="+(i+1);window.events.hashchange();assert.equal(get("source").textContent,data[i].source);assert.equal(get("stdout").textContent,data[i].stdout);assert.equal(get("source-link").href,data[i].source_file);assert.equal(get("digest").textContent,data[i].elf_sha256);assert.equal(new URL(get("share-url").value).hash,location.hash)}
location.hash="case=99";window.events.hashchange();assert.equal(get("case").value,"1");
get("case").value="2";get("case").events.change();assert.equal(location.hash,"#case=2");
await get("copy").events.click();assert.equal(copied,get("share-url").value);
navigator.clipboard.writeText=async()=>{throw Error("denied")};await get("copy").events.click();assert.equal(get("share-url").selected,true);
console.log("PASS: original sources and outputs; all 3 routes, invalid fragment and clipboard fallback (DOM harness, not browser).");
