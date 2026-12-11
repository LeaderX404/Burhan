//! تعليمات التمثيل الوسيط الجذري المستقل عن العتاد في برهان.
//!
//! لا تخزن هذه التعليمات الكلمات النهائية؛ بل تحتفظ بالجذور والأوزان
//! كي تؤجل بناء الكلمة إلى وقت التنفيذ داخل الآلة الافتراضية.

/// تمثيل جذر صرفي على هيئة حروفه الأصلية.
pub type Root = Vec<char>;

/// أوزان الاشتقاق التي تعرفها آلة برهان الافتراضية.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// وزن تَفْعِلَة مع أداة التعريف، مثل «التحية» من الجذر «حيي».
    AlTaf3ila,
}

/// تعليمات الآلة الافتراضية الجذرية لبرهان.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IRInstruction {
    /// تحميل جذر إلى سياق التنفيذ.
    LoadRoot(Vec<char>),

    /// اشتقاق كلمة أثناء التنفيذ من جذر صرفي ووزن محدد.
    DeriveWord(Root, Pattern),

    /// تحميل عدد صحيح.
    LoadInt(i32),

    /// طباعة أعلى قيمة مشتقة أو محمّلة في المكدس.
    Print,

    /// إيقاف التنفيذ.
    Halt,
}

#[cfg(test)]
mod tests {
    use super::{IRInstruction, Pattern};

    #[test]
    fn يمثل_الجذر_والوزن_دون_تخزين_الكلمة() {
        let root = vec!['ح', 'ي', 'ي'];
        let instruction = IRInstruction::DeriveWord(root, Pattern::AlTaf3ila);

        assert_eq!(
            instruction,
            IRInstruction::DeriveWord(
                vec!['ح', 'ي', 'ي'],
                Pattern::AlTaf3ila
            )
        );
    }
}
