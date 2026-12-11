//! نقطة تشغيل مترجم برهان.
//!
//! مسار الترجمة:
//! Lexer -> Parser -> Semantic Analyzer -> Root-based IR Generator.

mod compiler;

use compiler::codegen::{generate_ir, obfuscate_ir};
use compiler::lexer::tokenize;
use compiler::parser::Parser;
use compiler::semantic::analyze;

fn main() {
    let source = "اطبع التحية 10";

    println!("النص المصدر: {source}");

    // المرحلة الأولى: تحويل النص إلى رموز.
    let tokens = tokenize(source);

    // المرحلة الثانية: بناء شجرة البنية المجردة.
    let mut parser = Parser::new(tokens);
    let ast = match parser.parse() {
        Ok(ast) => ast,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    // المرحلة الثالثة: التحقق الدلالي قبل توليد أي تعليمات.
    if let Err(error) = analyze(&ast) {
        eprintln!("{error}");
        std::process::exit(1);
    }

    // المرحلة الرابعة: توليد التمثيل الوسيط الجذري.
    let debug_ir = generate_ir(ast);

    println!("\n=== Debug IR (الأصلي) ===");
    for (index, instruction) in debug_ir.iter().enumerate() {
        println!("{:02}: {:?}", index + 1, instruction);
    }

    // تمويه نسخة مستقلة للعرض؛ لا نغير التعليمات الأصلية.
    let hell_ir = obfuscate_ir(&debug_ir);

    println!("\n=== Hell IR (المموّه) ===");
    for (index, instruction) in hell_ir.iter().enumerate() {
        println!("{:02}: {}", index + 1, instruction);
    }
}
