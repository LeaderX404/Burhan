use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("burhan-stdlib-{}-{id}", std::process::id()));
        fs::create_dir_all(path.join("lib")).unwrap();
        Self(path)
    }

    fn source(&self, module: &str, lines: &str) -> PathBuf {
        let relative = format!("lib/{module}.burhan");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(&relative),
            self.0.join(&relative),
        )
        .unwrap();
        let program = self.0.join("probe.burhan");
        fs::write(&program, format!("استورد \"{relative}\"\n{lines}\n")).unwrap();
        program
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(program: &Path, disk: Option<&Path>) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_burhan_logic_engine"));
    command.arg("run").arg(program);
    if let Some(disk) = disk {
        command.arg("--disk").arg(disk);
    }
    let Output { status, stdout, stderr } = command.output().unwrap();
    assert!(status.success(), "{}", String::from_utf8_lossy(&stderr));
    String::from_utf8(stdout).unwrap()
}

#[test]
fn arabic_text_uses_unicode_character_indices() {
    let fixture = Fixture::new();
    let program = fixture.source(
        "نصوص",
        r#"اطبع_سطر طول_نص("قم🌙ر")
اطبع_سطر اقتطع("قم🌙ر"، 1، 3)
اطبع_سطر ابحث("قم🌙ر"، "🌙ر")، "/"، ابحث("قم🌙ر"، "ط")، "/"، ابحث("قمر"، "")
اطبع_سطر استبدل("نعم نعم"، "نعم"، "حق")
اطبع_سطر ادمج(اقسم("أ،ب"، "،")، "/")
اطبع_سطر أزل_فراغات("  كلمة\t ")
اطبع_سطر ابدأ_بـ("قمر"، "ق")، "/"، انته_بـ("قمر"، "مر")، "/"، انته_بـ("قمر"، "كتاب")"#,
    );
    assert_eq!(run(&program, None), "4\nم🌙\n2/-1/0\nحق حق\nأ/ب\nكلمة\nحق/حق/باطل\n");
}

#[test]
fn arabic_lists_copy_reverse_sort_and_pop() {
    let fixture = Fixture::new();
    let program = fixture.source(
        "قوائم",
        r#"اجعل أصل = [3، 1، 2]
اجعل نسخة = انسخ(أصل)
أضف(نسخة، 9)
اطبع_سطر طول(أصل)، "/"، طول(نسخة)، "/"، يحتوي(نسخة، 9)
اطبع_سطر احذف_آخر(نسخة)، "/"، احذف_آخر([])
اطبع_سطر رتب_تصاعدي(أصل)
اطبع_سطر اعكس(أصل)
اطبع_سطر أصل"#,
    );
    assert_eq!(run(&program, None), "3/4/حق\n9/لاشيء\n[1، 2، 3]\n[2، 1، 3]\n[3، 1، 2]\n");
}

#[test]
fn arabic_dictionary_values_follow_keys_and_distinguish_nil() {
    let fixture = Fixture::new();
    let program = fixture.source(
        "قواميس",
        r#"اجعل دفتر = {"ب": 2، "أ": لاشيء}
اطبع_سطر صل(مفاتيح(دفتر)، "/")
اطبع_سطر قيم(دفتر)
اطبع_سطر يحتوي_مفتاح(دفتر، "أ")، "/"، يحتوي_مفتاح(دفتر، "غ")
اطبع_سطر احذف_مفتاح(دفتر، "ب")، "/"، يحتوي_مفتاح(دفتر، "ب")"#,
    );
    assert_eq!(run(&program, None), "أ/ب\n[لاشيء، 2]\nحق/باطل\n2/باطل\n");
}

#[test]
fn arabic_math_includes_power_and_euclidean_factors() {
    let fixture = Fixture::new();
    let program = fixture.source(
        "رياضيات",
        r#"اطبع_سطر جذر_تربيعي(81)، "/"، قوة(2، 10)، "/"، قوة(2، -2)
اطبع_سطر مطلق(-7)، "/"، أدنى(3، 8)، "/"، أقصى(3، 8)
اطبع_سطر قاسم_مشترك(-18، 24)، "/"، مضاعف_مشترك(-6، 8)، "/"، مضاعف_مشترك(0، 8)"#,
    );
    assert_eq!(run(&program, None), "9/1024/0.25\n7/3/8\n6/24/0\n");
}

