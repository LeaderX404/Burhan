// Independent regression oracle ported from the retired historical tests/stdlib.rs.
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, mkdir, copyFile, writeFile, readFile, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
const root = fileURLToPath(new URL("../", import.meta.url));
async function fixture(t) {
    const d = await mkdtemp(join(tmpdir(), "burhan-native-stdlib-"));
    t.after(() => rm(d, {recursive:true,force:true}));
    await mkdir(join(d,"lib"));
    return d;
}
async function run(d, module, source, disk) {
    await copyFile(join(root,"lib",module+".burhan"),join(d,"lib",module+".burhan"));
    const f = join(d,"probe.burhan");
    await writeFile(f, 'استورد "lib/'+module+'.burhan"\n'+source+'\n');
    const r=spawnSync(join(root,"tools/burhan"),["run-guest",f,...(disk?["--disk",disk]:[])],{ encoding:"utf8",timeout:30000 });
    assert.ifError(r.error); assert.equal(r.status,0,r.stderr);
    return r.stdout;
}
const cases = [
  [
    "نصوص",
    "اطبع_سطر طول_نص(\"قم🌙ر\")\nاطبع_سطر اقتطع(\"قم🌙ر\"، 1، 3)\nاطبع_سطر ابحث(\"قم🌙ر\"، \"🌙ر\")، \"/\"، ابحث(\"قم🌙ر\"، \"ط\")، \"/\"، ابحث(\"قمر\"، \"\")\nاطبع_سطر استبدل(\"نعم نعم\"، \"نعم\"، \"حق\")\nاطبع_سطر ادمج(اقسم(\"أ،ب\"، \"،\")، \"/\")\nاطبع_سطر أزل_فراغات(\"  كلمة\\t \")\nاطبع_سطر ابدأ_بـ(\"قمر\"، \"ق\")، \"/\"، انته_بـ(\"قمر\"، \"مر\")، \"/\"، انته_بـ(\"قمر\"، \"كتاب\")",
    "None",
    "4\nم🌙\n2/-1/0\nحق حق\nأ/ب\nكلمة\nحق/حق/باطل\n"
  ],
  [
    "قوائم",
    "اجعل أصل = [3، 1، 2]\nاجعل نسخة = انسخ(أصل)\nأضف(نسخة، 9)\nاطبع_سطر طول(أصل)، \"/\"، طول(نسخة)، \"/\"، يحتوي(نسخة، 9)\nاطبع_سطر احذف_آخر(نسخة)، \"/\"، احذف_آخر([])\nاطبع_سطر رتب_تصاعدي(أصل)\nاطبع_سطر اعكس(أصل)\nاطبع_سطر أصل",
    "None",
    "3/4/حق\n9/لاشيء\n[1، 2، 3]\n[2، 1، 3]\n[3، 1، 2]\n"
  ],
  [
    "قواميس",
    "اجعل دفتر = {\"ب\": 2، \"أ\": لاشيء}\nاطبع_سطر صل(مفاتيح(دفتر)، \"/\")\nاطبع_سطر قيم(دفتر)\nاطبع_سطر يحتوي_مفتاح(دفتر، \"أ\")، \"/\"، يحتوي_مفتاح(دفتر، \"غ\")\nاطبع_سطر احذف_مفتاح(دفتر، \"ب\")، \"/\"، يحتوي_مفتاح(دفتر، \"ب\")",
    "None",
    "أ/ب\n[لاشيء، 2]\nحق/باطل\n2/باطل\n"
  ],
  [
    "رياضيات",
    "اطبع_سطر جذر_تربيعي(81)، \"/\"، قوة(2، 10)، \"/\"، قوة(2، -2)\nاطبع_سطر مطلق(-7)، \"/\"، أدنى(3، 8)، \"/\"، أقصى(3، 8)\nاطبع_سطر قاسم_مشترك(-18، 24)، \"/\"، مضاعف_مشترك(-6، 8)، \"/\"، مضاعف_مشترك(0، 8)",
    "None",
    "9/1024/0.25\n7/3/8\n6/24/0\n"
  ],
  [
    "ملفات",
    "اطبع_سطر هل_موجود(\"دفتر\")\nاكتب_ملف(\"دفتر\"، \"عربية\")\nاكتب_ملف(\"فارغ\"، \"\")\nاطبع_سطر اقرأ_ملف(\"دفتر\")",
    "Some(&disk)",
    "باطل\nعربية\n"
  ],
  [
    "ملفات",
    "اطبع_سطر هل_موجود(\"دفتر\")، \"/\"، اقرأ_ملف(\"دفتر\")\nاطبع_سطر هل_موجود(\"فارغ\")، \"/\"، اقرأ_ملف(\"فارغ\") == \"\"\nاطبع_سطر احذف_ملف(\"دفتر\")، \"/\"، احذف_ملف(\"دفتر\")\nاطبع_سطر هل_موجود(\"دفتر\")",
    "Some(&disk)",
    "حق/عربية\nحق/حق\nحق/باطل\nباطل\n"
  ],
  [
    "ملفات",
    "اطبع_سطر هل_موجود(\"دفتر\")، \"/\"، اقرأ_ملف(\"دفتر\") == لاشيء\nاكتب_ملف(\"دفتر\"، \"جديد\")\nاطبع_سطر اقرأ_ملف(\"دفتر\")",
    "Some(&disk)",
    "باطل/حق\nجديد\n"
  ]
];
for (const [module, source, mode, expected] of cases.slice(0,4)) {
    test("ported standard library: "+module, async t => {
        assert.equal(await run(await fixture(t),module,source), expected);
    });
}
test("ported standard library: disk persistence, empty file, logical delete, recreate", async t => {
    const d=await fixture(t), disk=join(d,"data.bfs");
    for (const [module,source,mode,expected] of cases.slice(4)) {
        assert.equal(await run(d,module,source,disk),expected);
        assert.equal((await readFile(disk)).subarray(0,15).toString(),"BurhanAppDisk1\n");
    }
});
test("active source tree contains no Rust source, Cargo manifest or Rust workflow", async () => {
    async function scan(dir) {
        for (const e of await readdir(dir,{withFileTypes:true})) {
            if (e.name === ".git" || e.name === "node_modules") continue;
            assert.ok(!/\.rs$|^Cargo\.(toml|lock)$|^rust-toolchain(\.toml)?$/.test(e.name),join(dir,e.name));
            if(e.isDirectory()) await scan(join(dir,e.name));
        }
    }
    await scan(root);
    const workflows=join(root,".github/workflows");
    for(const name of await readdir(workflows)) {
        assert.doesNotMatch(await readFile(join(workflows,name),"utf8"),/setup-rust-toolchain|rustup|\bcargo\s+(run|build|check|test)|--legacy-rust/);
    }
});

