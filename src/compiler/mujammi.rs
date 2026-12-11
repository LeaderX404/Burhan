//! المُجمّع العربي المباشر إلى تعليمات x86_64 بصياغة Intel.
//!
//! لا يُنشئ هذا المُجمّع شجرةً وسيطة أو VM؛ بل يحلل كل أمر عربي
//! ويصدر تعليمة Assembly مقابلة مباشرة.

use std::collections::HashMap;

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
            ("الشاشة", "syscall"),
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

                    if !Self::is_valid_label(label) {
                        return Err(format!(
                            "السطر {line_number}: اسم علامة القفز غير صالح «{label}»."
                        ));
                    }

                    format!("{opcode} {label}")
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
                _ => unreachable!("Every command must be represented in the mapping."),
            };

            output.push(instruction);
        }

        if output.is_empty() {
            return Err("لا توجد أوامر عربية قابلة للترجمة.".to_owned());
        }

        Ok(output.join("\n"))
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
            "CMP RAX, 5\nJMP loop_start\nsyscall"
        );
    }

    #[test]
    fn يرفض_الصيغة_الناقصة() {
        assert!(ArabicAssembler::new()
            .translate("احمل 5 المسجل_الأول")
            .is_err());
    }
}