#[test]
fn arabic_files_round_trip_and_delete_on_real_bfs() {
    let fixture = Fixture::new();
    let disk = fixture.0.join("test.bfs");
    let write = fixture.source(
        "ملفات",
        r#"اطبع_سطر هل_موجود("دفتر")
اكتب_ملف("دفتر"، "عربية")
اكتب_ملف("فارغ"، "")
اطبع_سطر اقرأ_ملف("دفتر")"#,
    );
    assert_eq!(run(&write, Some(&disk)), "باطل\nعربية\n");
    assert!(fs::read(&disk).unwrap().starts_with(b"BurhanAppDisk1\n"));
    let delete = fixture.source(
        "ملفات",
        r#"اطبع_سطر هل_موجود("دفتر")، "/"، اقرأ_ملف("دفتر")
اطبع_سطر هل_موجود("فارغ")، "/"، اقرأ_ملف("فارغ") == ""
اطبع_سطر احذف_ملف("دفتر")، "/"، احذف_ملف("دفتر")
اطبع_سطر هل_موجود("دفتر")"#,
    );
    assert_eq!(run(&delete, Some(&disk)), "حق/عربية\nحق/حق\nحق/باطل\nباطل\n");
    let reopen = fixture.source(
        "ملفات",
        r#"اطبع_سطر هل_موجود("دفتر")، "/"، اقرأ_ملف("دفتر") == لاشيء
اكتب_ملف("دفتر"، "جديد")
اطبع_سطر اقرأ_ملف("دفتر")"#,
    );
    assert_eq!(run(&reopen, Some(&disk)), "باطل/حق\nجديد\n");
}

#[test]
fn arabic_date_time_handles_gregorian_epoch_and_utc_offsets() {
    let fixture = Fixture::new();
    let program = fixture.source(
        "تاريخ_ووقت",
        r#"اطبع_سطر سنة_كبيسة(2000)، "/"، سنة_كبيسة(1900)، "/"، تاريخ_صالح(2024، 2، 29)، "/"، تاريخ_صالح(2023، 2، 29)
اطبع_سطر يوم_السنة(2024، 12، 31)، "/"، رقم_يوم_الأسبوع(1970، 1، 1)
اطبع_سطر أيام_منذ_1970(1970، 1، 1)، "/"، تاريخ_من_أيام_منذ_1970(-1)
اطبع_سطر إلى_طابع_زمني_utc(2000، 1، 1، 0، 0، 0)، "/"، من_طابع_زمني_utc(-1)
اطبع_سطر طبّق_إزاحة_دقائق(2024، 12، 31، 23، 30، 0، 90)
اطبع_سطر نسق_تاريخ_ووقت_utc(2024، 2، 29، 3، 4، 5)
اطبع_سطر أضف_ثواني(2000، 1، 1، 0، 0، 0، 1)، "/"، أضف_ثواني(9999، 12، 31، 23، 59، 59، 1)، "/"، نسق_تاريخ(7، 1، 2)
اطبع_سطر أيام_في_الشهر(2024، 13)، "/"، ثواني_من_منتصف_الليل(24، 0، 0)، "/"، إلى_طابع_زمني_utc(2023، 2، 29، 0، 0، 0)"#,
    );
    assert_eq!(
        run(&program, None),
        "حق/باطل/حق/باطل\n366/3\n0/[1969، 12، 31]\n946684800/[1969، 12، 31، 23، 59، 59]\n[2025، 1، 1، 1، 0، 0]\n2024-02-29T03:04:05Z\n[2000، 1، 1، 0، 0، 1]/لاشيء/0007-01-02\nلاشيء/لاشيء/لاشيء\n"
    );
}
