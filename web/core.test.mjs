import test from "node:test";
import assert from "node:assert/strict";
import { lex, shareDecode, shareEncode } from "./core.mjs";

test("highlights Arabic keywords, numbers, text and comments without changing the source", () => {
  const source = 'اجعل عدد = ١٢\nاطبع "قمر 🌙 # لا تعليق" # تعليق';
  const tokens = lex(source);
  assert.equal(tokens.map(([, raw]) => raw).join(""), source);
  for (const token of [["keyword", "اجعل"], ["number", "١٢"], ["string", '"قمر 🌙 # لا تعليق"'], ["comment", "# تعليق"]]) {
    assert(tokens.some(item => item[0] === token[0] && item[1] === token[1]), token.join(" "));
  }
});

test("shares a program and its mode in a Unicode-safe URL fragment", () => {
  const source = 'اطبع_سطر "قَمَر 🌙"\n';
  const encoded = shareEncode(source, "app");
  assert.match(encoded, /^[A-Za-z0-9_-]+$/u);
  assert.deepEqual(shareDecode("#code=" + encoded), { v: 1, source, mode: "app" });
  assert.equal(shareDecode("#elsewhere"), null);
  assert.throws(() => shareDecode("#code=<script>"));
  assert.throws(() => shareEncode("ش".repeat(20000), "app"));
});
