// Frozen, explicit expectations from the former Rust reference's rule families.
// The compiler and inference engine executed by these tests are both Burhan.
import assert from "node:assert/strict";
import { mkdtemp, readFile, writeFile, rm } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { runBrowser } from "../wasm/sovereign/browser.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const node = (label, edges = [], { state = "مرفوع", negated = false, asserted = false, verb = false, stem = label } = {}) =>
  `عقدة(${JSON.stringify(stem)}،${JSON.stringify(label)}،${JSON.stringify(state)}،${negated?"حق":"باطل"}،${asserted?"حق":"باطل"}،${verb?"حق":"باطل"}،${JSON.stringify(edges)})`;
const rules = {
  chain: "القياس الاقتراني الشرطي", assert: "القياس الاستثنائي بإثبات المقدم",
  universal: "القياس الكلي", instance: "القياس الكلي — تنزيل المحمول على الفرد",
};
const chain = (a,b,c) => [rules.chain, [`إذا كان ${a} فإن ${b}`, `إذا كان ${b} فإن ${c}`], `إذا كان ${a} فإن ${c}`];
const entail = (a,b) => [rules.assert, [`إذا كان ${a} فإن ${b}`, `${a} متحقق ضمن المقدمات`], `${b} متحقق`];
const universal = (a,b,c) => [rules.universal, [`كل ${a} هو ${b}`, `كل ${b} هو ${c}`], `كل ${a} هو ${c}`];
const instance = (a,b,c) => [rules.instance, [`كل ${b} هو ${c}`, `${a} فرد من ${b}`], `${a} هو ${c}`];
const noInference = "لم تتوافر سلسلة شرطية أو كلية أو مقدمة مثبتة تسمح باشتقاق نتيجة.";
const contradictory = "لا يمكن قبول القضية ونقيضها معاً في مجموعة مقدمات متسقة.";
const success = (steps) => ({ steps, status: "استدلال ناجح", conclusion: steps.map(s => s[2]).join("؛ ") });
const empty = { steps: [], status: "لم تُستخرج نتيجة", message: noInference };
const invalid = message => ({ steps: [], status: "شجرة غير صالحة", message });
const negative = (a, b) => ({ steps: [["كشف التناقض (اجتماع الإثبات والنفي)", [a, "ليس " + b], `تناقض في القضية «${b}»`]],
  status: "تناقض منطقي", conclusion: `تناقض في القضية «${b}»`, message: contradictory });
const grammar = (subject = "مرفوع", object = "منصوب", modifier = "مجرور") => [
  node("كتب", [["فاعل",1],["مفعول",2]], {verb:true}),
  node("زيد", [], {state:subject}), node("رسالة", [["إضافة",3]], {state:object}), node("عمرو", [], {state:modifier}),
];
const conditional = target => [["شرطي",target]];
const cases = [
  ["conditional chain and numbered premises", [node("أ",conditional(1)),node("ب",conditional(2)),node("ج")], success([chain("أ","ب","ج")])],
  ["affirming the antecedent", [node("أ",conditional(1),{asserted:true}),node("ب")], success([entail("أ","ب")])],
  ["reverse-ordered chain and repeated propagation", [node("ج"),node("ب",conditional(0)),node("أ",conditional(1),{asserted:true})], success([chain("أ","ب","ج"),entail("أ","ب"),entail("ب","ج")])],
  ["conditional cycle terminates without reflexive conclusions", [node("ج",conditional(2)),node("ب",conditional(0)),node("أ",conditional(1),{asserted:true})], success([chain("ب","ج","أ"),chain("أ","ب","ج"),chain("ج","أ","ب"),entail("أ","ب"),entail("ب","ج")])],
  ["universal transitive inference", [node("أ",[["كلي",1]]),node("ب",[["كلي",2]]),node("ج")], success([universal("أ","ب","ج")])],
  ["individual membership", [node("سقراط",[["انتماء",1]]),node("إنسان",[["كلي",2]]),node("فان")], success([instance("سقراط","إنسان","فان")])],
  ["universal chain and individual membership", [node("سقراط",[["انتماء",1]]),node("إنسان",[["كلي",2]]),node("حي",[["كلي",3]]),node("فان")], success([universal("إنسان","حي","فان"),instance("سقراط","إنسان","حي"),instance("سقراط","إنسان","فان")])],
  ["positive and negative contradiction", [node("أ"),node("أ",[],{negated:true})], negative("أ","أ")],
  ["trimmed contradictory concepts", [node(" مطر ",[],{negated:true}),node("مطر")], negative("مطر"," مطر ")],
  ["no conclusion", [node("مقدمة منفردة")], empty],
  ["empty graph", [], invalid("خطأ إعراب: شجرة الجذور فارغة.")],
  ["invalid edge", [node("أ",conditional(2))], invalid("خطأ إعراب: علاقة العقدة رقم 0 تشير إلى هدف غير موجود.")],
  ["verb without subject", [node("كتب",[],{verb:true})], invalid("خطأ إعراب: الفعل «كتب» لا يملك فاعلاً مرفوعاً.")],
  ["valid nominative subject, accusative object, genitive modifier", grammar(), empty],
  ["invalid nominative subject", grammar("منصوب"), invalid("خطأ إعراب: فاعل الفعل «زيد» يجب أن يكون مرفوعاً.")],
  ["invalid accusative object", grammar("مرفوع","مرفوع"), invalid("خطأ إعراب: مفعول الفعل «رسالة» يجب أن يكون منصوباً.")],
  ["invalid genitive modifier", grammar("مرفوع","منصوب","مرفوع"), invalid("خطأ إعراب: المضاف إليه «عمرو» يجب أن يكون مجروراً.")],
  ["invalid case of conditional relation", [node("أ",conditional(1),{state:"منصوب"}),node("ب")], invalid("خطأ إعراب: طرفا القضية الشرطية يجب أن يكونا مرفوعين.")],
];
function render({steps,status,conclusion,message}) {
  const lines = ["سجل البرهان — أثر البرهان"];
  if (!steps.length) lines.push("└─ لم تُسجّل خطوات استدلالية.");
  for (const [i,[rule,premises,result]] of steps.entries()) {
    lines.push(`${i===steps.length-1?"└─":"├─"} الخطوة ${i+1}: ${rule}`);
    for (const premise of premises) lines.push("│  مقدمة: "+premise);
    lines.push("│  النتيجة: "+result);
  }
  lines.push("الحكم النهائي: "+status);
  if (conclusion !== undefined) lines.push("الخلاصة: "+conclusion);
  if (message !== undefined) lines.push("البيان: "+message);
  return lines.join("\n")+"\n";
}
const source = 'استورد "برهان/منطق"\n' + cases.map(([,nodes]) =>
  `اطبع_البرهان(استدل([${nodes.join("،")}]))\nاطبع_سطر "==="\n`).join("");
