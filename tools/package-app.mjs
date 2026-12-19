// BRP v1: canonical UTF-8 JSON for linked source + selected compiled targets.
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { constants } from "node:fs";
import { link, lstat, mkdtemp, open, realpath, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, extname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const rootDefault = fileURLToPath(new URL("../", import.meta.url));
const order = ["wasm", "riscv", "x86"];
const limits = { manifest: 16 * 1024, source: 196607, target: 1024 * 1024, package: 8 * 1024 * 1024 };
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const format = "burhan-brp-v1";
const hash = b => createHash("sha256").update(b).digest("hex");
const canonical = b => Buffer.from(JSON.stringify(b) + "\n", "utf8");
const fail = message => { throw new Error(message); };
const keys = (o, fields) => o !== null && typeof o === "object" && !Array.isArray(o) &&
  Object.keys(o).length === fields.length && fields.every(k => Object.hasOwn(o, k));
const utf = (bytes, label) => {
  try { return utf8.decode(bytes); } catch { fail(label + ": UTF-8 غير صالح."); }
};

function projectIdentity(name, version) {
  if (typeof name !== "string" || name !== name.normalize("NFC") ||
      !/^[\p{L}\p{N}][\p{L}\p{M}\p{N}_.-]{0,63}$/u.test(name)) {
    fail("اسم الحزمة غير صالح: استخدم حروفًا أو أرقامًا و_.- فقط (حتى 64 محرفًا).");
  }
  if (typeof version !== "string" || version.length > 96 ||
      !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/u.test(version)) {
    fail("إصدار الحزمة غير صالح: استخدم صيغة مثل 1.2.3.");
  }
  const prerelease = /^\d+\.\d+\.\d+-([^+]+)/u.exec(version)?.[1];
  if (prerelease?.split(".").some(s => /^0\d+$/u.test(s))) fail("معرّف إصدار تمهيدي رقمي يبدأ بصفر.");
}

async function readBounded(path, max, label) {
  const before = await stat(path);
  if (!before.isFile() || before.size > max) fail(label + ": الملف ليس عاديًا أو يتجاوز الحد.");
  const file = await open(path, constants.O_RDONLY | (constants.O_NONBLOCK ?? 0));
  try {
    const now = await file.stat();
    if (!now.isFile() || now.size > max || now.dev !== before.dev || now.ino !== before.ino) {
      fail(label + ": تغيّر المسار أثناء القراءة.");
    }
    const bytes = Buffer.alloc(now.size + 1);
    let at = 0;
    while (at < bytes.length) {
      const { bytesRead } = await file.read(bytes, at, bytes.length - at, at);
      if (!bytesRead) break;
      at += bytesRead;
    }
    if (at !== now.size) fail(label + ": تغيّر حجم الملف أثناء القراءة.");
    return bytes.subarray(0, at);
  } finally {
    await file.close();
  }
}

function parse(bytes, label) {
  const text = utf(bytes, label);
  try { return { text, data: JSON.parse(text) }; }
  catch { fail(label + ": JSON غير صالح."); }
}

function inside(root, candidate) {
  const r = relative(root, candidate);
  return r !== "" && r !== ".." && !r.startsWith(".." + sep) && !isAbsolute(r);
}

async function readManifest(input) {
  const wanted = resolve(input);
  const dir = await realpath(dirname(wanted));
  const path = await realpath(wanted);
  if (!inside(dir, path)) fail("البيان خارج مجلده بعد حل الروابط.");
  const {text, data} = parse(await readBounded(path, limits.manifest, "البيان"), "البيان");
  if (!keys(data, ["name", "version", "entry", "targets"])) {
    fail("مفاتيح البيان المطلوبة فقط: name، version، entry، targets.");
  }
  projectIdentity(data.name, data.version);
  if (!Array.isArray(data.targets) || !data.targets.length || data.targets.length > order.length ||
      data.targets.some(t => !order.includes(t)) || new Set(data.targets).size !== data.targets.length) {
    fail("اختر أهدافًا فريدة من wasm وriscv وx86.");
  }
  if (typeof data.entry !== "string" || !data.entry || data.entry.length > 1024 ||
      isAbsolute(data.entry) || /[:\\\x00-\x1f\x7f]/u.test(data.entry) ||
      data.entry.split("/").some(p => !p || p === "." || p === "..") || extname(data.entry) !== ".burhan") {
    fail("entry يجب أن يكون مسار .burhan نسبيًا داخل مجلد البيان، دون .. أو مسارات مطلقة.");
  }
  // The shape above confines JSON values to strings or an array of strings.
  // Scan complete quoted tokens so even escaped duplicates (\u006eame) fail.
  const seen = new Set();
  const quoted = /"(?:[^"\\]|\\[\s\S])*"/gu;
  for (const match of text.matchAll(quoted)) {
    if (!/^\s*:/u.test(text.slice(match.index + match[0].length))) continue;
    const k = JSON.parse(match[0]);
    if (seen.has(k)) fail("مفتاح مكرر في البيان: " + k);
    seen.add(k);
  }
  const entry = await realpath(resolve(dir, data.entry));
  if (!inside(dir, entry) || extname(entry) !== ".burhan") fail("ملف entry يخرج عن مجلد البيان بعد حل الروابط.");
  if (!(await stat(entry)).isFile()) fail("entry ليس ملفًا عاديًا.");
  return {name: data.name, version: data.version, entry, targets: order.filter(t => data.targets.includes(t))};
}

