//! نقطة تشغيل مترجم برهان.
//!
//! مسار الترجمة مستقل عن العتاد:
//! Lexer -> Parser -> Semantic Analyzer -> IR Generator.

mod compiler;

use compiler::codegen::generate_ir;
use compiler::ir::IRInstruction;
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

    // المرحلة الثالثة: التحقق من المعنى وصحة أنواع العقد.
    if let Err(error) = analyze(&ast) {
        eprintln!("{error}");
        std::process::exit(1);
    }

    // المرحلة الرابعة: توليد التمثيل الوسيط المستقل عن المعالج.
    let instructions = generate_ir(ast);

    println!("تعليمات برهان الوسيطة (IR):");
    for (index, instruction) in instructions.iter().enumerate() {
        println!("{:02}: {:?}", index + 1, instruction);
    }

    // إبقاء النوع ظاهراً في واجهة main وإظهار نهاية البرنامج بوضوح.
    if instructions.last() != Some(&IRInstruction::Halt) {
        eprintln!("خطأ داخلي: لم ينتهِ التمثيل الوسيط بتعليمة Halt.");
        std::process::exit(1);
    }
}
