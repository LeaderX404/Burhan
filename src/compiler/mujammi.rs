//! المُجمّع العربي، محلّل العلامات، ومولّد مقاطع الكود والبيانات.
//!
//! يحوّل أوامر اطبع إلى Linux x86_64 write syscall، ويحل العلامات
//! إلى إزاحات ملفية قبل ترميز JMP rel32.

use std::collections::HashMap;

use super::encoder::{encode_to_bytes, Resolver};
use super::elf_builder::{
    data_file_offset, file_offset_to_vaddr, ELF_CODE_FILE_OFFSET,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledProgram {
    pub code: Vec<u8>,
    pub data: Vec<u8>,
    pub resolver: Resolver,
}

#[derive(Debug, Clone)]
enum Statement {
    Label(String),
    Print { symbol: String, bytes: Vec<u8> },
    Jump(String),
    ConditionalJump { mnemonic: String, label: String },
    Instruction(String),
}

#[derive(Debug, Clone)]
pub struct ArabicAssembler {
    mapping: HashMap<&'static str, &'static str>,
    registers: HashMap<&'static str, &'static str>,
}

impl ArabicAssembler {
    pub fn new() -> Self {
        let mapping = HashMap::from([
            ("احمل", "MOV"),
            ("اجمع", "ADD"),
            ("اطرح", "SUB"),
            ("اقفز", "JMP"),
            ("قارن", "CMP"),
            ("الشاشة", "SYSCALL"),
            ("صفّر", "XOR RAX, RAX"),
            ("ارجع", "RET"),
        ]);

        let registers = HashMap::from([
            ("المسجل_الأول", "RAX"),
            ("المسجل_الثاني", "RBX"),
            ("المسجل_الثالث", "RCX"),
            ("المسجل_الرابع", "RDX"),
            ("المسجل_الخامس", "RSI"),
            ("المسجل_السادس", "RDI"),
        ]);

        Self { mapping, registers }
    }

    /// ترجمة الأوامر البسيطة التي لا تحتاج إلى حل رموز أو مقطع بيانات.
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
                    if tokens.len() != 4 {
                        return Err(format!(
                            "السطر {line_number}: صيغة الأمر «{command}» غير مكتملة."
                        ));
                    }

                    let (destination, source) = if command == "اطرح" && tokens[2] == "من" {
                        // Arabic natural order: subtract the value from the named register.
                        (self.register(tokens[3], line_number)?, self.operand(tokens[1], line_number)?)
                    } else if tokens[2] == "في" {
                        (self.register(tokens[3], line_number)?, self.operand(tokens[1], line_number)?)
                    } else {
                        return Err(format!(
                            "السطر {line_number}: استخدم «{command} قيمة في المسجل» أو «اطرح قيمة من المسجل»."
                        ));
                    };

                    format!("{opcode} {destination}, {source}")
                }
                "اقفز" => {
                    let label = match tokens.as_slice() {
                        [_, label] => *label,
                        [_, preposition, label] if *preposition == "إلى" => *label,
                        _ => {
                            return Err(format!(
                                "السطر {line_number}: الصيغة الصحيحة هي «اقفز إلى اسم_العلامة»."
                            ));
                        }
                    };

                    if parse_arabic_number(label).is_some() {
                        format!("{opcode} {label}")
                    } else if Self::is_valid_identifier(label) {
                        format!("{opcode} {label}")
                    } else {
                        return Err(format!(
                            "السطر {line_number}: اسم العلامة غير صالح «{label}»."
                        ));
                    }
                }
                "قارن" => {
                    if tokens.len() != 4 || (tokens[2] != "مع" && tokens[2] != "بـ") {
                        return Err(format!(
                            "السطر {line_number}: الصيغة الصحيحة هي «قارن المسجل بـ القيمة»."
                        ));
                    }

                    let left = self.register(tokens[1], line_number)?;
                    let right = self.operand(tokens[3], line_number)?;
                    format!("{opcode} {left}, {right}")
                }
                "الشاشة" | "صفّر" | "ارجع" => {
                    if tokens.len() != 1 {
                        return Err(format!(
                            "السطر {line_number}: الأمر «{command}» لا يقبل معاملات."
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

    fn is_valid_identifier(name: &str) -> bool {
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return false;
        };

        (first.is_alphabetic() || first == '_')
            && chars.all(|ch| ch.is_alphanumeric() || ch == '_')
    }
}

impl Default for ArabicAssembler {
    fn default() -> Self {
        Self::new()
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

fn parse_quoted_text(source: &str, line_number: usize) -> Result<Vec<u8>, String> {
    let chars: Vec<char> = source.trim().chars().collect();
    if chars.len() < 2 || chars[0] != '"' || chars[chars.len() - 1] != '"' {
        return Err(format!(
            "السطر {line_number}: صيغة الطباعة هي «اطبع \"النص\"»."
        ));
    }

    let mut text = String::new();
    let mut index = 1;

    while index + 1 < chars.len() {
        let ch = chars[index];
        if ch == '\\' {
            index += 1;
            if index >= chars.len() - 1 {
                return Err(format!("السطر {line_number}: محرف هروب غير مكتمل."));
            }
            let escaped = match chars[index] {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                other => {
                    return Err(format!(
                        "السطر {line_number}: محرف هروب غير مدعوم «\\{other}»."
                    ));
                }
            };
            text.push(escaped);
        } else {
            text.push(ch);
        }
        index += 1;
    }

    Ok(text.into_bytes())
}

fn parse_program(source: &str) -> Result<(Vec<Statement>, Vec<Vec<u8>>), String> {
    let assembler = ArabicAssembler::new();
    let mut statements = Vec::new();
    let mut data_items = Vec::new();
    let mut print_index = 0usize;

    for (line_index, raw_line) in source.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }

        let conditional_prefixes = [
            ("إذا تساوى اقفز إلى ", "JE"),
            ("إذا اختلف اقفز إلى ", "JNE"),
            ("إذا كان أكبر اقفز إلى ", "JG"),
            ("إذا كان أصغر اقفز إلى ", "JL"),
        ];

        let mut matched_conditional = false;
        for (prefix, mnemonic) in conditional_prefixes {
            if let Some(label) = line.strip_prefix(prefix) {
                let label = label.trim();
                if !ArabicAssembler::is_valid_identifier(label) {
                    return Err(format!(
                        "السطر {line_number}: اسم علامة القفز الشرطي غير صالح «{label}»."
                    ));
                }
                statements.push(Statement::ConditionalJump {
                    mnemonic: mnemonic.to_owned(),
                    label: label.to_owned(),
                });
                matched_conditional = true;
                break;
            }
        }
        if matched_conditional {
            continue;
        }

        if let Some(label) = line.strip_suffix(':') {
            if !ArabicAssembler::is_valid_identifier(label) {
                return Err(format!("السطر {line_number}: اسم العلامة غير صالح «{label}»."));
            }
            statements.push(Statement::Label(label.to_owned()));
            continue;
        }

        if let Some(rest) = line.strip_prefix("اطبع") {
            if !rest.chars().next().is_some_and(char::is_whitespace) {
                return Err(format!("السطر {line_number}: ضع مسافة بعد الأمر «اطبع»."));
            }
            let bytes = parse_quoted_text(rest.trim(), line_number)?;
            let symbol = format!("رسالة_{print_index}");
            print_index += 1;
            data_items.push(bytes.clone());
            statements.push(Statement::Print { symbol, bytes });
            continue;
        }

        if let Some(label) = line.strip_prefix("اقفز إلى ") {
            let label = label.trim();
            if !ArabicAssembler::is_valid_identifier(label) {
                return Err(format!("السطر {line_number}: اسم علامة القفز غير صالح «{label}»."));
            }
            statements.push(Statement::Jump(label.to_owned()));
            continue;
        }

        let assembly = assembler.translate(line).map_err(|error| {
            format!("السطر {line_number}: {error}")
        })?;

        for instruction in assembly.lines() {
            statements.push(Statement::Instruction(instruction.to_owned()));
        }
    }

    if statements.is_empty() {
        return Err("البرنامج العربي فارغ.".to_owned());
    }

    Ok((statements, data_items))
}

/// ترجمة البرنامج العربي إلى مقطعي كود وبيانات مع حل العلامات.
/// كل عنوان في Resolver هو إزاحة داخل الملف، لا عنواناً افتراضياً.
pub fn compile_program(source: &str) -> Result<CompiledProgram, String> {
    let (statements, data_items) = parse_program(source)?;

    // First pass: determine the byte offset of every instruction and code label.
    let mut statement_offsets = Vec::with_capacity(statements.len());
    let mut code_size = 0usize;

    for statement in &statements {
        statement_offsets.push(code_size);
        code_size += match statement {
            Statement::Label(_) => 0,
            Statement::Print { .. } => 30, // four MOV r64, imm32 plus SYSCALL
            Statement::Jump(_) => 5,       // JMP rel32
            Statement::ConditionalJump { .. } => 6, // 0F 8x rel32
            Statement::Instruction(instruction) => encode_to_bytes(instruction)?.len(),
        };
    }

    // A Linux x86_64 exit(0) epilogue. It is the target of a terminal label.
    const EXIT_EPILOGUE_SIZE: usize = 7 + 7 + 2;
    let total_code_size = code_size + EXIT_EPILOGUE_SIZE;
    let data_offset = data_file_offset(total_code_size);

    let mut resolver = Resolver::new();

    for (statement, code_offset) in statements.iter().zip(statement_offsets.iter()) {
        if let Statement::Label(name) = statement {
            resolver.define_label(name, (ELF_CODE_FILE_OFFSET + *code_offset) as u64)?;
        }
    }

    let mut data_cursor = 0usize;
    for statement in &statements {
        if let Statement::Print { symbol, bytes } = statement {
            resolver.define_label(
                symbol,
                (data_offset + data_cursor) as u64,
            )?;
            data_cursor += bytes.len();
        }
    }

    // Reject unresolved jumps before emitting any code bytes.
    for statement in &statements {
        let target = match statement {
            Statement::Jump(name) => Some(name),
            Statement::ConditionalJump { label, .. } => Some(label),
            _ => None,
        };

        if let Some(name) = target {
            if resolver.resolve_label(name).is_none() {
                return Err(format!("العلامة الهدف «{name}» غير معرّفة."));
            }
        }
    }

    // Second pass: emit instructions and patch symbolic addresses/displacements.
    let mut code = Vec::with_capacity(total_code_size);

    for (statement, code_offset) in statements.iter().zip(statement_offsets.iter()) {
        match statement {
            Statement::Label(_) => {}
            Statement::Instruction(instruction) => {
                code.extend_from_slice(&encode_to_bytes(instruction)?);
            }
            Statement::Print { symbol, bytes } => {
                let data_file_address = resolver
                    .resolve_label(symbol)
                    .ok_or_else(|| format!("عنوان مقطع البيانات «{symbol}» غير موجود."))?
                    as usize;
                let data_virtual_address = file_offset_to_vaddr(data_file_address);

                // Linux write(1, data_address, utf8_byte_length).
                for instruction in [
                    "MOV RAX, 1".to_owned(),
                    "MOV RDI, 1".to_owned(),
                    format!("MOV RSI, {data_virtual_address}"),
                    format!("MOV RDX, {}", bytes.len()),
                    "SYSCALL".to_owned(),
                ] {
                    code.extend_from_slice(&encode_to_bytes(&instruction)?);
                }
            }
            Statement::Jump(name) => {
                let target_file_offset = resolver
                    .resolve_label(name)
                    .ok_or_else(|| format!("العلامة الهدف «{name}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + *code_offset + 5) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    name,
                )?;
                code.extend_from_slice(&encode_to_bytes(&format!("JMP {displacement}"))?);
            }
            Statement::ConditionalJump { mnemonic, label } => {
                let target_file_offset = resolver
                    .resolve_label(label)
                    .ok_or_else(|| format!("العلامة الهدف «{label}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + *code_offset + 6) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    label,
                )?;
                code.extend_from_slice(
                    &encode_to_bytes(&format!("{mnemonic} {displacement}"))?
                );
            }
        }
    }

    // exit(0): mov rax, 60; mov rdi, 0; syscall.
    code.extend_from_slice(&encode_to_bytes("MOV RAX, 60")?);
    code.extend_from_slice(&encode_to_bytes("MOV RDI, 0")?);
    code.extend_from_slice(&encode_to_bytes("SYSCALL")?);

    let data = data_items.concat();

    debug_assert_eq!(code.len(), total_code_size);

    Ok(CompiledProgram {
        code,
        data,
        resolver,
    })
}

fn relative_displacement(
    target_file_offset: u64,
    next_instruction_file_offset: u64,
    label: &str,
) -> Result<i32, String> {
    let displacement = target_file_offset as i128 - next_instruction_file_offset as i128;
    i32::try_from(displacement)
        .map_err(|_| format!("إزاحة القفز إلى العلامة «{label}» تتجاوز مجال rel32."))
}

/// ترجمة البرنامج إلى عرض Assembly رمزي، مع إظهار مراجع البيانات والعلامات.
pub fn translate_to_asm(arabic_code: &str) -> String {
    match render_assembly(arabic_code) {
        Ok(assembly) => assembly,
        Err(error) => format!("; خطأ في المُجمّع العربي: {error}"),
    }
}

fn render_assembly(source: &str) -> Result<String, String> {
    let (statements, _) = parse_program(source)?;
    let mut lines = Vec::new();

    for statement in statements {
        match statement {
            Statement::Label(name) => lines.push(format!("{name}:")),
            Statement::Jump(name) => lines.push(format!("JMP {name}")),
            Statement::ConditionalJump { mnemonic, label } => {
                lines.push(format!("{mnemonic} {label}"));
            }
            Statement::Instruction(instruction) => lines.push(instruction),
            Statement::Print { symbol, bytes } => {
                lines.push("MOV RAX, 1".to_owned());
                lines.push("MOV RDI, 1".to_owned());
                lines.push(format!("MOV RSI, [{symbol}]"));
                lines.push(format!("MOV RDX, {}", bytes.len()));
                lines.push("SYSCALL".to_owned());
            }
        }
    }

    Ok(lines.join("\n"))
}

/// ترجمة الأوامر البسيطة فقط إلى بايتات؛ البرامج ذات العلامات والبيانات تستخدم compile_program.
pub fn translate_to_bytes(arabic_code: &str) -> Result<Vec<u8>, String> {
    ArabicAssembler::new().translate_to_bytes(arabic_code)
}

#[cfg(test)]
mod tests {
    use super::{compile_program, parse_arabic_number, translate_to_asm, translate_to_bytes, ArabicAssembler};
    use super::super::encoder::Resolver;
    use super::super::elf_builder::{data_file_offset, file_offset_to_vaddr};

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
    fn يرفض_الأمر_غير_الموجود_في_القاموس() {
        assert!(ArabicAssembler::new().translate("اطبخ").is_err());
        assert!(translate_to_asm("اطبخ").starts_with("; خطأ في المُجمّع العربي:"));
    }

    #[test]
    fn يترجم_الأرقام_العربية_الهندية() {
        assert_eq!(parse_arabic_number("٥"), Some(5));
        assert_eq!(parse_arabic_number("١٢٣"), Some(123));
        assert_eq!(parse_arabic_number("-٤٢"), Some(-42));
        assert_eq!(parse_arabic_number("٥x"), None);
    }

    #[test]
    fn يحافظ_على_ترميز_mov_السابق() {
        assert_eq!(
            translate_to_bytes("احمل 5 في المسجل_الأول").unwrap(),
            vec![0x48, 0xC7, 0xC0, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn يترجم_اطبع_إلى_تعليمات_write_مع_مرجع_بيانات() {
        let assembly = translate_to_asm("اطبع \"مرحباً بالعالم\"");
        assert!(assembly.contains("MOV RAX, 1"));
        assert!(assembly.contains("MOV RDI, 1"));
        assert!(assembly.contains("MOV RSI, [رسالة_0]"));
        assert!(assembly.contains("MOV RDX, 27"));
        assert!(assembly.ends_with("SYSCALL"));
    }

    #[test]
    fn يحل_عنوان_نص_اطبع_ويضعه_في_مقطع_البيانات() {
        let program = compile_program("اطبع \"مرحباً بالعالم\"").unwrap();
        let symbol = program.resolver.resolve_label("رسالة_0").unwrap();
        let expected_data_offset = data_file_offset(program.code.len());

        assert_eq!(symbol as usize, expected_data_offset);
        assert_eq!(file_offset_to_vaddr(symbol as usize), 0x0040_2000);
        assert_eq!(program.data, "مرحباً بالعالم".as_bytes());

        // MOV RSI, imm32 contains the resolved virtual address of the string.
        assert!(program.code.windows(7).any(|bytes| {
            bytes == [0x48, 0xC7, 0xC6, 0x00, 0x20, 0x40, 0x00]
        }));
    }

    #[test]
    fn يحسب_إزاحة_القفز_إلى_علامة_لاحقة() {
        let program = compile_program(
            "علامة_البداية:\nاطبع \"أهلاً\"\nاقفز إلى علامة_النهاية\nعلامة_النهاية:"
        ).unwrap();

        let target = program.resolver.resolve_label("علامة_النهاية").unwrap();
        assert!(target > 0x1000);
        // A forward jump to the immediately following label has displacement 0.
        assert!(program.code.windows(5).any(|bytes| bytes == [0xE9, 0, 0, 0, 0]));
    }

    #[test]
    fn يترجم_صياغة_المقارنة_والطرح_العربية() {
        let assembler = ArabicAssembler::new();
        assert_eq!(
            assembler.translate("اطرح ١ من المسجل_الثاني").unwrap(),
            "SUB RBX, 1"
        );
        assert_eq!(
            assembler.translate("قارن المسجل_الثاني بـ ٠").unwrap(),
            "CMP RBX, 0"
        );
    }

    #[test]
    fn يترجم_القفزات_الشرطية_الأربع_إلى_علامات() {
        let source = "إذا تساوى اقفز إلى متساوي\nإذا اختلف اقفز إلى مختلف\nإذا كان أكبر اقفز إلى اكبر\nإذا كان أصغر اقفز إلى اصغر";
        let assembly = translate_to_asm(source);

        assert!(assembly.contains("JE متساوي"));
        assert!(assembly.contains("JNE مختلف"));
        assert!(assembly.contains("JG اكبر"));
        assert!(assembly.contains("JL اصغر"));
    }

    #[test]
    fn يحسب_الإزاحة_السالبة_للقفز_الخلفي_بدقة() {
        let source = "احمل ٣ في المسجل_الثاني\nعلامة_الحلقة:\nاطبع \"مرحباً\"\nاطرح ١ من المسجل_الثاني\nقارن المسجل_الثاني بـ ٠\nإذا كان أكبر اقفز إلى علامة_الحلقة";
        let program = compile_program(source).unwrap();

        // MOV RBX,3 (7) + PRINT (30) + SUB RBX,1 (7) + CMP RBX,0 (7).
        // JG is six bytes, and its next-instruction offset is 57.
        // The loop label is at offset 7, so rel32 = 7 - 57 = -50.
        assert!(program.code.windows(6).any(|bytes| {
            bytes == [0x0F, 0x8F, 0xCE, 0xFF, 0xFF, 0xFF]
        }));
    }

    #[test]
    fn يحسب_طول_القفز_الشرطي_في_المرحلة_الأولى() {
        let source = "بداية:\nإذا اختلف اقفز إلى نهاية\nنهاية:";
        let program = compile_program(source).unwrap();
        let target = program.resolver.resolve_label("نهاية").unwrap();
        let after_branch_file_offset = 0x1000 + 6;

        assert_eq!(target as i64 - after_branch_file_offset as i64, 0);
        assert!(program.code.windows(6).any(|bytes| {
            bytes == [0x0F, 0x85, 0, 0, 0, 0]
        }));
    }

    #[test]
    fn يرفض_علامة_غير_معرّفة_وعلامات_مكررة() {
        assert!(compile_program("اقفز إلى مجهولة").is_err());
        assert!(compile_program("نهاية:\nنهاية:").is_err());
    }

    #[test]
    fn يحل_المجدول_إزاحات_العلامات() {
        let mut resolver = Resolver::new();
        resolver.define_label("بداية", 0x1000).unwrap();
        resolver.define_label("رسالة", 0x2000).unwrap();
        assert_eq!(resolver.resolve_label("بداية"), Some(0x1000));
        assert_eq!(resolver.resolve_label("رسالة"), Some(0x2000));
        assert_eq!(resolver.resolve_label("مجهولة"), None);
    }
}
