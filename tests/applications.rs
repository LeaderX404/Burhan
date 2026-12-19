use burhan_web::compiler::{
    app::{self, Program},
    emulator::{BurhanEmulator, StopReason},
    guest,
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

fn run(source: &str, input: &str) -> String {
    let p = app::compile(source).unwrap();
    let restored = Program::unpack(&p.pack()).unwrap();
    assert_eq!(p, restored);
    restored.capture(input).unwrap()
}

fn assert_stage1_rejection(source: &str, symbol: &str, expected: &str, example: &str) {
    let input = format!("# السطر الأول\n{source}\n");
    let error = guest::compile_guest_source_with_payload(input.as_bytes(), &guest::load_seed().unwrap(), 200_000)
        .unwrap_err();
    for fragment in ["السطر 2", symbol, expected, example] {
        assert!(error.contains(fragment), "{error}");
    }
}

#[test]
fn stage1_explains_unknown_instruction() {
    assert_stage1_rejection("مجهول", "«مجهول»", "توقعت: اجعل، اطبع، احمل", "مثال: اطبع");
}

#[test]
fn stage1_explains_missing_quote() {
    assert_stage1_rejection(r#"اطبع "نص"#, "«\"نص»", "توقعت: نصًا بين علامتي اقتباس", "مثال: اطبع");
}

#[test]
fn stage1_explains_invalid_load_operand() {
    assert_stage1_rejection(
        "احمل قرد في المسجل_الأول",
        "قرد",
        "توقعت: عددًا أو سجلًا",
        "مثال: احمل 5 في المسجل_الأول",
    );
}

#[test]
fn stage1_explains_missing_jump_label() {
    assert_stage1_rejection(
        "اقفز إلى غائب",
        "«غائب»",
        "توقعت: اسم علامة معرّفة",
        "مثال: بداية:",
    );
}

#[test]
fn stage1_explains_out_of_range_integer() {
    assert_stage1_rejection(
        "اجعل عدد = 2147483648",
        "«2147483648»",
        "توقعت: اسم متغير = عدد صحيح من 32 بت",
        "مثال: اجعل عدد = 5",
    );
}

#[test]
fn service_instruction_has_no_implicit_host_access() {
    let assemble =
        |s: &str| guest::compile_guest_source_with_payload(s.as_bytes(), &guest::load_seed().unwrap(), 200_000);
    let payload = assemble("خدمة 1234567\n").unwrap();
    assert_eq!(payload, [0xb8, 0x87, 0xd6, 0x12, 0, 0xcd, 0x31, 0xcd, 0x20]);
    assert_eq!(
        BurhanEmulator::run_kernel(&payload).stop_reason,
        Some(StopReason::UnsupportedOpcode(0x31))
    );
    for bad in ["خدمة \n", "خدمة لا", "خدمة 5 س", "خدمتك 5"] {
        assert!(assemble(bad).is_err(), "{bad}")
    }
}

#[test]
fn arithmetic_precedence_and_numeric_boundaries() {
    assert_eq!(
        run(
            "اطبع_سطر ٣ + ٤ * ۲، \"/\"، (٣ + ٤) * ۲\nاطبع -17 // 5، \",\"، -17 % 5، \",\"، ٥٫٥ / ٢",
            ""
        ),
        "11/14\n-3,-2,2.75"
    );
    assert_eq!(
        run(
            "اطبع 9007199254740993 == 9007199254740992.0, ١ == 1.0, جذر(٨١), مطلق(-6), قرب(٢٫٧)",
            ""
        ),
        "باطلحق963"
    );
    assert_eq!(
        run(
            "اطبع باطل و (1 / 0), حق أو ارفض(\"خطأ\"), ليس (حق و باطل)",
            ""
        ),
        "باطلحقحق"
    );
}

#[test]
fn calls_forward_recursion_and_frame_isolation() {
    let code = r#"اجعل أصل = ٧
اطبع حاصل(5)
دالة حاصل(ن)
    اجعل أصل = ن
    إن ن <= 1
        أرجع 1
    نهاية
    أرجع حاصل(ن - 1) * أصل
نهاية
دالة خارج()
    أرجع أصل
نهاية
اطبع " ", خارج()"#;
    assert_eq!(run(code, ""), "120 7");
}

#[test]
fn iterable_control_flow_and_mutation() {
    let code = r#"اجعل جدول = {
    "س": [
        1, 2, 3, # فاصل
    ],
}
اجعل مرجع = جدول["س"]
اجعل مرجع[1] = 10
لكل عنصر في جدول["س"]
    إن عنصر == 1
        تابع
    وإلا إن عنصر == 3
        توقف
    وإلا
        اطبع عنصر
    نهاية
نهاية
اطبع احذف(مرجع, 0), جزء(مرجع, 1, 2), طول(جدول), احذف(جدول, "مفقود")"#;
    assert_eq!(run(code, ""), "101[3]1لاشيء");
}

#[test]
fn strings_input_eof_and_empty_line_are_distinct() {
    let code = r#"اقرأ اسم
اطبع_سطر اسم[1], جزء(اسم,0,2), " # \" \\ \t"
اطبع اقرأ() == "", اقرأ() == لاشيء"#;
    assert_eq!(run(code, "أب🌙\r\n\n"), "بأب # \" \\ \t\nحقحق");
    assert_eq!(run("اطبع \"\"\n# فقط", ""), "");
    assert_eq!(run("", ""), "");
}

#[test]
fn frontend_rejects_invalid_programs_with_locations() {
    for (source, reason) in [
        ("اطبع \"س", "نص غير مغلق"),
        ("اطبع \"\\q\"", "تهريب"),
        ("اجعل س = ٢\nاطبع مجهول", "السطر 2، العمود 6"),
        ("توقف", "خارج حلقة"),
        ("أرجع", "خارج دالة"),
        ("إن حق\nاطبع 1", "نهاية"),
        ("نهاية", "زائد"),
        ("اجعل إن = 1", "اسما"),
        ("دالة د(أ,أ)\nنهاية", "مكرر"),
        ("طول()", "وسائط"),
        ("شبح(1)", "غير معروفة"),
        ("د(1)\nدالة د()\nنهاية", "وسائط"),
        ("دالة د()\nنهاية\nدالة د()\nنهاية", "مسبقا"),
        ("اطبع [1, 2)", "توقعت"),
        ("اطبع 9223372036854775808", "خارج المجال"),
    ] {
        let error = app::compile(source).unwrap_err();
        assert!(error.contains(reason), "{source} — {error}");
    }
}

#[test]
fn runtime_faults_are_diagnostics() {
    for (source, reason) in [
        ("اطبع 9223372036854775807 + 1", "تجاوز"),
        ("اطبع ٤ / ٠", "صفر"),
        ("اطبع [1][2]", "الفهرس"),
        ("اطبع {}[\"س\"]", "مفتاح"),
        ("اطبع 1 + \"أ\"", "عددا"),
        ("اطبع عدد(\"خطأ\")", "صالح"),
        ("إن باطل\nاجعل س = ١\nنهاية\nاطبع س", "تهيئته"),
        ("اجعل س = []\nأضف(س,س)\nاطبع س", "دورية"),
        ("دالة أ()\nأرجع أ()\nنهاية\nأ()", "عمق"),
        ("دالة ب()\nأرجع 1 % 0\nنهاية\nب()", "السطر 2 ← 4"),
        ("احفظ(\"اب\", \"نص\")\nاحفظ(\"با\", \"س\")", "تصادم"),
    ] {
        let error = app::compile(source).unwrap().capture("").unwrap_err();
        assert!(error.contains(reason), "{source} — {error}")
    }
}

#[test]
fn malformed_packages_never_reach_emulator() {
    let p = app::compile("دالة د()\nأرجع 1\nنهاية\nاطبع د()")
        .unwrap()
        .pack();
    for n in 0..p.len() {
        assert!(Program::unpack(&p[..n]).is_err(), "{n}")
    }
    let mut bad = p.clone();
    bad[12] = 0x90;
    assert!(Program::unpack(&bad).is_err());
    let mut bad = p.clone();
    bad[13..17].copy_from_slice(&1i32.to_le_bytes());
    assert!(Program::unpack(&bad).is_err());
    let mut bad = p.clone();
    bad[8..12].fill(0xff);
    assert!(Program::unpack(&bad).is_err());
}

#[test]
fn applications_use_real_input() {
    assert_eq!(
        run(
            include_str!("../examples/programs/words.burhan"),
            "برهان، برهان.\nلغة\n"
        ),
        "برهان × 2\nلغة × 1\n"
    );
    let maze = include_str!("../examples/programs/maze.burhan");
    assert_eq!(run(maze, "S.#\n#.#\n#.E\n"), "S*#\n#*#\n#*E\n");
    assert_eq!(run(maze, "S#E\n"), "لا يوجد مسار\n");
}

fn cli(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_burhan_logic_engine"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn success(args: &[&str], input: &str) -> String {
    let out = cli(args, input);
    assert!(
        out.status.success(),
        "{:?} {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn asm_application_prints_stage1_bytes_and_reports_rejections() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/asm.burhan");
    let source = "اقفز إلى نهاية_البرنامج\nاحمل 5 في المسجل_الأول\nنهاية_البرنامج:\nاطبع \"A\"\n";
    assert_eq!(
        success(&["run", path], source),
        "E9 05 00 00 00 B8 05 00 00 00 B2 41 CD 30 CD 20\n"
    );
    assert_eq!(
        success(&["run", path], "احمل 5 في المسجل_الأول"),
        "B8 05 00 00 00 CD 20\n"
    );
    let bad = cli(&["run", path], "مجهول\n");
    assert!(!bad.status.success());
    assert!(bad.stdout.is_empty());
    let diagnostic = String::from_utf8_lossy(&bad.stderr);
    assert!(diagnostic.contains("السطر 1") && diagnostic.contains("«مجهول»"), "{diagnostic}");
    assert!(!cli(&["asm"], "").status.success());
}

#[test]
fn qiyas_reads_two_premises_and_proves_the_conclusion() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/qiyas.burhan");
    assert_eq!(
        success(&["run", path], "كل إنسان فان\nسقراط إنسان\n"),
        "النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n"
    );

    let program = app::compile(include_str!("../apps/qiyas.burhan")).unwrap();
    assert_eq!(
        program.capture("  كل  طائر\tفقاري\nنسر طائر\n").unwrap(),
        "النتيجة: نسر فقاري\nالبرهان: 1) كل طائر فقاري 2) نسر طائر 3) إذن نسر فقاري\n"
    );
    for (input, expected) in [
        ("إنسان فان\nسقراط إنسان\n", "المقدمة الأولى"),
        ("كل إنسان فان\n", "المقدمة الثانية"),
        ("كل إنسان فان\nسقراط 123\n", "المقدمة الثانية"),
        ("كل إنسان فان\nسقراط طائر\n", "الفئة في المقدمتين غير متطابقة"),
    ] {
        let output = program.capture(input).unwrap();
        assert!(
            output.starts_with("خطأ: ") && output.contains(expected),
            "{input:?}: {output:?}"
        );
        assert_eq!(output.lines().count(), 1);
    }
}