function binary(target, bytes) {
  const bad = () => fail("ترويسة أو بنية " + target + " غير صالحة.");
  if (!bytes.length || bytes.length > limits.target) fail("حجم " + target + " غير صالح.");
  if (target === "wasm") {
    if (bytes.length < 8 || bytes.subarray(0, 8).toString("hex") !== "0061736d01000000" ||
        !WebAssembly.validate(bytes)) bad();
  } else if (target === "riscv") {
    if (bytes.length < 52 || bytes.subarray(0, 7).toString("hex") !== "7f454c46010101" ||
        bytes.readUInt16LE(16) !== 2 || bytes.readUInt16LE(18) !== 243 ||
        bytes.readUInt32LE(20) !== 1 || bytes.readUInt32LE(36) !== 0 ||
        bytes.readUInt16LE(40) !== 52 || bytes.readUInt16LE(42) !== 32) bad();
    const entry = bytes.readUInt32LE(24), ph = bytes.readUInt32LE(28), count = bytes.readUInt16LE(44);
    if (entry % 4 || ph < 52 || !count || count > 128 || ph + count * 32 > bytes.length) bad();
    let executable = false;
    for (let i = 0; i < count; ++i) {
      const at = ph + i * 32, type = bytes.readUInt32LE(at);
      if (type === 3) bad(); // No PT_INTERP in native Burhan output.
      if (type !== 1) continue;
      const off = bytes.readUInt32LE(at + 4), va = bytes.readUInt32LE(at + 8);
      const used = bytes.readUInt32LE(at + 16), mem = bytes.readUInt32LE(at + 20);
      if (used > mem || off + used > bytes.length || va + mem > 2 ** 32) bad();
      if ((bytes.readUInt32LE(at + 24) & 1) !== 0 && va <= entry && entry + 4 <= va + used) executable = true;
    }
    if (!executable) bad();
  } else if (target === "x86") {
    if (bytes.length < 14 || bytes.subarray(0, 8).toString("hex") !== "425248415050310a") bad();
    const len = bytes.readUInt32LE(8);
    if (len < 2 || 12 + len > bytes.length || bytes[10 + len] !== 0xcd || bytes[11 + len] !== 0x20) bad();
    let at = 12 + len, count = 0;
    while (at < bytes.length) {
      if (++count > Math.floor(len / 7)) bad();
      const type = bytes[at++];
      if (type === 1) {
        if (at + 4 > bytes.length) bad();
        const n = bytes.readUInt32LE(at);
        at += 4;
        if (at + n > bytes.length) bad();
        utf(bytes.subarray(at, at + n), "ثابت x86");
        at += n;
      } else if (type === 2 || type === 3) {
        if (at + 8 > bytes.length || (type === 3 && !Number.isFinite(bytes.readDoubleLE(at)))) bad();
        at += 8;
      } else bad();
    }
  } else fail("اسم هدف غير معروف.");
}

