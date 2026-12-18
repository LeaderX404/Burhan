const HEADER = [0, 0x61, 0x73, 0x6d, 1, 0, 0, 0];

export async function runModule(bytes, print) {
  const code = new Uint8Array(bytes);
  if (!HEADER.every((value, i) => code[i] === value)) {
    throw new Error("الملف ليس وحدة WebAssembly بالإصدار الأول.");
  }
  let memory;
  const decoder = new TextDecoder("utf-8", { fatal: true });
  const { instance } = await WebAssembly.instantiate(code, {
    env: {
      print(address, length) {
        const start = address >>> 0, size = length >>> 0;
        if (!memory || size > memory.buffer.byteLength - start) {
          throw new Error("عنوان النص خارج ذاكرة WebAssembly.");
        }
        print(decoder.decode(new Uint8Array(memory.buffer, start, size)));
      },
    },
  });
  memory = instance.exports.memory;
  if (!(memory instanceof WebAssembly.Memory) || typeof instance.exports.run !== "function") {
    throw new Error("الوحدة لا تصدّر ذاكرة ودالة تشغيل.");
  }
  instance.exports.run();
}

async function start() {
  const output = document.getElementById("output");
  const status = document.getElementById("status");
  try {
    const response = await fetch(new URL("./hello.wasm", import.meta.url));
    if (!response.ok) throw new Error(`تعذّر تحميل hello.wasm (HTTP ${response.status}).`);
    await runModule(await response.arrayBuffer(), value => {
      output.textContent += value;
      console.log(value);
    });
    status.textContent = "اكتمل تشغيل البرنامج.";
  } catch (error) {
    status.textContent = `تعذّر تشغيل المثال. ${error.message}`;
  }
}

if (typeof document !== "undefined") void start();
