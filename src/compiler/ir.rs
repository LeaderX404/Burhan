//! تعليمات التمثيل الوسيط الجذري المستقل عن العتاد في برهان.
//!
//! تحتفظ التعليمات بالجذور ومعرّفات الأوزان، لا بالكلمات النهائية.

/// جذر صرفي ممثل بحروفه الأصلية.
pub type Root = Vec<char>;

/// معرّف وزن صرفي؛ تفاصيل الوزن موجودة في ملف البيانات الخارجي.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub name: String,
}

impl Pattern {
    /// إنشاء مرجع إلى وزن مسجل في ملف الأوزان الخارجي.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// تعليمات الآلة الافتراضية الجذرية لبرهان.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IRInstruction {
    /// تحميل جذر فعل الأمر إلى سياق التنفيذ.
    LoadRoot(Vec<char>),

    /// اشتقاق كلمة من جذر صرفي ومعرّف وزن.
    DeriveWord(Root, Pattern),

    /// تحميل عدد صحيح.
    LoadInt(i32),

    /// طباعة أعلى قيمة في المكدس واستهلاكها.
    Print,

    /// إيقاف التنفيذ.
    Halt,
}

#[cfg(test)]
mod tests {
    use super::{IRInstruction, Pattern};

    #[test]
    fn يخزن_معرف_الوزن_دون_تثبيت_قواعده_في_النواة() {
        let instruction = IRInstruction::DeriveWord(
            vec!['ح', 'ي', 'ي'],
            Pattern::new("AlTaf3ila"),
        );

        assert_eq!(
            instruction,
            IRInstruction::DeriveWord(
                vec!['ح', 'ي', 'ي'],
                Pattern::new("AlTaf3ila")
            )
        );
    }
}
