//! المُجمّع العربي، محلّل العلامات، ومولّد مقاطع الكود والبيانات والذاكرة.
//!
//! يدعم النصوص الثابتة، المتغيرات ذات عناوين Abjad، القراءة من stdin،
//! وطباعة محتوى المتغيرات باستخدام Linux x86_64 syscalls.

use std::collections::HashMap;

use super::encoder::{encode_to_bytes, Resolver};
use super::elf_builder::{
    bss_file_offset, data_file_offset, file_offset_to_vaddr, ELF_CODE_FILE_OFFSET,
};

pub const VARIABLE_VALUE_CAPACITY: usize = 64;
pub const VARIABLE_READ_CAPACITY: usize = 64;
pub const VARIABLE_LENGTH_SIZE: usize = 8;
/// Legacy layout constant retained for callers; new variables use per-value sizing.
pub const VARIABLE_SLOT_SIZE: usize = VARIABLE_VALUE_CAPACITY + VARIABLE_LENGTH_SIZE;
const MAX_VARIABLE_NAME_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableLayout {
    /// Abjad value is an identity key; storage is allocated sequentially.
    pub abjad_value: u64,
    /// Byte offset from the start of .bss.
    pub bss_offset: usize,
    /// Capacity reserved for the variable payload.
    pub capacity: usize,
    /// Byte offset of the stored payload length from the start of .bss.
    pub length_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledProgram {
    pub code: Vec<u8>,
    pub data: Vec<u8>,
    pub bss_size: usize,
    pub resolver: Resolver,
    pub variables: HashMap<String, VariableLayout>,
}

#[derive(Debug, Clone)]
enum Statement {
    Label(String),
    FunctionLabel(String),
    PrintLiteral { symbol: String, bytes: Vec<u8> },
    AssignVariable { name: String, bytes: Vec<u8> },
    ReadVariable { name: String },
    PrintVariable { name: String },
    PointerLoad { name: String, register: String },
    Jump(String),
    ConditionalJump { mnemonic: String, label: String },
    Call(String),
    Return,
    Exit,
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

                    if parse_arabic_number(label).is_some()
                        || Self::is_valid_identifier(label)
                    {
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

    fn register_name(name: &str) -> Option<&'static str> {
        let registers = HashMap::from([
            ("المسجل_الأول", "RAX"),
            ("المسجل_الثاني", "RBX"),
            ("المسجل_الثالث", "RCX"),
            ("المسجل_الرابع", "RDX"),
            ("المسجل_الخامس", "RSI"),
            ("المسجل_السادس", "RDI"),
        ]);
        registers.get(name).copied()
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

/// حساب الجُمّل الكبير للحروف العربية.
/// تُوحّد أشكال الألف والهمزة، وتُهمل التشكيلات والتطويل.
pub fn calculate_abjad(word: &str) -> u64 {
    word.chars().fold(0u64, |total, character| {
        total.saturating_add(abjad_letter_value(character).unwrap_or(0))
    })
}

fn abjad_letter_value(character: char) -> Option<u64> {
    match character {
        'ا' | 'أ' | 'إ' | 'آ' | 'ٱ' | 'ء' => Some(1),
        'ب' => Some(2),
        'ج' => Some(3),
        'د' => Some(4),
        'ه' | 'ة' => Some(5),
        'و' | 'ؤ' => Some(6),
        'ز' => Some(7),
        'ح' => Some(8),
        'ط' => Some(9),
        'ي' | 'ى' | 'ئ' => Some(10),
        'ك' => Some(20),
        'ل' => Some(30),
        'م' => Some(40),
        'ن' => Some(50),
        'س' => Some(60),
        'ع' => Some(70),
        'ف' => Some(80),
        'ص' => Some(90),
        'ق' => Some(100),
        'ر' => Some(200),
        'ش' => Some(300),
        'ت' => Some(400),
        'ث' => Some(500),
        'خ' => Some(600),
        'ذ' => Some(700),
        'ض' => Some(800),
        'ظ' => Some(900),
        'غ' => Some(1000),
        '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => None,
        _ => None,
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
            "السطر {line_number}: صيغة النص هي «\"النص\"»."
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

fn register_variable(
    name: &str,
    capacity: usize,
    line_number: usize,
    variables: &mut HashMap<String, VariableLayout>,
) -> Result<(), String> {
    if !ArabicAssembler::is_valid_identifier(name)
        || name.chars().count() > MAX_VARIABLE_NAME_CHARS
    {
        return Err(format!("السطر {line_number}: اسم متغير غير صالح «{name}»."));
    }

    if let Some(layout) = variables.get_mut(name) {
        layout.capacity = layout.capacity.max(capacity.max(1));
        return Ok(());
    }

    let abjad_value = calculate_abjad(name);
    if abjad_value == 0 {
        return Err(format!(
            "السطر {line_number}: اسم المتغير «{name}» لا يحتوي على حروف عربية ذات قيمة أبجدية."
        ));
    }

    if let Some((existing_name, _)) = variables
        .iter()
        .find(|(_, layout)| layout.abjad_value == abjad_value)
    {
        return Err(format!(
            "السطر {line_number}: تصادم حساب الجُمّل؛ المتغيران «{existing_name}» و«{name}» لهما القيمة {abjad_value}."
        ));
    }

    variables.insert(
        name.to_owned(),
        VariableLayout {
            abjad_value,
            bss_offset: 0,
            capacity: capacity.max(1),
            length_offset: 0,
        },
    );
    Ok(())
}

fn layout_variables(
    variables: &mut HashMap<String, VariableLayout>,
) -> Result<usize, String> {
    let mut names: Vec<(String, u64)> = variables
        .iter()
        .map(|(name, layout)| (name.clone(), layout.abjad_value))
        .collect();
    names.sort_by_key(|(name, abjad)| (*abjad, name.clone()));

    let mut cursor = 0usize;
    for (name, _) in names {
        let layout = variables
            .get_mut(&name)
            .ok_or_else(|| format!("تعذر تخصيص ذاكرة المتغير «{name}»."))?;
        let aligned_capacity = layout
            .capacity
            .checked_add(7)
            .map(|size| size & !7)
            .ok_or_else(|| format!("حجم المتغير «{name}» تجاوز المجال."))?;
        layout.bss_offset = cursor;
        layout.length_offset = cursor
            .checked_add(aligned_capacity)
            .ok_or_else(|| format!("إزاحة طول المتغير «{name}» تجاوزت المجال."))?;
        cursor = layout
            .length_offset
            .checked_add(VARIABLE_LENGTH_SIZE)
            .ok_or_else(|| format!("حجم .bss تجاوز المجال عند المتغير «{name}»."))?;
    }

    Ok(cursor)
}

fn parse_variable_value(value: &str, line_number: usize) -> Result<Vec<u8>, String> {
    if value.starts_with('"') {
        return parse_quoted_text(value, line_number);
    }

    if let Some(number) = parse_arabic_number(value) {
        return Ok(number.to_string().into_bytes());
    }

    Err(format!(
        "السطر {line_number}: قيمة «اجعل» يجب أن تكون عدداً أو نصاً بين علامتي تنصيص."
    ))
}

fn push_statement(
    main: &mut Vec<Statement>,
    active_function: &mut Option<(String, Vec<Statement>)>,
    statement: Statement,
) {
    if let Some((_, body)) = active_function.as_mut() {
        body.push(statement);
    } else {
        main.push(statement);
    }
}

fn parse_function_declaration(line: &str) -> Option<Result<String, String>> {
    if let Some(rest) = line.strip_prefix("دالة ") {
        let name = rest.strip_suffix(':')?.trim();
        return Some(if ArabicAssembler::is_valid_identifier(name) {
            Ok(name.to_owned())
        } else {
            Err(format!("اسم الدالة غير صالح «{name}»."))
        });
    }

    let label = line.strip_suffix(':')?;
    if label.starts_with("دالة_") {
        return Some(if ArabicAssembler::is_valid_identifier(label) {
            Ok(label.to_owned())
        } else {
            Err(format!("اسم الدالة غير صالح «{label}»."))
        });
    }

    None
}

fn parse_pointer_load(
    line: &str,
    line_number: usize,
    variables: &mut HashMap<String, VariableLayout>,
) -> Result<Option<Statement>, String> {
    let Some(rest) = line.strip_prefix("احمل ") else {
        return Ok(None);
    };

    let (raw_name, register) = if let Some((name, register_name)) = rest.split_once(" في ") {
        let Some(register) = ArabicAssembler::register_name(register_name.trim()) else {
            return Ok(None);
        };
        (name.trim(), register.to_owned())
    } else if rest.starts_with('[') && rest.ends_with(']') {
        (rest.trim_start_matches('[').trim_end_matches(']').trim(), "RAX".to_owned())
    } else {
        return Ok(None);
    };

    let name = raw_name
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(raw_name)
        .trim();

    // Numeric operands remain ordinary MOV immediates.
    if parse_arabic_number(name).is_some()
        || ArabicAssembler::is_integer(name)
        || ArabicAssembler::register_name(name).is_some()
    {
        return Ok(None);
    }

    if !ArabicAssembler::is_valid_identifier(name) {
        return Err(format!("السطر {line_number}: اسم متغير غير صالح «{name}»."));
    }

    register_variable(name, 1, line_number, variables)?;
    Ok(Some(Statement::PointerLoad {
        name: name.to_owned(),
        register,
    }))
}

fn parse_program(
    source: &str,
) -> Result<
    (
        Vec<Statement>,
        Vec<Vec<u8>>,
        HashMap<String, VariableLayout>,
    ),
    String,
> {
    let assembler = ArabicAssembler::new();
    let mut main_statements = Vec::new();
    let mut functions: Vec<(String, Vec<Statement>)> = Vec::new();
    let mut active_function: Option<(String, Vec<Statement>)> = None;
    let mut function_names = HashMap::<String, ()>::new();
    let mut data_items = Vec::new();
    let mut variables = HashMap::new();
    let mut print_index = 0usize;

    for (line_index, raw_line) in source.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }

        if let Some(parsed_name) = parse_function_declaration(line) {
            if let Some((current_name, _)) = active_function.as_ref() {
                return Err(format!(
                    "السطر {line_number}: الدالة «{current_name}» لم تُغلق بأمر «ارجع»."
                ));
            }
            let name = parsed_name?;
            if function_names.insert(name.clone(), ()).is_some() {
                return Err(format!("الدالة «{name}» معرّفة أكثر من مرة."));
            }
            active_function = Some((name, Vec::new()));
            continue;
        }

        if line == "ارجع" {
            let Some((name, mut body)) = active_function.take() else {
                return Err(format!(
                    "السطر {line_number}: «ارجع» يجب أن يظهر داخل دالة."
                ));
            };
            body.push(Statement::Return);
            functions.push((name, body));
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
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::ConditionalJump {
                        mnemonic: mnemonic.to_owned(),
                        label: label.to_owned(),
                    },
                );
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
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Label(label.to_owned()),
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("اجعل ") {
            let (name, value) = rest.split_once('=').ok_or_else(|| {
                format!("السطر {line_number}: الصيغة الصحيحة هي «اجعل اسم = قيمة».")
            })?;
            let name = name.trim();
            if name.is_empty() || value.trim().is_empty() {
                return Err(format!(
                    "السطر {line_number}: اسم المتغير والقيمة مطلوبان في «اجعل»."
                ));
            }
            let bytes = parse_variable_value(value.trim(), line_number)?;
            register_variable(name, bytes.len().max(1), line_number, &mut variables)?;
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::AssignVariable {
                    name: name.to_owned(),
                    bytes,
                },
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("اقرأ") {
            if !rest.chars().next().is_some_and(char::is_whitespace) {
                return Err(format!("السطر {line_number}: ضع مسافة بعد الأمر «اقرأ»."));
            }
            let argument = rest.trim();
            let name = argument.strip_prefix("في ").ok_or_else(|| {
                format!("السطر {line_number}: الصيغة الصحيحة هي «اقرأ في اسم_المتغير».")
            })?.trim();
            if name.is_empty() || name.split_whitespace().count() != 1 {
                return Err(format!(
                    "السطر {line_number}: الصيغة الصحيحة هي «اقرأ في اسم_المتغير»."
                ));
            }
            register_variable(name, VARIABLE_READ_CAPACITY, line_number, &mut variables)?;
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::ReadVariable {
                    name: name.to_owned(),
                },
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("اطبع") {
            if !rest.chars().next().is_some_and(char::is_whitespace) {
                return Err(format!("السطر {line_number}: ضع مسافة بعد الأمر «اطبع»."));
            }
            let argument = rest.trim();

            if argument.starts_with('"') {
                let bytes = parse_quoted_text(argument, line_number)?;
                let symbol = format!("رسالة_{print_index}");
                print_index += 1;
                data_items.push(bytes.clone());
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::PrintLiteral { symbol, bytes },
                );
            } else {
                if argument.split_whitespace().count() != 1
                    || !ArabicAssembler::is_valid_identifier(argument)
                {
                    return Err(format!(
                        "السطر {line_number}: استخدم «اطبع \"نص\"» أو «اطبع اسم_المتغير»."
                    ));
                }
                register_variable(argument, 1, line_number, &mut variables)?;
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::PrintVariable {
                        name: argument.to_owned(),
                    },
                );
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("نادِ ").or_else(|| line.strip_prefix("ناد ")) {
            let name = rest.trim();
            if !ArabicAssembler::is_valid_identifier(name) {
                return Err(format!("السطر {line_number}: اسم الدالة غير صالح «{name}»."));
            }
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Call(name.to_owned()),
            );
            continue;
        }

        if let Some(pointer) = parse_pointer_load(line, line_number, &mut variables)? {
            push_statement(&mut main_statements, &mut active_function, pointer);
            continue;
        }

        if let Some(label) = line.strip_prefix("اقفز إلى ") {
            let label = label.trim();
            if !ArabicAssembler::is_valid_identifier(label) {
                return Err(format!("السطر {line_number}: اسم علامة القفز غير صالح «{label}»."));
            }
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Jump(label.to_owned()),
            );
            continue;
        }

        let assembly = assembler.translate(line).map_err(|error| {
            format!("السطر {line_number}: {error}")
        })?;

        for instruction in assembly.lines() {
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Instruction(instruction.to_owned()),
            );
        }
    }

    if let Some((name, _)) = active_function {
        return Err(format!("الدالة «{name}» لم تُغلق بأمر «ارجع»."));
    }

    if main_statements.is_empty() && functions.is_empty() {
        return Err("البرنامج العربي فارغ.".to_owned());
    }

    let mut statements = main_statements;
    // Main execution exits before reaching the out-of-line function bodies.
    statements.push(Statement::Exit);

    for (name, body) in functions {
        statements.push(Statement::FunctionLabel(name));
        statements.extend(body);
    }

    let defined_functions: HashMap<String, ()> = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::FunctionLabel(name) => Some((name.clone(), ())),
            _ => None,
        })
        .collect();

    for statement in &statements {
        if let Statement::Call(name) = statement {
            if !defined_functions.contains_key(name) {
                return Err(format!("الدالة المستهدفة «{name}» غير معرّفة."));
            }
        }
    }

    Ok((statements, data_items, variables))
}

