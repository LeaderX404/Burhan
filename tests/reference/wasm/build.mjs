import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// Native RV32I emulation can execute many host services per guest instruction.
// An unexported capability keeps this accounting profile opt-in for the emulator;
// every other caller retains the regular WebAssembly limits.
const RV32_NATIVE_BUDGET = Symbol("RV32 native emulation");

// Self-contained build-time host snapshots. The browser copies live in Burhan-IDE.
// These implement the existing service ABI and byte framing, not code generation.
export const runModule = (() => {
  // Native WebAssembly owns program counters, branches and calls. This host owns
  // only the dynamic values and I/O of an isolated invocation of burhan.svc.
  const IO_LIMIT = 4 * 1024 * 1024;
  const WORK_LIMIT = 128 * 1024 * 1024;
  const MIN = -(1n << 63n);
  const MAX = (1n << 63n) - 1n;
  const INDEX = "الفهرس خارج الحدود";
  const encoder = new TextEncoder();

  function fail(message) { throw new Error(message); }
  function bytesOf(s) {
    let n = 0;
    for (const ch of s) {
      const cp = ch.codePointAt(0);
      n += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
    }
    return n;
  }
  const trim = s => s.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "");
  function bounded(value, fallback, maximum = fallback) {
    if (value === undefined) return fallback;
    if (!Number.isSafeInteger(value) || value < 0 || value > maximum) {
      fail("حد تشغيل برهان غير صالح.");
    }
    return value;
  }
  function kind(value) {
    if (value === null) return "لاشيء";
    if (Array.isArray(value)) return "قائمة";
    if (value instanceof Map) return "قاموس";
    return { boolean: "منطق", bigint: "صحيح", number: "عشري", string: "نص" }[typeof value];
  }
  function string(value) {
    if (typeof value !== "string") fail("توقعت نصا، وجدت " + kind(value));
    return value;
  }
  function integer(value) {
    if (typeof value !== "bigint") fail("توقعت عددا صحيحا");
    return value;
  }
  function index(value) {
    const n = integer(value);
    if (n < 0n) fail("فهرس سالب أو كبير");
    return Number(n); // Indices beyond the exact JS range necessarily exceed our collection caps.
  }
  function real(value) {
    if (typeof value !== "bigint" && typeof value !== "number") fail("توقعت عددا، وجدت " + kind(value));
    return Number(value);
  }
  function finite(value) {
    if (!Number.isFinite(value)) fail("نتيجة عددية غير منتهية");
    return value;
  }
  function int64(n) {
    if (n < MIN || n > MAX) fail("تجاوز مجال العدد الصحيح");
    return n;
  }
  function parseNumber(raw) {
    const s = trim(raw).replace(/[٠-٩۰-۹٫]/g, ch =>
      ch === "٫" ? "." : String(ch.charCodeAt(0) - (ch < "۰" ? 0x660 : 0x6f0)));
    if (/[.eE]/.test(s)) {
      if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(s)) fail("عدد غير صالح أو خارج المجال");
      return finite(Number(s));
    }
    if (!/^[+-]?\d+$/.test(s)) fail("عدد غير صالح أو خارج المجال");
    const n = BigInt(s);
    if (n < MIN || n > MAX) fail("عدد غير صالح أو خارج المجال");
    return n;
  }
  const numeric = x => typeof x === "number" || typeof x === "bigint";
  const equal = (a, b) => a === b || (numeric(a) && numeric(b) && !(a < b || a > b));
  function order(a, b) {
    // Relational JS comparison between finite Number and BigInt is exact.
    if (numeric(a) && numeric(b)) return a < b ? -1 : a > b ? 1 : 0;
    if (typeof a !== "string" || typeof b !== "string") fail("المقارنة تتطلب عددين أو نصين");
    const it = b[Symbol.iterator]();
    for (const ch of a) {
      const next = it.next();
      if (next.done) return 1;
      const diff = ch.codePointAt(0) - next.value.codePointAt(0);
      if (diff) return Math.sign(diff);
    }
    return it.next().done ? 0 : -1;
  }
  function arithmetic(id, a, b) {
    if (id === 10) return equal(a, b);
    if (id === 11) return !equal(a, b);
    if (id === 12) return order(a, b) < 0;
    if (id === 13) return order(a, b) <= 0;
    if (id === 14) return order(a, b) > 0;
    if (id === 15) return order(a, b) >= 0;
    if (id >= 19 && (b === 0 || b === 0n)) fail("قسمة على صفر");
    if (typeof a === "bigint" && typeof b === "bigint" && id !== 19) {
      if (id === 16) return int64(a + b);
      if (id === 17) return int64(a - b);
      if (id === 18) return int64(a * b);
      if (a === MIN && b === -1n) fail("تجاوز مجال العدد الصحيح");
      return id === 20 ? a % b : a / b;
    }
    const x = real(a), y = real(b);
    if (id === 16) return finite(x + y);
    if (id === 17) return finite(x - y);
    if (id === 18) return finite(x * y);
    if (id === 19) return finite(x / y);
    if (id === 20) return finite(x % y);
    fail("القسمة الصحيحة تتطلب عددين صحيحين");
  }
  function decimal(value) {
    if (Object.is(value, -0)) return "-0";
    const s = String(value);
    if (!s.includes("e")) return s;
    const [coefficient, exponent] = s.split("e");
    const sign = coefficient.startsWith("-") ? "-" : "";
    const [head, tail = ""] = coefficient.slice(sign.length).split(".");
    const digits = head + tail;
    const point = head.length + Number(exponent);
    if (point <= 0) return sign + "0." + "0".repeat(-point) + digits;
    if (point >= digits.length) return sign + digits + "0".repeat(point - digits.length);
    return sign + digits.slice(0, point) + "." + digits.slice(point);
  }
  function loadConstants(module) {
    const sections = WebAssembly.Module.customSections(module, "burhan.constants");
    if (!sections.length) return [];
    if (sections.length !== 1 || sections[0].byteLength > IO_LIMIT) fail("قسم ثوابت برهان مكرر أو كبير.");
    const raw = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(sections[0]);
    if (raw === "") return [];
    const rows = raw.split("\n");
    if (rows.at(-1) === "") rows.pop();
    return rows.map(s => {
      if (s[0] !== '"') return parseNumber(s);
      // The frontend permits literal tabs in addition to its five escaped forms.
      try { return JSON.parse(s.replace(/\t/g, "\\t").replace(/\r/g, "\\r")); }
      catch { fail("نص ثابت غير صالح."); }
    });
  }

  function host(constants, input, options) {
    const maxInput = bounded(options.maxInputBytes, IO_LIMIT);
    const maxOutput = bounded(options.maxOutputBytes, IO_LIMIT);
    const rv32 = options[RV32_NATIVE_BUDGET] === true;
    let budget = bounded(options.maxWorkBytes, rv32 ? 1024 * 1024 * 1024 : WORK_LIMIT);
    let fuel = bounded(options.fuel, rv32 ? 800_000_000 : 100_000_000);
    if (typeof input !== "string") fail("مدخل برهان يجب أن يكون نصا.");
    if (input.length > maxInput || bytesOf(input) > maxInput) fail("المدخل كبير جدا");
    input = new TextDecoder("utf-8", { ignoreBOM: true }).decode(encoder.encode(input));

    const stack = [];
    const frames = [{ locals: [], base: 0, line: 0 }];
    const output = [];
    let inputAt = 0, outputSize = 0;
    const frame = () => frames.at(-1);
    function charge(cost) {
      budget -= cost;
      if (budget < 0) fail("تجاوز ميزانية الذاكرة والعمل");
    }
    function list(values) {
      charge(64 + values.length * 32);
      return values;
    }
    function pop() {
      if (stack.length <= frame().base) fail("مكدس القيم فارغ");
      return stack.pop();
    }
    function take(n) {
      if (stack.length - n < frame().base) fail("وسائط ناقصة");
      return stack.splice(stack.length - n, n);
    }
    function truth(v) {
      if (Array.isArray(v)) return v.length !== 0;
      if (v instanceof Map) return v.size !== 0;
      return Boolean(v);
    }
    function display(value) {
      const chunks = [];
      let size = 0;
      function append(text) {
        size += bytesOf(text);
        if (size > IO_LIMIT) fail("بنية دورية أو كبيرة");
        chunks.push(text);
      }
      function visit(v, depth) {
        if (depth > 32) fail("بنية دورية أو كبيرة");
        if (v === null) return append("لاشيء");
        if (typeof v === "boolean") return append(v ? "حق" : "باطل");
        if (typeof v === "number") return append(decimal(v));
        if (typeof v === "bigint" || typeof v === "string") return append(String(v));
        if (Array.isArray(v)) {
          append("[");
          v.forEach((item, i) => { if (i) append("، "); visit(item, depth + 1); });
          append("]");
        } else {
          append("{");
          [...v.keys()].sort(order).forEach((key, i) => {
            if (i) append("، ");
            append(key); append(": "); visit(v.get(key), depth + 1);
          });
          append("}");
        }
      }
      visit(value, 0);
      return chunks.join("");
    }
    function print(s) {
      outputSize += bytesOf(s);
      if (outputSize > maxOutput) fail("تجاوز سعة الخرج");
      output.push(s);
    }
    function read(all) {
      if (!all && inputAt === input.length) { charge(16); return null; }
      const newline = all ? -1 : input.indexOf("\n", inputAt);
      const end = newline < 0 ? input.length : newline + 1;
      const raw = input.slice(inputAt, end);
      inputAt = end;
      charge(bytesOf(raw) + 16);
      return newline < 0 ? raw : raw.replace(/\r?\n$/, "");
    }
    function get(base, key) {
      if (base instanceof Map) {
        const name = string(key);
        charge(bytesOf(name));
        if (!base.has(name)) fail("مفتاح غير موجود «" + name + "»");
        return base.get(name);
      }
      if (Array.isArray(base)) {
        const i = index(key);
        if (i >= base.length) fail(INDEX);
        return base[i];
      }
      if (typeof base === "string") {
        charge(bytesOf(base));
        let i = index(key);
        for (const ch of base) if (i-- === 0) return ch;
        fail(INDEX);
      }
      fail("القيمة غير قابلة للفهرسة");
    }
    function set(base, key, value) {
      if (base instanceof Map) {
        if (typeof key !== "string") fail("مفتاح القاموس يجب أن يكون نصا");
        charge(128 + bytesOf(key));
        base.set(key, value);
      } else if (Array.isArray(base)) {
        const i = index(key);
        if (i >= base.length) fail(INDEX);
        base[i] = value;
      } else fail("الإسناد يتطلب قائمة أو قاموسا");
    }
    function builtin(id) {
      if (id === 38 || id === 39) return read(id === 39);
      if (id === 50 || id === 51 || id === 52) fail("خدمات الملفات وBFS غير متاحة في هدف WebAssembly.");
      if (id === 57) fail("تجميع x86 غير متاح في هدف WebAssembly.");
      const c = id === 45 || id === 49 ? pop() : null;
      const b = [33, 35, 37, 42, 44, 45, 46, 49].includes(id) ? pop() : null;
      const a = pop();
      switch (id) {
        case 30:
          if (typeof a === "string") {
            charge(bytesOf(a));
            let n = 0;
            for (const _ of a) n++;
            return BigInt(n);
          }
          if (Array.isArray(a)) return BigInt(a.length);
          if (a instanceof Map) return BigInt(a.size);
          fail("لا طول لهذه القيمة");
        case 31: {
          const s = display(a);
          charge(bytesOf(s) + 16);
          return s;
        }
        case 32: case 56:
          if (numeric(a)) return a;
          if (typeof a === "string") charge(bytesOf(a));
          try {
            if (typeof a !== "string") fail("تعذر التحويل إلى عدد");
            return parseNumber(a);
          } catch (error) {
            if (id === 56) return null;
            throw error;
          }
        case 33:
          if (!Array.isArray(a)) fail("توقعت قائمة");
          charge(32);
          a.push(b);
          return null;
        case 34:
          if (!(a instanceof Map)) fail("توقعت قاموسا");
          return list([...a.keys()].sort(order));
        case 35:
          if (Array.isArray(a)) { charge(a.length); return a.some(v => equal(v, b)); }
          if (a instanceof Map) { charge(bytesOf(string(b))); return a.has(b); }
          if (typeof a === "string") { charge(bytesOf(a)); return a.includes(string(b)); }
          fail("توقعت قائمة أو قاموسا أو نصا");
        case 36: case 44: {
          const s = string(a), separator = id === 44 ? string(b) : "";
          const parts = separator === "" ? Array.from(s) : s.split(separator);
          charge(bytesOf(s) + 32 * parts.length);
          return list(parts);
        }
        case 37: {
          if (!Array.isArray(a)) fail("توقعت قائمة");
          const separator = string(b);
          let size = bytesOf(separator) * Math.max(0, a.length - 1);
          for (const x of a) size += bytesOf(string(x));
          if (size > IO_LIMIT) fail("تجاوز طول النص");
          charge(size + 16);
          return a.length ? a.join(separator) : "";
        }
        case 40: fail(string(a));
        case 41: return kind(a);
        case 42:
          if (a instanceof Map) {
            const key = string(b), old = a.get(key) ?? null;
            a.delete(key);
            return old;
          }
          if (Array.isArray(a)) {
            const i = index(b);
            if (i >= a.length) fail(INDEX);
            charge(a.length - i);
            return a.splice(i, 1)[0];
          }
          fail("توقعت قائمة أو قاموسا");
        case 43:
          if (!Array.isArray(a)) fail("توقعت قائمة");
          for (const x of a) {
            if (typeof x === "string") charge(bytesOf(x));
            order(a[0], x);
          }
          return list(a.slice().sort(order));
        case 45: {
          const lo = index(b), hi = index(c);
          if (lo > hi) fail(INDEX);
          if (Array.isArray(a)) {
            if (hi > a.length) fail(INDEX);
            return list(a.slice(lo, hi));
          }
          const s = string(a);
          charge(bytesOf(s) + 16);
          const chars = Array.from(s);
          if (hi > chars.length) fail(INDEX);
          return chars.slice(lo, hi).join("");
        }
        case 46: {
          const lo = integer(a), hi = integer(b);
          if (hi - lo > 1_000_000n) fail("مدى أكبر من المسموح");
          return list(Array.from({ length: Number(hi > lo ? hi - lo : 0n) }, (_, i) => lo + BigInt(i)));
        }
        case 47: {
          const ch = string(a)[Symbol.iterator]().next().value;
          if (!ch) fail("توقعت حرفا");
          if (/[0-9٠-٩۰-۹]/u.test(ch)) return "عدد";
          return /[\p{Alphabetic}_\u064b-\u065f]/u.test(ch) ? "اسم" : "آخر";
        }
        case 48: {
          const s = trim(string(a));
          charge(bytesOf(s) + 16);
          return s;
        }
        case 49: {
          const s = string(a), from = string(b), to = string(c);
          let size = bytesOf(s), count = 0;
          const fromSize = bytesOf(from);
          charge(size + fromSize);
          if (!from) {
            count = 1;
            for (const _ of s) count++;
          } else {
            for (let i = 0; (i = s.indexOf(from, i)) >= 0; i += from.length) count++;
          }
          size += count * Math.max(0, bytesOf(to) - fromSize);
          if (size > IO_LIMIT) fail("تجاوز طول النص");
          charge(size + 16);
          if (!from) return s ? to + Array.from(s).join(to) + to : to;
          return s.replaceAll(from, () => to);
        }
        case 53: return finite(Math.sqrt(real(a)));
        case 54: return typeof a === "bigint" ? int64(a < 0n ? -a : a) : finite(Math.abs(real(a)));
        case 55: return typeof a === "bigint" ? a : finite(Math.sign(real(a)) * Math.round(Math.abs(a)));
        default: fail("خدمة غير معروفة " + id);
      }
    }
    function service(id) {
      if (--fuel < 0) fail("تجاوز حد خطوات التنفيذ");
      if (id === -1) return 0;
      if (!Number.isSafeInteger(id) || id < 0) fail("رقم خدمة غير صالح");
      if (stack.length > 65536) fail("تجاوز مكدس القيم");
      const family = Math.floor(id / 1_000_000);
      const n = id % 1_000_000;
      switch (family) {
        case 0: {
          if (id === 0) { pop(); return 0; }
          if (id === 6) return truth(pop()) ? 1 : 0;
          if (id === 25) { print(display(pop())); return 0; }
          if (id === 26) { print("\n"); return 0; }
          let result;
          if (id === 1) result = null;
          else if (id === 2 || id === 3) result = id === 2;
          else if (id === 4) result = arithmetic(17, 0n, pop());
          else if (id === 5) result = !truth(pop());
          else if (id === 7) result = truth(pop());
          else if (id === 8) { result = pop(); stack.push(result); }
          else if (id >= 10 && id <= 21) {
            const b = pop(), a = pop();
            if (typeof a === "string" && typeof b === "string") {
              const x = bytesOf(a), y = bytesOf(b);
              if (id === 16) {
                if (x + y > IO_LIMIT) fail("تجاوز ميزانية طول النص");
                charge(x + y + 16);
                result = a + b;
              } else {
                charge(Math.min(x, y));
                result = arithmetic(id, a, b);
              }
            } else result = arithmetic(id, a, b);
          } else if (id === 22) {
            const key = pop();
            result = get(pop(), key);
          } else if (id === 23) {
            const value = pop(), key = pop();
            set(pop(), key, value);
            return 0;
          } else if (id >= 30 && id <= 57) result = builtin(id);
          else fail("خدمة غير معروفة " + id);
          stack.push(result);
          return 0;
        }
        case 1: case 2: {
          const value = constants[n];
          if (value === undefined) fail("ثابت غير موجود");
          if (family === 1 ? typeof value !== "string" : !numeric(value)) fail("نوع ثابت غير صحيح");
          stack.push(value);
          return 0;
        }
        case 3: case 5: {
          const value = (family === 3 ? frame() : frames[0]).locals[n];
          if (value === undefined) fail("قراءة متغير قبل تهيئته");
          stack.push(value);
          return 0;
        }
        case 4: {
          const value = pop(), locals = frame().locals;
          if (n >= locals.length) charge((n + 1 - locals.length) * 32);
          locals[n] = value;
          return 0;
        }
        case 6: stack.push(list(take(n))); return 0;
        case 7: {
          if (frames.length >= 1024) fail("تجاوز عمق الاستدعاء");
          const locals = take(n);
          charge(32 * (n + 1));
          frames.push({ locals, base: stack.length, line: 0 });
          return 0;
        }
        case 8:
          if (frames.length === 1 || stack.length !== frame().base + 1) fail("عودة غير متوازنة");
          frames.pop();
          return 0;
        case 9: frame().line = n; return 0;
        case 10: {
          charge(64 + n * 128);
          const pairs = take(n * 2), map = new Map();
          for (let i = 0; i < pairs.length; i += 2) {
            const key = pairs[i];
            if (typeof key !== "string") fail("مفتاح القاموس يجب أن يكون نصا");
            charge(bytesOf(key));
            map.set(key, pairs[i + 1]);
          }
          stack.push(map);
          return 0;
        }
        default: fail("رقم خدمة غير صالح");
      }
    }
    function diagnostic(message) {
      return new Error("السطر " + frames.slice(-8).reverse().map(f => f.line).join(" ← ") + " — " + message);
    }
    return {
      svc(id) {
        try { return service(id); }
        catch (error) { throw id === 40 ? error : diagnostic(error.message); }
      },
      finish() {
        if (frames.length !== 1 || stack.length !== 0) throw diagnostic("توقف غير سليم لبرنامج برهان.");
        return output.join("");
      },
      diagnostic,
    };
  }

  // Intended for modules emitted by the Burhan backend, which inserts fuel
  // checkpoints. Arbitrary foreign WASM without such instrumentation should be
  // run only inside a worker the caller can terminate.
  async function runModule(bytes, input = "", options = {}) {
    const module = bytes instanceof WebAssembly.Module ? bytes : await WebAssembly.compile(bytes);
    const imports = WebAssembly.Module.imports(module);
    if (imports.length !== 1 || imports[0].kind !== "function" ||
        imports[0].module !== "burhan" || imports[0].name !== "svc") {
      fail("وحدة برهان لا تستخدم واجهة WebAssembly المعتمدة.");
    }
    const runtime = host(loadConstants(module), input, options);
    const { exports } = await WebAssembly.instantiate(module, { burhan: { svc: runtime.svc } });
    if (typeof exports.run !== "function") fail("نقطة تشغيل برهان غير موجودة.");
    try { exports.run(); }
    catch (error) {
      if (error instanceof WebAssembly.RuntimeError || error instanceof RangeError) {
        throw runtime.diagnostic("تعذّر تنفيذ وحدة WebAssembly.");
      }
      throw error;
    }
    return runtime.finish();
  }
  return runModule;
})();
const packTransport = (() => {
  // The compiler emits executable Wasm sections as hex plus literal records.
  // Framing those records as metadata does not translate or execute instructions.
  const encoder = new TextEncoder();
  const name = encoder.encode("burhan.constants");

  function vlq(value) {
    const bytes = [];
    do {
      const rest = value >>> 7;
      bytes.push((value & 127) | (rest === 0 ? 0 : 128));
      value = rest;
    } while (value !== 0);
    return bytes;
  }

  function packTransport(transport) {
    const at = transport.indexOf("\n");
    if (at < 16 || at > 2 * 1024 * 1024 || (at % 2) ||
        !/^0061736d01000000[0-9a-f]+$/iu.test(transport.slice(0, at))) {
      throw new Error("مُخرَج المترجم ليس وحدة WebAssembly صالحة.");
    }
    const meta = encoder.encode(transport.slice(at + 1));
    if (meta.length > 1024 * 1024) throw new Error("قسم الثوابت يتجاوز الحد.");
    const nameSize = vlq(name.length);
    const size = vlq(nameSize.length + name.length + meta.length);
    const bytes = new Uint8Array(at / 2 + 1 + size.length + nameSize.length + name.length + meta.length);
    for (let i = 0; i < at; i += 2) bytes[i / 2] = Number.parseInt(transport.slice(i, i + 2), 16);
    let offset = at / 2;
    bytes[offset++] = 0;
    for (const part of [size, nameSize, name, meta]) {
      bytes.set(part, offset);
      offset += part.length;
    }
    return bytes;
  }
  return packTransport;
})();

