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

export function packTransport(transport) {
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
