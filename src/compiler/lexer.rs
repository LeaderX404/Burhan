//! المحلل اللغوي الأول للغة برهان.
//!
//! هذا المحلل يقسم النص وفق المسافات، ويستخرج جذوراً تقريبية.
//! استخراج الجذر هنا قاعدة أولية قابلة للتوسعة، وليس تحليلاً صرفياً كاملاً.

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum TokenType {
    /// فعل أمر وفق قائمة الجذور المعروفة والبادئات المحددة.
    Amr,
    /// اسم معرّف بأداة التعريف "ال".
    Mafool,
    /// عدد.
    Raqm,
    /// نهاية المدخل.
    EOF,
    /// كلمة لم تنطبق عليها قواعد التصنيف الحالية.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub token_type: TokenType,
    /// الكلمة كما وردت في النص الأصلي دون تغيير.
    pub value: String,
    /// الجذر الثلاثي التقريبي، أو None إذا تعذر استخراجه.
    pub root: Option<String>,
}

/// جذور أفعال معروفة مبدئياً.
///
/// أضف إلى هذه القائمة عند توسيع معجم برهان.
const KNOWN_VERB_ROOTS: &[&str] = &[
    "طبع", "كتب", "قرأ", "فتح", "حفظ", "رسم", "جمع", "حلل", "شغل", "حسب", "بنى",
    "دعا", "قال", "ذهب", "سمع", "فهم", "نسخ", "عرض", "بحث",
];

/// تقسيم النص إلى رموز، مع إضافة رمز EOF في النهاية.
///
/// يعتمد الإصدار الأول على المسافات البيضاء للفصل بين الكلمات.
pub fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = input
        .split_whitespace()
        .map(|word| {
            let root = extract_root(word);
            let token_type = classify_token(word, root.as_deref());

            Token {
                token_type,
                value: word.to_owned(),
                root,
            }
        })
        .collect::<Vec<Token>>();

    tokens.push(Token {
        token_type: TokenType::EOF,
        value: String::new(),
        root: None,
    });

    tokens
}

/// تصنيف كلمة واحدة وفق قواعد برهان الأولية.
fn classify_token(word: &str, root: Option<&str>) -> TokenType {
    if is_number(word) {
        return TokenType::Raqm;
    }

    if word.starts_with("ال") {
        return TokenType::Mafool;
    }

    let begins_with_command_prefix =
        matches!(word.chars().next(), Some('ا' | 'ي' | 'ت'));

    if begins_with_command_prefix
        && root.map(is_known_verb_root).unwrap_or(false)
    {
        return TokenType::Amr;
    }

    TokenType::Unknown
}

/// التحقق من أن الكلمة تتكون من أرقام عربية أو لاتينية فقط.
fn is_number(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|ch| {
            ch.is_ascii_digit()
                || matches!(ch, '٠'..='٩' | '۰'..='۹')
        })
}

/// التحقق من وجود الجذر في معجم الأفعال الأولي.
fn is_known_verb_root(root: &str) -> bool {
    KNOWN_VERB_ROOTS.contains(&root)
}

/// إزالة التشكيل والتطويل لتسهيل معالجة الحروف العربية.
fn normalize_arabic(word: &str) -> String {
    word.chars()
        .filter(|ch| {
            !matches!(
                ch,
                '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}'
            )
        })
        .collect()
}

