//! نقطة تشغيل محرك برهان والمُجمّع العربي وبناء ELF64 متعدد المقاطع.

mod compiler;

use compiler::athar::ProofStatus;
use compiler::elf_builder::build_elf_with_bss;
use compiler::iraab::IraabState;
use compiler::mantiq::istidlal;
use compiler::mujammi::{compile_program, translate_to_asm};
use compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

const FUNCTION_PROGRAM: &str = r#"دالة_تحية:
اطبع "مرحباً من داخل الدالة!"
ارجع
علامة_البداية:
اجعل مرجع = "سلسلة"
احمل مرجع في المسجل_الأول
اطبع "بداية البرنامج."
نادِ دالة_تحية
اطبع "انتهى البرنامج.""#;

const COUNTDOWN_PROGRAM: &str = r#"احمل ٣ في المسجل_الثاني
علامة_الحلقة:
اطبع "مرحباً"
اطرح ١ من المسجل_الثاني
قارن المسجل_الثاني بـ ٠
إذا كان أكبر اقفز إلى علامة_الحلقة"#;

fn main() {
    let mut args = std::env::args().skip(1);

    match args.next().as_deref() {
        Some("asm") | Some("assembler") => {
            let supplied_code: Vec<String> = args.collect();
            let arabic_code = if supplied_code.is_empty() {
                FUNCTION_PROGRAM.to_owned()
            } else {
                supplied_code.join(" ")
            };

            run_arabic_assembler(&arabic_code);
        }
        Some("build") => {
            let supplied_code: Vec<String> = args.collect();
            let arabic_code = if supplied_code.is_empty() {
                FUNCTION_PROGRAM.to_owned()
            } else {
                supplied_code.join(" ")
            };

            build_executable(&arabic_code);
        }
        _ => run_logic_engine(),
    }
}

fn run_arabic_assembler(arabic_code: &str) {
    println!("برهان — المُجمّع العربي إلى x86_64");
    println!("\nالكود العربي:\n{arabic_code}");

    let assembly = translate_to_asm(arabic_code);
    println!("\nالناتج الوسيط للعرض فقط:");
    println!("{assembly}");

    if assembly.starts_with("; خطأ في المُجمّع العربي:") {
        std::process::exit(2);
    }
}

/// بناء ELF64 يحوي .text و.بيانات و.bss، دون رابط خارجي.
fn build_executable(arabic_code: &str) {
    println!("برهان — بناء برنامج ELF64 عربي");
    println!("\nالكود العربي:\n{arabic_code}");

    let program = match compile_program(arabic_code) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("فشل بناء البرنامج: {error}");
            std::process::exit(2);
        }
    };

    let code_size = program.code.len();
    let data_size = program.data.len();
    let bss_size = program.bss_size;
    let elf_bytes = build_elf_with_bss(program.code, program.data, bss_size);

    if let Err(error) = std::fs::write("program.elf", &elf_bytes) {
        eprintln!("تعذر كتابة program.elf: {error}");
        std::process::exit(1);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        if let Err(error) = std::fs::set_permissions(
            "program.elf",
            std::fs::Permissions::from_mode(0o755),
        ) {
            eprintln!("تعذر ضبط صلاحيات program.elf: {error}");
            std::process::exit(1);
        }
    }

    println!("حجم مقطع الكود: {} بايت", code_size);
    println!("حجم مقطع البيانات: {} بايت", data_size);
    println!("حجم مقطع .bss: {} بايت", bss_size);
    println!("حجم ملف ELF64: {} بايت", elf_bytes.len());
    println!("تم إنشاء program.elf. شغّله بالأمر: ./program.elf");
}

fn run_logic_engine() {
    println!("برهان — محرك المنطق والاستدلال");
    println!("بناء شجرة القضايا الشرطية...");

    let mut shajara = JidhrGraph::new();

    let rain = shajara.add_node(
        JidhrNode::new(
            "مطر".chars(),
            "هطول المطر",
            IraabState::Marfoo,
        )
        .as_asserted(),
    );

    let wet_ground = shajara.add_node(JidhrNode::new(
        "بلل".chars(),
        "ابتلال الأرض",
        IraabState::Marfoo,
    ));

    let plants_benefit = shajara.add_node(JidhrNode::new(
        "نفع".chars(),
        "انتفاع النبات",
        IraabState::Marfoo,
    ));

    if let Err(error) =
        shajara.add_relation(rain, wet_ground, RelationKind::Conditional)
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    if let Err(error) =
        shajara.add_relation(wet_ground, plants_benefit, RelationKind::Conditional)
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    println!("المقدمة الأولى: إذا هطل المطر ابتلت الأرض.");
    println!("المقدمة الثانية: إذا ابتلت الأرض انتفع النبات.");
    println!("المقدمة المثبتة: هطول المطر متحقق.");
    println!("\nتشغيل محرك الاستدلال...");

    let trace = istidlal(&shajara);
    println!("{trace}");

    if trace.status == ProofStatus::InvalidGraph {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{COUNTDOWN_PROGRAM, FUNCTION_PROGRAM};
    use crate::compiler::mujammi::compile_program;

    #[test]
    fn يبني_برنامج_الدوال_والمؤشرات_ويحفظ_تدفق_التنفيذ() {
        let program = compile_program(FUNCTION_PROGRAM).unwrap();

        assert_eq!(
            program.data,
            [
                "مرحباً من داخل الدالة!",
                "بداية البرنامج.",
                "انتهى البرنامج."
            ].concat().as_bytes()
        );
        assert!(program.variables.contains_key("مرجع"));
        assert!(program.bss_size > 0);
        assert!(program.code.windows(5).any(|bytes| bytes.first() == Some(&0xE8)));
        assert!(program.code.contains(&0xC3));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8D, 0x05]));
    }

    #[test]
    fn يبني_برنامج_العد_التنازلي_بقفزة_خلفية() {
        let program = compile_program(COUNTDOWN_PROGRAM).unwrap();

        assert_eq!(program.data, "مرحباً".as_bytes());

        // Expected loop branch: JG -50, targeting the loop label.
        assert!(program.code.windows(6).any(|bytes| {
            bytes == [0x0F, 0x8F, 0xCE, 0xFF, 0xFF, 0xFF]
        }));
    }
}
