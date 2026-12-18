// Keep compilation and program execution off the page's UI thread.
let runProgram;
self.onmessage = async ({ data }) => {
  const { type, source, input, bindingsUrl, wasmUrl } = data;
  try {
    if (type === "init") {
      const bindings = await import(bindingsUrl);
      await bindings.default({ module_or_path: wasmUrl });
      runProgram = bindings.run_program;
      self.postMessage({ type: "ready" });
    } else if (type === "run") {
      self.postMessage({ type: "output", text: runProgram(source, input) });
    }
  } catch (error) {
    const text = typeof error === "string" ? error : "تعذّر تشغيل محرّك برهان.";
    self.postMessage({ type: "error", text });
  }
};
