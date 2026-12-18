const source = document.getElementById("ui-source");
const input = document.getElementById("ui-input");
const run = document.getElementById("ui-run");
const qiyas = document.getElementById("ui-qiyas");
const output = document.getElementById("ui-output");
const status = document.getElementById("ui-status");
const maxInputBytes = 128 * 1024;
const startLimit = 15000;
const runLimit = 5000;
let worker;
let ready = false;
let pending = null;
let timer;

function show(text, isError = false) {
  output.textContent = text;
  output.toggleAttribute("data-error", isError);
}

function stop(message) {
  clearTimeout(timer);
  worker?.terminate();
  worker = null;
  ready = false;
  pending = null;
  show(message, true);
  status.textContent = "يمكنك المحاولة مرة أخرى.";
  run.disabled = false;
}

function execute() {
  status.textContent = "جارٍ التشغيل…";
  show("جارٍ تنفيذ البرنامج…");
  worker.postMessage({ type: "run", ...pending });
  timer = setTimeout(() => stop("استغرق البرنامج وقتًا طويلًا فأوقفناه. راجع الحلقات ثم أعد المحاولة."), runLimit);
}

function start() {
  // Trunk preloads these two fingerprinted assets beside the page.
  const bindings = document.querySelector('link[rel="modulepreload"]');
  const wasm = document.querySelector('link[rel="preload"][type="application/wasm"]');
  if (!bindings || !wasm) {
    stop("لم تُحمّل ملفات برهان. أعد تحميل الصفحة.");
    return;
  }
  status.textContent = "جارٍ تجهيز برهان…";
  run.disabled = true;
  try {
    worker = new Worker(new URL("./burhan-worker.js", import.meta.url), { type: "module" });
    worker.onerror = event => {
      event.preventDefault();
      stop("تعذّر تجهيز برهان. تحقّق من الاتصال ثم أعد المحاولة.");
    };
    worker.onmessage = ({ data }) => {
      clearTimeout(timer);
      if (data.type === "ready") {
        ready = true;
        if (pending) execute();
        else {
          status.textContent = "جاهز للتشغيل.";
          run.disabled = false;
        }
        return;
      }
      if (!ready) {
        stop(data.text);
        return;
      }
      const failed = data.type === "error";
      show(data.text || "انتهى البرنامج دون طباعة شيء.", failed);
      status.textContent = failed ? "راجع رسالة الخطأ ثم أعد التشغيل." : "اكتمل التشغيل.";
      pending = null;
      run.disabled = false;
    };
    timer = setTimeout(() => stop("تأخر تحميل برهان. أعد المحاولة."), startLimit);
    worker.postMessage({ type: "init", bindingsUrl: bindings.href, wasmUrl: wasm.href });
  } catch {
    stop("تعذّر تجهيز برهان في هذا المتصفح.");
  }
}

run.addEventListener("click", () => {
  if (!source.value.trim()) {
    show("اكتب برنامجًا في مربع الشيفرة أولًا.", true);
    status.textContent = "لم يُشغّل برنامج.";
    source.focus();
    return;
  }
  if (new TextEncoder().encode(input.value).length > maxInputBytes) {
    show("المدخلات طويلة جدًا. جرّب 128 كيلوبايت أو أقل.", true);
    status.textContent = "لم يُشغّل برنامج.";
    return;
  }
  pending = { source: source.value, input: input.value };
  run.disabled = true;
  if (ready) execute();
  else start();
});

qiyas.addEventListener("click", async () => {
  const originalSource = source.value;
  const originalInput = input.value;
  qiyas.disabled = true;
  try {
    const example = await fetch(new URL("./qiyas.burhan", import.meta.url));
    if (!example.ok) throw new Error();
    const code = await example.text();
    if (source.value !== originalSource || input.value !== originalInput) return;
    source.value = code;
    input.value = "كل إنسان فان\nسقراط إنسان";
    document.getElementById("ui-inputs").open = true;
    if (!pending) show("اضغط «تشغيل» لترى نتيجة القياس.");
    source.focus();
  } catch {
    if (!pending) show("تعذّر تحميل مثال القياس. لا يزال بإمكانك كتابة برنامجك.", true);
  } finally {
    qiyas.disabled = false;
  }
});

start();
