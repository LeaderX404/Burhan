//! المحلل النحوي وبناء شجرة AST للغة برهان.

use super::lexer::{Token, TokenType};

/// شجرة البنية المجردة للبرنامج.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ASTNode {
    /// جذر البرنامج: أمر، ثم القيمة العددية المرافقة له.
    ///
    /// وجود هذه العقدة يسمح بتمثيل الرموز الثلاثة في شجرة واحدة،
    /// مع بقاء عقدة الأمر مرتبطة بالمفعول عبر الحقل target.
    ProgramNode {
        command: Box<ASTNode>,
        number: Box<ASTNode>,
    },

    /// فعل أمر يأخذ مفعولاً به.
    AmrNode {
        root: String,
        target: Box<ASTNode>,
    },

    /// المفعول به.
    MafoolNode {
        root: String,
        /// النص الأصلي للمفعول كما كتبه المستخدم.
        value: String,
    },

    /// قيمة عددية صحيحة.
    RaqmNode {
        value: i32,
    },
}

/// محلل نحوي يحتفظ بالرموز ومؤشر موضع القراءة.
pub struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

impl Parser {
    /// إنشاء محلل من قائمة الرموز التي ينتجها Lexer.
    pub fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            position: 0,
        }
    }

    /// تحليل القاعدة:
    ///
    /// فعل أمر + مفعول به + رقم + نهاية الملف.
    pub fn parse(&mut self) -> Result<ASTNode, String> {
        let command_token = self.take_expected(
            &TokenType::Amr,
            "خطأ نحوي: يجب أن تبدأ الجملة بفعل أمر.",
        )?;

        let command_root = command_token.root.ok_or_else(|| {
            "خطأ نحوي: تعذر تحديد جذر فعل الأمر.".to_owned()
        })?;

        let object_token = self.take_expected(
            &TokenType::Mafool,
            "خطأ نحوي: فعل الأمر يجب أن يتبعه مفعول به معرّف بـ(ال).",
        )?;

        let object_value = object_token.value.clone();
        let object_root = object_token.root.ok_or_else(|| {
            "خطأ نحوي: تعذر استخراج جذر المفعول به.".to_owned()
        })?;

        let number_token = self.take_expected(
            &TokenType::Raqm,
            "خطأ نحوي: يجب أن يأتي رقم بعد المفعول به.",
        )?;

        let number_value = parse_integer(&number_token.value)?;

        self.take_expected(
            &TokenType::EOF,
            "خطأ نحوي: توجد رموز زائدة بعد اكتمال الجملة.",
        )?;

        let object_node = ASTNode::MafoolNode {
            root: object_root,
            value: object_value,
        };
        let command_node = ASTNode::AmrNode {
            root: command_root,
            target: Box::new(object_node),
        };

        Ok(ASTNode::ProgramNode {
            command: Box::new(command_node),
            number: Box::new(ASTNode::RaqmNode {
                value: number_value,
            }),
        })
    }

    /// استهلاك الرمز الحالي إذا طابق النوع المطلوب.
    fn take_expected(
        &mut self,
        expected: &TokenType,
        error_message: &str,
    ) -> Result<Token, String> {
        let token = self.tokens.get(self.position).cloned().ok_or_else(|| {
            format!("{error_message} انتهت قائمة الرموز قبل أوانها.")
        })?;

        if &token.token_type != expected {
            return Err(format!(
                "{error_message} النوع الموجود: {:?}.",
                token.token_type
            ));
        }

        self.position += 1;
        Ok(token)
    }
}

/// تحويل الأرقام اللاتينية والعربية إلى i32.
fn parse_integer(value: &str) -> Result<i32, String> {
    let normalized: String = value
        .chars()
        .map(|ch| match ch {
            '٠'..='٩' => char::from(b'0' + (ch as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (ch as u32 - '۰' as u32) as u8),
            other => other,
        })
        .collect();

    normalized.parse::<i32>().map_err(|_| {
        format!("خطأ: الرقم «{value}» خارج النطاق المدعوم للأعداد الصحيحة.")
    })
}

#[cfg(test)]
mod tests {
    use super::{ASTNode, Parser};
    use crate::compiler::lexer::{attach_aether_signature, tokenize};

    #[test]
    fn يبني_شجرة_اطبع_التحية_10() {
        let signed = attach_aether_signature("اطبع التحية 10");
        let tokens = tokenize(&signed).expect("بصمة الأثير صحيحة");
        let mut parser = Parser::new(tokens);

        let ast = parser.parse().expect("يجب أن تكون الجملة صحيحة");

        let expected = ASTNode::ProgramNode {
            command: Box::new(ASTNode::AmrNode {
                root: "طبع".to_owned(),
                target: Box::new(ASTNode::MafoolNode {
                    root: "حيي".to_owned(),
                    value: "التحية".to_owned(),
                }),
            }),
            number: Box::new(ASTNode::RaqmNode { value: 10 }),
        };

        assert_eq!(ast, expected);
    }

    #[test]
    fn يرفض_غياب_المفعول_به() {
        let signed = attach_aether_signature("اطبع 10");
        let tokens = tokenize(&signed).expect("بصمة الأثير صحيحة");
        let mut parser = Parser::new(tokens);

        let error = parser.parse().expect_err("يجب رفض النحو غير المكتمل");
        assert!(error.contains("مفعول به"));
    }

    #[test]
    fn يقبل_الأرقام_العربية() {
        let signed = attach_aether_signature("اطبع التحية ١٠");
        let tokens = tokenize(&signed).expect("بصمة الأثير صحيحة");
        let mut parser = Parser::new(tokens);

        let ast = parser.parse().expect("يجب قبول الرقم العربي");
        let number_node = match ast {
            ASTNode::ProgramNode { number, .. } => number,
            other => panic!("بنية البرنامج غير متوقعة: {other:?}"),
        };

        assert_eq!(*number_node, ASTNode::RaqmNode { value: 10 });
    }
}