fn assignment_code_size(bytes: &[u8]) -> Result<usize, String> {
    let chunks = (bytes.len() + 7) / 8;
    let chunk_code = chunks
        .checked_mul(7 + 10 + 3)
        .ok_or_else(|| "حجم تعليمة إسناد المتغير تجاوز المجال.".to_owned())?;
    let length_code = 7 + encode_to_bytes(&format!("MOV RBX, {}", bytes.len()))?.len() + 3;
    chunk_code
        .checked_add(length_code)
        .ok_or_else(|| "حجم تعليمة إسناد المتغير تجاوز المجال.".to_owned())
}

fn statement_size(
    statement: &Statement,
    variables: &HashMap<String, VariableLayout>,
) -> Result<usize, String> {
    match statement {
        Statement::Label(_) | Statement::FunctionLabel(_) => Ok(0),
        Statement::PrintLiteral { .. } => Ok(30),
        Statement::AssignVariable { bytes, .. } => assignment_code_size(bytes),
        Statement::ReadVariable { name } => {
            variables.get(name)
                .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
            Ok(46)
        }
        Statement::PrintVariable { .. } => Ok(39),
        Statement::PointerLoad { .. } => Ok(7),
        Statement::Jump(_) | Statement::Call(_) => Ok(5),
        Statement::ConditionalJump { .. } => Ok(6),
        Statement::Return => Ok(1),
        Statement::Exit => Ok(16),
        Statement::Instruction(instruction) => Ok(encode_to_bytes(instruction)?.len()),
    }
}

