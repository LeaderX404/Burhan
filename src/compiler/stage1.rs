//! Stage 1 reference compiler for the first executable Burhan instruction set.
//!
//! This deliberately small compiler is line-oriented and emits a documented
//! x86-32 ABI understood by BurhanEmulator: INT 0x30 writes DL to its terminal,
//! and INT 0x20 terminates the guest. It is a reference implementation while
//! the equivalent parser is being moved into compiler.burhan.

#![cfg(test)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Label(String),
    Print(Vec<u8>),
    LoadEax(u32),
    AddEax(u32),
    Jump(String),
}

fn strip_comment(line: &str) -> String {
    let mut quoted = false;
    let mut escaped = false;
    let mut output = String::new();

    for ch in line.chars() {
        if escaped {
            output.push(ch);
            escaped = false;
            continue;
        }
        if quoted && ch == '\\' {
            output.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            quoted = !quoted;
            output.push(ch);
            continue;
        }
        if ch == '#' && !quoted {
            break;
        }
        output.push(ch);
    }

    output
}

fn parse_number(raw: &str, line: usize) -> Result<u32, String> {
    let value = raw.trim();
    let value = if value.starts_with('[') || value.ends_with(']') {
        value.strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .map(str::trim)
            .ok_or_else(|| format!("السطر {line}: الأقواس العددية غير متطابقة «{raw}»."))?
    } else {
        value
    };

    let mut normalized = String::with_capacity(value.len());
    for ch in value.chars() {
        let digit = match ch {
            '٠' => '0', '١' => '1', '٢' => '2',
            '٣' => '3', '٤' => '4', '٥' => '5',
            '٦' => '6', '٧' => '7', '٨' => '8',
            '٩' => '9', '۰' => '0', '۱' => '1',
            '۲' => '2', '۳' => '3', '۴' => '4',
            '۵' => '5', '۶' => '6', '۷' => '7',
            '۸' => '8', '۹' => '9',
            other => other,
        };
        normalized.push(digit);
    }

    let parsed = if let Some(hex) = normalized.strip_prefix("0x").or_else(|| normalized.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16)
    } else {
        normalized.parse::<u32>()
    };
    parsed.map_err(|_| format!("السطر {line}: قيمة عددية غير صالحة «{raw}»."))
}

fn parse_print(line_text: &str, line_number: usize) -> Result<Vec<u8>, String> {
    let rest = line_text
        .strip_prefix("اطبع")
        .ok_or_else(|| format!("السطر {line_number}: تعليمة طباعة غير صالحة."))?
        .trim_start();
    let body = rest
        .strip_prefix('"')
        .ok_or_else(|| format!("السطر {line_number}: صيغة الطباعة هي اطبع \"نص\"."))?;

    let mut output = String::new();
    let mut chars = body.chars();
    let mut closed = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                closed = true;
                break;
            }
            '\\' => {
                let escaped = chars.next().ok_or_else(|| {
                    format!("السطر {line_number}: محرف هروب غير مكتمل.")
                })?;
                match escaped {
                    '"' => output.push('"'),
                    '\\' => output.push('\\'),
                    'n' => output.push('\n'),
                    't' => output.push('\t'),
                    other => return Err(format!(
                        "السطر {line_number}: محرف هروب غير مدعوم \\{other}."
                    )),
                }
            }
            other => output.push(other),
        }
    }

    if !closed || !chars.as_str().trim().is_empty() {
        return Err(format!(
            "السطر {line_number}: النص يجب أن ينتهي بعلامة اقتباس مزدوجة."
        ));
    }
    if output.contains('\0') {
        return Err(format!("السطر {line_number}: لا يسمح بمحرف NUL داخل النص."));
    }
    Ok(output.into_bytes())
}

fn valid_label(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first.is_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_alphanumeric())
}

