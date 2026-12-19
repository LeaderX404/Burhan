// Compile high-level Burhan using the shared frontend and a Burhan i386 codegen.
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { compile, runModule } from "../../wasm/build.mjs";
import { linkProjectFile } from "../../tools/source-linker.mjs";

const here = name => fileURLToPath(new URL(name, import.meta.url));
const frontSink = 'اطبع صل(شيفرة, "\\n") + "\\n"';
const builtins = '\nاجعل عمليات = {';
let cached;
export async function linkedLinuxCompiler() {
  const [frontend, backend] = await Promise.all([
    readFile(here("../../apps/compiler.burhan"), "utf8"),
    readFile(here("compiler_linux.burhan"), "utf8"),
  ]);
  const source = frontend.trimEnd();
  if (!source.endsWith(frontSink) || source.split(builtins).length !== 2) {
    throw new Error("تغيّر عقد ربط المحلل المشترك.");
  }
  const bindings = [
    ["لينكس_اقرأ_ملف", 58, 1], ["لينكس_اكتب_ملف", 59, 2],
    ["لينكس_وسيط", 60, 1], ["لينكس_اخرج", 61, 1], ["لينكس_تنفيذي_جديد", 62, 2],
  ].map(([name,id,n]) => `اجعل مكتبة["${name}"] = [${id}, ${n}]`).join("\n");
  return backend + "\n" + source.slice(0, -frontSink.length)
    .replace(builtins, "\n" + bindings + "\n" + builtins) + "اطبع لكس_أصدر(شيفرة)\n";
}
async function compiler() {
  return WebAssembly.compile(await compile(await readFile(here("../../wasm/compiler.wasm")), await linkedLinuxCompiler()));
}

function checked(command, args, cwd) {
  const run = spawnSync(command, args, { cwd, encoding:"utf8", timeout:30000 });
  if (run.status !== 0) throw run.error ?? new Error(`${command}: ${run.stderr || run.status}`);
}

const assembly = `.section .burhan.code,"ax",@progbits
.global burhan_code
burhan_code:
.incbin "code.bin"
.section .burhan.meta,"a",@progbits
.global burhan_meta,burhan_meta_end
burhan_meta:
.incbin "meta.bin"
burhan_meta_end:
.section .note.GNU-stack,"",@progbits
`;

export async function compileLinux(source) {
  return compileLinkedLinux(await linkProjectFile(source));
}
export async function compileLinkedLinux(source, {slot=false} = {}) {
  const program = await runModule(await (cached ??= compiler()), source);
  const nl = program.indexOf("\n");
  const hex = program.slice(0,nl);
  if (nl < 2 || hex.length > 524288 || !/^(?:[0-9a-f]{2})+$/u.test(hex)) {
    throw new Error("خرج شيفرة Linux x86 غير صالح.");
  }
  const meta = Buffer.from(program.slice(nl+1), "utf8");
  if (meta.length > 4*1024*1024) throw new Error("قسم الثوابت يتجاوز الحد.");
  const code = Buffer.from(hex,"hex");
  const slotHeader = Buffer.alloc(16);
  slotHeader.writeUInt32LE(0x314c5242,0);
  slotHeader.writeUInt32LE(code.length,4);
  slotHeader.writeUInt32LE(meta.length,8);
  const tmp = await mkdtemp(join(tmpdir(),"burhan-linux-high-"));
  try {
    await Promise.all([
      writeFile(join(tmp,"code.bin"),code),
      writeFile(join(tmp,"slot.bin"),Buffer.concat([slotHeader,code,meta])),
      writeFile(join(tmp,"meta.bin"),meta),
      writeFile(join(tmp,"app.S"),slot ? '.section .burhan.slot,"ax",@progbits\n.incbin "slot.bin"\n' : assembly),
    ]);
    const cc = process.env.LINUX_I386_CC || "gcc";
    const ld = process.env.LINUX_I386_LD || "ld";
    const flags = ["-m32","-march=i386","-mpreferred-stack-boundary=2","-mincoming-stack-boundary=2",
      "-O2","-ffreestanding","-fno-builtin","-fno-pic","-fno-pie","-fno-stack-protector",
      "-fno-unwind-tables","-fno-asynchronous-unwind-tables"];
    if (slot) flags.push("-DBURHAN_NATIVE_SLOT");
    const files = ["native/entry.S","native/entry.c","native/services.c",
      "../../riscv/native/values.c","native/div64.c"].map(here).concat("app.S");
    for (const [i,file] of files.entries()) checked(cc,[...flags,"-c",file,"-o",i+".o"],tmp);
    checked(ld,["-m","elf_i386","--build-id=none","-z","noexecstack","-T",here(slot?"native/slot.ld":"native/layout.ld"),
      "-o","app.i386",...files.map((_,i)=>i+".o")],tmp);
    const image = await readFile(join(tmp,"app.i386"));
    if (!slot) return image;
    // Match the runtime's ELF transport: drop linked sections and zero alignment.
    const ph = 52 + 64;
    if (image.readUInt16LE(44)!==4 || image.readUInt32LE(ph+8)!==0x10000000) {
      throw new Error("ترويسة قالب ELF32 غير متوقعة.");
    }
    const length=image.readUInt32LE(52+16), offset=image.readUInt32LE(ph+4);
    const expected=(length+4095)&~4095;
    const payloadSize=16+code.length+meta.length;
    if (length<180||length>131072||offset!==expected||offset+payloadSize>image.length) {
      throw new Error("موضع حمولة ELF32 غير متوقع.");
    }
    const executable=Buffer.alloc(offset+payloadSize);
    image.copy(executable,0,0,length);
    image.copy(executable,offset,offset,offset+payloadSize);
    executable.fill(0,32,36);
    executable.fill(0,46,52);
    return executable;
  } finally { await rm(tmp,{recursive:true,force:true}); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [, , source, output, ...extra] = process.argv;
    if (!source || !output || extra.length) throw new Error("node linux/x86/compile.mjs SOURCE.burhan OUTPUT");
    const image = await compileLinux(source);
    await writeFile(output,image,{flag:"wx",mode:0o755});
    console.log(`Linux/i386: ${image.length} bytes`);
  } catch (error) { console.error(error.message); process.exitCode=1; }
}
