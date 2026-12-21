import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, readFile, writeFile, symlink, rm } from "node:fs/promises";
import { createHash } from "node:crypto";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
const root=fileURLToPath(new URL("../",import.meta.url));
const tool=(args)=>spawnSync(join(root,"tools/burhan"),args,{env:{PATH:"/not-present"},timeout:90000});
test("host integrity: rejects one changed BIOS payload byte against an independent trusted SHA-256",async t=>{
  const dir=await mkdtemp(join(tmpdir(),"burhan-integrity-"));t.after(()=>rm(dir,{recursive:true,force:true}));
  const disk=join(dir,"good.img");
  const built=tool(["bios-image",join(root,"examples/hello.burhan"),disk,"--compile"]);
  assert.ifError(built.error);assert.equal(built.status,0,built.stderr.toString());
  const bytes=await readFile(disk), digest=createHash("sha256").update(bytes).digest("hex");
  const okay=tool(["verify-bios-image",disk,digest]);
  assert.ifError(okay.error);assert.equal(okay.status,0,okay.stderr.toString());
  assert.match(okay.stdout.toString(),/host integrity only/);
  const tampered=join(dir,"tampered.img");
  // BIOS Stage-1 seed starts at LBA 3 (after MBR and 2 loader sectors).
  bytes[3*512+17]^=1;await writeFile(tampered,bytes);
  const bad=tool(["verify-bios-image",tampered,digest]);
  assert.ifError(bad.error);assert.notEqual(bad.status,0);assert.match(bad.stderr.toString(),/SHA-256 mismatch/);
  const sym=join(dir,"alias.img");await symlink(disk,sym);
  assert.notEqual(tool(["verify-bios-image",sym,digest]).status,0);
  assert.notEqual(tool(["verify-bios-image",disk,"not-a-hash"]).status,0);
});
