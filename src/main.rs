//! نقطة تشغيل مترجم برهان.

mod compiler;

use compiler::lexer::tokenize;
use compiler::parser::Parser;

fn main() {
    let source = "اطبع التحية 10";

    println!("النص المصدر: {source}");

    let tokens = tokenize(source);
    let mut parser = Parser::new(tokens);

    match parser.parse() {
        Ok(ast) => {
            println!("شجرة البنية المجردة (AST):");
            println!("{ast:#?}");
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
