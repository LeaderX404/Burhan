import assert from "node:assert/strict";
import { mkdtemp, rm, readFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const root=fileURLToPath(new URL("../",import.meta.url));
const x64=join(root,"linux/x86_64/seed1");
const native=process.platform==="linux"&&process.arch==="x64";
const okay=r=>{assert.ifError(r.error);assert.equal(r.status,0,r.stderr?.toString());return r.stdout;};
const opts={timeout:180000,maxBuffer:8*1024*1024};
function elf(bytes) {
    assert.equal(bytes.subarray(0,7).toString("hex"),"7f454c46020101");
    assert.equal(bytes.readUInt16LE(18),183);
    assert.equal(bytes.readBigUInt64LE(24),0x08049000n);
    assert.equal(bytes.readUInt16LE(56),4);
    const off=Number(bytes.readBigUInt64LE(32));
    const phsize=bytes.readUInt16LE(54);
    const ph=Array.from({length:4},(_,i)=>off+i*phsize);
    assert.deepEqual(ph.map(i=>[bytes.readUInt32LE(i),bytes.readUInt32LE(i+4)]),
        [[1,5],[1,6],[1,5],[0x6474e551,6]]);
    const app=Number(bytes.readBigUInt64LE(ph[2]+8));
    assert.equal(bytes.subarray(app,app+4).toString(),"BRL1");
    const code=bytes.readUInt32LE(app+4);
    assert(code>0&&code%4===0&&code<=262144);
    assert.equal(app+16+code+bytes.readUInt32LE(app+8),bytes.length);
    // AArch64 instruction oracles, independent of the encoder.
    assert.equal(bytes.subarray(4096,4100).toString("hex"),"09000014"); // B +36
    assert.equal(bytes.subarray(4112,4116).toString("hex"),"fe0f1ff8"); // STR X30,[SP,#-16]!
    assert.equal(bytes.subarray(app+16,app+20).toString("hex"),"fe0f1ff8");
}
test("experimental ARM64 cross backend emits deterministic ELF64 compiler and application binaries; does not claim execution",{skip:!native},async t=>{
    const dir=await mkdtemp(join(tmpdir(),"burhan-arm64-cross-"));
    t.after(()=>rm(dir,{recursive:true,force:true}));
    // This is the cross-host build even if the caller also set the
    // target runner for the separate ARM64 execution gate.
    const crossEnv={...process.env};
    delete crossEnv.QEMU_AARCH64;
    for(const gen of ["g1","g2"]) {
        const out=join(dir,gen);
        okay(spawnSync("sh",[join(root,"linux/arm64/rebuild.sh"),x64,out],{...opts,env:crossEnv}));
        elf(await readFile(join(out,"seed")));
        for(const name of ["qiyas","muadalat"]) {
            const exe=join(out,name);
            // The cross compiler reads runtime.hex from cwd; it is a native x86-64 process.
            okay(spawnSync(join(out,"bootstrap"),[join(root,"apps",name+".burhan"),exe],{...opts,cwd:out,env:{PATH:"/not-present"}}));
            elf(await readFile(exe));
        }
    }
    for(const name of ["seed","runtime.hex","qiyas","muadalat"])
        assert.deepEqual(await readFile(join(dir,"g1",name)),await readFile(join(dir,"g2",name)));
});