#[test]
fn na7w_runs_all_five_generated_programs_through_the_compiler() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/na7w.burhan");
    let dir = scratch("na7w");
    let file = dir.join("generated.burhan");
    let cases = [
        ("اجمع 2 و 3", "اجعل النتيجة = 2 + 3\nاطبع النتيجة\n", "", "", "5"),
        ("اطرح 2 من 5", "اجعل النتيجة = 5 - 2\nاطبع النتيجة\n", "", "", "3"),
        ("ليكن العدد 7", "اجعل العدد = 7\n", "", "اطبع العدد\n", "7"),
        (
            "إذا كان العدد أكبر من 3 فاطبع \"نجح الاختبار\"",
            "إن العدد > 3\n    اطبع \"نجح الاختبار\"\nنهاية\n",
            "اجعل العدد = 7\n",
            "",
            "نجح الاختبار",
        ),
        (
            "كرر 3 مرات: اطبع \"أهلًا\"",
            "اجعل عداد = 0\nطالما عداد != 3\n    اطبع \"أهلًا\"\n    اجعل عداد = عداد + 1\nنهاية\n",
            "",
            "",
            "أهلًاأهلًاأهلًا",
        ),
    ];
    for (input, code, before, after, value) in cases {
        let actual = success(&["run", path], &format!("{input}\n"));
        assert_eq!(actual, code, "{input}");
        fs::write(&file, format!("{before}{actual}{after}")).unwrap();
        assert_eq!(success(&["run", file.to_str().unwrap()], ""), value, "{input}");
    }
    let frontend = app::compile(include_str!("../apps/na7w.burhan")).unwrap();
    for bad in ["احسب 2 و 3", "كرر -1 مرات: اطبع 1", "كرر 3 مرات: اجعل عداد = 0"] {
        assert!(frontend.capture(bad).is_err(), "{bad}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn na7w_rules_six_through_fifteen_compile_and_execute() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/na7w.burhan");
    let dir = scratch("na7w-expanded");
    let file = dir.join("generated.burhan");
    // The prelude supplies variables or the function context when the rule
    // intentionally emits a fragment rather than a stand-alone program.
    let cases = [
        ("اضرب 6 في 7", "اجعل النتيجة = 6 * 7\nاطبع النتيجة\n", "", "", "", "42"),
        ("اقسم 9 على 2", "اجعل النتيجة = 9 / 2\nاطبع النتيجة\n", "", "", "", "4.5"),
        (
            "إذا كان عدد يساوي 2 فاطبع \"مساوٍ\"",
            "إن عدد == 2\n    اطبع \"مساوٍ\"\nنهاية\n",
            "اجعل عدد = 2\n", "", "", "مساوٍ",
        ),
        (
            "إذا كان عدد أصغر من 3 فاطبع \"أصغر\"",
            "إن عدد < 3\n    اطبع \"أصغر\"\nنهاية\n",
            "اجعل عدد = 2\n", "", "", "أصغر",
        ),
        (
            "إذا كان عدد أكبر من 3: اطبع \"أكبر\" نهاية",
            "إن عدد > 3\n    اطبع \"أكبر\"\nنهاية\n",
            "اجعل عدد = 7\n", "", "", "أكبر",
        ),
        (
            "طالما عدد لا يساوي 3: اجعل عدد = عدد + 1 نهاية",
            "طالما عدد != 3\n    اجعل عدد = عدد + 1\nنهاية\n",
            "اجعل عدد = 0\n", "اطبع عدد\n", "", "3",
        ),
        (
            "عرّف هات: أعد 7 نهاية",
            "دالة هات()\n    أرجع 7\nنهاية\n",
            "", "اطبع هات()\n", "", "7",
        ),
        (
            "نادِ تحية",
            "تحية()\n",
            "دالة تحية()\n    اطبع \"أهلًا\"\nنهاية\n", "", "", "أهلًا",
        ),
        (
            "أعد 7",
            "أرجع 7\n",
            "دالة اختبر()\n", "نهاية\nاطبع اختبر()\n", "", "7",
        ),
        (
            "اقرأ اسم",
            "اقرأ اسم\n",
            "", "اطبع اسم\n", "ليلى\n", "ليلى",
        ),
    ];
    for (sentence, expected_code, before, after, input, expected_output) in cases {
        let code = success(&["run", path], &format!("{sentence}\n"));
        assert_eq!(code, expected_code, "{sentence}");
        fs::write(&file, format!("{before}{code}{after}")).unwrap();
        assert_eq!(
            success(&["run", file.to_str().unwrap()], input),
            expected_output,
            "{sentence}"
        );
    }
    let compiler = app::compile(include_str!("../apps/na7w.burhan")).unwrap();
    for bad in [
        "عرّف هات: أعد 7",
        "طالما عدد لا يساوي 3: احذف_ملف(\"دفتر\") نهاية",
        "اقرأ نهاية",
    ] {
        assert!(compiler.capture(bad).is_err(), "{bad}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn arud_cuts_complete_tawil_and_kamil_verses() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/arud.burhan");
    for (verse, meter, feet) in [
        (
            "أَلَا أَيُّهَا اللَّيْلُ الطَّوِيلُ أَلَا انْجَلِي | بِصُبْحٍ وَمَا الْإِصْبَاحُ مِنْكَ بِأَمْثَلِ\n",
            "الطويل",
            &["فعولن", "مفاعيلن"][..],
        ),
        (
            "هَلْ غَادَرَ الشُّعَرَاءُ مِنْ مُتَرَدَّمِ | أَمْ هَلْ عَرَفْتَ الدَّارَ بَعْدَ تَوَهُّمِ\n",
            "الكامل",
            &["متفاعلن"][..],
        ),
    ] {
        let output = success(&["run", path], verse);
        let mut lines = output.lines();
        assert_eq!(
            lines.next().and_then(|line| line.strip_prefix("البحر: ")),
            Some(meter),
            "{output}"
        );
        let scansion = lines.collect::<Vec<_>>().join("\n");
        for foot in feet {
            assert!(scansion.contains(foot), "{scansion}");
        }
    }
    assert_eq!(
        success(&["run", path], "هذه جملة عادية لا وزن لها\n"),
        "البحر: غير معروف\n"
    );
    // Give the four remaining templates fully vocalized synthetic syllables.
    // Each U maps to a short syllable and - to a closed, long syllable.
    let program = app::compile(include_str!("../apps/arud.burhan")).unwrap();
    // Without vocalization, this Wafir can accidentally fit another template.
    assert_eq!(
        program
            .capture("ألا هبي بصحنك فاصبحينا | ولا تبقي خمور الأندرينا\n")
            .unwrap(),
        "البحر: غير معروف\n"
    );
    let syllables = |feet: &[&str]| {
        feet.iter()
            .map(|foot| foot.replace('U', "سَ").replace('-', "سَمْ"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    for (feet, meter) in [
        (&["--U-", "-U-", "--U-", "UU-"][..], "البسيط"),
        (&["U-UU-", "U-UU-", "U--"][..], "الوافر"),
        (&["-U--", "-U--", "-U-"][..], "الرمل"),
        (&["U--", "U--", "U--", "U--"][..], "المتقارب"),
    ] {
        let half = syllables(feet);
        let input = format!("{half} | {half}\n");
        let out = program.capture(&input).unwrap();
        assert_eq!(
            out.lines().next().and_then(|line| line.strip_prefix("البحر: ")),
            Some(meter),
            "{out}"
        );
    }
}

#[test]
fn muadalat_solves_integers_and_exact_fractions() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/muadalat.burhan");
    for (equation, expected) in [
        ("2س + 3 = 7\n", "الحل: س = 2\n"),
        ("3 * (س - 1) = 2\n", "الحل: س = 5/3\n"),
        ("-(س + 2) / 2 = -4\n", "الحل: س = 6\n"),
    ] {
        assert_eq!(success(&["run", path], equation), expected, "{equation}");
    }
    for (invalid, reason) in [
        ("س * س = 1\n", "المعادلة غير خطية"),
        ("س / (2 - 2) = 1\n", "القسمة على صفر"),
        ("(س + 2 = 4\n", "قوس إغلاق مفقود"),
    ] {
        let output = cli(&["run", path], invalid);
        assert!(!output.status.success(), "{invalid}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains(reason), "{invalid}: {message}");
    }
}

#[test]
fn daftar_saves_and_reopens_notes_on_the_bfs_disk() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/daftar.burhan");
    let dir = scratch("daftar-bfs");
    let disk = dir.join("notes.bfs");
    let args = ["run", path, "--disk", disk.to_str().unwrap()];
    // Reopening discards the unsaved deletion and reads what was saved.
    let output = success(
        &args,
        "أضف \"اشتر كتابًا\"\nأضف \"موعد القراءة\"\nاحفظ\nاحذف 1\nافتح\nاعرض\n",
    );
    let expected = "1) اشتر كتابًا\n2) موعد القراءة\n";
    assert!(output.ends_with(expected), "{output}");
    let image = fs::read(&disk).unwrap();
    assert!(image.starts_with(b"BurhanAppDisk1\n"));
    assert!(image
        .chunks_exact(512)
        .any(|sector| sector.starts_with(b"BFS1")));

    // A new process cannot return these notes from the first process's memory.
    let reopened = success(&args, "افتح\nاعرض\n");
    assert!(reopened.ends_with(expected), "{reopened}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn monthly_sales_applies_explicit_policy_and_validates_csv() {
    let source = include_str!("../apps/monthly_sales.burhan");
    let sample = include_str!("../examples/data/monthly_sales.csv");
    let needs_choice = app::compile(source).unwrap().capture(sample).unwrap_err();
    assert!(needs_choice.contains("هل تريد خصمه"), "{needs_choice}");

    let compile = |policy| {
        app::compile(&source.replace(
            r#"تقرير_شهري("اسأل")"#,
            &format!(r#"تقرير_شهري("{policy}")"#),
        ))
        .unwrap()
    };
    let net = compile("اخصم");
    assert_eq!(
        net.capture(sample).unwrap(),
        "الشهر | المجموع\n2026-01 | 100.30\n2026-02 | 100.00\nصفوف ناقصة متجاهلة: 1\nمرتجعات مستبعدة: 0\n"
    );
    assert_eq!(
        compile("استبعد").capture(sample).unwrap(),
        "الشهر | المجموع\n2026-01 | 100.30\n2026-02 | 120.50\nصفوف ناقصة متجاهلة: 1\nمرتجعات مستبعدة: 1\n"
    );
    assert!(net
        .capture("\u{feff}\"التاريخ\",\"المبلغ\"\r\n2024-02-29,-۱٫۲\r\n")
        .unwrap()
        .contains("2024-02 | -1.20"));
    for (record, expected) in [
        ("2026-02-29,10", "تاريخ غير صالح"),
        ("2026-02-01,2.345", "مبلغ غير صالح"),
        ("\"2026-02-01,10", "حقل مقتبس غير مغلق"),
        ("2026-02-01,10,4", "عمودين فقط"),
    ] {
        let input = format!("التاريخ,المبلغ\n{record}\n");
        let error = net.capture(&input).unwrap_err();
        assert!(error.contains("السطر 2") && error.contains(expected), "{error}");
    }
}

#[test]
fn logic_command_runs_the_burhan_inference_demo() {
    let actual = success(&["logic"], "");
    assert!(actual.starts_with("برهان — محرك المنطق والاستدلال\n"));
    assert!(actual.contains("├─ الخطوة 1: القياس الاقتراني الشرطي\n"));
    assert!(actual.contains("└─ الخطوة 3: القياس الاستثنائي بإثبات المقدم\n"));
    assert!(actual.ends_with(
        "الحكم النهائي: استدلال ناجح\nالخلاصة: إذا كان هطول المطر فإن انتفاع النبات؛ ابتلال الأرض متحقق؛ انتفاع النبات متحقق\n\n"
    ));
}

#[test]
fn embedded_standard_library_works_without_a_repository_or_local_modules() {
    let source = r#"استورد "برهان/مال"
استورد "برهان/نصوص" # تبعية مستوردة سلفًا
استورد "برهان/جداول"
اطبع_سطر اعرض_مبلغ(اقرأ_مبلغ("-١٢٫٣"))
اطبع_سطر اقرأ_مبلغ("") == لاشيء
اطبع_سطر اقرأ_سجل_جدول("\"أ،ب\",ج", 1)[0]
اطبع_سطر استبدل_النص("سس", "س", "أ") == بدل("سس", "س", "أ")
اطبع_سطر استبدل_النص("س", "", "-") == بدل("س", "", "-")
اطبع_سطر استبدل_النص("", "", "-") == بدل("", "", "-")
"#;
    let expected = "-12.30\nحق\nأ،ب\nحق\nحق\nحق\n";
    assert_eq!(run(source, ""), expected);

    let dir = scratch("stdlib");
    let entry = dir.join("program.burhan");
    let package = dir.join("program.brh");
    fs::write(&entry, source).unwrap();
    assert_eq!(success(&["run", entry.to_str().unwrap()], ""), expected);
    success(&["compile", entry.to_str().unwrap(), package.to_str().unwrap()], "");
    fs::remove_file(&entry).unwrap();
    assert_eq!(success(&["exec", package.to_str().unwrap()], ""), expected);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn embedded_standard_library_rejects_unknown_and_late_imports() {
    let dir = scratch("stdlib-errors");
    let entry = dir.join("program.burhan");
    fs::create_dir(dir.join("برهان")).unwrap();
    fs::write(dir.join("برهان/خارج.burhan"), "اطبع 42").unwrap();
    for (source, needle) in [
        ("استورد \"برهان/خارج.burhan\"\n", "وحدة مضمّنة غير معروفة"),
        ("اطبع 1\nاستورد \"برهان/نصوص\"\n", "بداية الملف"),
    ] {
        let error = app::compile(source).unwrap_err();
        assert!(error.contains(needle), "{error}");
        fs::write(&entry, source).unwrap();
        let out = cli(&["check", entry.to_str().unwrap()], "");
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains(needle), "{out:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pinned_standard_library_release_matches_its_compatibility_fixture() {
    let source = include_str!("../stdlib/compatibility.burhan");
    let expected = "12.55\nلغة/برهان\nس،ص\nسقراط هو فان\n";
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/stdlib/compatibility.burhan");
    assert_eq!(run(source, ""), expected);
    assert_eq!(success(&["run", path], ""), expected);

    let dir = scratch("stdlib-version");
    let entry = dir.join("program.burhan");
    for (bad, needle) in [
        (r#"استورد "برهان@99.0.0/مال""#, "لا تطابق النسخة المضمّنة"),
        (r#"استورد "برهان@/مال""#, "صيغة الإصدار"),
        (r#"استورد "برهان@0.1.0/../مال""#, "وحدة مضمّنة غير معروفة"),
    ] {
        let error = app::compile(bad).unwrap_err();
        assert!(error.contains(needle), "{error}");
        fs::write(&entry, bad).unwrap();
        let out = cli(&["check", entry.to_str().unwrap()], "");
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains(needle), "{out:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("burhan-{}-{name}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn compiled_ledger_survives_restart_and_rolls_back_on_failure() {
    let dir = scratch("ledger");
    let file = dir.join("app.brh");
    let package = file.to_str().unwrap();
    let disk = dir.join("store.bfs");
    let image = disk.to_str().unwrap();
    success(&["compile", "examples/programs/ledger.burhan", package], "");
    let args = ["exec", package, "--disk", image];
    assert!(success(&args, "قلم\n12\n").contains("رصيد قلم = 12"));
    assert!(success(&args, "قلم\n-3\n").contains("رصيد قلم = 9"));
    let saved = fs::read(&disk).unwrap();
    assert!(!cli(&args, "قلم\n4\n!!\n").status.success());
    assert_eq!(fs::read(&disk).unwrap(), saved);
    fs::write(&disk, b"foreign").unwrap();
    assert!(!cli(&args, "").status.success());
    assert_eq!(fs::read(&disk).unwrap(), b"foreign");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn modules_reports_and_bad_imports() {
    let grades = success(
        &["run", "examples/programs/grades.burhan"],
        "عمر،٨٥\nمها,40\nهدى,١٠١\n",
    );
    assert!(grades.contains("درجة غير صالحة"));
    assert!(grades.ends_with("المتوسط 62.5 والوسيط 62.5\n"));
    let dir = scratch("modules");
    let main = dir.join("main.burhan");
    let module = dir.join("lib.burhan");
    let args = ["run", main.to_str().unwrap()];
    fs::write(
        &main,
        "استورد \"lib.burhan\"\nاستورد \"lib.burhan\"\nاطبع د()",
    )
    .unwrap();
    fs::write(&module, "دالة د()\nأرجع ٣\nنهاية").unwrap();
    assert_eq!(success(&args, ""), "3");
    fs::write(&module, "استورد \"main.burhan\"").unwrap();
    assert!(!cli(&args, "").status.success());
    fs::write(&module, "دالة د()\nأرجع 1 / 0\nنهاية").unwrap();
    assert!(String::from_utf8(cli(&args, "").stderr)
        .unwrap()
        .contains("lib.burhan:2"));
    fs::create_dir(dir.join("sub")).unwrap();
    let child = dir.join("sub/child.burhan");
    fs::write(&child, "استورد \"../lib.burhan\"").unwrap();
    assert!(!cli(&["check", child.to_str().unwrap()], "")
        .status
        .success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn three_application_generations_and_independent_probe() {
    assert!(app::verify().unwrap() > 0)
}

#[test]
fn execution_limits_report_errors_and_isolate_the_next_run() {
    let loop_program = app::compile("طالما حق\nنهاية").unwrap();
    assert!(loop_program
        .capture("")
        .unwrap_err()
        .contains("خطوات التنفيذ"));
    let growing = app::compile("اجعل س = \"ن\"\nطالما حق\nاجعل س = س + س\nنهاية").unwrap();
    assert!(growing.capture("").unwrap_err().contains("ميزانية"));
    assert_eq!(run("اطبع ٦ * ٧", ""), "42");
}

#[test]
fn docs_quick_start_works_as_published() {
    let example = include_str!("../docs/APPLICATIONS.md")
        .split_once("```text\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    assert_eq!(run(example, "١٠\n٢٠\n١٢\n"), "المجموع 42\n");
    assert_eq!(run(example, "5\nلا\n-2\n\n6"), "أدخل عددا\nالمجموع 3\n");
}

#[test]
fn na7w_repair_terminal_confirms_once_and_keeps_session_choices() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/na7w.burhan");
    let out = success(
        &["run", path],
        "حوار\nاكتوب مرحبا\nنعم\nاسمي أحمد\n1\nما هو الاسم؟\nنعم\n",
    );
    let parts = out.lines().map(str::trim).collect::<Vec<_>>();
    let repair = parts.iter().position(|p| p.contains("لم أفهم «اكتوب»")).unwrap();
    let print = parts.iter().position(|p| *p == "مرحبا").unwrap();
    let name = parts.iter().position(|p| p.contains("المتغير «اسم»")).unwrap();
    let set = parts.iter().position(|p| *p == "تم.").unwrap();
    let read = parts.iter().position(|p| *p == "أحمد").unwrap();
    assert!(repair < print && print < name && name < set && set < read, "{out}");
}

#[test]
fn na7w_repair_terminal_declines_without_writing_or_printing() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/apps/na7w.burhan");
    let out = success(&["run", path], "حوار\nاكتوب مرحبا\nلا\nلا\nلا\n");
    assert!(!out.lines().any(|line| line.trim() == "مرحبا"), "{out}");
    assert_eq!(
        out.lines().filter(|line| line.trim() == "اعتذر لم أفهم طلبك. يمكنك التواصل مع الدعم").count(),
        1,
        "{out}"
    );
}

#[test]
fn marsad_profiles_a_real_arabic_csv_with_local_modules() {
    let sample = include_str!("../examples/data/marsad.csv");
    let expected = include_str!("../examples/data/marsad.expected.txt");
    let output = cli(&["run", "apps/marsad.burhan"], sample);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(std::str::from_utf8(&output.stdout).unwrap(), expected);
}

#[test]
fn kashaf_searches_arabic_corpus_from_x86_cli() {
    let sample = include_str!("../examples/data/kashaf.txt");
    let expected = include_str!("../examples/data/kashaf.expected.txt");
    assert_eq!(success(&["run", "apps/kashaf.burhan"], sample), expected);
}
