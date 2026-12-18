// Do not block the editor during compilation or guest execution.
let bindings;
self.onmessage = async ({ data }) => {
  try {
    if (data.type === "init") {
      bindings = await import(data.javascript);
      await bindings.default({ module_or_path: data.wasm });
      self.postMessage({ kind: "ready" });
    } else if (data.type === "run") {
      const text = data.mode === "asm"
        ? bindings.compile_arabic(data.source)
        : bindings.run_program(data.source, data.input);
      self.postMessage({ kind: "output", text });
    }
  } catch (error) {
    self.postMessage({ kind: "error", text: String(error) });
  }
};