fn emit_instruction(code: &mut Vec<u8>, instruction: &str) -> Result<(), String> {
    // Compatibility path for the older hosted ELF compiler only. The new
    // bare-metal backend rejects syscall instructions and never calls this.
    if instruction.trim().eq_ignore_ascii_case("SYSCALL") {
        code.extend_from_slice(&[0x0F, 0x05]);
        return Ok(());
    }
    code.extend_from_slice(&encode_to_bytes(instruction)?);
    Ok(())
}

/// Emit a RIP-relative LEA to a .bss file offset.
fn emit_lea_register(
    code: &mut Vec<u8>,
    target_file_offset: usize,
    register: &str,
) -> Result<(), String> {
    let next_instruction_file_offset = ELF_CODE_FILE_OFFSET
        .checked_add(code.len())
        .and_then(|offset| offset.checked_add(7))
        .ok_or_else(|| "إزاحة تعليمة LEA تجاوزت المجال.".to_owned())?;

    let target_address = file_offset_to_vaddr(target_file_offset);
    let next_instruction_address = file_offset_to_vaddr(next_instruction_file_offset);
    let displacement = i32::try_from(
        target_address as i128 - next_instruction_address as i128,
    )
    .map_err(|_| "إزاحة RIP-relative تتجاوز مجال rel32.".to_owned())?;

    emit_instruction(code, &format!("LEA {register}, [RIP + {displacement}]"))
}