const fields = (bytes) => ({ size:bytes.length, sha256:hash(bytes) });
function checkFields(data, bytes, label) {
  if (data.size !== bytes.length || typeof data.sha256 !== "string" || !/^[a-f0-9]{64}$/u.test(data.sha256) ||
      hash(bytes) !== data.sha256) fail("الحجم أو بصمة SHA-256 غير مطابق: " + label);
}

function sourceBytes(text) {
  if (typeof text !== "string" || !text || text.includes("\0") || text.charCodeAt(0) === 0xfeff ||
      Buffer.byteLength(text) > limits.source) fail("نص المصدر غير صالح أو يتجاوز الحد.");
  const bytes = Buffer.from(text, "utf8");
  if (utf(bytes, "المصدر") !== text) fail("نص المصدر يحتوي بديل UTF-16 غير صالح.");
  return bytes;
}

export async function verifyPackage(pathOrBytes) {
  const input = typeof pathOrBytes === "string" ? await readBounded(pathOrBytes, limits.package, "الحزمة")
    : pathOrBytes instanceof Uint8Array && pathOrBytes.length <= limits.package ? Buffer.from(pathOrBytes)
    : fail("الحزمة ليست مصفوفة بايتات صالحة أو تتجاوز الحد.");
  const {data} = parse(input, "الحزمة");
  if (!keys(data, ["format", "name", "version", "source", "targets"]) || data.format !== format ||
      !keys(data.source, ["size", "sha256", "text"]) || !Array.isArray(data.targets) ||
      !data.targets.length || data.targets.length > order.length) fail("بنية حزمة BRP v1 غير صالحة.");
  projectIdentity(data.name, data.version);
  const src = sourceBytes(data.source.text);
  checkFields(data.source, src, "المصدر");
  const bytes = new Map([["source", src]]);
  let previous = -1;
  const records = [];
  for (const record of data.targets) {
    if (!keys(record, ["target","size","sha256","base64"])) fail("سجل الهدف غير صالح.");
    const target = record.target, i = order.indexOf(target);
    if (i <= previous) fail("هدف مكرر أو مجهول أو خارج الترتيب القياسي.");
    previous = i;
    const s = record.base64;
    if (typeof s !== "string" || !s.length || s.length > Math.ceil(limits.target / 3) * 4 ||
        s.length % 4 || !/^[A-Za-z0-9+/]+={0,2}$/u.test(s)) fail("ترميز base64 غير صالح: " + target);
    const decoded = Buffer.from(s, "base64");
    if (decoded.toString("base64") !== s) fail("ترميز base64 غير قياسي: " + target);
    checkFields(record, decoded, target);
    binary(target, decoded);
    bytes.set(target, decoded);
    records.push({ target, ...fields(decoded), base64:s });
  }
  const descriptor = {format, name:data.name, version:data.version, source:{...fields(src), text:data.source.text}, targets:records};
  if (!input.equals(canonical(descriptor))) fail("الحزمة ليست JSON قياسيًا لـ BRP v1، أو تحتوي مفتاحًا مكررًا.");
  return {...descriptor, bytes};
}

function execute(target, command, args, options = {}) {
  const result = spawnSync(command, args, { ...options, timeout: 180000, maxBuffer: limits.target + 65536,
    shell: false, windowsHide: true });
  if (result.error || result.status !== 0) {
    const reason = result.error?.message ?? `exit=${result.status ?? result.signal}`;
    const guidance = target === "riscv" ? " اضبط QEMU_RISCV32 لمسار qemu-riscv32."
      : " اضبط BURHAN_X86 إلى تنفيذية برهان أو جهّز بناء Cargo دون اتصال.";
    fail("فشل بناء " + target + ": " + reason + "." + guidance +
      (result.stderr?.length ? "\n" + result.stderr.toString("utf8").trim().slice(0, 1200) : ""));
  }
  return result.stdout;
}

