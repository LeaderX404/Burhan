import { linkProgram, sourceError } from "./linker.mjs";
import { packTransport } from "./transport.mjs";
import { runModule } from "./runtime.mjs";

let compiler;
const modules = new Map();
async function loadLibrary(name) {
  if (!modules.has(name)) {
    const response = await fetch(new URL(name, import.meta.url));
    if (!response.ok) throw new Error(`تعذّر تحميل وحدة المكتبة ${name}.`);
    modules.set(name, await response.text());
  }
  return modules.get(name);
}

self.onmessage = async ({ data }) => {
  let addedLines = 0;
  try {
    if (data.type === "init") {
      const response = await fetch(new URL("./compiler.wasm", import.meta.url));
      if (!response.ok) throw new Error("تعذّر تحميل compiler.wasm.");
      compiler = await WebAssembly.compile(await response.arrayBuffer());
      self.postMessage({ kind: "ready" });
    } else if (data.type === "run") {
      const linked = await linkProgram(data.source, loadLibrary);
      addedLines = linked.addedLines;
      const wasm = packTransport(await runModule(compiler, linked.source));
      if (data.mode === "asm") {
        const preview = Array.from(wasm.subarray(0, 256), b => b.toString(16).padStart(2, "0"));
        const bytes = preview.map((b, i) => i > 0 && i % 16 === 0 ? "\n" + b : b).join(" ");
        self.postMessage({ kind: "output", text: `WebAssembly · ${wasm.length} بايت\n${bytes}`, wasm }, [wasm.buffer]);
      } else {
        const text = await runModule(wasm, data.input);
        self.postMessage({ kind: "output", text });
      }
    }
  } catch (error) {
    self.postMessage({ kind: "error", text: sourceError(error, addedLines) });
  }
};