fn emit_variable_assignment(
    code: &mut Vec<u8>,
    variable_file_offset: usize,
    length_file_offset: usize,
    bytes: &[u8],
) -> Result<(), String> {
    for (chunk_index, chunk) in bytes.chunks(8).enumerate() {
        let mut word_bytes = [0u8; 8];
        word_bytes[..chunk.len()].copy_from_slice(chunk);
        let word = u64::from_le_bytes(word_bytes);
        let target = variable_file_offset + chunk_index * 8;

        emit_lea_register(code, target, "RAX")?;
        emit_instruction(code, &format!("MOV RBX, 0x{word:016X}"))?;
        emit_instruction(code, "MOV [RAX], RBX")?;
    }

    emit_lea_register(code, length_file_offset, "RAX")?;
    emit_instruction(code, &format!("MOV RBX, {}", bytes.len()))?;
    emit_instruction(code, "MOV [RAX], RBX")?;
    Ok(())
}

fn emit_variable_read(
    code: &mut Vec<u8>,
    variable_file_offset: usize,
    length_file_offset: usize,
    capacity: usize,
) -> Result<(), String> {
    emit_lea_register(code, variable_file_offset, "RAX")?;
    emit_instruction(code, "MOV RSI, RAX")?;
    emit_instruction(code, "MOV RAX, 0")?;
    emit_instruction(code, "MOV RDI, 0")?;
    emit_instruction(code, &format!("MOV RDX, {capacity}"))?;
    emit_instruction(code, "SYSCALL")?;

    // Preserve the number of bytes returned by read(2).
    emit_instruction(code, "MOV RBX, RAX")?;
    emit_lea_register(code, length_file_offset, "RAX")?;
    emit_instruction(code, "MOV [RAX], RBX")?;
    Ok(())
}

fn emit_variable_print(
    code: &mut Vec<u8>,
    variable_file_offset: usize,
    length_file_offset: usize,
) -> Result<(), String> {
    emit_lea_register(code, variable_file_offset, "RAX")?;
    emit_instruction(code, "MOV RSI, RAX")?;
    emit_lea_register(code, length_file_offset, "RAX")?;
    emit_instruction(code, "MOV RBX, [RAX]")?;
    emit_instruction(code, "MOV RDX, RBX")?;
    emit_instruction(code, "MOV RAX, 1")?;
    emit_instruction(code, "MOV RDI, 1")?;
    emit_instruction(code, "SYSCALL")?;
    Ok(())
}

fn relative_displacement(
    target_file_offset: u64,
    next_instruction_file_offset: u64,
    label: &str,
) -> Result<i32, String> {
    let displacement = target_file_offset as i128 - next_instruction_file_offset as i128;
    i32::try_from(displacement)
        .map_err(|_| format!("إزاحة القفز أو الاستدعاء إلى «{label}» تتجاوز مجال rel32."))
}

