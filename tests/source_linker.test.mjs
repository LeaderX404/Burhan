import test from "node:test";
import assert from "node:assert/strict";
import { readStableSource } from "./reference/tools/source-linker.mjs";

// A real read() is allowed to return fewer bytes than requested. Model both
// short chunks and an early EOF after fstat, deterministically (no races).
function descriptor(data, declared) {
  const bytes = Buffer.from(data);
  return {
    stat: async () => ({ isFile: () => true, size: declared }),
    async read(buf, offset, length, position) {
      const slice = bytes.subarray(position, position + Math.min(length, 2));
      slice.copy(buf, offset);
      return { bytesRead: slice.length };
    }
  };
}
test("linker accepts complete short reads but rejects truncated/grown source", async () => {
  const data = "اطبع 42\n";
  const size = Buffer.byteLength(data);
  assert.equal(await readStableSource(descriptor(data, size), 100), data);
  await assert.rejects(readStableSource(descriptor(data, size + 1), 100), /تغيّر المصدر/u);
  await assert.rejects(readStableSource(descriptor(data, size - 1), 100), /تغيّر المصدر/u);
  assert.equal(await readStableSource(descriptor("", 0), 100), "");
});
