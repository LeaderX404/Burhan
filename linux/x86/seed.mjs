// Stage-0 only: seed1 itself does not need JavaScript/GCC/ld.
import { readFile, writeFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import { catalog } from "../../tools/source-linker.mjs";
import { compileLinkedLinux, linkedLinuxCompiler } from "./compile.mjs";

export async function linkedSeed() {
  const files = await Promise.all([...catalog].map(async ([name,[file,...deps]]) => {
    const content = await readFile(new URL("../../apps/lib/"+file,import.meta.url),"utf8");
    const prefix = deps.map(dep=>`استورد "برهان/${dep}"\n`).join("");
    return [name, prefix+content];
  }));
  const rows=[];
  for (const [name,content] of files) {
    const atom=`["برهان/${name}", ${JSON.stringify(content)}]`;
    rows.push(`    "برهان/${name}":${atom}`,`    "برهان@0.1.0/${name}":${atom}`);
  }
  const embedded="دالة بذ_مكتبات()\n  أرجع {\n"+rows.join(",\n")+"\n  }\nنهاية\n";
  const cli=await readFile(new URL("seed_cli.burhan",import.meta.url),"utf8");
  const compiler=await linkedLinuxCompiler();
  const input="حلل(اقرأ_الكل())", output="اطبع لكس_أصدر(شيفرة)";
  if (compiler.split(input).length!==2 || compiler.split(output).length!==2) {
    throw new Error("تغيّر عقد ربط CLI بالمحلل.");
  }
  return embedded + "\n" + cli + "\n" + compiler
    .replace(input,"حلل(بذ_مصدر(طلب_بذرة))").replace(output,"بذ_احفظ(طلب_بذرة، لكس_أجزاء(شيفرة))");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [, , kind, target, ...extra] = process.argv;
    if (!["build","linked"].includes(kind)||!target||extra.length) {
      throw new Error("node linux/x86/seed.mjs build SEED1 | linked SOURCE.burhan");
    }
    const source=await linkedSeed();
    const bytes=kind==="build" ? await compileLinkedLinux(source,{slot:true}) : source;
    await writeFile(target,bytes,{flag:"wx",mode:kind==="build"?0o700:0o644});
  } catch (error) {
    console.error(error.message);
    process.exitCode=1;
  }
}
