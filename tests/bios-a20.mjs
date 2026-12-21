import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function exerciseA20(disk, dir, boot, success) {
  const bytes = await readFile(disk);
  const stage = bytes.subarray(512, 512 + 2048);
  const start = stage.indexOf(Buffer.from("fae8","hex"));
  assert.ok(start >= 0,"A20 guard starts with cli/call");
  // Find exact fast-gate/fallback patterns and their preceding check/JNZ.
  const fast = stage.indexOf(Buffer.from("e49224fe0c02e692","hex"));
  const fallback = stage.indexOf(Buffer.from("1e06505351525657fbb80124cd15fa5f5e5a595b58071f","hex"));
  assert.ok(fast > 2 && fallback > fast);
  assert.equal(stage[fast-2],0x75);
  assert.equal(stage[fallback-2],0x75);
  const check = stage.indexOf(Buffer.from("8a1c268a3dc6040026c605ff803cff","hex"));
  assert.ok(check > fallback);
  const forcedFallback=Buffer.from(bytes);
  for(const offset of [512+fast-2,512+fallback-2]){
    forcedFallback[offset]=0x90;forcedFallback[offset+1]=0x90;
  }
  const entry=join(dir,"a20-force-bios.img");await writeFile(entry,forcedFallback);
  const result=boot(entry);assert.ifError(result.error);assert.equal(result.status,33,result.stderr.toString());
  assert.deepEqual(result.stdout,success);
  // Force the predicate to report aliasing after all attempts, without
  // changing execution offsets: cmp [si],ff -> xor ax,ax; nop.
  const failed=Buffer.from(bytes);
  Buffer.from("31c090","hex").copy(failed,512+check+12);
  const refuse=join(dir,"a20-force-failure.img");await writeFile(refuse,failed);
  const blocked=boot(refuse);assert.ifError(blocked.error);
  assert.equal(blocked.status,41,blocked.stderr.toString());
  assert.equal(blocked.stdout.length,0,"payload must not execute if A20 never verifies");
}
