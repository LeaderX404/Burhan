//! نقطة تشغيل مترجم وآلة برهان الافتراضية.
//!
//! مسار التنفيذ:
//! Lexer -> Parser -> Semantic Analyzer -> IR Generator -> Runtime.

mod compiler;

use compiler::codegen::generate_ir;
use compiler::ir::IRInstruction;
use compiler::lexer::tokenize;
use compiler::morphology::derive_word;
use compiler::parser::Parser;
use compiler::semantic::analyze;

/// تنفيذ تعليمات برهان الجذرية على مكدس قيم بسيط.
///
/// جذر الأمر المحمّل بواسطة LoadRoot يحدد العملية الحالية.
/// يدعم النموذج الأولي الأمر «طبع»؛ وتُضاف معالجات الأوامر الأخرى لاحقاً.
fn execute(instructions: &[IRInstruction]) -> Result<Vec<String>, String> {
    let mut stack: Vec<String> = Vec::new();
    let mut active_verb_root: Option<Vec<char>> = None;
    let mut printed_values = Vec::new();
    let mut instruction_pointer = 0;

    while instruction_pointer < instructions.len() {
        match &instructions[instruction_pointer] {
            IRInstruction::LoadRoot(root) => {
                if root.len() != 3 {
                    return Err("خطأ وقت التشغيل: جذر الأمر يجب أن يكون ثلاثياً.".to_owned());
                }
                active_verb_root = Some(root.clone());
            }

            IRInstruction::DeriveWord(root, pattern) => {
                if active_verb_root.is_none() {
                    return Err(
                        "خطأ وقت التشغيل: يجب تحميل جذر الأمر قبل الاشتقاق.".to_owned()
                    );
                }

                let word = derive_word(root, pattern);
                if word.starts_with("خطأ اشتقاق:") {
                    return Err(word);
                }

                stack.push(word);
            }

            IRInstruction::LoadInt(value) => {
                stack.push(value.to_string());
            }

            IRInstruction::Print => {
                let command_root = active_verb_root.as_deref().ok_or_else(|| {
                    "خطأ وقت التشغيل: لا يوجد أمر نشط لتنفيذ الطباعة.".to_owned()
                })?;

                if command_root != &['ط', 'ب', 'ع'][..] {
                    return Err(
                        "خطأ وقت التشغيل: جذر الأمر غير مدعوم في هذا الإصدار.".to_owned()
                    );
                }

                let value = stack.pop().ok_or_else(|| {
                    "خطأ وقت التشغيل: لا توجد قيمة في المكدس للطباعة.".to_owned()
                })?;

                println!("{value}");
                printed_values.push(value);
            }

            IRInstruction::Halt => {
                return Ok(printed_values);
            }
        }

        instruction_pointer += 1;
    }

    Err("خطأ وقت التشغيل: انتهت التعليمات دون الوصول إلى Halt.".to_owned())
}

fn main() {
    let source = "اطبع التحية 10";

    println!("جاري تنفيذ برهان...");

    // المرحلة الأولى: التحليل اللغوي.
    let tokens = tokenize(source);

    // المرحلة الثانية: بناء شجرة AST.
    let mut parser = Parser::new(tokens);
    let ast = match parser.parse() {
        Ok(ast) => ast,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    // المرحلة الثالثة: التحقق الدلالي.
    if let Err(error) = analyze(&ast) {
        eprintln!("{error}");
        std::process::exit(1);
    }

    // المرحلة الرابعة: توليد تعليمات IR الجذرية.
    let instructions = generate_ir(ast);

    // المرحلة الخامسة: تنفيذ التعليمات في آلة برهان الافتراضية.
    if let Err(error) = execute(&instructions) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::execute;
    use crate::compiler::codegen::generate_ir;
    use crate::compiler::lexer::tokenize;
    use crate::compiler::parser::Parser;
    use crate::compiler::semantic::analyze;

    #[test]
    fn ينفذ_تعليمات_برهان_ويطبع_النص_والرقم() {
        let tokens = tokenize("اطبع التحية 10");
        let mut parser = Parser::new(tokens);
        let ast = parser.parse().expect("يجب نجاح التحليل النحوي");
        analyze(&ast).expect("يجب نجاح التحليل الدلالي");

        let instructions = generate_ir(ast);
        let output = execute(&instructions).expect("يجب نجاح تنفيذ الآلة الافتراضية");

        assert_eq!(output, vec!["التحية".to_owned(), "10".to_owned()]);
    }
}
