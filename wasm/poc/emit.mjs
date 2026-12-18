// Stage A only: assemble a single Burhan print statement for a browser smoke test.
import { readFile, writeFile } from "node:fs/promises";

function unsigned(n) {
  const bytes = [];
  do { bytes.push((n & 127) | (n > 127 ? 128 : 0)); n >>>= 7; } while (n);
  return bytes;
}

function signed(n) {
  const bytes = [];
  while (true) {
    const byte = n & 127;
    n >>= 7;
    if ((n === 0 && !(byte & 64)) || (n === -1 && (byte & 64))) {
      bytes.push(byte);
      return bytes;
    }
    bytes.push(byte | 128);
  }
}

const utf8 = value => Array.from(new TextEncoder().encode(value));
const name = value => [...unsigned(utf8(value).length), ...utf8(value)];
const section = (id, payload) => [id, ...unsigned(payload.length), ...payload];

export function emitPrint(source) {
  const match = /^اطبع\s+("(?:[^"\\\n]|\\.)*")\s*$/u.exec(source.trim());
  if (!match) throw new Error('الإثبات يقبل سطرًا واحدًا: اطبع "نص".');
  const text = utf8(JSON.parse(match[1]));
  if (text.length > 32768) throw new Error("نص إثبات الطباعة أطول من الحد.");
  const body = [0, 0x41, 0, 0x41, ...signed(text.length), 0x10, 0, 0x0b];
  return Uint8Array.of(
    0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
    ...section(1, [2, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
    ...section(2, [1, ...name("env"), ...name("print"), 0, 0]),
    ...section(3, [1, 1]),
    ...section(5, [1, 0, 1]),
    ...section(7, [2, ...name("memory"), 2, 0, ...name("run"), 0, 1]),
    ...section(10, [1, ...unsigned(body.length), ...body]),
    ...section(11, [1, 0, 0x41, 0, 0x0b, ...unsigned(text.length), ...text]),
  );
}

const [input, output] = process.argv.slice(2);
if (input && output) await writeFile(output, emitPrint(await readFile(input, "utf8")));
else if (input) throw new Error("Usage: node wasm/poc/emit.mjs source.burhan output.wasm");