pub fn parse_source(source: &str) -> Result<Vec<Statement>, String> {
    let mut statements = Vec::new();

    for (index, raw_line) in source.lines().enumerate() {
        let line_number = index + 1;
        let cleaned = strip_comment(raw_line);
        let line = cleaned.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(name) = line.strip_suffix(':') {
            let name = name.trim();
            if !valid_label(name) {
                return Err(format!("السطر {line_number}: اسم علامة غير صالح «{name}»."));
            }
            statements.push(Statement::Label(name.to_owned()));
            continue;
        }

        if line.starts_with("اطبع") {
            statements.push(Statement::Print(parse_print(line, line_number)?));
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        match tokens.as_slice() {
            ["احمل", value, "في", "المسجل_الأول"] => {
                statements.push(Statement::LoadEax(parse_number(value, line_number)?));
            }
            ["اجمع", value, "في", "المسجل_الأول"] => {
                statements.push(Statement::AddEax(parse_number(value, line_number)?));
            }
            ["اقفز", "إلى", raw_label] => {
                let label = raw_label.trim();
                let label = if label.starts_with('[') || label.ends_with(']') {
                    label.strip_prefix('[')
                        .and_then(|inner| inner.strip_suffix(']'))
                        .ok_or_else(|| format!(
                            "السطر {line_number}: أقواس اسم العلامة غير متطابقة «{raw_label}»."
                        ))?
                } else {
                    label
                };
                if !valid_label(label) {
                    return Err(format!("السطر {line_number}: اسم علامة غير صالح «{label}»."));
                }
                statements.push(Statement::Jump(label.to_owned()));
            }
            _ => {
                return Err(format!("السطر {line_number}: صيغة Stage 1 غير معروفة «{line}»."));
            }
        }
    }

    if statements.is_empty() {
        return Err("ملف برهان لا يحتوي على تعليمات.".to_owned());
    }
    Ok(statements)
}

fn encoded_len(statement: &Statement) -> Result<usize, String> {
    match statement {
        Statement::Label(_) => Ok(0),
        Statement::Print(bytes) => bytes.len().checked_mul(4)
            .ok_or_else(|| "حجم نص الطباعة تجاوز المجال.".to_owned()),
        Statement::LoadEax(_) | Statement::AddEax(_) | Statement::Jump(_) => Ok(5),
    }
}

/// Parse and emit executable x86-32 for the initial Stage 1 statement set.
pub fn compile_source(source: &str) -> Result<Vec<u8>, String> {
    let statements = parse_source(source)?;
    let mut labels = HashMap::<String, usize>::new();
    let mut offsets = Vec::with_capacity(statements.len());
    let mut cursor = 0usize;

    for statement in &statements {
        offsets.push(cursor);
        match statement {
            Statement::Label(name) => {
                if labels.insert(name.clone(), cursor).is_some() {
                    return Err(format!("تكرار تعريف العلامة «{name}»."));
                }
            }
            _ => {
                cursor = cursor.checked_add(encoded_len(statement)?)
                    .ok_or_else(|| "حجم البرنامج تجاوز المجال.".to_owned())?;
            }
        }
    }

    let mut code = Vec::with_capacity(cursor + 2);
    for (statement, offset) in statements.iter().zip(offsets) {
        match statement {
            Statement::Label(_) => {}
            Statement::Print(bytes) => {
                // MOV DL, imm8; INT 30h. The emulator captures DL as UTF-8 bytes.
                for byte in bytes {
                    code.extend_from_slice(&[0xB2, *byte, 0xCD, 0x30]);
                }
            }
            Statement::LoadEax(value) => {
                code.push(0xB8); // MOV EAX, imm32
                code.extend_from_slice(&value.to_le_bytes());
            }
            Statement::AddEax(value) => {
                code.push(0x05); // ADD EAX, imm32
                code.extend_from_slice(&value.to_le_bytes());
            }
            Statement::Jump(label) => {
                let target = labels.get(label).copied()
                    .ok_or_else(|| format!("العلامة «{label}» غير معرّفة."))?;
                let next_instruction = offset + 5;
                let displacement = i64::try_from(target)
                    .and_then(|target| i64::try_from(next_instruction).map(|next| target - next))
                    .map_err(|_| "إزاحة القفز تجاوزت المجال.".to_owned())?;
                let displacement = i32::try_from(displacement)
                    .map_err(|_| format!("العلامة «{label}» بعيدة عن مجال JMP rel32."))?;
                code.push(0xE9); // JMP rel32
                code.extend_from_slice(&displacement.to_le_bytes());
            }
        }
    }

    code.extend_from_slice(&[0xCD, 0x20]); // INT 20h: deterministic guest exit.
    Ok(code)
}

/// Read a real UTF-8 source file, parse it line-by-line, and return x86-32 bytes.
pub fn compile_file(path: impl AsRef<Path>) -> Result<Vec<u8>, String> {
    let path = path.as_ref();
    let source = fs::read_to_string(path)
        .map_err(|error| format!("تعذرت قراءة {}: {error}", path.display()))?;
    compile_source(&source)
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{compile_file, compile_source, parse_source, Statement};
    use crate::compiler::emulator::{BurhanEmulator, StopReason};

    #[test]
    fn parses_every_initial_stage1_statement_kind() {
        let ast = parse_source(concat!(
            "علامة_البداية:\n",
            "اطبع \"جاهز\"\n",
            "احمل [٧] في المسجل_الأول\n",
            "اجمع 0x5 في المسجل_الأول\n",
            "اقفز إلى [النهاية]\n",
            "النهاية:\n",
        )).unwrap();
        assert!(matches!(ast[0], Statement::Label(_)));
        assert!(matches!(ast[1], Statement::Print(_)));
        assert_eq!(ast[2], Statement::LoadEax(7));
        assert_eq!(ast[3], Statement::AddEax(5));
        assert_eq!(ast[4], Statement::Jump("النهاية".to_owned()));
    }

    #[test]
    fn compiles_and_executes_arithmetic_and_forward_jump() {
        let source = concat!(
            "علامة_البداية:\n",
            "احمل 7 في المسجل_الأول\n",
            "اجمع 5 في المسجل_الأول\n",
            "اقفز إلى بعد_القيمة\n",
            "احمل 99 في المسجل_الأول\n",
            "بعد_القيمة:\n",
            "اطبع \"OK\"\n",
        );
        let code = compile_source(source).unwrap();
        let emulator = BurhanEmulator::run_kernel(&code);
        assert_eq!(emulator.stop_reason, Some(StopReason::Halted));
        assert_eq!(emulator.registers[0], 12);
        assert_eq!(emulator.console_output, b"OK");
    }

    #[test]
    fn reads_hello_file_compiles_and_executes_it_in_the_emulator() {
        let code = compile_file("examples/hello.burhan").unwrap();
        let emulator = BurhanEmulator::run_kernel(&code);
        assert_eq!(emulator.stop_reason, Some(StopReason::Halted));
        assert_eq!(emulator.console_output, "التحية".as_bytes());
        assert!(emulator.steps > 0);
    }

    #[test]
    fn compiles_and_executes_the_checked_in_four_instruction_example() {
        let code = compile_file("examples/stage1_subset.burhan").unwrap();
        let emulator = BurhanEmulator::run_kernel(&code);
        assert_eq!(emulator.stop_reason, Some(StopReason::Halted));
        assert_eq!(emulator.registers[0], 12);
        assert_eq!(emulator.console_output, b"OK");
    }

    #[test]
    fn rejects_malformed_numeric_brackets_and_invalid_label_starts() {
        assert!(parse_source("احمل [٧ في المسجل_الأول").is_err());
        assert!(parse_source("اقفز إلى [النهاية").is_err());
        assert!(parse_source("اقفز إلى 9نهاية").is_err());
    }

    #[test]
    fn rejects_unresolved_jump_targets() {
        let error = compile_source("اقفز إلى مفقودة").unwrap_err();
        assert!(error.contains("غير معرّفة"));
    }
}
