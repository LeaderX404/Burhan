import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { invokeLinux, unavailable, rv32, wasm, x64, arm64 } from "./linux-runner.mjs";

if (arm64 && !process.env.BURHAN_TEST_SEED) throw new Error("Provide a cross-emitted ARM64 compiler via BURHAN_TEST_SEED");
const seed = process.env.BURHAN_TEST_SEED ?? fileURLToPath(new URL(x64 ? "../linux/x86_64/seed1" : arm64 ? "../linux/arm64/seed1" : wasm ? "../wasm/sovereign/seed1.wasm" : rv32 ? (process.env.BURHAN_TEST_RV32I === "1" ? "../riscv/rv32i/seed1" : "../riscv/rv32/seed1") : "../seed1",import.meta.url));
async function program(t, source, input) {
  const cwd = await mkdtemp(join(tmpdir(), "burhan-rt-"));
  t.after(() => rm(cwd,{recursive:true,force:true}));
  await writeFile(join(cwd,"test.burhan"),source+"\n");
  const opts = {cwd,env:{PATH:"/not-present"}};
  const built = invokeLinux(seed,["test.burhan"],opts);
  assert.equal(built.status,0,built.stderr?.toString());
  return invokeLinux(arm64 ? "./test.arm64" : x64 ? "./test.x64" : wasm ? "./test.wasm" : rv32 ? "./test.riscv" : "./test.i386",[],{...opts,input});
}

for (const [feature,source,expected,input] of [
  ["recursion, frames, globals and short-circuiting", `
اجعل أساس = 1
دالة مضروب(ن)
    إن ن <= 1
        أرجع أساس
    نهاية
    أرجع ن * مضروب(ن - 1)
نهاية
اطبع_سطر مضروب(20)
اطبع_سطر باطل و 1 // 0
اطبع_سطر حق أو 1 // 0`, "2432902008176640000\nباطل\nحق\n"],
  ["exact i64, remainder and mixed comparisons", `
اطبع_سطر 9223372036854775807
اطبع_سطر -9223372036854775807 - 1
اطبع_سطر -19 // 4
اطبع_سطر -19 % 4
اطبع_سطر 9007199254740993 > 9007199254740992.0
اطبع_سطر 9223372036854775807 // 3`, "9223372036854775807\n-9223372036854775808\n-4\n-3\nحق\n3074457345618258602\n"],
  ["decimal syntax, numeric builtins and Arabic digits", `
اطبع_سطر عدد("  ١٢٫٥  ") + 0.25
اطبع_سطر عدد("1.25e-2")
اطبع_سطر جذر(81)
اطبع_سطر مطلق(-3)
اطبع_سطر قرب(-2.5)
اطبع_سطر حاول_عد("3x")
اطبع_سطر 7 / 2`, "12.75\n0.0125\n9\n3\n-3\nلاشيء\n3.5\n"],
  ["Unicode slicing, replacement, splitting and joining", `
اجعل عبارة = "أب🌍ج"
اطبع_سطر طول(عبارة)
اطبع_سطر عبارة[2]
اطبع_سطر جزء(عبارة، 1، 3)
اطبع_سطر بدل("بج"، ""، "-")
اطبع_سطر صل(قسم("س:ص:"، ":")، "/")
اطبع_سطر تنظيف("  لفظ  ")`, "4\n🌍\nب🌍\n-ب-ج-\nس/ص/\nلفظ\n"],
  ["map/list mutation, deletion, sort and range", `
اجعل ق = {"ب": 1، "أ": 2}
اجعل ق["ج"] = 7
اطبع_سطر مفاتيح(ق)
اطبع_سطر احذف(ق، "ب")
اطبع_سطر ق
اجعل س = [7، 3، 5]
اجعل س[1] = 2
أضف(س، 0)
اطبع_سطر احذف(س، 2)
اطبع_سطر رتب(س)
اطبع_سطر س
اطبع_سطر مدى(-2، 2)`, "[أ، ب، ج]\n1\n{أ: 2، ج: 7}\n5\n[0، 2، 7]\n[7، 2، 0]\n[-2، -1، 0، 1]\n"],
  ["streaming input, CRLF, rest and EOF", `
اطبع_سطر اقرأ()
اطبع_سطر اقرأ_الكل()
اطبع_سطر اقرأ()`, "مدخل\nباقي\nلاشيء\n","مدخل\r\nباقي"],
]) test("Burhan runtime: "+feature, {skip:unavailable}, async t => {
  const result = await program(t,source,input);
  assert.equal(result.status,0,result.stderr?.toString());
  assert.equal(result.stdout.toString(),expected);
});

for(const [name,source,error] of [
  ["overflow","اطبع_سطر 9223372036854775807 + 1",/مجال العدد/u],
  ["division by zero","اطبع_سطر 4 // 0",/صفر/u],
  ["invalid index","اطبع_سطر \"ع\"[1]",/الحدود/u],
  ["missing key",'اطبع_سطر {}["اسم"]',/مفتاح غير موجود «اسم»/u],
  ["cyclic structure","اجعل س = []\nأضف(س، س)\nاطبع_سطر س",/دورية/u],
  ["recursion limit","دالة عمق()\nأرجع عمق()\nنهاية\nعمق()",/عمق الاستدعاء/u],
]) test("Burhan runtime rejects "+name,{skip:unavailable}, async t => {
  const result = await program(t,source);
  assert.equal(result.status,1,result.stderr?.toString());
  assert.match(result.stderr.toString(),error);
});
