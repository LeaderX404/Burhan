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
async function compiler() {
  const [frontend, backend, seed] = await Promise.all([
    readFile(here("../../apps/compiler.burhan"), "utf8"),
    readFile(here("compiler_linux.burhan"), "utf8"),
    readFile(here("../../wasm/compiler.wasm")),
  ]);
  const source = frontend.trimEnd();
  if (!source.endsWith(frontSink) || source.split(builtins).length !== 2) {
    throw new Error("تغيّر عقد ربط المحلل المشترك.");
  }
  const bindings = [
    ["لينكس_اقرأ_ملف", 58, 1], ["لينكس_اكتب_ملف", 59, 2],
    ["لينكس_وسيط", 60, 1], ["لينكس_اخرج", 61, 1],
  ].map(([name,id,n]) => `اجعل مكتبة["${name}"] = [${id}, ${n}]`).join("\n");
  const linked = backend + "\n" + source.slice(0, -frontSink.length)
    .replace(builtins, "\n" + bindings + "\n" + builtins) + "اطبع لكس_أصدر(شيفرة)\n";
  return WebAssembly.compile(await compile(seed, linked));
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
  const linked = await linkProjectFile(source);
  const program = await runModule(await (cached ??= compiler()), linked);
  const nl = program.indexOf("\n");
  const hex = program.slice(0,nl);
  if (nl < 2 || hex.length > 524288 || !/^(?:[0-9a-f]{2})+$/u.test(hex)) {
    throw new Error("خرج شيفرة Linux x86 غير صالح.");
  }
  const meta = Buffer.from(program.slice(nl+1), "utf8");
  if (meta.length > 4*1024*1024) throw new Error("قسم الثوابت يتجاوز الحد.");
  const tmp = await mkdtemp(join(tmpdir(),"burhan-linux-high-"));
  try {
    await Promise.all([
      writeFile(join(tmp,"code.bin"),Buffer.from(hex,"hex")),
      writeFile(join(tmp,"meta.bin"),meta),
      writeFile(join(tmp,"app.S"),assembly),
    ]);
    const cc = process.env.LINUX_I386_CC || "gcc";
    const ld = process.env.LINUX_I386_LD || "ld";
    const flags = ["-m32","-march=i386","-mpreferred-stack-boundary=2","-mincoming-stack-boundary=2",
      "-O2","-ffreestanding","-fno-builtin","-fno-pic","-fno-pie","-fno-stack-protector",
      "-fno-unwind-tables","-fno-asynchronous-unwind-tables"];
    const files = ["native/entry.S","native/entry.c","native/services.c",
      "../../riscv/native/values.c","native/div64.c"].map(here).concat("app.S");
    for (const [i,file] of files.entries()) checked(cc,[...flags,"-c",file,"-o",i+".o"],tmp);
    checked(ld,["-m","elf_i386","--build-id=none","-z","noexecstack","-T",here("native/layout.ld"),
      "-o","app.i386",...files.map((_,i)=>i+".o")],tmp);
    return await readFile(join(tmp,"app.i386"));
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
