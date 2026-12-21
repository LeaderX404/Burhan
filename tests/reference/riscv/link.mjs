import { readFile } from "node:fs/promises";

const root = new URL("../../../", import.meta.url);
const lib = new Map([
  ["نصوص", ["text.burhan"]],
  ["جداول", ["csv.burhan"]],
  ["مال", ["money.burhan", "نصوص"]],
  ["منطق", ["istidlal.burhan"]],
]);

// Preserve the frontend, as with the WASM target, replacing only its sink
// after checking the exact existing contract. No grammar is copied here.
export async function linkedCompiler() {
  const [enc, back, source] = await Promise.all(
    ["riscv/encoder.burhan", "riscv/compiler_riscv.burhan", "apps/compiler.burhan"]
      .map(name => readFile(new URL(name, root), "utf8")),
  );
  const front = source.trimEnd();
  const sink = 'اطبع صل(شيفرة, "\\n") + "\\n"';
  if (!front.endsWith(sink)) throw new Error("The shared frontend's output hook changed.");
  return enc.trimEnd() + "\n\n" + back.trimEnd() + "\n\n" + front.slice(0, -sink.length) +
    'اجعل ر_هوية = "@burhan-rv-compiler-v1"\nاطبع ر_أصدر(شيفرة)\n';
}

// Approved static sources only. The native compiler accepts the linked result.
export async function linkProgram(source) {
  const pending = [];
  const seen = new Set();
  async function add(name, row) {
    const entry = lib.get(name);
    if (!entry) throw new Error(`السطر ${row}: وحدة غير مدعومة في RV32I: «${name}».`);
    if (seen.has(name)) return;
    seen.add(name);
    for (const dep of entry.slice(1)) await add(dep, row);
    pending.push((await readFile(new URL("apps/lib/" + entry[0], root), "utf8")).trimEnd() + "\n");
  }
  let header = true;
  const lines = source.split(/\r?\n/u);
  for (const [i, line] of lines.entries()) {
    const s = line.trim();
    if (/^استورد(?:\s|$)/u.test(s)) {
      const match = /^استورد\s+"برهان(?:@0\.1\.0)?\/([^"/]+)"\s*(?:#.*)?$/u.exec(s);
      if (!header || !match) throw new Error(`السطر ${i + 1}: استورد «برهان/اسم» في بداية الملف.`);
      await add(match[1], i + 1);
      lines[i] = "";
    } else if (s && !s.startsWith("#")) {
      header = false;
    }
  }
  return pending.join("") + lines.join("\n");
}
