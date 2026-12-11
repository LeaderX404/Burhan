//! نقطة تشغيل مترجم وآلة برهان الافتراضية.

mod compiler;

use compiler::codegen::generate_ir;
use compiler::lexer::tokenize;
use compiler::parser::Parser;
use compiler::semantic::analyze;
use compiler::vm::{ExecutionContext, Register, VirtualMachine};

fn run_in_register(
    instructions: &[compiler::ir::IRInstruction],
    register: Register,
    register_name: &str,
) -> Result<(), String> {
    println!("\n--- السياق: {register_name} ---");

    let context = ExecutionContext::new(register);
    let mut vm = VirtualMachine::new(context);
    let output = vm.run(instructions)?;

    for value in output {
        println!("{value}");
    }

    Ok(())
}

fn main() {
    let source = "اطبع التحية 10";
    println!("جاري تنفيذ برهان...");

    // تحويل النص العربي إلى رموز.
    let tokens = tokenize(source);

    // بناء شجرة AST.
    let mut parser = Parser::new(tokens);
    let ast = match parser.parse() {
        Ok(ast) => ast,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    // التحقق الدلالي قبل توليد تعليمات الآلة الافتراضية.
    if let Err(error) = analyze(&ast) {
        eprintln!("{error}");
        std::process::exit(1);
    }

    // توليد برنامج IR واحد، ثم تنفيذه في سياقين لغويين مختلفين.
    let instructions = generate_ir(ast);

    if let Err(error) = run_in_register(&instructions, Register::Fusha, "فصحى") {
        eprintln!("{error}");
        std::process::exit(1);
    }

    if let Err(error) = run_in_register(&instructions, Register::Amiya, "عامية") {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