const root = new URL("../../../", import.meta.url);
const seedPath = new URL("../../../wasm/compiler.wasm", import.meta.url);
const linked = async () => {
  const front = await readFile(new URL("apps/compiler.burhan", root), "utf8");
  const back = await readFile(new URL("../../../wasm/compiler_wasm.burhan", import.meta.url), "utf8");
  const sink = 'اطبع صل(شيفرة, "\\n") + "\\n"';
  assert(front.trimEnd().endsWith(sink), "The shared frontend's output hook changed");
  return back.trimEnd() + "\n\n" + front.trimEnd().slice(0, -sink.length) + "اطبع أصدر_واسم(شيفرة)\n";
};

export function runRV32Native(module, input) {
  return runModule(module, input, { [RV32_NATIVE_BUDGET]: true });
}

export async function compile(seed, source) {
  return packTransport(await runModule(seed, source));
}

// Independent x86 Burhan seed compiles and executes the linked WASM emitter.
// JS only frames its emitted bytes and literal records using packTransport.
export async function bootstrapWasm() {
  const tmp = await mkdtemp(join(tmpdir(), "burhan-wasm-"));
  try {
    const input = join(tmp, "compiler.burhan"), binary = join(tmp, "emitter");
    const source = await linked();
    await writeFile(input, source);
    const x64 = process.platform === "linux" && process.arch === "x64" && process.env.BURHAN_NATIVE_I386 !== "1";
    const seed = fileURLToPath(new URL(x64 ? "linux/x86_64/seed1" : "seed1", root));
    const native = x64 || process.env.BURHAN_NATIVE_I386 === "1";
    const runner = process.env.QEMU_I386 || "qemu-i386";
    function nativeRun(exe, args, input) {
      const result = spawnSync(native ? exe : runner, native ? args : [exe, ...args],
        { cwd: root, input, timeout: 180000, maxBuffer: 16 * 1024 * 1024 });
      if (result.status !== 0) throw result.error ?? new Error(result.stderr?.toString() || "Burhan Stage-0 failed");
      return result.stdout;
    }
    nativeRun(seed, [input, binary]);
    return packTransport(nativeRun(binary, [], source).toString("utf8"));
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

async function stageZero(path) {
  const binary = await bootstrapWasm();
  // Check the new seed's fixed point before updating the requested artifact.
  await verify(binary);
  await writeFile(path, binary);
}

export async function verify(seed, directory) {
  seed ??= await readFile(seedPath);
  const source = await linked();
  const second = await compile(seed, source);
  const third = await compile(second, source);
  assert.deepEqual(second, Uint8Array.from(seed), "Seed-1 differs from Seed-2");
  assert.deepEqual(third, second, "Seed-2 differs from Seed-3");
  if (directory) {
    await mkdir(directory, { recursive: true });
    await writeFile(join(directory, "compiler_wasm_2.wasm"), second);
    await writeFile(join(directory, "compiler_wasm_3.wasm"), third);
  }
  console.log(`Source: ${Buffer.byteLength(source)} bytes`);
  console.log(`WASM Seed-1 = Seed-2 = Seed-3: ${third.length} bytes; byte-for-byte`);
  return third;
}

const [command, input, output] = process.argv.slice(2);
if (process.argv[1] && import.meta.url === new URL(process.argv[1], "file:").href) {
  if (command === "bootstrap") {
    await stageZero(seedPath);
    await verify();
  } else if (command === "verify" && !output) {
    await verify(undefined, input);
  } else if (command === "compile" && input && output) {
    const binary = await compile(await readFile(seedPath), await readFile(input, "utf8"));
    await writeFile(output, binary);
    console.log(`WASM: ${binary.length} bytes`);
  } else {
    console.error("node wasm/build.mjs bootstrap | verify [OUTPUT_DIRECTORY] | compile SOURCE OUTPUT");
    process.exitCode = 2;
  }
}
