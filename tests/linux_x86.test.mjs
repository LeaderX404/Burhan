import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, open, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { linuxElf, loadLinuxEmitter } from "./reference/linux/x86/build.mjs";
import { invokeLinux as run, qemu, unavailable } from "./linux-runner.mjs";

const emitter = await loadLinuxEmitter();
const source = await readFile(new URL("../examples/linux_file.burhan", import.meta.url), "utf8");
const raw = await linuxElf(emitter, source);
const execute = (cmd, args, options = {}) => spawnSync(cmd, args, {timeout: 5000, ...options});

test("Burhan emits deterministic i386 ELF with separate RX and RW, non-executable stack and no interpreter", async () => {
  assert.deepEqual(await linuxElf(emitter, source.replaceAll("\n", "\r\n")), raw);
  assert.equal(raw.subarray(0, 7).toString("hex"), "7f454c46010101");
  assert.equal(raw.readUInt16LE(16), 2);
  assert.equal(raw.readUInt16LE(18), 3);
  const head = raw.readUInt32LE(28);
  const count = raw.readUInt16LE(44);
  const size = raw.readUInt16LE(42);
  assert.deepEqual([head, count, size], [52, 3, 32]);
  const headers = [0, 1, 2].map(i => Array.from({length:8}, (_, j) =>
    raw.readUInt32LE(head + size*i + 4*j)));
  assert.deepEqual(headers.map(h => [h[0], h[6]]), [[1,5], [1,6], [0x6474e551,6]]);
  assert.equal(headers[0][4], raw.length);
  assert.equal(headers[1][4], 0);
  assert.equal(headers[1][5], 4096);
  assert.equal(raw.readUInt32LE(24), headers[0][2] + head + count*size);
  for (const id of [1, 3, 4, 5]) {
    assert(raw.includes(Buffer.from([0xb8, id, 0, 0, 0, 0xcd, 0x80])));
  }
});

test("Linux emitter rejects unknown opcodes, labels, names, sizes and syscalls before output", async () => {
  const exit = "\nنداء_لينكس خروج\n";
  for (const [text, expected] of [
    ["شيء" + exit, /السطر 1.*أمر غير معروف/u],
    ["نداء_لينكس تشغيل" + exit, /نداء غير مدعوم/u],
    ["اقفز غائبة" + exit, /علامة غير معروفة/u],
    ["عنوان ecx غائب" + exit, /مخزن غير معروف/u],
    ["مخزن كتلة 1\nمخزن كتلة 2" + exit, /السطر 2.*مكرر/u],
    ["مخزن كتلة 65537" + exit, /65536/u],
    ["احمل eax 4294967296" + exit, /32 بت/u],
    ["احمل esp 1" + exit, /سجل غير معروف/u],
    ["احمل eax 0", /أضف نداء_لينكس خروج/u],
  ]) await assert.rejects(linuxElf(emitter, text), expected);
});

test("Linux i386 actually opens, streams and exits with independent kernel ABI behavior", async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-linux-test-"));
  t.after(() => rm(dir, {recursive:true, force:true}));
  const file = join(dir, "قطعة بيانات.bin"), exe = join(dir, "copy.i386");
  const minimal = join(dir, "exit.i386");
  await writeFile(minimal, await linuxElf(emitter, "احمل ebx 19\nنداء_لينكس خروج\n"), {mode:0o700});
  await writeFile(exe, raw, {mode:0o700});
  const content = Buffer.concat([Buffer.from("سيادة\n"), Buffer.alloc(18209, 0xa5), Buffer.from([0, 255, 10])]);
  await writeFile(file, content);
  if (unavailable) return t.skip(unavailable);
  const start = run(minimal, []);
  assert.equal(start.status, 19, start.stderr?.toString());
  const result = run(exe, [file]);
  assert.equal(result.status, 0, result.stderr?.toString());
  assert.deepEqual(result.stdout, content);
  for (const [args, status] of [[[],64], [[join(dir,"غائب")],66], [[dir],74]]) {
    const failure = run(exe, args);
    assert.equal(failure.status, status, failure.stderr?.toString());
    assert.deepEqual(failure.stdout, Buffer.alloc(0));
  }
  const readOnly = await open(file, "r");
  try {
    assert.equal(run(exe, [file], {stdio:["ignore", readOnly.fd, "pipe"]}).status, 75);
  } finally { await readOnly.close(); }
  assert.deepEqual(await readFile(file), content);
});

test("the copy loop retries an interrupted open, read or write without losing bytes", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-linux-retry-"));
  t.after(() => rm(dir, {recursive:true, force:true}));
  const file = join(dir, "data"), bytes = Buffer.alloc(4097, 0xa5);
  await writeFile(file, bytes);
  // Inject -EINTR once in EAX instead of trapping. The retry must then
  // execute the original syscall. EDI is unused by the copy example.
  for (const name of ["فتح", "قراءة", "كتابة"]) {
    const call = "نداء_لينكس " + name;
    assert.equal(source.split(call).length, 2);
    const injected = "احمل edi 0\n" + source.replace(call, [
      "قارن edi 1", "إن_صفر نفذ", "احمل edi 1", "احمل eax -4",
      "اقفز نتيجة", "علامة نفذ", call, "علامة نتيجة",
    ].join("\n"));
    const exe = join(dir, name + ".i386");
    await writeFile(exe, await linuxElf(emitter, injected), {mode:0o700});
    const result = run(exe, [file]);
    assert.equal(result.status, 0, name);
    assert.deepEqual(result.stdout, bytes);
  }
});

