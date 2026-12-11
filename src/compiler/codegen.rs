//! مولّد التمثيل الوسيط من شجرة AST.

use super::ir::IRInstruction;
use super::parser::ASTNode;

/// تحويل AST صالح دلالياً إلى تعليمات آلة برهان الافتراضية.
///
/// عند تنفيذ الأمر "اطبع التحية 10" تكون التعليمات:
/// تحميل النص، طباعته، تحميل الرقم، طباعته، ثم إيقاف التنفيذ.
///
/// يفترض هذا المولّد أن semantic::analyze قد نجح قبل استدعائه.
/// عند تلقي شجرة غير مطابقة للبنية المدعومة، يعيد Halt كإجراء آمن.
pub fn generate_ir(ast: ASTNode) -> Vec<IRInstruction> {
    let mut instructions = Vec::new();

    let (command, number) = match ast {
        ASTNode::ProgramNode { command, number } => (*command, *number),
        _ => return vec![IRInstruction::Halt],
    };

    let target_value = match command {
        ASTNode::AmrNode { target, .. } => match *target {
            ASTNode::MafoolNode { value, .. } => value,
            _ => return vec![IRInstruction::Halt],
        },
        _ => return vec![IRInstruction::Halt],
    };

    let number_value = match number {
        ASTNode::RaqmNode { value } => value,
        _ => return vec![IRInstruction::Halt],
    };

    instructions.push(IRInstruction::LoadString(target_value));
    instructions.push(IRInstruction::Print);
    instructions.push(IRInstruction::LoadInt(number_value));
    instructions.push(IRInstruction::Print);
    instructions.push(IRInstruction::Halt);

    instructions
}

#[cfg(test)]
mod tests {
    use super::generate_ir;
    use crate::compiler::ir::IRInstruction;
    use crate::compiler::lexer::tokenize;
    use crate::compiler::parser::Parser;
    use crate::compiler::semantic::analyze;

    #[test]
    fn يولد_تعليمات_اطبع_التحية_10() {
        let tokens = tokenize("اطبع التحية 10");
        let mut parser = Parser::new(tokens);
        let ast = parser.parse().expect("يجب أن ينجح التحليل النحوي");
        analyze(&ast).expect("يجب أن تنجح المراجعة الدلالية");

        let instructions = generate_ir(ast);

        assert_eq!(
            instructions,
            vec![
                IRInstruction::LoadString("التحية".to_owned()),
                IRInstruction::Print,
                IRInstruction::LoadInt(10),
                IRInstruction::Print,
                IRInstruction::Halt,
            ]
        );
    }
}
