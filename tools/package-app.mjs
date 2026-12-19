// BRP v1: canonical UTF-8 JSON for linked source + selected compiled targets.
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { constants } from "node:fs";
import { link, lstat, mkdtemp, open, realpath, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, extname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { binary, canonical, fail, format, keys, limits, order, parse, projectIdentity, sourceBytes, verifyPackageBytes } from "./brp-format.mjs";

const rootDefault = fileURLToPath(new URL("../", import.meta.url));
const hash = b => createHash("sha256").update(b).digest("hex");
const fields = bytes => ({size:bytes.length, sha256:hash(bytes)});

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

export async function verifyPackage(pathOrBytes) {
  const input = typeof pathOrBytes === "string"
    ? await readBounded(pathOrBytes, limits.package, "الحزمة")
    : pathOrBytes instanceof Uint8Array && pathOrBytes.length <= limits.package ? Buffer.from(pathOrBytes) : pathOrBytes;
  const checked = await verifyPackageBytes(input, hash);
  // Preserve the CLI API's Buffer values; the shared verifier is platform-neutral.
  return {...checked, bytes: new Map([...checked.bytes].map(([k, v]) => [k, Buffer.from(v)]))};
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
  const output = Buffer.from(canonical({format, name:project.name, version:project.version, source:{...fields(src), text}, targets}));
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
