//! مُرمّز تعليمات محدود لمعمارية x86_64.
//!
//! يدعم ترميز MOV وADD وSUB على RAX/RBX مع قيمة فورية موقعة 32-bit،
//! إضافة إلى RET. لا يعتمد على NASM أو GAS أو GCC.

#[derive(Debug, Clone, Copy)]
struct OpcodeSpec {
    mnemonic: &'static str,
    opcode: &'static [u8],
    extension: Option<u8>,
    has_immediate: bool,
}

/// جدول تعليمات x86_64 المدعومة في هذا الإصدار.
/// المجموعة 0 من 81 هي ADD، والمجموعة 5 هي SUB.
/// C7 /0 ترمز MOV r/m64, imm32 مع REX.W.
const OPCODE_TABLE: &[OpcodeSpec] = &[
    OpcodeSpec {
        mnemonic: "MOV",
        opcode: &[0xC7],
        extension: Some(0),
        has_immediate: true,
    },
    OpcodeSpec {
        mnemonic: "ADD",
        opcode: &[0x81],
        extension: Some(0),
        has_immediate: true,
    },
    OpcodeSpec {
        mnemonic: "SUB",
        opcode: &[0x81],
        extension: Some(5),
        has_immediate: true,
    },
    OpcodeSpec {
        mnemonic: "RET",
        opcode: &[0xC3],
        extension: None,
        has_immediate: false,
    },
];

/// يحول تعليمة Intel واحدة إلى بايتات x86_64 خام.
///
/// أمثلة:
/// - MOV RAX, 5 -> 48 C7 C0 05 00 00 00
/// - ADD RBX, 3 -> 48 81 C3 03 00 00 00
/// - SUB RAX, 1 -> 48 81 E8 01 00 00 00
/// - RET -> C3
pub fn encode_to_bytes(asm_instruction: &str) -> Result<Vec<u8>, String> {
    let instruction = asm_instruction.trim();
    if instruction.is_empty() {
        return Err("تعليمة Assembly فارغة.".to_owned());
    }

    let (mnemonic, spec) = find_opcode(instruction)?;
    if !spec.has_immediate {
        if instruction != mnemonic {
            return Err(format!("التعليمة {mnemonic} لا تقبل معاملات."));
        }
        return Ok(spec.opcode.to_vec());
    }

    let operands = instruction[mnemonic.len()..].trim();
    let (register, immediate) = operands
        .split_once(',')
        .ok_or_else(|| format!("صيغة {mnemonic} تتطلب مسجلاً وقيمة مفصولة بفاصلة."))?;

    let register = register.trim().to_ascii_uppercase();
    let register_code = match register.as_str() {
        "RAX" => 0b000,
        "RBX" => 0b011,
        _ => {
            return Err(format!(
                "المسجل «{register}» غير مدعوم؛ المتاح حالياً RAX وRBX."
            ));
        }
    };

    let immediate = parse_signed_imm32(immediate.trim())?;
    let extension = spec
        .extension
        .ok_or_else(|| format!("جدول الترميز للتعليمة {mnemonic} غير مكتمل."))?;

    // ModRM: mod=11 (register), reg=opcode extension, r/m=register code.
    let modrm = 0b11_000_000 | (extension << 3) | register_code;

    let mut bytes = Vec::with_capacity(7);
    // REX.W selects 64-bit operand size.
    bytes.push(0x48);
    bytes.extend_from_slice(spec.opcode);
    bytes.push(modrm);
    bytes.extend_from_slice(&immediate.to_le_bytes());
    Ok(bytes)
}

fn find_opcode(instruction: &str) -> Result<(&str, &'static OpcodeSpec), String> {
    let mnemonic = instruction
        .split_whitespace()
        .next()
        .ok_or_else(|| "تعليمة Assembly فارغة.".to_owned())?
        .to_ascii_uppercase();

    OPCODE_TABLE
        .iter()
        .find(|spec| spec.mnemonic == mnemonic)
        .map(|spec| (spec.mnemonic, spec))
        .ok_or_else(|| format!("لا يوجد ترميز لل opcode «{mnemonic}» في الجدول الحالي."))
}

fn parse_signed_imm32(value: &str) -> Result<i32, String> {
    let parsed = if let Some(hex) = value.strip_prefix("-0x").or_else(|| value.strip_prefix("-0X")) {
        let magnitude = i64::from_str_radix(hex, 16)
            .map_err(|_| format!("قيمة فورية غير صحيحة «{value}»."))?;
        -magnitude
    } else if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16)
            .map_err(|_| format!("قيمة فورية غير صحيحة «{value}». "))?
    } else {
        value
            .parse::<i64>()
            .map_err(|_| format!("قيمة فورية غير صحيحة «{value}»."))?
    };

    i32::try_from(parsed).map_err(|_| {
        format!(
            "القيمة «{value}» خارج مجال immediate الموقّع 32-bit المستخدم في هذا الترميز."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::encode_to_bytes;

    #[test]
    fn encodes_mov_rax_5_exactly() {
        assert_eq!(
            encode_to_bytes("MOV RAX, 5").unwrap(),
            vec![0x48, 0xC7, 0xC0, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_mov_rbx_5() {
        assert_eq!(
            encode_to_bytes("MOV RBX, 5").unwrap(),
            vec![0x48, 0xC7, 0xC3, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_add_rbx_3() {
        assert_eq!(
            encode_to_bytes("ADD RBX, 3").unwrap(),
            vec![0x48, 0x81, 0xC3, 0x03, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_sub_rax_1() {
        assert_eq!(
            encode_to_bytes("SUB RAX, 1").unwrap(),
            vec![0x48, 0x81, 0xE8, 0x01, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_ret() {
        assert_eq!(encode_to_bytes("RET").unwrap(), vec![0xC3]);
    }

    #[test]
    fn encodes_signed_negative_immediate_as_twos_complement() {
        assert_eq!(
            encode_to_bytes("MOV RAX, -1").unwrap(),
            vec![0x48, 0xC7, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF]
        );
    }

    #[test]
    fn rejects_unsupported_mnemonics_registers_and_immediate_ranges() {
        assert!(encode_to_bytes("JMP label").is_err());
        assert!(encode_to_bytes("MOV RCX, 1").is_err());
        assert!(encode_to_bytes("MOV RAX, 2147483648").is_err());
        assert!(encode_to_bytes("RET 1").is_err());
    }
}
