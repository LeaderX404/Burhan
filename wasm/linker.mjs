// The browser only links approved static source files. Language parsing and
// compilation are performed after linking, inside compiler.wasm.
const catalog = new Map([
  ["نصوص", ["text.burhan"]],
  ["جداول", ["csv.burhan"]],
  ["مال", ["money.burhan", "نصوص"]],
  ["منطق", ["istidlal.burhan"]],
]);
const version = "0.1.0";
const bytes = new TextEncoder();

export async function linkProgram(source, load) {
  const pending = [];
  const seen = new Set();
  const lines = [];
  let header = true;
  async function add(name, row) {
    const entry = catalog.get(name);
    if (!entry) throw new Error(`السطر ${row} — وحدة مكتبة غير معروفة «${name}».`);
    if (seen.has(name)) return;
    seen.add(name);
    for (const dependency of entry.slice(1)) await add(dependency, row);
    pending.push((await load(entry[0])).trimEnd() + "\n");
  }
  for (const [i, line] of source.split(/\r?\n/u).entries()) {
    const trimmed = line.trim();
    if (/^استورد(?:\s|$)/u.test(trimmed)) {
      const match = /^استورد\s+"برهان(?:@([^"/]+))?\/([^"/]+)"\s*(?:#.*)?$/u.exec(trimmed);
      if (!header || !match) throw new Error(`السطر ${i + 1} — استورد وحدة من «برهان/اسم» في بداية الملف.`);
      if (match[1] !== undefined && match[1] !== version) {
        throw new Error(`السطر ${i + 1} — نسخة المكتبة «${match[1]}» لا تطابق «${version}».`);
      }
      await add(match[2], i + 1);
      lines.push("");
    } else {
      if (trimmed && !trimmed.startsWith("#")) header = false;
      lines.push(line);
    }
  }
  const prefix = pending.join("");
  const linked = prefix + lines.join("\n");
  if (bytes.encode(linked).length > 196607) throw new Error("المصدر بعد ربط المكتبة أطول من الحد.");
  const addedLines = prefix.split("\n").length - 1;
  return { source: linked, addedLines };
}

export function sourceError(error, addedLines) {
  const text = error instanceof Error ? error.message : String(error);
  return text.replace(/^السطر (\d+)/u, (_, row) =>
    Number(row) > addedLines ? `السطر ${Number(row) - addedLines}` : `المكتبة، السطر ${row}`);
}
