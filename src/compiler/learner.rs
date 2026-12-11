//! متعلم الأوزان الصرفية في برهان.
//!
//! يستنتج المتعلم قالباً موضعياً بمطابقة حروف الجذر مع الكلمة الهدف.
//! هذه آلية استقراء أولية، وليست حكماً لغوياً على صحة الكلمة أو وزنها.

use super::ir::Pattern;
use super::morphology::derive_word;

/// استنتاج قالب صرفي من جذر ثلاثي وكلمة معروفة.
///
/// مثال:
/// الجذر «علم» والكلمة «معلوم» ينتجان القالب «م{1}{2}و{3}»
/// واسمه الصرفي المعروف «مفعول».
pub fn learn_pattern(root: &[char], target_word: &str) -> Option<Pattern> {
    if root.len() != 3
        || target_word.is_empty()
        || target_word.chars().any(char::is_whitespace)
    {
        return None;
    }

    let target: Vec<char> = target_word.chars().collect();
    let mut radical_positions = Vec::with_capacity(3);
    let mut search_from = 0;

    // إيجاد مواضع أحرف الجذر بترتيبها داخل الكلمة المستهدفة.
    for radical in root {
        let relative_position = target[search_from..]
            .iter()
            .position(|candidate| candidate == radical)?;

        let absolute_position = search_from + relative_position;
        radical_positions.push(absolute_position);
        search_from = absolute_position + 1;
    }

    // بناء القالب مع إبقاء الحروف الزائدة في مواضعها.
    let mut template = String::new();
    for (index, ch) in target.iter().enumerate() {
        if let Some(radical_index) = radical_positions.iter().position(|pos| *pos == index) {
            template.push_str(&format!("{{{}}}", radical_index + 1));
        } else {
            template.push(*ch);
        }
    }

    // لا نقبل قالباً لم يضع مواقع الجذر الثلاثة مرة واحدة.
    for slot in ["{1}", "{2}", "{3}"] {
        if template.matches(slot).count() != 1 {
            return None;
        }
    }

    let name = identify_common_pattern(&template)
        .unwrap_or_else(|| format!("وزن_متعلم_{}", stable_template_id(&template)));

    let learned = Pattern::with_definition(
        name,
        "",
        template,
        Vec::new(),
    );

    // تحقق إعادة البناء من أن القالب يعيد الكلمة المقدمة نفسها.
    let reconstructed = derive_word(root, &learned);
    if reconstructed == target_word {
        Some(learned)
    } else {
        None
    }
}

/// إعطاء الاسم الصرفي المعروف للقوالب الشائعة.
fn identify_common_pattern(template: &str) -> Option<String> {
    match template {
        "م{1}{2}و{3}" => Some("مفعول".to_owned()),
        "م{1}ا{2}{3}" => Some("فاعل".to_owned()),
        "ت{1}{2}{3}ة" => Some("تفعلة".to_owned()),
        _ => None,
    }
}

/// إنشاء معرّف حتمي للقوالب التي لا يطابقها اسم معروف.
fn stable_template_id(template: &str) -> String {
    let hash = template
        .chars()
        .fold(0_u64, |state, ch| state.wrapping_mul(31).wrapping_add(ch as u64));

    format!("{hash:x}")
}

#[cfg(test)]
mod tests {
    use super::learn_pattern;
    use crate::compiler::morphology::derive_word;

    #[test]
    fn يتعلم_وزن_مفعول_من_علم_ومعلوم() {
        let pattern = learn_pattern(&['ع', 'ل', 'م'], "معلوم")
            .expect("يجب استنتاج وزن مفعول");

        assert_eq!(pattern.name, "مفعول");
        assert_eq!(pattern.template, "م{1}{2}و{3}");

        let generalized = derive_word(&['ك', 'ت', 'ب'], &pattern);
        assert_eq!(generalized, "مكتوب");
    }

    #[test]
    fn يرفض_جذراً_غير_ثلاثي() {
        assert!(learn_pattern(&['ع', 'ل'], "معلوم").is_none());
    }

    #[test]
    fn يرفض_كلمة_لا_تحتوي_حروف_الجذر_بالترتيب() {
        assert!(learn_pattern(&['ع', 'ل', 'م'], "كتاب").is_none());
    }
}
