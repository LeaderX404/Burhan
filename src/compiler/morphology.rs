//! محرك الاشتقاق الصرفي في برهان.
//!
//! خوارزمية المحرك ثابتة، أما تعريفات الأوزان فتُقرأ من ملف خارجي:
//! patterns/arabic.patterns
//!
//! يمكن إضافة أوزان جديدة بتعديل ملف البيانات دون تعديل هذا المحرك.

const EMBEDDED_PATTERN_DATA: &str = include_str!("../../patterns/arabic.patterns");


/// تعريف وزن صرفي مستقل عن شجرة IR حتى يكون محرك الاشتقاق جزءاً من النواة.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub name: String,
    pub prefix: String,
    pub template: String,
    pub rules: Vec<String>,
}

impl Pattern {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            prefix: String::new(),
            template: String::new(),
            rules: Vec::new(),
        }
    }

    pub fn from_template(name: &str, prefix: &str, template: &str, rules: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            prefix: prefix.to_owned(),
            template: template.to_owned(),
            rules: rules.iter().map(|rule| (*rule).to_owned()).collect(),
        }
    }
}

#[derive(Debug)]
struct PatternDefinition {
    prefix: String,
    template: String,
    rules: Vec<String>,
}

/// اشتقاق كلمة من جذر ثلاثي وفق وزن مسجل.
///
/// تعيد الدالة رسالة خطأ عربية داخل النص إذا كان الجذر أو الوزن غير صالح.
/// يستحسن لمحرك التنفيذ التحقق من البادئة "خطأ اشتقاق:" قبل دفع الناتج للمكدس.
pub fn derive_word(root: &[char], pattern: &Pattern) -> String {
    match derive_word_checked(root, pattern) {
        Ok(word) => word,
        Err(error) => error,
    }
}

/// نسخة داخلية ذات نتيجة صريحة لتسهيل التحقق والاختبار.
pub fn derive_word_checked(root: &[char], pattern: &Pattern) -> Result<String, String> {
    if root.len() != 3 {
        return Err(format!(
            "خطأ اشتقاق: الوزن «{}» يتطلب جذراً ثلاثياً، واستقبل {} أحرف.",
            pattern.name,
            root.len()
        ));
    }

    // إذا احتوى Pattern على تعريف مباشر، فهو وزن متعلم داخل الذاكرة.
    // وإلا نبحث عن الاسم في سجل الأوزان الخارجي.
    let definition = if !pattern.template.is_empty() {
        PatternDefinition {
            prefix: pattern.prefix.clone(),
            template: pattern.template.clone(),
            rules: pattern.rules.clone(),
        }
    } else {
        load_pattern_definition(&pattern.name)?
    };
    let mut stem = definition.template;

    // استبدال مواقع الجذر في قالب الوزن.
    for (index, radical) in root.iter().enumerate() {
        let slot = format!("{{{}}}", index + 1);
        stem = stem.replace(&slot, &radical.to_string());
    }

    // التحقق من عدم بقاء مواقع جذر غير معرفة في القالب.
    if stem.contains("{1}") || stem.contains("{2}") || stem.contains("{3}") {
        return Err(format!(
            "خطأ اشتقاق: قالب الوزن «{}» غير مكتمل.",
            pattern.name
        ));
    }

    // تطبيق القواعد الصوتية/الإملائية المسموح بها لهذا الوزن.
    for rule in &definition.rules {
        match rule.as_str() {
            "collapse_weak_gemination" => {
                stem = collapse_weak_gemination(&stem);
            }
            "" | "-" => {}
            unsupported => {
                return Err(format!(
                    "خطأ اشتقاق: القاعدة «{unsupported}» غير مدعومة في المحرك."
                ));
            }
        }
    }

    Ok(format!("{}{}", definition.prefix, stem))
}

/// قراءة تعريف الوزن من ملف البيانات الموجود بجذر المشروع.
///
/// عند تشغيل الملف من مجلد عمل آخر، يستخدم المحرك نسخة البيانات
/// المضمنة أثناء البناء بوصفها مساراً احتياطياً.
fn load_pattern_definition(name: &str) -> Result<PatternDefinition, String> {
    // سجل الأوزان مضمن في صورة النواة؛ لا يعتمد الاشتقاق على مسار عمل المضيف.
    let source = EMBEDDED_PATTERN_DATA;

    for raw_line in source.lines() {
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let mut fields = line.split('|');
        let pattern_name = fields.next().unwrap_or("").trim();

        if pattern_name != name {
            continue;
        }

        let prefix = fields.next().unwrap_or("").trim();
        let template = fields.next().unwrap_or("").trim();
        let rules_field = fields.next().unwrap_or("").trim();

        if prefix.is_empty() && template.is_empty() {
            return Err(format!(
                "خطأ اشتقاق: تعريف الوزن «{name}» غير مكتمل."
            ));
        }

        let rules = if rules_field.is_empty() || rules_field == "-" {
            Vec::new()
        } else {
            rules_field
                .split(',')
                .map(|rule| rule.trim().to_owned())
                .collect()
        };

        return Ok(PatternDefinition {
            prefix: prefix.to_owned(),
            template: template.to_owned(),
            rules,
        });
    }

    Err(format!(
        "خطأ اشتقاق: الوزن «{name}» غير موجود في ملف الأوزان."
    ))
}

/// دمج التكرار المتجاور لحروف العلة الضعيفة في ناتج هذا الوزن.
///
/// تطبق القاعدة فقط عندما يعلن ملف الوزن عنها.
fn collapse_weak_gemination(word: &str) -> String {
    let mut output = String::new();
    let mut previous = None;

    for ch in word.chars() {
        let is_repeated_weak = previous == Some(ch) && matches!(ch, 'ا' | 'و' | 'ي');

        if !is_repeated_weak {
            output.push(ch);
        }

        previous = Some(ch);
    }

    output
}

#[cfg(test)]
mod tests {
    use super::derive_word;
    use super::Pattern;

    #[test]
    fn يشتق_التحية_من_الجذر_حيي() {
        let word = derive_word(&['ح', 'ي', 'ي'], &Pattern::new("AlTaf3ila"));
        assert_eq!(word, "التحية");
    }

    #[test]
    fn يطبق_الوزن_على_جذر_ثلاثي_آخر() {
        let word = derive_word(&['ك', 'ت', 'ب'], &Pattern::new("AlTaf3ila"));
        assert_eq!(word, "التكتبة");
    }

    #[test]
    fn يرفض_الجذر_غير_الثلاثي() {
        let word = derive_word(&['ح', 'ي'], &Pattern::new("AlTaf3ila"));
        assert!(word.starts_with("خطأ اشتقاق:"));
    }

    #[test]
    fn يرفض_وزناً_غير_مسجل() {
        let word = derive_word(&['ح', 'ي', 'ي'], &Pattern::new("UnknownPattern"));
        assert!(word.starts_with("خطأ اشتقاق:"));
    }

    #[test]
    fn يشتق_صيغة_عامية_مبسطة() {
        let word = derive_word(&['ح', 'ي', 'ي'], &Pattern::new("AlAmiya"));
        assert_eq!(word, "تحية");
    }

    #[test]
    fn يشتق_الصيغة_الرسمية() {
        let word = derive_word(&['ح', 'ي', 'ي'], &Pattern::new("AlRasmi"));
        assert_eq!(word, "الـتحية");
    }
}
