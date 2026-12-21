// Local source-only imports for Node. No external imports, eval, or build hooks.
import { open, realpath } from "node:fs/promises";
import { dirname, extname, isAbsolute, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const catalog = new Map([
  ["نصوص", ["text.burhan"]],
  ["جداول", ["csv.burhan"]],
  ["مال", ["money.burhan", "نصوص"]],
  ["منطق", ["istidlal.burhan"]],
]);
const limit = 196607;
const libPath = fileURLToPath(new URL("../../../apps/lib/", import.meta.url));

// Export the descriptor-level read for a deterministic short-read regression.
export async function readStableSource(file, max) {
    const stat = await file.stat();
    if (!stat.isFile() || stat.size > max) throw new Error("تجاوز حجم المصدر أو أن المسار ليس ملفًا.");
    const bytes = Buffer.alloc(stat.size + 1);
    let at = 0;
    while (at < bytes.length) {
      const { bytesRead } = await file.read(bytes, at, bytes.length - at, at);
      if (!bytesRead) break;
      at += bytesRead;
    }
    if (at !== stat.size) throw new Error("تغيّر المصدر أثناء القراءة.");
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: false }).decode(bytes.subarray(0, at));
}

async function load(path, max) {
  const file = await open(path, "r");
  try {
    return await readStableSource(file, max);
  } finally {
    await file.close();
  }
}

export async function linkProjectFile(entry) {
  const rootEntry = await realpath(entry instanceof URL ? fileURLToPath(entry) : entry);
  const root = dirname(rootEntry);
  const modules = [], seen = new Set(), active = new Set();
  let bytes = 0;
  function inside(path) {
    const rel = relative(root, path);
    return rel !== ".." && !rel.startsWith(".." + sep) && !isAbsolute(rel);
  }
  async function readModule(key, path, trustedLibrary = null) {
    if (active.has(key)) throw new Error("استيراد دائري: " + path);
    if (seen.has(key)) return;
    if (active.size >= 32 || seen.size + active.size >= 256) throw new Error("تجاوز حد وحدات برهان.");
    active.add(key);
    const text = await load(path, limit - bytes);
    bytes += Buffer.byteLength(text) + 1;
    if (bytes > limit) throw new Error("المصدر بعد الربط يتجاوز الحد.");
    if (trustedLibrary) {
      for (const dep of trustedLibrary) await addLibrary(dep);
      // Bundled files are project-owned; as with the browser catalog, dependencies
      // are explicit rather than delegated to a filesystem pathname from input.
      modules.push(text.trimEnd() + "\n");
    } else {
      const lines = text.split(/\r?\n/u);
      let header = true;
      for (const [i, line] of lines.entries()) {
        const s = line.trim();
        if (/^استورد(?:\s|$)/u.test(s)) {
          const match = /^استورد\s+"([^"]+)"\s*(?:#.*)?$/u.exec(s);
          if (!header || !match) throw new Error(`${path}:${i + 1} — الاستيراد يتطلب اسمًا مقتبسًا في بداية الملف.`);
          const name = match[1];
          const lib = /^برهان(?:@0\.1\.0)?\/([^/]+)$/u.exec(name);
          if (lib) await addLibrary(lib[1]);
          else {
            if (isAbsolute(name) || /[:\\\u0000-\u001f]/u.test(name) || extname(name) !== ".burhan") {
              throw new Error(`${path}:${i + 1} — يجب أن يكون الاستيراد ملف برهان نسبيًا.`);
            }
            const unresolved = resolve(dirname(path), name);
            if (!inside(unresolved)) throw new Error("استيراد خارج المشروع: " + name);
            const resolved = await realpath(unresolved);
            if (!inside(resolved) || extname(resolved) !== ".burhan") throw new Error("استيراد خارج المشروع: " + name);
            await readModule(resolved, resolved);
          }
          lines[i] = "";
        } else if (s && !s.startsWith("#")) header = false;
      }
      modules.push(lines.join("\n").trimEnd() + "\n");
    }
    active.delete(key);
    seen.add(key);
  }
  async function addLibrary(name) {
    const entry = catalog.get(name);
    if (!entry) throw new Error("وحدة برهان مضمّنة غير مدعومة: " + name);
    await readModule("برهان/" + name, resolve(libPath, entry[0]), entry.slice(1));
  }
  if (extname(rootEntry) !== ".burhan") throw new Error("المصدر يجب أن يكون ملف .burhan.");
  await readModule(rootEntry, rootEntry);
  return modules.join("");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    if (process.argv.length !== 3) throw new Error("node tools/source-linker.mjs PROGRAM.burhan");
    process.stdout.write(await linkProjectFile(process.argv[2]));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
