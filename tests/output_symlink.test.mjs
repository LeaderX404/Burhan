import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, readFile, writeFile, symlink, lstat, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
const root = fileURLToPath(new URL("../", import.meta.url));
test("native BIOS writer refuses existing and dangling symlink output paths", async t => {
  const dir = await mkdtemp(join(tmpdir(),"burhan-symlink-"));
  t.after(() => rm(dir,{recursive:true,force:true}));
  const outside = join(dir,"protected.txt"), missing = join(dir,"missing");
  const content = Buffer.from("sentinel: preserve bytes");
  await writeFile(outside,content);
  for (const [name,target] of [["burhan.img",outside],["compiler.img",missing]]) {
    const output=join(dir,name);
    await symlink(target,output);
    const r=spawnSync(join(root,"tools/burhan"),
      ["bios-image",join(root,"examples/hello.burhan"),output,"--compile"],
      {env:{PATH:"/not-present"},timeout:90000});
    assert.ifError(r.error);
    assert.notEqual(r.status,0,r.stdout?.toString());
    assert.ok((await lstat(output)).isSymbolicLink());
  }
  assert.deepEqual(await readFile(outside),content);
  await assert.rejects(lstat(missing),{code:"ENOENT"});
});