const verify = stdout => {
  const traces = stdout.split("===\n");
  assert.equal(traces.pop(), "");
  assert.equal(traces.length, cases.length);
  for(const [i,[name,,expected]] of cases.entries()) assert.equal(traces[i],render(expected),name);
};
const qemuI = process.env.QEMU_I386 || "qemu-i386";
const qemuR = process.env.QEMU_RISCV32 || "qemu-riscv32";
for (const [name,seed,runner,flags] of [
  ["Linux/i386","seed1",qemuI,[]],
  ["Linux/RV32I","riscv/rv32i/seed1",qemuR,["-cpu","rv32i"]],
  ["Linux/RV32IMFD","riscv/rv32/seed1",qemuR,[]],
]) {
  const available=spawnSync(runner,["--version"],{stdio:"ignore"}).status===0;
  test(`${name}: ${cases.length} inference and grammar golden traces`, {skip:!available},async t=>{
    const dir=await mkdtemp(join(tmpdir(),"burhan-logic-"));
    t.after(()=>rm(dir,{recursive:true,force:true}));
    const src=join(dir,"logic.burhan"), exe=join(dir,"logic");
    await writeFile(src,source);
    for (const [binary,args] of [[join(root,seed),[src,exe]],[exe,[]]]) {
      const run=spawnSync(runner,[...flags,binary,...args],{encoding:"utf8",env:{PATH:"/not-present"},timeout:120000});
      assert.ifError(run.error); assert.equal(run.status,0,run.stderr);
      if(binary===exe) verify(run.stdout);
    }
  });
}
test(`Linux/x86-64: ${cases.length} inference and grammar golden traces`, {skip:process.platform !== "linux" || process.arch !== "x64"}, async t=>{
  const dir=await mkdtemp(join(tmpdir(),"burhan-logic-x64-"));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const src=join(dir,"logic.burhan"), exe=join(dir,"logic");
  await writeFile(src,source);
  for (const [binary,args] of [[join(root,"linux/x86_64/seed1"),[src,exe]],[exe,[]]]) {
    const run=spawnSync(binary,args,{encoding:"utf8",env:{PATH:"/not-present"},timeout:120000});
    assert.ifError(run.error); assert.equal(run.status,0,run.stderr);
    if(binary===exe) verify(run.stdout);
  }
});
test(`Wasm: ${cases.length} inference and grammar golden traces`, async()=>{
  const seed=await readFile(join(root,"wasm/sovereign/seed1.wasm"));
  const compiled=await runBrowser(seed,{args:["logic.burhan"],files:new Map([["logic.burhan",source]])});
  assert.equal(compiled.status,0,compiled.stderr);
  const result=await runBrowser(compiled.files.get("logic.wasm"));
  assert.equal(result.status,0,result.stderr); verify(result.stdout);
});