/// Compile the program into executable code, read-only data, and a right-sized .bss.
pub fn compile_program(source: &str) -> Result<CompiledProgram, String> {
    let (statements, data_items, mut variables) = parse_program(source)?;
    let bss_size = layout_variables(&mut variables)?;

    let mut statement_offsets = Vec::with_capacity(statements.len());
    let mut code_size = 0usize;
    for statement in &statements {
        statement_offsets.push(code_size);
        code_size = code_size
            .checked_add(statement_size(statement, &variables)?)
            .ok_or_else(|| "حجم مقطع الكود تجاوز المجال.".to_owned())?;
    }

    let total_code_size = code_size;
    let data_size: usize = data_items.iter().map(Vec::len).sum();
    let data_offset = data_file_offset(total_code_size);
    let bss_offset = bss_file_offset(total_code_size, data_size);

    let mut resolver = Resolver::new();
    let mut code_labels = HashMap::<String, u64>::new();
    let mut function_labels = HashMap::<String, u64>::new();

    for (statement, code_offset) in statements.iter().zip(statement_offsets.iter()) {
        match statement {
            Statement::Label(name) | Statement::FunctionLabel(name) => {
                let file_offset = (ELF_CODE_FILE_OFFSET + *code_offset) as u64;
                resolver.define_label(name, file_offset)?;
                code_labels.insert(name.clone(), file_offset);
                if matches!(statement, Statement::FunctionLabel(_)) {
                    function_labels.insert(name.clone(), file_offset);
                }
            }
            _ => {}
        }
    }

    let mut data_cursor = 0usize;
    let mut data = Vec::with_capacity(data_size);
    for statement in &statements {
        if let Statement::PrintLiteral { symbol, bytes } = statement {
            resolver.define_label(symbol, (data_offset + data_cursor) as u64)?;
            data.extend_from_slice(bytes);
            data_cursor += bytes.len();
        }
    }

    for (name, layout) in &variables {
        let file_offset = bss_offset
            .checked_add(layout.bss_offset)
            .ok_or_else(|| format!("إزاحة .bss للمتغير «{name}» تجاوزت المجال."))?;
        resolver.define_label(name, file_offset as u64)?;
    }

    for statement in &statements {
        let target = match statement {
            Statement::Jump(name) => Some(name),
            Statement::ConditionalJump { label, .. } => Some(label),
            _ => None,
        };
        if let Some(name) = target {
            if !code_labels.contains_key(name) {
                return Err(format!("العلامة الهدف «{name}» غير معرّفة."));
            }
        }

        if let Statement::Call(name) = statement {
            if !function_labels.contains_key(name) {
                return Err(format!("الدالة المستهدفة «{name}» غير معرّفة."));
            }
        }
    }

    let mut code = Vec::with_capacity(total_code_size);
    for statement in &statements {
        match statement {
            Statement::Label(_) | Statement::FunctionLabel(_) => {}
            Statement::Instruction(instruction) => emit_instruction(&mut code, instruction)?,
            Statement::Exit => {
                emit_instruction(&mut code, "MOV RAX, 60")?;
                emit_instruction(&mut code, "MOV RDI, 0")?;
                emit_instruction(&mut code, "SYSCALL")?;
            }
            Statement::Return => emit_instruction(&mut code, "RET")?,
            Statement::PrintLiteral { symbol, bytes } => {
                let data_file_offset = resolver
                    .resolve_label(symbol)
                    .ok_or_else(|| format!("عنوان النص «{symbol}» غير موجود."))?
                    as usize;
                let data_virtual_address = file_offset_to_vaddr(data_file_offset);

                for instruction in [
                    "MOV RAX, 1".to_owned(),
                    "MOV RDI, 1".to_owned(),
                    format!("MOV RSI, {data_virtual_address}"),
                    format!("MOV RDX, {}", bytes.len()),
                    "SYSCALL".to_owned(),
                ] {
                    emit_instruction(&mut code, &instruction)?;
                }
            }
            Statement::AssignVariable { name, bytes } => {
                let layout = variables.get(name)
                    .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
                let file_offset = resolver.resolve_label(name).unwrap() as usize;
                emit_variable_assignment(
                    &mut code,
                    file_offset,
                    bss_offset + layout.length_offset,
                    bytes,
                )?;
            }
            Statement::ReadVariable { name } => {
                let layout = variables.get(name)
                    .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
                let file_offset = resolver.resolve_label(name).unwrap() as usize;
                emit_variable_read(
                    &mut code,
                    file_offset,
                    bss_offset + layout.length_offset,
                    layout.capacity,
                )?;
            }
            Statement::PrintVariable { name } => {
                let layout = variables.get(name)
                    .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
                let file_offset = resolver.resolve_label(name).unwrap() as usize;
                emit_variable_print(
                    &mut code,
                    file_offset,
                    bss_offset + layout.length_offset,
                )?;
            }
            Statement::PointerLoad { name, register } => {
                let file_offset = resolver
                    .resolve_label(name)
                    .ok_or_else(|| format!("عنوان المتغير «{name}» غير موجود."))?
                    as usize;
                emit_lea_register(&mut code, file_offset, register)?;
            }
            Statement::Jump(name) => {
                let target_file_offset = *code_labels
                    .get(name)
                    .ok_or_else(|| format!("العلامة الهدف «{name}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + code.len() + 5) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    name,
                )?;
                emit_instruction(&mut code, &format!("JMP {displacement}"))?;
            }
            Statement::Call(name) => {
                let target_file_offset = *function_labels
                    .get(name)
                    .ok_or_else(|| format!("الدالة «{name}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + code.len() + 5) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    name,
                )?;
                emit_instruction(&mut code, &format!("CALL {displacement}"))?;
            }
            Statement::ConditionalJump { mnemonic, label } => {
                let target_file_offset = *code_labels
                    .get(label)
                    .ok_or_else(|| format!("العلامة الهدف «{label}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + code.len() + 6) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    label,
                )?;
                emit_instruction(&mut code, &format!("{mnemonic} {displacement}"))?;
            }
        }
    }

    debug_assert_eq!(code.len(), total_code_size);

    Ok(CompiledProgram {
        code,
        data,
        bss_size,
        resolver,
        variables,
    })
}

fn baremetal_print_size(bytes: &[u8]) -> Result<usize, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "نص الطباعة ليس UTF-8 صالحاً.".to_owned())?;
    let mut size = 0usize;
    let mut column = 0usize;

    for character in text.chars() {
        if !character.is_ascii() {
            return Err(format!(
                "لا يدعم VGA text mode محارف Unicode «{character}» دون محرك خطوط؛ استخدم ASCII في صورة الإقلاع الحالية."
            ));
        }
        match character {
            '\r' => {}
            '\n' => {
                size += 6; // ADD EDI, (80 - column) * 2
                column = 0;
            }
            _ => {
                size += 10; // MOV AX, cell; MOV [EDI], AX; ADD EDI, 2
                column += 1;
                if column == 80 {
                    column = 0;
                }
            }
        }
    }

    Ok(size)
}

fn baremetal_statement_size(statement: &Statement) -> Result<usize, String> {
    match statement {
        Statement::Label(_) | Statement::FunctionLabel(_) => Ok(0),
        Statement::PrintLiteral { bytes, .. } => baremetal_print_size(bytes),
        Statement::Call(_) | Statement::Jump(_) => Ok(5),
        Statement::ConditionalJump { .. } => Ok(6),
        Statement::Return => Ok(1),
        Statement::Exit => Ok(4), // CLI; HLT; JMP back to HLT.
        Statement::Instruction(instruction) => Err(format!(
            "التعليمة «{instruction}» ليست ضمن مجموعة تعليمات 32-bit bare-metal."
        )),
        Statement::AssignVariable { .. }
        | Statement::ReadVariable { .. }
        | Statement::PrintVariable { .. }
        | Statement::PointerLoad { .. } => Err(
            "عمليات المتغيرات والمؤشرات تحتاج إلى تخصيص ذاكرة bare-metal؛ لم تُربط بهذا الهدف بعد."
                .to_owned(),
        ),
    }
}

fn emit_vga_print(
    code: &mut Vec<u8>,
    bytes: &[u8],
    column: &mut usize,
) -> Result<(), String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "نص الطباعة ليس UTF-8 صالحاً.".to_owned())?;

    for character in text.chars() {
        if !character.is_ascii() {
            return Err(format!(
                "المحرف «{character}» يحتاج إلى خط عربي مخصص؛ VGA text mode لا يعرض Unicode مباشرة."
            ));
        }

        match character {
            '\r' => {}
            '\n' => {
                let advance = ((80 - *column) * 2) as u32;
                code.extend_from_slice(&[0x81, 0xC7]); // ADD EDI, imm32
                code.extend_from_slice(&advance.to_le_bytes());
                *column = 0;
            }
            value => {
                let cell = (value as u16) | 0x0F00; // White foreground, black background.
                code.extend_from_slice(&[
                    0x66, 0xB8, cell as u8, (cell >> 8) as u8, // MOV AX, cell
                    0x66, 0x89, 0x07,                         // MOV [EDI], AX
                    0x83, 0xC7, 0x02,                         // ADD EDI, 2
                ]);
                *column += 1;
                if *column == 80 {
                    *column = 0;
                }
            }
        }
    }

    Ok(())
}

