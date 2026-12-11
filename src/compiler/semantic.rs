//! المحلل الدلالي للغة برهان.
//!
//! يتحقق من سلامة بنية AST وصحة العلاقات بين العقد قبل توليد IR.

use super::parser::ASTNode;

/// الحد الأعلى للقيمة العددية التي يقبلها مترجم برهان في الإصدار الأول.
pub const MAX_INTEGER_VALUE: i32 = 1_000_000;

/// تحليل AST دلالياً.
///
/// لا يُجري هذا الفحص أي افتراض متعلق بمعمارية المعالج.
pub fn analyze(ast: &ASTNode) -> Result<(), String> {
    match ast {
        ASTNode::ProgramNode { command, number } => {
            validate_command(command)?;
            validate_number(number)
        }
        ASTNode::AmrNode { .. } => {
            Err("خطأ دلالي: يجب أن يكون فعل الأمر داخل عقدة برنامج.".to_owned())
        }
        ASTNode::MafoolNode { .. } => {
            Err("خطأ دلالي: المفعول به لا يمكن أن يكون برنامجاً مستقلاً.".to_owned())
        }
        ASTNode::RaqmNode { .. } => {
            Err("خطأ دلالي: الرقم لا يمكن أن يكون برنامجاً مستقلاً.".to_owned())
        }
    }
}

fn validate_command(node: &ASTNode) -> Result<(), String> {
    match node {
        ASTNode::AmrNode { root, target } => {
            if root.trim().is_empty() {
                return Err("خطأ دلالي: جذر فعل الأمر فارغ.".to_owned());
            }

            match target.as_ref() {
                ASTNode::MafoolNode { root, value } => {
                    if root.trim().is_empty() {
                        return Err("خطأ دلالي: تعذر تحديد جذر المفعول به.".to_owned());
                    }

                    if !value.starts_with("ال") || value.chars().count() <= 2 {
                        return Err(
                            "خطأ دلالي: المفعول به يجب أن يكون اسماً معرّفاً وصالحاً."
                                .to_owned(),
                        );
                    }

                    Ok(())
                }
                _ => Err(
                    "خطأ دلالي: فعل الأمر يحتاج إلى مفعول به من نوع Mafool.".to_owned(),
                ),
            }
        }
        _ => Err("خطأ دلالي: الموضع الأول يجب أن يحتوي على فعل أمر.".to_owned()),
    }
}

fn validate_number(node: &ASTNode) -> Result<(), String> {
    match node {
        ASTNode::RaqmNode { value } if *value < 0 => {
            Err("خطأ دلالي: لا يُسمح بقيمة عددية سالبة هنا.".to_owned())
        }
        ASTNode::RaqmNode { value } if *value > MAX_INTEGER_VALUE => Err(format!(
            "خطأ دلالي: الرقم يتجاوز الحد الأعلى المسموح ({MAX_INTEGER_VALUE})."
        )),
        ASTNode::RaqmNode { .. } => Ok(()),
        _ => Err("خطأ دلالي: يجب أن تنتهي الجملة بعقدة رقمية.".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{analyze, MAX_INTEGER_VALUE};
    use crate::compiler::lexer::{attach_aether_signature, tokenize};
    use crate::compiler::parser::{ASTNode, Parser};

    fn parse_source(source: &str) -> ASTNode {
        let signed = attach_aether_signature(source);
        let tokens = tokenize(&signed).expect("بصمة الأثير صحيحة");
        Parser::new(tokens)
            .parse()
            .expect("يجب أن ينجح التحليل النحوي في هذا الاختبار")
    }

    #[test]
    fn يقبل_الشجرة_الصحيحة() {
        let ast = parse_source("اطبع التحية 10");
        assert_eq!(analyze(&ast), Ok(()));
    }

    #[test]
    fn يرفض_رقماً_يتجاوز_الحد() {
        let ast = ASTNode::ProgramNode {
            command: Box::new(ASTNode::AmrNode {
                root: "طبع".to_owned(),
                target: Box::new(ASTNode::MafoolNode {
                    root: "حيي".to_owned(),
                    value: "التحية".to_owned(),
                }),
            }),
            number: Box::new(ASTNode::RaqmNode {
                value: MAX_INTEGER_VALUE + 1,
            }),
        };

        let error = analyze(&ast).expect_err("يجب رفض الرقم المتجاوز");
        assert!(error.contains("يتجاوز الحد الأعلى"));
    }

    #[test]
    fn يرفض_فعل_الأمر_دون_مفعول() {
        let ast = ASTNode::ProgramNode {
            command: Box::new(ASTNode::AmrNode {
                root: "طبع".to_owned(),
                target: Box::new(ASTNode::RaqmNode { value: 10 }),
            }),
            number: Box::new(ASTNode::RaqmNode { value: 10 }),
        };

        let error = analyze(&ast).expect_err("يجب رفض نوع المفعول الخاطئ");
        assert!(error.contains("يحتاج إلى مفعول به"));
    }
}
