//! المُجمّع العربي المباشر إلى تعليمات x86_64 بصياغة Intel.
//!
//! لا يُنشئ هذا المُجمّع شجرةً وسيطة أو VM؛ بل يحلل كل أمر عربي
//! ويصدر تعليمة Assembly مقابلة مباشرة.

use std::collections::HashMap;

use super::encoder::encode_to_bytes;

/// مُجمّع الأوامر العربية إلى مقاطع Assembly.
#[derive(Debug, Clone)]
pub struct ArabicAssembler {
    mapping: HashMap<&'static str, &'static str>,
    registers: HashMap<&'static str, &'static str>,
}

impl ArabicAssembler {
    /// إنشاء قاموس الأوامر والمسجلات الأساسي.
    pub fn new() -> Self {
        let mapping = HashMap::from([
            ("احمل", "MOV"),
            ("اجمع", "ADD"),
            ("اطرح", "SUB"),
            ("اقفز", "JMP"),
            ("قارن", "CMP"),
            // In x86_64 Linux, SYSCALL is the native system-call instruction.
            ("الشاشة", "SYSCALL"),
            ("صفّر", "XOR RAX, RAX"),
            ("ارجع", "RET"),
        ]);

        let registers = HashMap::from([
            ("المسجل_الأول", "RAX"),
            ("المسجل_الثاني", "RBX"),
        ]);

        Self { mapping, registers }
    }

    /// ترجمة برنامج عربي سطراً بسطر، مع رفض الأوامر والصيغ غير المدعومة.
    pub fn translate(&self, arabic_code: &str) -> Result<String, String> {
        let mut output = Vec::new();

        for (line_index, raw_line) in arabic_code.lines().enumerate() {
            let line_number = line_index + 1;
            let line = raw_line.trim();

            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }

            let tokens: Vec<&str> = line.split_whitespace().collect();
            let command = tokens[0];
            let opcode = self.mapping.get(command).ok_or_else(|| {
                format!("السطر {line_number}: أمر عربي غير معروف «{command}».")
            })?;

            let instruction = match command {
                "احمل" | "اجمع" | "اطرح" => {
                    if tokens.len() != 4 || tokens[2] != "في" {
                        return Err(format!(
                            "السطر {line_number}: الصيغة الصحيحة هي «{command} قيمة في اسم_المسجل»."
                        ));
                    }

                    let destination = self.register(tokens[3], line_number)?;
                    let source = self.operand(tokens[1], line_number)?;

                    format!("{opcode} {destination}, {source}")
                }
                "اقفز" => {
                    let label = match tokens.as_slice() {
                        [_, label] => *label,
                        [_, preposition, label] if *preposition == "إلى" => *label,
                        _ => {
                            return Err(format!(
                                "السطر {line_number}: الصيغة الصحيحة هي «اقفز اسم_العلامة»."
                            ));
                        }
                    };

                    if let Some(displacement) = parse_arabic_number(label) {
                        format!("{opcode} {displacement}")
                    } else if Self::is_valid_label(label) {
                        format!("{opcode} {label}")
                    } else {
                        return Err(format!(
                            "السطر {line_number}: الإزاحة أو علامة القفز غير صالحة «{label}»."
                        ));
                    }
                }
                "قارن" => {
                    if tokens.len() != 4 || tokens[2] != "مع" {
                        return Err(format!(
                            "السطر {line_number}: الصيغة الصحيحة هي «قارن اسم_المسجل مع قيمة»."
                        ));
                    }

                    let left = self.register(tokens[1], line_number)?;
                    let right = self.operand(tokens[3], line_number)?;

                    format!("{opcode} {left}, {right}")
                }
                "الشاشة" => {
                    if tokens.len() != 1 {
                        return Err(format!(
                            "السطر {line_number}: أمر «الشاشة» لا يقبل معاملات."
                        ));
                    }

                    // SYSCALL invokes the OS; it does not print by itself.
                    // The caller must prepare the Linux x86_64 syscall registers first.
                    (*opcode).to_owned()
                }
                "صفّر" => {
                    if tokens.len() != 1 {
                        return Err(format!(
                            "السطر {line_number}: أمر «صفّر» لا يقبل معاملات."
                        ));
                    }

                    (*opcode).to_owned()
                }
                "ارجع" => {
                    if tokens.len() != 1 {
                        return Err(format!(
                            "السطر {line_number}: أمر «ارجع» لا يقبل معاملات."
                        ));
                    }

                    (*opcode).to_owned()
                }
                _ => unreachable!("Every command must be represented in the mapping."),
            };

            output.push(instruction);
        }

