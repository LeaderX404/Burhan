//! مولّد التمثيل الوسيط الجذري من شجرة AST.
//!
//! يحفظ هذا المولّد الجذور والأوزان، ولا يبني الكلمات النهائية.

use super::ir::{IRInstruction, Pattern, Root};
use super::parser::ASTNode;

/// تحويل AST صالح دلالياً إلى تعليمات آلة برهان الافتراضية.
pub fn generate_ir(ast: ASTNode) -> Vec<IRInstruction> {
    let (command, number) = match ast {
        ASTNode::ProgramNode { command, number } => (*command, *number),
        _ => return vec![IRInstruction::Halt],
    };

    let (command_root, target) = match command {
        ASTNode::AmrNode { root, target } => (root, *target),
        _ => return vec![IRInstruction::Halt],
    };

    let object_root: Root = match target {
        ASTNode::MafoolNode { root, .. } => root.chars().collect(),
        _ => return vec![IRInstruction::Halt],
    };

    let number_value = match number {
        ASTNode::RaqmNode { value } => value,
        _ => return vec![IRInstruction::Halt],
    };

    let command_root: Root = command_root.chars().collect();

    vec![
        // تحميل جذر فعل الأمر بدلاً من تخزين الكلمة كاملة.
        IRInstruction::LoadRoot(command_root),

        // تأجيل بناء المفعول إلى لحظة التنفيذ باستخدام الجذر والوزن.
        IRInstruction::DeriveWord(object_root, Pattern::new("AlTaf3ila")),

        IRInstruction::Print,
        IRInstruction::LoadInt(number_value),
        IRInstruction::Print,
        IRInstruction::Halt,
    ]
}

/// تمويه تعليمات IR بإزاحة الحروف العربية ثلاث خانات.
///
/// تعيد الدالة تمثيلاً نصياً للعرض فقط؛ لا ينبغي تنفيذ Hell IR مباشرة.
/// هذا تمويه توضيحي قابل للعكس وليس خوارزمية تشفير أمنية.
pub fn obfuscate_ir(instructions: &[IRInstruction]) -> Vec<String> {
    instructions
        .iter()
        .map(|instruction| {
            format!("{instruction:?}")
                .chars()
                .map(shift_arabic_char)
                .collect()
        })
        .collect()
}

/// إزاحة الحروف ضمن الأبجدية العربية مع إبقاء بقية الرموز كما هي.
fn shift_arabic_char(ch: char) -> char {
    const ALPHABET: [char; 28] = [
        'ا', 'ب', 'ت', 'ث', 'ج', 'ح', 'خ', 'د', 'ذ', 'ر', 'ز', 'س', 'ش', 'ص',
        'ض', 'ط', 'ظ', 'ع', 'غ', 'ف', 'ق', 'ك', 'ل', 'م', 'ن', 'ه', 'و', 'ي',
    ];

    match ALPHABET.iter().position(|letter| *letter == ch) {
        Some(index) => ALPHABET[(index + 3) % ALPHABET.len()],
        None => ch,
    }
}

#[cfg(test)]
mod tests {
    use super::{generate_ir, obfuscate_ir};
    use crate::compiler::ir::{IRInstruction, Pattern};
    use crate::compiler::lexer::{attach_aether_signature, tokenize};
    use crate::compiler::parser::Parser;
    use crate::compiler::semantic::analyze;

    #[test]
    fn يولد_تعليمات_جذرية_لجملة_برهان() {
        let signed = attach_aether_signature("اطبع التحية 10");
        let tokens = tokenize(&signed).expect("بصمة الأثير صحيحة");
        let mut parser = Parser::new(tokens);
        let ast = parser.parse().expect("يجب أن ينجح التحليل النحوي");
        analyze(&ast).expect("يجب أن تنجح المراجعة الدلالية");

        let instructions = generate_ir(ast);

        assert_eq!(
            instructions,
            vec![
                IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
                IRInstruction::DeriveWord(
                    vec!['ح', 'ي', 'ي'],
                    Pattern::new("AlTaf3ila")
                ),
                IRInstruction::Print,
                IRInstruction::LoadInt(10),
                IRInstruction::Print,
                IRInstruction::Halt,
            ]
        );
    }

    #[test]
    fn ينتج_تمويهاً_مختلفاً_عن_التمثيل_الأصلي() {
        let instructions = vec![
            IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
            IRInstruction::Halt,
        ];

        let hell_ir = obfuscate_ir(&instructions);

        assert_eq!(hell_ir.len(), instructions.len());
        assert_ne!(hell_ir[0], format!("{:?}", instructions[0]));
        assert_eq!(hell_ir[1], "Halt");
    }
}
