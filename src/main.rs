//! نقطة تشغيل محرك برهان والمُجمّع العربي وبناء ملفات ELF64.

mod compiler;

use compiler::athar::ProofStatus;
use compiler::elf_builder::build_elf;
use compiler::iraab::IraabState;
use compiler::mantiq::istidlal;
use compiler::mujammi::{translate_to_asm, translate_to_bytes};
use compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

fn main() {
    let mut args = std::env::args().skip(1);

    match args.next().as_deref() {
        Some("asm") | Some("assembler") => {
            let supplied_code: Vec<String> = args.collect();
            let arabic_code = if supplied_code.is_empty() {
                "احمل 10 في المسجل_الأول".to_owned()
            } else {
                supplied_code.join(" ")
            };

            run_arabic_assembler(&arabic_code);
        }
        Some("build") => {
            let supplied_code: Vec<String> = args.collect();
            let arabic_code = if supplied_code.is_empty() {
                "احمل 5 في المسجل_الأول".to_owned()
            } else {
                supplied_code.join(" ")
            };

            build_binary(&arabic_code);
        }
        _ => run_logic_engine(),
    }
}

fn run_arabic_assembler(arabic_code: &str) {
    println!("برهان — المُجمّع العربي إلى x86_64");
    println!("الأمر العربي: {arabic_code}");

    let assembly = translate_to_asm(arabic_code);
    println!("\nالناتج بصياغة Intel:");
    println!("{assembly}");

    if assembly.starts_with("; خطأ في المُجمّع العربي:") {
        std::process::exit(2);
    }
}

/// يبني ELF64 ويضيف مسار خروج Linux لضمان انتهاء المثال البسيط بصورة سليمة.
/// الملف الناتج لا يُشغّل تلقائياً.
fn build_binary(arabic_code: &str) {
    println!("برهان — بناء ملف ELF64 من الأوامر العربية");
    println!("الكود العربي: {arabic_code}");

    let mut code_bytes = match translate_to_bytes(arabic_code) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("فشل البناء: {error}");
            std::process::exit(2);
        }
    };

    // Linux x86_64 exit(0): mov eax, 60; xor edi, edi; syscall.
    // This is a tiny runtime epilogue so the sample does not fall through
    // beyond the last user instruction when it reaches the end of the code.
    code_bytes.extend_from_slice(&[
        0xB8, 0x3C, 0x00, 0x00, 0x00,
        0x31, 0xFF,
        0x0F, 0x05,
    ]);

    let elf_bytes = build_elf(code_bytes);

    if let Err(error) = std::fs::write("program.elf", &elf_bytes) {
        eprintln!("تعذر كتابة program.elf: {error}");
        std::process::exit(1);
    }

    // Mark the ELF executable on Unix-like systems.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let permissions = std::fs::Permissions::from_mode(0o755);
        if let Err(error) = std::fs::set_permissions("program.elf", permissions) {
            eprintln!("تعذر ضبط صلاحيات program.elf: {error}");
            std::process::exit(1);
        }
    }

    println!("حجم الملف: {} بايت", elf_bytes.len());
    println!("تم إنشاء ملف program.elf كملف تنفيذي عربي");
}

fn run_logic_engine() {
    println!("برهان — محرك المنطق والاستدلال");
    println!("بناء شجرة القضايا الشرطية...");

    let mut shajara = JidhrGraph::new();

    // Premise 1: rainfall is given as an established proposition.
    let rain = shajara.add_node(
        JidhrNode::new(
            "مطر".chars(),
            "هطول المطر",
            IraabState::Marfoo,
        )
        .as_asserted(),
    );

    // Premise 2: if rain falls, the ground becomes wet.
    let wet_ground = shajara.add_node(JidhrNode::new(
        "بلل".chars(),
        "ابتلال الأرض",
        IraabState::Marfoo,
    ));

    // Premise 3: if the ground is wet, plants benefit.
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
