// BRP v1 verifier shared with Burhan-IDE; no Node, I/O, or payload execution.
export const order = ["wasm", "riscv", "x86"];
export const limits = { manifest: 16 * 1024, source: 196607, target: 1024 * 1024, package: 8 * 1024 * 1024 };
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
export const format = "burhan-brp-v1";
const encoder = new TextEncoder();
export const canonical = b => encoder.encode(JSON.stringify(b) + "\n");
export const fail = message => { throw new Error(message); };
export const keys = (o, fields) => o !== null && typeof o === "object" && !Array.isArray(o) &&
  Object.keys(o).length === fields.length && fields.every(k => Object.hasOwn(o, k));
const utf = (bytes, label) => {
  try { return utf8.decode(bytes); } catch { fail(label + ": UTF-8 غير صالح."); }
};

export function projectIdentity(name, version) {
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

export function parse(bytes, label) {
  const text = utf(bytes, label);
  try { return { text, data: JSON.parse(text) }; }
  catch { fail(label + ": JSON غير صالح."); }
}

const hex = bytes => Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
async function browserDigest(bytes) {
  if (!globalThis.crypto?.subtle) fail("فحص الحزم يحتاج متصفحًا يتيح Web Crypto لهذه الصفحة.");
  return hex(new Uint8Array(await globalThis.crypto.subtle.digest("SHA-256", bytes)));
}

export function binary(target, bytes) {
  const bad = () => fail("ترويسة أو بنية " + target + " غير صالحة.");
  if (!bytes.length || bytes.length > limits.target) fail("حجم " + target + " غير صالح.");
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const u16 = at => view.getUint16(at, true);
  const u32 = at => view.getUint32(at, true);
  if (target === "wasm") {
    if (bytes.length < 8 || hex(bytes.subarray(0, 8)) !== "0061736d01000000" ||
        !WebAssembly.validate(bytes)) bad();
  } else if (target === "riscv") {
    if (bytes.length < 52 || hex(bytes.subarray(0, 7)) !== "7f454c46010101" ||
        u16(16) !== 2 || u16(18) !== 243 ||
        u32(20) !== 1 || u32(36) !== 0 ||
        u16(40) !== 52 || u16(42) !== 32) bad();
    const entry = u32(24), ph = u32(28), count = u16(44);
    if (entry % 4 || ph < 52 || !count || count > 128 || ph + count * 32 > bytes.length) bad();
    let executable = false;
    for (let i = 0; i < count; ++i) {
      const at = ph + i * 32, type = u32(at);
      if (type === 3) bad(); // No PT_INTERP in native Burhan output.
      if (type !== 1) continue;
      const off = u32(at + 4), va = u32(at + 8);
      const used = u32(at + 16), mem = u32(at + 20);
      if (used > mem || off + used > bytes.length || va + mem > 2 ** 32) bad();
      if ((u32(at + 24) & 1) !== 0 && va <= entry && entry + 4 <= va + used) executable = true;
    }
    if (!executable) bad();
  } else if (target === "x86") {
    if (bytes.length < 14 || hex(bytes.subarray(0, 8)) !== "425248415050310a") bad();
    const len = u32(8);
    if (len < 2 || 12 + len > bytes.length || bytes[10 + len] !== 0xcd || bytes[11 + len] !== 0x20) bad();
    let at = 12 + len, count = 0;
    while (at < bytes.length) {
      if (++count > Math.floor(len / 7)) bad();
      const type = bytes[at++];
      if (type === 1) {
        if (at + 4 > bytes.length) bad();
        const n = u32(at);
        at += 4;
        if (at + n > bytes.length) bad();
        utf(bytes.subarray(at, at + n), "ثابت x86");
        at += n;
      } else if (type === 2 || type === 3) {
        if (at + 8 > bytes.length || (type === 3 && !Number.isFinite(view.getFloat64(at, true)))) bad();
        at += 8;
      } else bad();
    }
  } else fail("اسم هدف غير معروف.");
}

async function checkFields(data, bytes, label, digest) {
  if (data.size !== bytes.length || typeof data.sha256 !== "string" || !/^[a-f0-9]{64}$/u.test(data.sha256) ||
      await digest(bytes) !== data.sha256) fail("الحجم أو بصمة SHA-256 غير مطابق: " + label);
}

export function sourceBytes(text) {
  if (typeof text !== "string" || !text || text.includes("\0") || text.charCodeAt(0) === 0xfeff) fail("نص المصدر غير صالح أو يتجاوز الحد.");
  const bytes = encoder.encode(text);
  if (bytes.length > limits.source) fail("نص المصدر غير صالح أو يتجاوز الحد.");
  if (utf(bytes, "المصدر") !== text) fail("نص المصدر يحتوي بديل UTF-16 غير صالح.");
  return bytes;
}

export async function verifyPackageBytes(input, digest = browserDigest) {
  if (!(input instanceof Uint8Array) || input.length > limits.package) {
    fail("الحزمة ليست مصفوفة بايتات صالحة أو تتجاوز الحد.");
  }
  const {text, data} = parse(input, "الحزمة");
  if (!keys(data, ["format", "name", "version", "source", "targets"]) || data.format !== format ||
      !keys(data.source, ["size", "sha256", "text"]) || !Array.isArray(data.targets) ||
      !data.targets.length || data.targets.length > order.length) fail("بنية حزمة BRP v1 غير صالحة.");
  projectIdentity(data.name, data.version);
  const src = sourceBytes(data.source.text);
  await checkFields(data.source, src, "المصدر", digest);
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
    let raw;
    try { raw = atob(s); }
    catch { fail("ترميز base64 غير صالح: " + target); }
    const decoded = Uint8Array.from(raw, ch => ch.charCodeAt(0));
    if (btoa(raw) !== s) fail("ترميز base64 غير قياسي: " + target);
    await checkFields(record, decoded, target, digest);
    binary(target, decoded);
    bytes.set(target, decoded);
    records.push({ target, size:decoded.length, sha256:record.sha256, base64:s });
  }
  const descriptor = {format, name:data.name, version:data.version, source:{size:src.length, sha256:data.source.sha256, text:data.source.text}, targets:records};
  if (text !== JSON.stringify(descriptor) + "\n") fail("الحزمة ليست JSON قياسيًا لـ BRP v1، أو تحتوي مفتاحًا مكررًا.");
  return {...descriptor, bytes};
}