export async function buildPackage(manifestPath, options = {}) {
  const project = await readManifest(manifestPath);
  const root = resolve(options.root ?? rootDefault);
  const { linkProjectFile } = await import(pathToFileURL(join(root, "tools/source-linker.mjs")));
  const text = await linkProjectFile(project.entry);
  const src = sourceBytes(text);
  const targets = [];
  for (const target of project.targets) {
    let bytes;
    if (target === "wasm") {
      const { compile } = await import(pathToFileURL(join(root, "wasm/build.mjs")));
      const seed = await readBounded(join(root, "wasm/compiler.wasm"), limits.target, "بذرة WASM");
      try { bytes = Buffer.from(await compile(seed, text)); }
      catch (error) { fail("فشل بناء wasm: " + error.message); }
    } else if (target === "riscv") {
      const seed = join(root, "riscv/compiler.riscv");
      binary("riscv", await readBounded(seed, limits.target, "بذرة RV32I"));
      bytes = execute(target, options.qemu ?? process.env.QEMU_RISCV32 ?? "qemu-riscv32",
        [seed], { input:src, cwd:root });
    } else {
      const tmp = await mkdtemp(join(tmpdir(), "burhan-brp-build-"));
      try {
        const input = join(tmp, "linked.burhan"), output = join(tmp, "program.brh");
        await writeFile(input, src, { flag:"wx", mode:0o600 });
        const native = options.x86 ?? process.env.BURHAN_X86;
        const cli = native || options.cargo || process.env.CARGO || "cargo";
        const args = native ? [] : ["run", "--quiet", "--offline", "--bin", "burhan_logic_engine", "--"];
        execute(target, cli, [...args, "compile", input, output], { cwd:root });
        bytes = await readBounded(output, limits.target, "خرج x86");
      } finally { await rm(tmp, {recursive:true,force:true}); }
    }
    binary(target, bytes);
    targets.push({target, ...fields(bytes), base64:bytes.toString("base64")});
  }
  const output = canonical({format, name:project.name, version:project.version, source:{...fields(src), text}, targets});
  await verifyPackage(output);
  return output;
}

async function available(output) {
  try { await lstat(output); fail("ملف الإخراج موجود بالفعل؛ لم يُستبدل: " + output); }
  catch (error) { if (error.code !== "ENOENT") throw error; }
}
async function publishFile(output, bytes, mode) {
  await available(output);
  const abs = resolve(output), tmp = await mkdtemp(join(dirname(abs), ".burhan-brp-"));
  try {
    const part = join(tmp, "artifact");
    await writeFile(part, bytes, { flag:"wx", mode });
    try { await link(part, abs); }
    catch (error) {
      if (error.code === "EEXIST") fail("ملف الإخراج موجود بالفعل؛ لم يُستبدل: " + output);
      throw error;
    }
  } finally { await rm(tmp, {recursive:true,force:true}); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [cmd, ...args] = process.argv.slice(2);
  try {
    if (cmd === "build" && args.length === 2) {
      const [manifest, output] = args;
      if (extname(output) !== ".brp") fail("امتداد حزمة BRP هو .brp وليس .brh.");
      await available(output);
      await publishFile(output, await buildPackage(manifest), 0o644);
    } else if (cmd === "verify" && args.length === 1) {
      const report = await verifyPackage(args[0]);
      console.log(`${report.name} ${report.version}: ${report.targets.map(t => t.target).join(", ")}`);
    } else if (cmd === "extract" && args.length === 3 && ["source", ...order].includes(args[1])) {
      const report = await verifyPackage(args[0]); // Verify all records before exposing any.
      const bytes = report.bytes.get(args[1]);
      if (!bytes) fail("الهدف غير موجود في الحزمة: " + args[1]);
      await publishFile(args[2], bytes, args[1] === "riscv" ? 0o755 : 0o644);
    } else fail("node tools/package-app.mjs build MANIFEST OUTPUT.brp | verify PACKAGE.brp | extract PACKAGE.brp {source|wasm|riscv|x86} OUTPUT");
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