        if output.is_empty() {
            return Err("لا توجد أوامر عربية قابلة للترجمة.".to_owned());
        }

        Ok(output.join("\n"))
    }

    /// ترجمة الأوامر العربية ثم ترميز تعليمات x86_64 إلى بايتات متتابعة.
    pub fn translate_to_bytes(&self, arabic_code: &str) -> Result<Vec<u8>, String> {
        let assembly = self.translate(arabic_code)?;
        let mut bytes = Vec::new();

        for (line_index, instruction) in assembly.lines().enumerate() {
            let encoded = encode_to_bytes(instruction).map_err(|error| {
                format!(
                    "تعذر ترميز تعليمة Assembly رقم {} («{}»): {}",
                    line_index + 1,
                    instruction,
                    error
                )
            })?;
            bytes.extend_from_slice(&encoded);
        }

        Ok(bytes)
    }

    fn register(&self, name: &str, line_number: usize) -> Result<&'static str, String> {
        self.registers.get(name).copied().ok_or_else(|| {
            format!("السطر {line_number}: مسجل غير معروف «{name}».")
        })
    }

    fn operand(&self, value: &str, line_number: usize) -> Result<String, String> {
        if let Some(register) = self.registers.get(value) {
            return Ok((*register).to_owned());
        }

        if let Some(number) = parse_arabic_number(value) {
            return Ok(number.to_string());
        }

        if Self::is_integer(value) {
            return Ok(value.to_owned());
        }

        Err(format!(
            "السطر {line_number}: قيمة أو مسجل غير مدعوم «{value}»."
        ))
    }

    fn is_integer(value: &str) -> bool {
        if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
            return !hex.is_empty() && u64::from_str_radix(hex, 16).is_ok();
        }

        if let Some(hex) = value.strip_prefix("-0x").or_else(|| value.strip_prefix("-0X")) {
            return !hex.is_empty() && u64::from_str_radix(hex, 16).is_ok();
        }

        value.parse::<i64>().is_ok()
    }

    fn is_valid_label(label: &str) -> bool {
        let mut chars = label.chars();
        let Some(first) = chars.next() else {
            return false;
        };

        (first.is_ascii_alphabetic() || first == '_' || first == '.')
            && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
            && label != "."
            && label != ".."
    }
}

/// تحليل عدد مكتوب بالأرقام العربية-الهندية أو اللاتينية إلى i32.
pub fn parse_arabic_number(value: &str) -> Option<i32> {
    if value.is_empty() {
        return None;
    }

    let mut normalized = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '٠'..='٩' => {
                let digit = (character as u32) - ('٠' as u32);
                normalized.push(char::from(b'0' + digit as u8));
            }
            '0'..='9' | '+' | '-' => normalized.push(character),
            '−' => normalized.push('-'),
            _ => return None,
        }
    }

    normalized.parse::<i32>().ok()
}

impl Default for ArabicAssembler {
    fn default() -> Self {
        Self::new()
    }
}

/// واجهة الترجمة المطلوبة؛ تعيد تعليمة Assembly أو تعليق خطأ صالحاً للتوقف عنده.
///
/// استخدم `ArabicAssembler::translate` عندما تحتاج إلى نتيجة `Result`
/// صريحة لمعالجة الأخطاء برمجياً.
pub fn translate_to_asm(arabic_code: &str) -> String {
    match ArabicAssembler::new().translate(arabic_code) {
        Ok(assembly) => assembly,
        Err(error) => format!("; خطأ في المُجمّع العربي: {error}"),
    }
}

/// ترجمة برنامج عربي مباشرة إلى بايتات x86_64 خام.
pub fn translate_to_bytes(arabic_code: &str) -> Result<Vec<u8>, String> {
    ArabicAssembler::new().translate_to_bytes(arabic_code)
}

#[cfg(test)]
mod tests {
    use super::{translate_to_asm, ArabicAssembler};