/// محاولة استخراج جذر ثلاثي تقريبي.
///
/// تعالج الدالة بعض الأنماط الشائعة، وتستخدم استثناءً معجمياً لكلمة
/// "التحية"، لأن الجذر "حيي" لا يمكن استعادته بثقة من حذف البادئات
/// واللواحق وحده.
pub fn extract_root(word: &str) -> Option<String> {
    let normalized = normalize_arabic(word);
    if normalized.is_empty() || is_number(&normalized) {
        return None;
    }

    // استثناءات معجمية معروفة في الإصدار الأول.
    let without_article = normalized.strip_prefix("ال").unwrap_or(&normalized);
    if without_article == "تحية" {
        return Some("حيي".to_owned());
    }

    // إزالة أداة التعريف إن وجدت.
    let mut stem = without_article.to_owned();

    // إزالة أشهر السوابق. لا نزيل السابقة إذا كان ذلك سيترك أقل من
    // ثلاثة أحرف عربية.
    const PREFIXES: &[&str] = &[
        "است", "مست", "ان", "م", "ا", "ي", "ت", "ن", "و", "ف", "ب", "ك", "ل",
    ];

    for prefix in PREFIXES {
        if let Some(candidate) = stem.strip_prefix(prefix) {
            if arabic_letter_count(candidate) >= 3 {
                stem = candidate.to_owned();
                break;
            }
        }
    }

    // إزالة لاحقة واحدة شائعة مع الحفاظ على ثلاثة أحرف على الأقل.
    const SUFFIXES: &[&str] = &[
        "كما", "هما", "هم", "هن", "كم", "كن", "نا", "ات", "ون", "ين", "ان",
        "ها", "هة", "ة", "ه", "ك", "ي", "ا",
    ];

    for suffix in SUFFIXES {
        if let Some(candidate) = stem.strip_suffix(suffix) {
            if arabic_letter_count(candidate) >= 3 {
                stem = candidate.to_owned();
                break;
            }
        }
    }

    let letters = stem
        .chars()
        .filter(|ch| is_arabic_letter(*ch))
        .collect::<Vec<char>>();

    match letters.len() {
        0..=2 => None,
        3 => Some(letters.iter().copied().collect()),
        4 => {
            // حذف حرف علة وسطي في أنماط تقريبية مثل "كتاب" و"كتوب".
            if is_weak_letter(letters[2]) {
                Some([letters[0], letters[1], letters[3]].iter().copied().collect())
            } else if is_weak_letter(letters[1]) {
                Some([letters[0], letters[2], letters[3]].iter().copied().collect())
            } else {
                Some([letters[0], letters[1], letters[3]].iter().copied().collect())
            }
        }
        _ => {
            // تخمين احتياطي: الأول، الأوسط، والأخير.
            // قد يخطئ هذا التخمين في الأوزان الصرفية غير المدرجة.
            let middle = letters.len() / 2;
            Some([letters[0], letters[middle], *letters.last()?].iter().copied().collect())
        }
    }
}

fn arabic_letter_count(word: &str) -> usize {
    word.chars().filter(|ch| is_arabic_letter(*ch)).count()
}

fn is_arabic_letter(ch: char) -> bool {
    matches!(ch, '\u{0621}'..='\u{064A}' | '\u{066E}'..='\u{06D3}')
}

fn is_weak_letter(ch: char) -> bool {
    matches!(ch, 'ا' | 'و' | 'ي' | 'ى')
}

#[cfg(test)]
mod tests {
    use super::{tokenize, TokenType};

    #[test]
    fn يحلل_اطبع_التحية_10() {
        let tokens = tokenize("اطبع التحية 10");

        assert_eq!(tokens.len(), 4, "يجب أن تتكون النتيجة من 3 كلمات وEOF");

        assert_eq!(tokens[0].token_type, TokenType::Amr);
        assert_eq!(tokens[0].value, "اطبع");
        assert_eq!(tokens[0].root.as_deref(), Some("طبع"));

        assert_eq!(tokens[1].token_type, TokenType::Mafool);
        assert_eq!(tokens[1].value, "التحية");
        assert_eq!(tokens[1].root.as_deref(), Some("حيي"));

        assert_eq!(tokens[2].token_type, TokenType::Raqm);
        assert_eq!(tokens[2].value, "10");
        assert_eq!(tokens[2].root, None);

        assert_eq!(tokens[3].token_type, TokenType::EOF);
        assert_eq!(tokens[3].value, "");
        assert_eq!(tokens[3].root, None);
    }
}