/// Compile the Arabic source subset directly to 32-bit protected-mode code.
///
/// The emitted program writes ASCII characters to VGA text memory at 0xB8000.
/// No Linux syscalls, ELF metadata, or hosted runtime are present in this code.
pub fn compile_baremetal_program(source: &str) -> Result<Vec<u8>, String> {
    let (statements, _, _) = parse_program(source)?;

    // EDI is the VGA text cursor; flat protected-mode segments are installed
    // by the first-stage bootloader before this payload is entered.
    const VGA_PREAMBLE: [u8; 5] = [0xBF, 0x00, 0x80, 0x0B, 0x00]; // MOV EDI, 0xB8000
    let mut offsets = Vec::with_capacity(statements.len());
    let mut code_size = VGA_PREAMBLE.len();

    for statement in &statements {
        offsets.push(code_size);
        code_size = code_size
            .checked_add(baremetal_statement_size(statement)?)
            .ok_or_else(|| "حجم كود bare-metal تجاوز المجال.".to_owned())?;
    }

    let mut code_labels = HashMap::<String, usize>::new();
    let mut function_labels = HashMap::<String, usize>::new();

    for (statement, offset) in statements.iter().zip(offsets.iter()) {
        match statement {
            Statement::Label(name) => {
                if code_labels.insert(name.clone(), *offset).is_some() {
                    return Err(format!("العلامة «{name}» مكررة."));
                }
            }
            Statement::FunctionLabel(name) => {
                if code_labels.insert(name.clone(), *offset).is_some() {
                    return Err(format!("العلامة «{name}» مكررة."));
                }
                function_labels.insert(name.clone(), *offset);
            }
            _ => {}
        }
    }

    for statement in &statements {
        match statement {
            Statement::Call(name) if !function_labels.contains_key(name) => {
                return Err(format!("الدالة المستهدفة «{name}» غير معرّفة."));
            }
            Statement::Jump(name) | Statement::ConditionalJump { label: name, .. }
                if !code_labels.contains_key(name) =>
            {
                return Err(format!("العلامة الهدف «{name}» غير معرّفة."));
            }
            _ => {}
        }
    }

    let mut code = Vec::with_capacity(code_size);
    code.extend_from_slice(&VGA_PREAMBLE);
    let mut column = 0usize;

    for statement in &statements {
        match statement {
            Statement::Label(_) | Statement::FunctionLabel(_) => {}
            Statement::PrintLiteral { bytes, .. } => {
                emit_vga_print(&mut code, bytes, &mut column)?;
            }
            Statement::Call(name) => {
                let target = *function_labels.get(name)
                    .ok_or_else(|| format!("الدالة «{name}» غير معرّفة."))?;
                let next = code.len() + 5;
                let displacement = i32::try_from(target as i64 - next as i64)
                    .map_err(|_| format!("مسافة CALL إلى «{name}» تجاوزت rel32."))?;
                code.push(0xE8);
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            Statement::Return => code.push(0xC3),
            Statement::Exit => code.extend_from_slice(&[0xFA, 0xF4, 0xEB, 0xFD]),
            Statement::Jump(name) => {
                let target = *code_labels.get(name)
                    .ok_or_else(|| format!("العلامة «{name}» غير معرّفة."))?;
                let next = code.len() + 5;
                let displacement = i32::try_from(target as i64 - next as i64)
                    .map_err(|_| format!("مسافة JMP إلى «{name}» تجاوزت rel32."))?;
                code.push(0xE9);
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            Statement::ConditionalJump { mnemonic, label } => {
                let target = *code_labels.get(label)
                    .ok_or_else(|| format!("العلامة «{label}» غير معرّفة."))?;
                let next = code.len() + 6;
                let displacement = i32::try_from(target as i64 - next as i64)
                    .map_err(|_| format!("مسافة القفز إلى «{label}» تجاوزت rel32."))?;
                let opcode: [u8; 2] = match mnemonic.as_str() {
                    "JE" => [0x0F, 0x84],
                    "JNE" => [0x0F, 0x85],
                    "JG" => [0x0F, 0x8F],
                    "JL" => [0x0F, 0x8C],
                    _ => return Err(format!("القفزة الشرطية «{mnemonic}» غير مدعومة.")),
                };
                code.extend_from_slice(&opcode);
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            _ => {
                return Err(
                    "يتضمن البرنامج أمراً غير مدعوم في هدف bare-metal الحالي.".to_owned(),
                );
            }
        }
    }

    debug_assert_eq!(code.len(), code_size);
    Ok(code)
}

/// ترجمة البرنامج إلى عرض Assembly رمزي، مع إظهار المتغيرات والبيانات.
pub fn translate_to_asm(arabic_code: &str) -> String {
    match render_assembly(arabic_code) {
        Ok(assembly) => assembly,
        Err(error) => format!("; خطأ في المُجمّع العربي: {error}"),
    }
}

fn render_assembly(source: &str) -> Result<String, String> {
    let (statements, _, variables) = parse_program(source)?;
    let mut lines = Vec::new();

    for statement in statements {
        match statement {
            Statement::Label(name) => lines.push(format!("{name}:")),
            Statement::FunctionLabel(name) => lines.push(format!("{name}: ; function")),
            Statement::Jump(name) => lines.push(format!("JMP {name}")),
            Statement::Call(name) => lines.push(format!("CALL {name}")),
            Statement::ConditionalJump { mnemonic, label } => {
                lines.push(format!("{mnemonic} {label}"));
            }
            Statement::Return => lines.push("RET".to_owned()),
            Statement::Exit => {
                lines.push("MOV RAX, 60".to_owned());
                lines.push("MOV RDI, 0".to_owned());
                lines.push("SYSCALL".to_owned());
            }
            Statement::Instruction(instruction) => lines.push(instruction),
            Statement::PrintLiteral { symbol, bytes } => {
                lines.push("MOV RAX, 1".to_owned());
                lines.push("MOV RDI, 1".to_owned());
                lines.push(format!("MOV RSI, [{symbol}]"));
                lines.push(format!("MOV RDX, {}", bytes.len()));
                lines.push("SYSCALL".to_owned());
            }
            Statement::AssignVariable { name, bytes } => {
                let capacity = variables.get(&name).map(|layout| layout.capacity).unwrap_or(bytes.len());
                lines.push(format!("; اجعل {name}: {} بايت، سعة محجوزة {capacity} في .bss", bytes.len()));
                lines.push("LEA RAX, [RIP + <عنوان المتغير>]".to_owned());
                lines.push("MOV RBX, <قيمة 64-bit>".to_owned());
                lines.push("MOV [RAX], RBX".to_owned());
            }
            Statement::ReadVariable { name } => {
                let capacity = variables.get(&name).map(|layout| layout.capacity).unwrap_or(VARIABLE_READ_CAPACITY);
                lines.push(format!("; اقرأ حتى {capacity} بايتاً في {name}"));
                lines.push("LEA RAX, [RIP + <عنوان المتغير>]".to_owned());
                lines.push("MOV RSI, RAX".to_owned());
                lines.push("MOV RAX, 0".to_owned());
                lines.push("MOV RDI, 0".to_owned());
                lines.push(format!("MOV RDX, {capacity}"));
                lines.push("SYSCALL".to_owned());
                lines.push("MOV RBX, RAX".to_owned());
                lines.push("MOV [عنوان_الطول], RBX".to_owned());
            }
            Statement::PrintVariable { name } => {
                lines.push(format!("; اطبع محتوى المتغير {name} وطوله المخزّن"));
                lines.push("LEA RAX, [RIP + <عنوان المتغير>]".to_owned());
                lines.push("MOV RSI, RAX".to_owned());
                lines.push("MOV RBX, [عنوان_الطول]".to_owned());
                lines.push("MOV RDX, RBX".to_owned());
                lines.push("MOV RAX, 1".to_owned());
                lines.push("MOV RDI, 1".to_owned());
                lines.push("SYSCALL".to_owned());
            }
            Statement::PointerLoad { name, register } => {
                lines.push(format!("; تحميل عنوان المتغير {name} في {register}"));
                lines.push(format!("LEA {register}, [RIP + <عنوان المتغير>]"));
            }
        }
    }

    Ok(lines.join("\n"))
}

/// ترجمة الأوامر البسيطة فقط إلى بايتات؛ البرامج ذات الرموز والذاكرة تستخدم compile_program.
pub fn translate_to_bytes(arabic_code: &str) -> Result<Vec<u8>, String> {
    ArabicAssembler::new().translate_to_bytes(arabic_code)
}

#[cfg(test)]
mod tests {
    use super::{
        calculate_abjad, compile_program, parse_arabic_number, translate_to_asm,
        translate_to_bytes, ArabicAssembler, VARIABLE_READ_CAPACITY, VARIABLE_VALUE_CAPACITY,
    };
    use super::super::encoder::Resolver;
    use super::super::elf_builder::{bss_file_offset, data_file_offset, file_offset_to_vaddr};

    #[test]
    fn يبني_كود_vga_مباشرا_دون_syscall() {
        let code = super::compile_baremetal_program("اطبع \"BURHAN\"").unwrap();
        assert_eq!(&code[..5], &[0xBF, 0x00, 0x80, 0x0B, 0x00]);
        assert!(code.windows(3).any(|bytes| bytes == [0x66, 0x89, 0x07]));
        assert!(code.windows(3).any(|bytes| bytes == [0x83, 0xC7, 0x02]));
        assert!(!code.windows(2).any(|bytes| bytes == [0x0F, 0x05]));
    }

    #[test]
    fn يجمع_استدعاء_الدالة_والعودة_في_هدف_32_بت() {
        let source = "دالة_تحية:\nاطبع \"FUNCTION\"\nارجع\nاطبع \"START\"\nنادِ دالة_تحية\nاطبع \"END\"";
        let code = super::compile_baremetal_program(source).unwrap();
        let call = code.iter().position(|byte| *byte == 0xE8).unwrap();
        let displacement = i32::from_le_bytes(code[call + 1..call + 5].try_into().unwrap());
        let target = (call + 5) as i64 + displacement as i64;
        assert!(target > call as i64);
        assert!(code.contains(&0xC3));
        assert!(!code.windows(2).any(|bytes| bytes == [0x0F, 0x05]));
    }

    #[test]
    fn يرفض_النصوص_العربية_حتى_يتوفر_محرك_خطوط_vga() {
        assert!(super::compile_baremetal_program("اطبع \"برهان\"").is_err());
    }

    #[test]
    fn يحسب_قيم_حساب_الجمل_للحروف_والاسم() {
        assert_eq!(calculate_abjad("أ"), 1);
        assert_eq!(calculate_abjad("ب"), 2);
        assert_eq!(calculate_abjad("أحمد"), 53);
        assert_eq!(calculate_abjad("أَ"), 1);
    }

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
    }

    #[test]
    fn يخزن_المتغيرات_تتابعيا_ويحتفظ_ببصمة_حساب_الجمل() {
        let program = compile_program("اجعل أحمد = 53\nاطبع أحمد").unwrap();
        let layout = program.variables.get("أحمد").unwrap();
        assert_eq!(layout.abjad_value, 53);
        assert_eq!(layout.bss_offset, 0);
        assert_eq!(layout.capacity, 2);
        assert_eq!(layout.length_offset, 8);
        assert_eq!(program.bss_size, 16);

        let base_file_offset = program.resolver.resolve_label("أحمد").unwrap() as usize;
        let expected_bss = bss_file_offset(program.code.len(), program.data.len());
        assert_eq!(base_file_offset, expected_bss + layout.bss_offset);

        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x89, 0x18]));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8B, 0x18]));
    }

    #[test]
    fn يخصص_ذاكرة_بحسب_حجم_القيمة_ويكبرها_للقراءة() {
        let small = compile_program("اجعل اسم = \"علي\"").unwrap();
        assert_eq!(small.variables["اسم"].capacity, "علي".as_bytes().len());
        assert_eq!(small.bss_size, 16);

        let long_value = "س".repeat(80);
        let large = compile_program(&format!("اجعل نص = \"{long_value}\"")).unwrap();
        assert_eq!(large.variables["نص"].capacity, 160);
        assert_eq!(large.bss_size, 168);

        let read = compile_program("اقرأ في الاسم\nاطبع الاسم").unwrap();
        assert_eq!(read.variables["الاسم"].capacity, VARIABLE_READ_CAPACITY);
        assert_eq!(read.bss_size, 72);
        assert_eq!(VARIABLE_VALUE_CAPACITY, 64);
    }

    #[test]
    fn يولد_قراءة_وطباعة_للمتغير_من_الذاكرة() {
        let program = compile_program("اقرأ في الاسم\nاطبع الاسم").unwrap();
        let layout = program.variables.get("الاسم").unwrap();

        assert_eq!(layout.abjad_value, calculate_abjad("الاسم"));
        assert!(program.bss_size >= layout.length_offset + 8);

        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8D, 0x05]));
        assert!(program.code.windows(4).any(|bytes| bytes == [0x48, 0xC7, 0xC0, 0x00]));
        assert!(program.code.windows(4).any(|bytes| bytes == [0x48, 0xC7, 0xC0, 0x01]));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x89, 0xC6]));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x89, 0x18]));
    }

    #[test]
    fn يرفض_تصادم_قيم_حساب_الجمل_بين_المتغيرات() {
        assert!(compile_program("اجعل أب = 1\nاجعل ج = 2").is_err());
    }

    #[test]
    fn يحسب_إزاحة_القفز_إلى_علامة_لاحقة() {
        let program = compile_program(
            "علامة_البداية:\nاطبع \"أهلاً\"\nاقفز إلى علامة_النهاية\nعلامة_النهاية:"
        ).unwrap();

        let target = program.resolver.resolve_label("علامة_النهاية").unwrap();
        assert!(target > 0x1000);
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
    fn يجمع_موقع_الدالة_ويولد_CALL_نسبي_مع_عودة_صحيحة() {
        let source = "دالة_تحية:\nاطبع \"مرحباً من داخل الدالة!\"\nارجع\nعلامة_البداية:\nاطبع \"بداية البرنامج.\"\nنادِ دالة_تحية\nاطبع \"انتهى البرنامج.\"";
        let program = compile_program(source).unwrap();

        let function_file_offset = program.resolver.resolve_label("دالة_تحية").unwrap();
        let call_pos = program.code.iter().position(|byte| *byte == 0xE8).unwrap();
        let displacement = i32::from_le_bytes(
            program.code[call_pos + 1..call_pos + 5].try_into().unwrap()
        );
        let call_next = 0x1000i64 + call_pos as i64 + 5;
        assert_eq!(call_next + displacement as i64, function_file_offset as i64);

        assert_eq!(program.code[call_pos], 0xE8);
        assert!(program.code.contains(&0xC3));
        // The exit syscall is placed before function bodies, preventing fall-through.
        let exit_pos = program.code.windows(7).position(|window| {
            window == [0x48, 0xC7, 0xC0, 0x3C, 0, 0, 0]
        }).unwrap();
        assert!(exit_pos < function_file_offset as usize - 0x1000);
        assert!(program.code[..call_pos].starts_with(&[0x48, 0xC7, 0xC0, 0x01]));
    }

    #[test]
    fn يحمل_عنوان_المتغير_في_المسجل_المطلوب() {
        let program = compile_program("اجعل نص = \"بيانات\"\nاحمل نص في المسجل_الثاني").unwrap();
        let variable_file_offset = program.resolver.resolve_label("نص").unwrap() as usize;
        let lea_pos = program.code.windows(3).position(|window| {
            window == [0x48, 0x8D, 0x1D]
        }).unwrap();
        let displacement = i32::from_le_bytes(
            program.code[lea_pos + 3..lea_pos + 7].try_into().unwrap()
        );
        let next_address = 0x401000i64 + lea_pos as i64 + 7;
        assert_eq!(next_address + displacement as i64, 0x400000i64 + variable_file_offset as i64);
    }

    #[test]
    fn يقبل_صيغة_تعريف_الدالة_المسماة_صراحة() {
        let program = compile_program("دالة تحية:\nارجع\nنادِ تحية").unwrap();
        assert!(program.resolver.resolve_label("تحية").is_some());
        assert!(program.code.iter().any(|byte| *byte == 0xE8));
    }

    #[test]
    fn يقبل_تحميل_عنوان_المتغير_إلى_RAX_بالصيغة_المختصرة() {
        let program = compile_program("اجعل قيمة = \"س\"\nاحمل [قيمة]").unwrap();
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8D, 0x05]));
    }

    #[test]
    fn يرفض_استدعاء_دالة_غير_معرفة_ودالة_بلا_ارجع() {
        assert!(compile_program("نادِ غير_موجودة").is_err());
        assert!(compile_program("دالة_ناقصة:\nاطبع \"x\"").is_err());
        assert!(compile_program("ارجع").is_err());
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