function tool(args,input="") {
    const r=spawnSync(join(root,"tools/burhan"),args,{input,encoding:"utf8",timeout:30000});
    assert.ifError(r.error); assert.equal(r.status,0,r.stderr); return r.stdout;
}
test("ported documentation example: real CLI input and invalid-number recovery",async t=>{
    const d=await fixture(t), f=join(d,"sum.burhan");
    const doc=await readFile(join(root,"docs/APPLICATIONS.md"),"utf8");
    await writeFile(f,doc.split("```text\n")[1].split("\n```")[0]+"\n");
    assert.equal(tool(["run",f],"١٠\n٢٠\n١٢\n"),"المجموع 42\n");
    assert.equal(tool(["run",f],"5\nلا\n-2\n\n6"),"أدخل عددا\nالمجموع 3\n");
});
test("ported logic command: native proof trace",()=>{
    const out=tool(["logic"]);
    assert.ok(out.startsWith("برهان — محرك المنطق والاستدلال\n"));
    assert.ok(out.includes("├─ الخطوة 1: القياس الاقتراني الشرطي\n"));
    assert.ok(out.includes("└─ الخطوة 3: القياس الاستثنائي بإثبات المقدم\n"));
    assert.ok(out.endsWith("الحكم النهائي: استدلال ناجح\nالخلاصة: إذا كان هطول المطر فإن انتفاع النبات؛ ابتلال الأرض متحقق؛ انتفاع النبات متحقق\n\n"));
});
test("ported na7w: confirmation and session choices, no action on refusal",()=>{
    const app=join(root,"apps/na7w.burhan");
    const out=tool(["run-guest",app],"حوار\nاكتوب مرحبا\nنعم\nاسمي أحمد\n1\nما هو الاسم؟\nنعم\n");
    const lines=out.split("\n").map(x=>x.trim());
    const order=[lines.findIndex(x=>x.includes("لم أفهم «اكتوب»")),lines.indexOf("مرحبا"),lines.findIndex(x=>x.includes("المتغير «اسم»")),lines.indexOf("تم."),lines.indexOf("أحمد")];
    assert.ok(order.every((v,i)=>v>=0 && (!i||v>order[i-1])),out);
    const refused=tool(["run-guest",app],"حوار\nاكتوب مرحبا\nلا\nلا\nلا\n");
    assert.ok(!refused.split("\n").some(x=>x.trim()==="مرحبا"),refused);
    assert.equal(refused.split("\n").filter(x=>x.trim()==="اعتذر لم أفهم طلبك. يمكنك التواصل مع الدعم").length,1,refused);
});