test("QEMU traces the four Linux i386 syscalls, including EOF and exit status", {
  skip: qemu ? false : "needs qemu-i386 -strace",
}, async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-linux-trace-"));
  t.after(() => rm(dir, {recursive:true, force:true}));
  const exe = join(dir, "copy.i386"), file = join(dir, "input");
  await writeFile(exe, raw, {mode:0o700});
  const bytes = Buffer.from("برهان\n");
  await writeFile(file, bytes);
  const result = execute(qemu, ["-strace", exe, file]);
  const trace = result.stderr.toString();
  assert.equal(result.status, 0, trace);
  assert.deepEqual(result.stdout, bytes);
  const calls = [...trace.matchAll(/^\s*\d+\s+(\w+)\((.*)\)(?:\s+=\s+(-?\d+))?/gmu)];
  assert.deepEqual(calls.map(m => m[1]), ["open", "read", "write", "read", "exit"], trace);
  const fd = calls[0][3];
  assert.ok(Number(fd) >= 0, trace);
  assert.equal(calls[1][2].split(",")[0], fd);
  assert.equal(Number(calls[1][3]), bytes.length);
  assert.equal(calls[2][2].split(",")[0], "1");
  assert.equal(Number(calls[2][3]), bytes.length);
  assert.equal(calls[3][2].split(",")[0], fd);
  assert.equal(calls[3][3], "0");
  assert.equal(calls[4][2], "0");
});

test("CLI leaves existing outputs intact and creates no file for rejected source", async t => {
  const dir = await mkdtemp(join(tmpdir(), "burhan-linux-cli-"));
  t.after(() => rm(dir, {recursive:true, force:true}));
  const good = fileURLToPath(new URL("../examples/linux_file.burhan", import.meta.url));
  const build = fileURLToPath(new URL("./reference/linux/x86/build.mjs", import.meta.url));
  const bad = join(dir, "bad.burhan"), output = join(dir, "try");
  await writeFile(bad, "نداء_لينكس غير_معروف\n");
  assert.equal(execute(process.execPath, [build,bad,output]).status, 1);
  await assert.rejects(readFile(output), {code:"ENOENT"});
  await writeFile(output, "تم");
  assert.equal(execute(process.execPath, [build,good,output]).status, 1);
  assert.equal(await readFile(output, "utf8"), "تم");
});

test("the raw syscall assembler and ELF writer run entirely under the Linux seed", {
  skip: unavailable,
}, async t => {
  const dir = await mkdtemp(join(tmpdir(),"burhan-linux-raw-"));
  t.after(() => rm(dir,{recursive:true,force:true}));
  const resolve = name => fileURLToPath(new URL("../"+name,import.meta.url));
  const opts = {cwd:dir, env:{PATH:"/not-present"}, timeout:60000};
  for (const [src, name] of [["apps/linux_x86.burhan","asm"],["linux/x86/write_elf.burhan","write-elf"]]) {
    const r = run(resolve("seed1"), [resolve(src),name],opts);
    assert.equal(r.status,0,r.stderr?.toString());
  }
  const hex = run("./asm",[],{...opts,input:source});
  assert.equal(hex.status,0,hex.stderr?.toString());
  const write = run("./write-elf",["cat.i386"],{...opts,input:hex.stdout});
  assert.equal(write.status,0,write.stderr?.toString());
  assert.deepEqual(await readFile(join(dir,"cat.i386")),raw);
  // #42: exact ELF32 header/table contract, including truncated body and
  // arithmetic-overflow claims. Refusal must precede output creation.
  const corrupt = (offset, value) => {
    const b = Buffer.from(raw); b.writeUInt32LE(value,offset); return b;
  };
  for (const [index, malformed] of [
    raw.subarray(0,147), raw.subarray(0,149), raw.subarray(0,raw.length-1),
    corrupt(28,0xffffffff), corrupt(24,0x09000000),
    corrupt(68,0xffffffff), corrupt(72,raw.length-1),
    corrupt(104,0xffffffff), corrupt(108,7),
    corrupt(140,7)
  ].entries()) {
    const output = "bad-"+index;
    const rejected = run("./write-elf",[output],{...opts,input:malformed.toString("hex")+"\n"});
    assert.notEqual(rejected.status,0,output);
    assert.match(rejected.stderr.toString(),/ELF32/u);
    await assert.rejects(readFile(join(dir,output)),{code:"ENOENT"});
  }

  const copy = run("./cat.i386",["cat.i386"],opts);
  assert.equal(copy.status,0,copy.stderr?.toString());
  assert.deepEqual(copy.stdout,raw);
});
