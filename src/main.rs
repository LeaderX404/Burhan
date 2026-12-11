//! نقطة تشغيل محرك برهان والمُجمّع العربي وبناء البايتات الخام.

mod compiler;

use compiler::athar::ProofStatus;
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

/// يبني ملفاً يحتوي على تعليمات x86_64 خام؛ لا ينفذ الملف الناتج.
fn build_binary(arabic_code: &str) {
    println!("برهان — بناء البايتات الخام من الأوامر العربية");
    println!("الكود العربي: {arabic_code}");

    let bytes = match translate_to_bytes(arabic_code) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("فشل البناء: {error}");
            std::process::exit(2);
        }
    };

    if let Err(error) = std::fs::write("program.bin", &bytes) {
        eprintln!("تعذر كتابة program.bin: {error}");
        std::process::exit(1);
    }

    let hex_bytes = bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");

    println!("البايتات: {hex_bytes}");
    println!("الحجم: {} بايت", bytes.len());
    println!("تم إنشاء ملف program.bin يحتوي على البايتات الخام للكود العربي");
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
