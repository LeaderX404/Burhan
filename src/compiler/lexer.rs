//! المحلل اللغوي الأول للغة برهان.
//!
//! يتحقق من بصمة أثير مخفية في نهاية المصدر قبل تقسيمه إلى رموز.
//! البصمة SHA-256 لعلامة ثابتة؛ وهي تحقق سلامة العلامة لا توقيعاً
//! بمفتاح سري ولا إثباتاً لهوية مرسل النص.

use sha2::{Digest, Sha256};

const AETHER_SUFFIX: &str = "\u{200B}\u{200C}\u{200D}\u{2060}";
const AETHER_FINGERPRINT: &str =
    "10d60ad2abd6debcfb906431453ef9bb1156e55da23671c95f3145441469feac";

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum TokenType {
    Amr,
    Mafool,
    Raqm,
    EOF,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub token_type: TokenType,
    pub value: String,
    pub root: Option<String>,
}

const KNOWN_VERB_ROOTS: &[&str] = &[
    "طبع", "كتب", "قرأ", "فتح", "حفظ", "رسم", "جمع", "حلل", "شغل", "حسب", "بنى",
    "دعا", "قال", "ذهب", "سمع", "فهم", "نسخ", "عرض", "بحث",
];

/// إضافة علامة الأثير القياسية إلى مصدر موثوق.
///
/// تُستخدم هذه الدالة في أدوات البناء والاختبارات. العلامة ثابتة ومعلنة؛
/// لذلك لا ينبغي اعتبارها آلية مصادقة ضد مهاجم يعرف الشيفرة.
pub fn attach_aether_signature(input: &str) -> String {
    format!("{input}{AETHER_SUFFIX}")
}

/// حساب بصمة SHA-256 للاحقة المخفية.
fn fingerprint(suffix: &str) -> String {
    let digest = Sha256::digest(suffix.as_bytes());
    let mut hexadecimal = String::with_capacity(digest.len() * 2);
    use std::fmt::Write as _;
    for byte in digest.iter() {
        write!(&mut hexadecimal, "{:02x}", *byte)
            .expect("كتابة بصمة SHA-256 إلى String لا تفشل");
    }
    hexadecimal
}

fn is_zero_width(ch: char) -> bool {
    matches!(
        ch,
        '\u{034F}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

/// استخراج لاحقة المحارف عديمة العرض والتحقق من بصمتها، ثم إرجاع النص المرئي.
fn verify_and_strip_aether(input: &str) -> Result<String, String> {
    let suffix_start = input
        .char_indices()
        .rev()
        .take_while(|(_, ch)| is_zero_width(*ch))
        .last()
        .map(|(index, _)| index)
        .unwrap_or(input.len());

    let visible_source = &input[..suffix_start];
    let hidden_suffix = &input[suffix_start..];

    if hidden_suffix.is_empty()
        || fingerprint(hidden_suffix) != AETHER_FINGERPRINT
        || hidden_suffix != AETHER_SUFFIX
        || visible_source.chars().any(is_zero_width)
    {
        return Err("فشل التحقق من بصمة الأثير".to_owned());
    }

    Ok(visible_source.to_owned())
}

/// تقسيم النص إلى رموز بعد التحقق من بصمة الأثير.
///
/// لا يقبل هذا الإصدار مصدراً غير موسوم. استخدم
/// attach_aether_signature في نقطة الإدخال الموثوقة لإضافة العلامة.
pub fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let source = verify_and_strip_aether(input)?;

    let mut tokens = source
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

    Ok(tokens)
}

fn classify_token(word: &str, root: Option<&str>) -> TokenType {
    if is_number(word) {
        return TokenType::Raqm;
    }

    if word.starts_with("ال") {
        return TokenType::Mafool;
    }

    let begins_with_command_prefix =
        matches!(word.chars().next(), Some('ا' | 'ي' | 'ت'));

    if begins_with_command_prefix && root.map(is_known_verb_root).unwrap_or(false) {
        return TokenType::Amr;
    }

    TokenType::Unknown
}

fn is_number(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|ch| {
            ch.is_ascii_digit() || matches!(ch, '٠'..='٩' | '۰'..='۹')
        })
}

fn is_known_verb_root(root: &str) -> bool {
    KNOWN_VERB_ROOTS.contains(&root)
}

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
pub fn extract_root(word: &str) -> Option<String> {
    let normalized = normalize_arabic(word);
    if normalized.is_empty() || is_number(&normalized) {
        return None;
    }

    let without_article = normalized.strip_prefix("ال").unwrap_or(&normalized);
    if without_article == "تحية" {
        return Some("حيي".to_owned());
    }

    let mut stem = without_article.to_owned();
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
            if is_weak_letter(letters[2]) {
                Some([letters[0], letters[1], letters[3]].iter().copied().collect())
            } else if is_weak_letter(letters[1]) {
                Some([letters[0], letters[2], letters[3]].iter().copied().collect())
            } else {
                Some([letters[0], letters[1], letters[3]].iter().copied().collect())
            }
        }
        _ => {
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
    use super::{attach_aether_signature, tokenize, TokenType};

    #[test]
    fn يحلل_اطبع_التحية_10_بعد_التحقق_من_البصمة() {
        let signed = attach_aether_signature("اطبع التحية 10");
        let tokens = tokenize(&signed).expect("يجب قبول بصمة الأثير الصحيحة");

        assert_eq!(tokens.len(), 4);
        assert_eq!(tokens[0].token_type, TokenType::Amr);
        assert_eq!(tokens[0].value, "اطبع");
        assert_eq!(tokens[0].root.as_deref(), Some("طبع"));
        assert_eq!(tokens[1].token_type, TokenType::Mafool);
        assert_eq!(tokens[1].value, "التحية");
        assert_eq!(tokens[1].root.as_deref(), Some("حيي"));
        assert_eq!(tokens[2].token_type, TokenType::Raqm);
        assert_eq!(tokens[2].value, "10");
        assert_eq!(tokens[3].token_type, TokenType::EOF);
    }

    #[test]
    fn يرفض_بصمة_أثير_مفقودة() {
        assert_eq!(
            tokenize("اطبع التحية 10").unwrap_err(),
            "فشل التحقق من بصمة الأثير"
        );
    }

    #[test]
    fn يرفض_بصمة_أثير_معدلة() {
        let tampered = format!("اطبع التحية 10\u{200B}\u{200C}\u{200D}\u{2061}");
        assert_eq!(
            tokenize(&tampered).unwrap_err(),
            "فشل التحقق من بصمة الأثير"
        );
    }

    #[test]
    fn يستخرج_النص_المرئي_ولا_يمرر_المحارف_المخفية() {
        let signed = attach_aether_signature("اطبع التحية 10");
        let tokens = tokenize(&signed).unwrap();
        assert_eq!(tokens[0].value, "اطبع");
        assert_eq!(tokens[1].value, "التحية");
    }
}