    #[test]
    fn يحول_احمل_إلى_mov_rax() {
        assert_eq!(
            translate_to_asm("احمل 5 في المسجل_الأول"),
            "MOV RAX, 5"
        );
    }

    #[test]
    fn يحول_اجمع_إلى_add_rbx() {
        assert_eq!(
            translate_to_asm("اجمع 3 في المسجل_الثاني"),
            "ADD RBX, 3"
        );
    }

    #[test]
    fn يترجم_مجموعة_أوامر_متتابعة() {
        let source = "احمل 5 في المسجل_الأول\nاجمع 3 في المسجل_الثاني";
        assert_eq!(
            translate_to_asm(source),
            "MOV RAX, 5\nADD RBX, 3"
        );
    }

    #[test]
    fn يرفض_الأمر_غير_الموجود_في_القاموس() {
        let result = ArabicAssembler::new().translate("اطبخ");

        assert!(result.is_err());
        assert!(translate_to_asm("اطبخ").starts_with("; خطأ في المُجمّع العربي:"));
    }

    #[test]
    fn يرفض_اسم_مسجل_غير_معروف() {
        assert!(ArabicAssembler::new()
            .translate("احمل 5 في المسجل_الثالث")
            .is_err());
    }

    #[test]
    fn يترجم_القفز_والمقارنة_واستدعاء_النظام() {
        let source = "قارن المسجل_الأول مع 5\nاقفز loop_start\nالشاشة";
        assert_eq!(
            translate_to_asm(source),
            "CMP RAX, 5\nJMP loop_start\nSYSCALL"
        );
    }

    #[test]
    fn يحول_الامر_العربي_إلى_بايتات_mov_المحددة() {
        assert_eq!(
            super::translate_to_bytes("احمل 5 في المسجل_الأول").unwrap(),
            vec![0x48, 0xC7, 0xC0, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn يجمع_بايتات_عدة_تعليمات_عربية() {
        assert_eq!(
            super::translate_to_bytes(
                "احمل 5 في المسجل_الأول\nاجمع 3 في المسجل_الثاني\nارجع"
            ).unwrap(),
            vec![
                0x48, 0xC7, 0xC0, 0x05, 0x00, 0x00, 0x00,
                0x48, 0x81, 0xC3, 0x03, 0x00, 0x00, 0x00,
                0xC3
            ]
        );
    }

    #[test]
    fn يرفض_الأوامر_العربية_التي_لا_تملك_ترميزاً_ثنائياً_بعد() {
        assert!(super::translate_to_bytes("اطبخ").is_err());
        assert!(super::translate_to_bytes("اقفز loop_start").is_err());
    }

    #[test]
    fn يقرأ_الأرقام_العربية_واللاتينية() {
        assert_eq!(super::parse_arabic_number("٥"), Some(5));
        assert_eq!(super::parse_arabic_number("١٢٣"), Some(123));
        assert_eq!(super::parse_arabic_number("-٤٢"), Some(-42));
        assert_eq!(super::parse_arabic_number("42"), Some(42));
        assert_eq!(super::parse_arabic_number("٥x"), None);
        assert_eq!(super::parse_arabic_number("٢١٤٧٤٨٣٦٤٨"), None);
    }

    #[test]
    fn يترجم_الأرقام_العربية_إلى_قيم_فورية() {
        assert_eq!(
            translate_to_asm("احمل ٥ في المسجل_الأول"),
            "MOV RAX, 5"
        );
        assert_eq!(
            super::translate_to_bytes("احمل ٥ في المسجل_الأول").unwrap(),
            vec![0x48, 0xC7, 0xC0, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn يترجم_القفز_النسبي_والتصفير_إلى_تعليمات_مدعومة() {
        assert_eq!(
            super::translate_to_bytes("اقفز ٨").unwrap(),
            vec![0xE9, 0x08, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            super::translate_to_bytes("صفّر").unwrap(),
            vec![0x48, 0x31, 0xC0]
        );
        assert_eq!(
            super::translate_to_bytes("الشاشة").unwrap(),
            vec![0x0F, 0x05]
        );
    }

    #[test]
    fn يرفض_الصيغة_الناقصة() {
        assert!(ArabicAssembler::new()
            .translate("احمل 5 المسجل_الأول")
            .is_err());
    }
}
