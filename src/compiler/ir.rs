//! تعليمات التمثيل الوسيط الجذري المستقل عن العتاد في برهان.

use super::value::Value;

/// جذر صرفي ممثل بحروفه الأصلية.
pub type Root = Vec<char>;

/// تعريف وزن صرفي؛ يمكن أن يكون مرجعاً إلى السجل الخارجي أو وزناً متعلماً.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub name: String,
    /// بادئة الوزن، وقد تكون فارغة.
    pub prefix: String,
    /// القالب الذي يحتوي على المواقع {1} و{2} و{3}.
    pub template: String,
    /// قواعد التحويل المسموح بها في محرك الاشتقاق.
    pub rules: Vec<String>,
}

impl Pattern {
    /// إنشاء مرجع إلى وزن معروف في سجل الأوزان الخارجي.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            prefix: String::new(),
            template: String::new(),
            rules: Vec::new(),
        }
    }

    /// إنشاء وزن بتعريف مباشر، مناسب للأوزان التي يتعلمها البرنامج.
    pub fn with_definition(
        name: impl Into<String>,
        prefix: impl Into<String>,
        template: impl Into<String>,
        rules: Vec<String>,
    ) -> Self {
        Self {
            name: name.into(),
            prefix: prefix.into(),
            template: template.into(),
            rules,
        }
    }

    /// تحويل تعريف الوزن إلى سجل نصي بسيط قابل للحفظ داخل تعليمة IR.
    pub fn to_registry_payload(&self) -> String {
        format!("{}|{}|{}", self.prefix, self.template, self.rules.join(","))
    }

    /// استعادة تعريف وزن من حمولة تعليمة Ta3leemPattern.
    pub fn from_registry_payload(
        name: impl Into<String>,
        payload: &str,
    ) -> Result<Self, String> {
        let mut fields = payload.splitn(3, '|');
        let prefix = fields.next().unwrap_or("");
        let template = fields.next().unwrap_or("");
        let rules_field = fields.next().unwrap_or("");

        if template.is_empty() {
            return Err("خطأ تعليم: قالب الوزن فارغ.".to_owned());
        }

        let rules = if rules_field.is_empty() {
            Vec::new()
        } else {
            rules_field.split(',').map(str::to_owned).collect()
        };

        Ok(Self::with_definition(name, prefix, template, rules))
    }
}

/// تعليمات الآلة الافتراضية الجذرية لبرهان.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IRInstruction {
    /// تحميل جذر إلى مكدس الآلة.
    LoadRoot(Vec<char>),

    /// اشتقاق كلمة من جذر صرفي ومعرّف وزن.
    DeriveWord(Root, Pattern),

    /// إنشاء حالة تراكب افتراضية ودفعها إلى المكدس.
    Qubit(Vec<Value>),

    /// طلب تحوير تعليمة محددة؛ تُرفض خارج الصندوق المعزول.
    Mutate(usize),

    /// تحميل عدد صحيح.
    LoadInt(i32),

    /// طباعة أعلى قيمة في المكدس واستهلاكها.
    Print,

    /// تعريف متغير في النطاق الحالي.
    Tareef(String, Value),

    /// استدعاء متغير ووضع قيمته على المكدس.
    Iskhaas(String),

    /// تحديث أقرب تعريف ظاهر لمتغير.
    Tahdeeth(String, Value),

    /// تعليم الآلة وزناً جديداً: الاسم ثم حمولة تعريفه.
    Ta3leemPattern(String, String),

    /// إيقاف التنفيذ.
    Halt,
}

#[cfg(test)]
mod tests {
    use super::{IRInstruction, Pattern};
    use crate::compiler::value::Value;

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

    #[test]
    fn يحمل_تعليم_الوزن_تعريفاً_قابلاً_للاستعادة() {
        let pattern = Pattern::with_definition(
            "مفعول",
            "",
            "م{1}{2}و{3}",
            Vec::new(),
        );
        let restored = Pattern::from_registry_payload(
            "مفعول",
            &pattern.to_registry_payload(),
        )
        .unwrap();

        assert_eq!(restored, pattern);
    }

    #[test]
    fn تتضمن_تعليمات_الذاكرة_قيماً_موحدة() {
        let instruction = IRInstruction::Tareef(
            "العدد".to_owned(),
            Value::Raqm(12),
        );
        assert_eq!(
            instruction,
            IRInstruction::Tareef("العدد".to_owned(), Value::Raqm(12))
        );
    }
}