test("na7w 0.3: natural Arabic forms lower deterministically and execute", async t => {
    const d = await mkdtemp(join(tmpdir(), "burhan-na7w-grammar-"));
    t.after(() => rm(d, {recursive:true, force:true}));
    const app = join(root, "apps/na7w.burhan");
    const generated = join(d, "generated.burhan");
    const cases = [
        ["زد العدد بمقدار 2", "اجعل العدد = العدد + 2\n", "اجعل العدد = 5\n", "اطبع العدد\n", "", "7"],
        ["أنقص العدد بمقدار ٣", "اجعل العدد = العدد - 3\n", "اجعل العدد = 5\n", "اطبع العدد\n", "", "2"],
        ["أدخل الاسم", "اقرأ الاسم\n", "", "اطبع الاسم\n", "ليلى\n", "ليلى"],
        ["قل \"مرحبًا\"", "اطبع_سطر \"مرحبًا\"\n", "", "", "", "مرحبًا\n"],
        ["إذا كان العدد أكبر من أو يساوي 3 فاطبع \"كبير\" وإلا فقل \"صغير\"", "إن العدد >= 3\n    اطبع \"كبير\"\nوإلا\n    اطبع_سطر \"صغير\"\nنهاية\n", "اجعل العدد = 3\n", "", "", "كبير"],
        ["ما دام العدد أصغر من 3: زد العدد بمقدار 1 نهاية", "طالما العدد < 3\n    اجعل العدد = العدد + 1\nنهاية\n", "اجعل العدد = 0\n", "اطبع العدد\n", "", "3"],
        ["كرر 2 مرات: قل \"دور\"؛ زد العدد بمقدار 1", "اجعل عداد = 0\nطالما عداد != 2\n    اطبع_سطر \"دور\"\n    اجعل العدد = العدد + 1\n    اجعل عداد = عداد + 1\nنهاية\n", "اجعل العدد = 0\n", "اطبع العدد\n", "", "دور\nدور\n2"]
    ];
    for (const [sentence, expectedCode, before, after, input, expectedOutput] of cases) {
        const code = tool(["run", app], sentence + "\n");
        assert.equal(code, expectedCode, sentence);
        await writeFile(generated, before + code + after);
        assert.equal(tool(["run", generated], input), expectedOutput, sentence);
    }
    const conditional = tool(["run", app], "إذا كان العدد أكبر من أو يساوي 3 فاطبع \"كبير\" وإلا فقل \"صغير\"\n");
    await writeFile(generated, "اجعل العدد = 2\n" + conditional);
    assert.equal(tool(["run", generated]), "صغير\n");
});

test("na7w 0.3 rejects incomplete and ambiguous natural clauses", () => {
    const app = join(root, "apps/na7w.burhan");
    for (const sentence of [
        "إذا كان العدد أكبر من 3 فاطبع \"كبير\" وإلا",
        "زد العدد بمقدار \"اثنين\"",
        "كرر 2 مرات: قل \"أ\"؛؛ قل \"ب\"",
        "ما دام العدد أصغر من 3 زد العدد بمقدار 1 نهاية"
    ]) {
        const result = spawnSync(join(root, "tools/burhan"), ["run", app], {
            input: sentence + "\n", encoding: "utf8", timeout: 30000
        });
        assert.ifError(result.error);
        assert.notEqual(result.status, 0, sentence + "\n" + result.stderr);
    }
});
