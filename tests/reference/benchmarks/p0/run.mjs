// Comparative benchmark: verify independent expected output before reporting timing.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { tmpdir, cpus, platform, arch, release } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { performance } from "node:perf_hooks";

if (platform() !== "linux" || arch() !== "x64") throw new Error("Run on native Linux x86-64");
const root=fileURLToPath(new URL("../../../../", import.meta.url));
const here=fileURLToPath(new URL("../../../../benchmarks/p0/", import.meta.url));
const repeats=Number(process.env.BURHAN_BENCH_REPEATS??7);
if (!Number.isInteger(repeats) || repeats<3 || repeats>100) throw new Error("Repeat count must be 3–100");
const seeds=[{name:"burhan-x64",compiler:resolve(process.env.BURHAN_BENCH_SEED??join(root,"linux/x86_64/seed1")),ext:"burhan",flags:[]}];
if(process.env.BURHAN_BENCH_BASELINE)seeds.unshift({name:"burhan-baseline",compiler:resolve(process.env.BURHAN_BENCH_BASELINE),ext:"burhan",flags:[]});
if(process.env.SULTANC)seeds.push(...["-O0","-O2"].map(flag=>({name:"sultanc-"+flag.slice(1),compiler:resolve(process.env.SULTANC),ext:"sn",flags:[flag,"--backend=native"]})));
const cases=[["accumulate","1250025000\n"],["recursive","6765\n"],["unicode","برهان 🌍\n"]];
const temp=await mkdtemp(join(tmpdir(),"burhan-bench-"));
const median=xs=>{const ys=[...xs].sort((a,b)=>a-b);return (ys[Math.floor((ys.length-1)/2)]+ys[Math.ceil((ys.length-1)/2)])/2;};
const sha=b=>createHash("sha256").update(b).digest("hex");
function run(bin,args,options={}) {
    const start=performance.now();
    const r=spawnSync(bin,args,{timeout:120000,maxBuffer:4*1024*1024,...options});
    const ms=performance.now()-start;
    if(r.error||r.status!==0)throw new Error(bin+": "+(r.error?.message??r.stderr?.toString()??r.signal));
    return {ms,stdout:r.stdout};
}
try {
    const results=[];
    for(const config of seeds) {
        const compilerSha=sha(await readFile(config.compiler));
        for(const [workload,wanted] of cases) {
            const source=join(here,workload+"."+config.ext);
            const c=[],r=[],hashes=[];
            let bytes=0;
            // One discarded warm-up invocation, then independent compile/run repetitions.
            for(let i=-1;i<repeats;i++) {
                const out=join(temp,config.name+"-"+workload+"-"+i);
                const built=run(config.compiler,[...config.flags,source,"-o",out]);
                const executed=run(out,[],{env:{PATH:"/not-present"}});
                if(!executed.stdout.equals(Buffer.from(wanted)))throw new Error(config.name+" incorrect output for "+workload);
                if(i<0)continue;
                c.push(built.ms);r.push(executed.ms);
                bytes=(await stat(out)).size;hashes.push(sha(await readFile(out)));
            }
            results.push({engine:config.name,compiler_sha256:compilerSha,flags:config.flags,workload,source_sha256:sha(await readFile(source)),compile_ms_median:median(c),run_ms_median:median(r),compile_ms_samples:c,run_ms_samples:r,executable_bytes:bytes,reproducible_across_output_paths:new Set(hashes).size===1,checked_output_sha256:sha(Buffer.from(wanted))});
        }
    }
    console.log(JSON.stringify({host:{platform:platform(),arch:arch(),kernel:release(),cpu:cpus()[0]?.model},repeats,sultanc:process.env.SULTANC?"measured":"not installed/provided; no comparative performance claim",results},null,2));
} finally { await rm(temp,{recursive:true,force:true}); }
