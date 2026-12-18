import { lex, maxSourceBytes, shareDecode, shareEncode } from "./core.mjs";

const get = id => document.getElementById(id);
const program = get("program");
const input = get("input");
const mode = get("mode");
const examples = get("examples");
const output = get("output");
const run = get("run");
const cancel = get("cancel");
const status = get("editor-status");
const engine = get("engine-status");
const offline = get("offline");
const workspaceKey = "burhan-ide:workspace:1";
const samples = {
  qiyas: "كل إنسان فان\nسقراط إنسان",
  arud: "أَلَا أَيُّهَا اللَّيْلُ الطَّوِيلُ أَلَا انْجَلِي | بِصُبْحٍ وَمَا الْإِصْبَاحُ مِنْكَ بِأَمْثَلِ",
  muadalat: "2س + 3 = 7",
  daftar: 'أضف "موعد القراءة"\nاحفظ\nافتح\nاعرض\nخروج',
  na7w: "اضرب 6 في 7",
};

function render() {
  const fragment = document.createDocumentFragment();
  for (const [kind, text] of lex(program.value)) {
    if (kind) {
      const span = document.createElement("span");
      span.className = `token-${kind}`;
      span.textContent = text;
      fragment.append(span);
    } else {
      fragment.append(document.createTextNode(text));
    }
  }
  fragment.append("\n");
  get("tokens").replaceChildren(fragment);
  get("highlight").hidden = false;
  get("surface").classList.add("highlighted");
  syncScroll();
}
function syncScroll() {
  get("highlight").scrollLeft = program.scrollLeft;
  get("highlight").scrollTop = program.scrollTop;
}
function save() {
  try {
    localStorage.setItem(workspaceKey, JSON.stringify({ source: program.value, input: input.value, mode: mode.value }));
    status.textContent = "حُفظ العمل على هذا المتصفح.";
  } catch {
    status.textContent = "تعذّر الحفظ المحلي؛ يمكنك نسخ الشيفرة.";
  }
}
try {
  const saved = JSON.parse(localStorage.getItem(workspaceKey));
  if (typeof saved?.source === "string") program.value = saved.source;
  if (typeof saved?.input === "string") input.value = saved.input;
  if (["app", "asm"].includes(saved?.mode)) mode.value = saved.mode;
} catch { /* storage can be disabled */ }
try {
  const incoming = shareDecode(location.hash);
  if (incoming) {
    program.value = incoming.source;
    mode.value = incoming.mode;
    input.value = "";
    status.textContent = "فُتح رابط الشيفرة دون تشغيله تلقائيًا.";
  }
} catch {
  status.textContent = "لم يُفتح رابط المشاركة لأنه غير صالح.";
}
if (input.value) get("input-details").open = true;
render();
program.addEventListener("scroll", syncScroll);
program.addEventListener("input", () => { render(); save(); });
input.addEventListener("input", save);
mode.addEventListener("change", save);

examples.addEventListener("change", async () => {
  const sample = examples.value;
  if (!Object.hasOwn(samples, sample)) return;
  const before = program.value;
  const beforeInput = input.value;
  const beforeMode = mode.value;
  try {
    const response = await fetch(new URL(`./${sample}.burhan`, import.meta.url));
    if (!response.ok) throw new Error("المثال غير متاح.");
    const text = await response.text();
    if (examples.value !== sample || before !== program.value || beforeInput !== input.value || beforeMode !== mode.value) return;
    program.value = text;
    input.value = samples[sample];
    mode.value = "app";
    get("input-details").open = true;
    render();
    save();
  } catch {
    status.textContent = "تعذّر تحميل المثال.";
  }
});

get("share").addEventListener("click", async () => {
  try {
    const link = new URL(location.href);
    link.hash = "code=" + shareEncode(program.value, mode.value);
    const field = get("share-link");
    field.value = link.href;
    get("shared").hidden = false;
    try {
      await navigator.clipboard.writeText(link.href);
      status.textContent = "نُسخ رابط الشيفرة دون المدخلات.";
    } catch {
      field.focus();
      field.select();
      status.textContent = "انسخ الرابط من الحقل. لا يتضمّن المدخلات.";
    }
  } catch (error) {
    status.textContent = error.message;
  }
});

const compilerURL = new URL("./compiler.wasm", import.meta.url).href;
let worker;
let ready = false;
let pending;
let timer;
let downloadURL;
const download = get("download-wasm");

