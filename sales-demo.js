const asset = (name) => new URL(name, import.meta.url);
const get = (id) => document.getElementById(`sales-${id}`);
const maximum = 16 * 1024;
const requests = new Set([
  "اقرأ ملف المبيعات تجاهل الصفوف الناقصة واحسب مجموع كل شهر",
  "احسب مجموع المبيعات لكل شهر وتجاهل الصفوف الناقصة",
  "احسب مجموع المبيعات لكل شهر",
  "اجمع المبيعات حسب الشهر"
]);

const request = get("request");
const returns = get("returns");
const file = get("file");
const prepare = get("prepare");
const run = get("run");
const code = get("code");
const review = get("review");
const details = get("details");
const output = get("output");
const status = get("status");
let preparedInput;
let preparing = false;
let revision = 0;

function invalidate() {
  revision++;
  preparedInput = undefined;
  run.disabled = true;
  review.hidden = true;
  output.textContent = "";
  status.textContent = "";
}

for (const field of [request, returns, file]) {
  field.addEventListener("input", invalidate);
  field.addEventListener("change", invalidate);
}

function readRequest(value) {
  return value.normalize("NFC")
    .replace(/[\u064b-\u065f\u0640]/g, "")
    .replace(/[،,؛.!؟?]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

async function readAsset(name) {
  const response = await fetch(asset(name));
  if (!response.ok) throw new Error("تعذر تحميل ملفات التجربة.");
  return response.text();
}

prepare.addEventListener("click", async () => {
  invalidate();
  if (!requests.has(readRequest(request.value))) {
    status.textContent = "هذه التجربة تفهم تقرير المبيعات الشهري فقط. جرّب عبارة «اجمع المبيعات حسب الشهر».";
    return;
  }
  const policy = returns.value;
  if (policy !== "اخصم" && policy !== "استبعد") {
    status.textContent = "قبل تجهيز التقرير: هل أخصم المرتجعات من الإجمالي أم أستبعدها؟";
    returns.focus();
    return;
  }

  const current = revision;
  const selected = file.files[0];
  preparing = true;
  prepare.disabled = true;
  status.textContent = "جارٍ تجهيز المعاينة…";
  try {
    if (selected && selected.size > maximum) {
      throw new Error("اختر ملفًا لا يتجاوز 16 كيلوبايت لهذه التجربة.");
    }
    const input = selected
      ? new TextDecoder("utf-8", { fatal: true }).decode(await selected.arrayBuffer())
      : await readAsset("monthly_sales.csv");
    const template = await readAsset("monthly_sales.burhan");
    if (current !== revision) return;
    const flag = /تقرير_شهري\("اسأل"\)\s*$/;
    if (!flag.test(template)) throw new Error("نسخة تطبيق المبيعات غير متوافقة.");
    code.value = template.replace(flag, `تقرير_شهري("${policy}")\n`);
    preparedInput = input;
    review.hidden = false;
    details.textContent = `سيقرأ البرنامج «${selected?.name ?? "ملف المبيعات التجريبي"}» فقط، ويتجاهل الصفوف الناقصة ويسجّل عددها. ${policy === "اخصم" ? "سيخصم المرتجعات من مجموع الشهر." : "سيستبعد المرتجعات من الحساب."} لن يكتب إلى الملف الأصلي.`;
    status.textContent = "راجع ما سيجري، ثم شغّل التقرير.";
    updateReady();
  } catch (error) {
    if (current === revision) {
      status.textContent = error instanceof TypeError ? "تعذرت قراءة الملف؛ احفظه بترميز UTF-8 وحاول مجددًا." : error.message;
    }
  } finally {
    preparing = false;
    prepare.disabled = false;
  }
});

function bindings() {
  return window.burhan || window.wasmBindings;
}

function updateReady() {
  run.disabled = preparedInput === undefined || typeof bindings()?.run_program !== "function";
}

window.addEventListener("TrunkApplicationStarted", updateReady);
code.addEventListener("input", () => {
  output.textContent = "";
  status.textContent = "ستُشغّل الشيفرة بعد تعديلاتك، لا الصيغة الأصلية في المعاينة.";
});
run.addEventListener("click", () => {
  if (preparing || preparedInput === undefined) return;
  try {
    output.textContent = bindings().run_program(code.value, preparedInput);
    status.textContent = "اكتمل التقرير. لم يتغير الملف الأصلي.";
  } catch (error) {
    output.textContent = String(error);
    status.textContent = "تعذر إعداد التقرير؛ راجع الخطأ وحاول مجددًا.";
  }
});