function clearDownload() {
  if (downloadURL) URL.revokeObjectURL(downloadURL);
  downloadURL = null;
  download.hidden = true;
  download.removeAttribute("href");
}

function write(text, isError = false) {
  output.textContent = text;
  output.toggleAttribute("data-error", isError);
}
function idle(message) {
  clearTimeout(timer);
  pending = null;
  engine.textContent = message;
  run.disabled = false;
  cancel.hidden = true;
}
function stop(text, isError = true) {
  worker?.terminate();
  worker = null;
  ready = false;
  write(text, isError);
  idle("يمكنك إعادة التشغيل.");
}
function startRun() {
  clearTimeout(timer);
  engine.textContent = "جارٍ تنفيذ البرنامج…";
  worker.postMessage(pending);
  timer = setTimeout(() => stop("توقّف البرنامج لأنه استغرق وقتًا طويلًا."), 20000);
}
function startWorker() {
  try {
    worker = new Worker(new URL("./runner.mjs", import.meta.url), { type: "module" });
    worker.onerror = event => { event.preventDefault(); stop("تعذّر تشغيل مترجم برهان في هذا المتصفح."); };
    worker.onmessage = ({ data }) => {
      clearTimeout(timer);
      if (data.kind === "ready") {
        ready = true;
        if (pending) startRun();
        return;
      }
      if (!ready) {
        stop(data.text);
        return;
      }
      const error = data.kind === "error";
      write(data.text || "انتهى البرنامج بلا مخرجات.", error);
      if (!error && data.wasm instanceof Uint8Array) {
        downloadURL = URL.createObjectURL(new Blob([data.wasm], {type: "application/wasm"}));
        download.href = downloadURL;
        download.hidden = false;
      }
      idle(error ? "راجع رسالة الخطأ." : "اكتمل التشغيل.");
    };
    timer = setTimeout(() => stop("تأخّر تحميل مترجم برهان."), 20000);
    worker.postMessage({ type: "init" });
  } catch {
    stop("تعذّر تشغيل مترجم برهان في هذا المتصفح.");
  }
}
run.addEventListener("click", () => {
  clearDownload();
  if (new TextEncoder().encode(program.value).length > maxSourceBytes) {
    write("حجم الشيفرة يتجاوز 32 كيلوبايت.", true);
    return;
  }
  if (new TextEncoder().encode(input.value).length > 128 * 1024) {
    write("حجم المدخلات يتجاوز 128 كيلوبايت.", true);
    return;
  }
  pending = { type: "run", source: program.value, input: input.value, mode: mode.value };
  run.disabled = true;
  cancel.hidden = false;
  write("جارٍ التشغيل…");
  if (ready) startRun();
  else {
    engine.textContent = "جارٍ تحميل مترجم برهان…";
    startWorker();
  }
});
cancel.addEventListener("click", () => stop("أُوقف التشغيل.", false));
program.addEventListener("keydown", event => {
  if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
    event.preventDefault();
    if (!run.disabled) run.click();
  }
});

async function installOffline() {
  if (!("serviceWorker" in navigator)) {
    offline.textContent = "العمل بلا إنترنت يحتاج HTTPS أو localhost وبناء Trunk.";
    return;
  }
  try {
    await navigator.serviceWorker.register(new URL("./sw.js", import.meta.url));
    const registration = await navigator.serviceWorker.ready;
    const channel = new MessageChannel();
    const ready = new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error("offline cache timeout")), 20000);
      channel.port1.onmessage = ({ data }) => {
        clearTimeout(timeout);
        data.ok ? resolve() : reject(data.error);
      };
    });
    const assets = [
      new URL("./", import.meta.url).href,
      ...["index.html", "core.mjs", "ide.mjs", "runner.mjs", "sw.js",
        "runtime.mjs", "transport.mjs", "linker.mjs", "text.burhan", "csv.burhan", "money.burhan", "istidlal.burhan",
        ...Object.keys(samples).map(name => `${name}.burhan`)]
        .map(name => new URL(`./${name}`, import.meta.url).href),
      ...Array.from(document.querySelectorAll('link[rel="stylesheet"]'), link => link.href),
      compilerURL,
    ];
    registration.active.postMessage({ type: "CACHE_IDE", urls: assets }, [channel.port2]);
    await ready;
    offline.textContent = "جاهز للعمل بلا إنترنت.";
  } catch {
    offline.textContent = "لم يكتمل التخزين بلا إنترنت. أعد التحميل عند الاتصال.";
  }
}
installOffline();
