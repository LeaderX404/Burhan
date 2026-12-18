//! مُرمّز تعليمات محدود لمعمارية x86_64.
//!
//! يدعم تعليمات الحساب والتحكم والوصول إلى الذاكرة؛ لا يرمّز استدعاءات النظام.
//! لا يعتمد على NASM أو GAS أو GCC.

use std::collections::HashMap;
use super::morphology::{derive_word, Pattern};

/// حساب الجُمّل الكبير للحروف العربية.
/// تُوحّد أشكال الألف والهمزة، وتُهمل التشكيلات والتطويل.
pub fn calculate_abjad(word: &str) -> u64 {
    word.chars().fold(0u64, |total, character| {
        total.saturating_add(abjad_letter_value(character).unwrap_or(0))
    })
}

pub(super) fn abjad_letter_value(character: char) -> Option<u64> {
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

/// سجل الرموز: يربط أسماء العلامات بإزاحاتها داخل الملف التنفيذي.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolver {
    symbols: HashMap<String, u64>,
}

impl Resolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// تسجيل علامة بإزاحة ملفية؛ يرفض إعادة تعريف الاسم.
    pub fn define_label(&mut self, name: &str, file_offset: u64) -> Result<(), String> {
        if name.trim().is_empty() {
            return Err("اسم العلامة فارغ.".to_owned());
        }
        if self.symbols.contains_key(name) {
            return Err(format!("العلامة «{name}» معرّفة مسبقاً."));
        }
        self.symbols.insert(name.to_owned(), file_offset);
        Ok(())
    }

    /// إرجاع إزاحة العلامة داخل الملف، أو None إن لم تكن معرّفة.
    pub fn resolve_label(&self, name: &str) -> Option<u64> {
        self.symbols.get(name).copied()
    }
}


/// ترويسة Burhan Cipher v2: magic + version + source length + integrity seal.
/// لا تخزن الحزمة جذر المفتاح؛ يقدمه المستخدم إلى المحاكي عند التشغيل.
const CIPHER_MAGIC: &[u8; 4] = b"BRHN";
const CIPHER_VERSION: u8 = 3;
const CIPHER_HEADER_SIZE: usize = 13;
const CIPHER_TRAILER_SIZE: usize = 8;
const CIPHER_PATTERN_NAME: &str = "AlTaf3ila";

/// أبجدية الترميز مرتبة بحسب أبجد الكبير؛ كل بايت يصبح راديكاليْن عربيين.
const MORPH_ABJAD_ALPHABET: [char; 28] = [
    'ا', 'ب', 'ج', 'د', 'ه', 'و', 'ز', 'ح', 'ط', 'ي',
    'ك', 'ل', 'م', 'ن', 'س', 'ع', 'ف', 'ص', 'ق', 'ر',
    'ش', 'ت', 'ث', 'خ', 'ذ', 'ض', 'ظ', 'غ',
];

const I3RAB_CASE_OFFSETS: [u64; 4] = [
    0, 5, 11, 17, // رفع، نصب، جر، جزم في جدول التحويل.
];

const MODULAR_UNITS_28: [u8; 12] = [
    1, 3, 5, 9, 11, 13, 15, 17, 19, 23, 25, 27,
];

#[derive(Debug, Clone)]
struct MorphologicalSchedule {
    derived_weights: Vec<u64>,
    root_sum: u64,
    root_hash: u64,
}

fn build_morphological_schedule(root: &[char]) -> Result<MorphologicalSchedule, String> {
    if root.len() != 3 || root.iter().any(|character| {
        calculate_abjad(&character.to_string()) == 0
    }) {
        return Err("مفتاح التشفير الصرفي يجب أن يكون جذراً عربياً ثلاثياً.".to_owned());
    }

    let pattern = Pattern::new(CIPHER_PATTERN_NAME);
    let derived = derive_word(root, &pattern);
    if derived.starts_with("خطأ اشتقاق:") {
        return Err(derived);
    }

    let derived_weights: Vec<u64> = derived.chars()
        .map(|character| calculate_abjad(&character.to_string()))
        .filter(|value| *value != 0)
        .collect();
    if derived_weights.is_empty() {
        return Err("لم ينتج الوزن الصرفي مادة أبجدية صالحة لمفتاح التشفير.".to_owned());
    }

    let root_sum = root.iter().fold(0u64, |sum, character| {
        sum.saturating_add(calculate_abjad(&character.to_string()))
    });

    let root_hash = root.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, character| {
        let value = calculate_abjad(&character.to_string());
        hash.rotate_left(7)
            .wrapping_add(value)
            .wrapping_mul(0x0000_0100_0000_01B3)
    });

    Ok(MorphologicalSchedule { derived_weights, root_sum, root_hash })
}

/// معاملات إبدال قابلة للعكس في Z/28؛ تختارها المادة المشتقة وحالة الإعراب.
/// القلب يحدد ترتيب الراديكاليْن، وحالة الإعراب تتغير مع موضع البايت.
fn morphological_position(
    schedule: &MorphologicalSchedule,
    position: usize,
    lane: usize,
) -> (u8, u8, bool) {
    let case_index = position % I3RAB_CASE_OFFSETS.len();
    let case_offset = I3RAB_CASE_OFFSETS[case_index];
    let count = schedule.derived_weights.len();
    let weight = schedule.derived_weights[(position + lane) % count];
    let next_weight = schedule.derived_weights[(position + lane + 1) % count];

    let multiplier_index = weight
        .wrapping_add(schedule.root_sum)
        .wrapping_add(case_offset)
        .wrapping_add((position as u64).wrapping_mul((lane + 1) as u64))
        % MODULAR_UNITS_28.len() as u64;
    let multiplier = MODULAR_UNITS_28[multiplier_index as usize];

    // الإعلال: كل موضع يغيّر الإزاحة بمقدار (index + 1) × بصمة الجذر.
    let root_position = schedule.root_hash.wrapping_mul(position as u64 + 1);
    let shift = next_weight
        .wrapping_add(schedule.root_sum / 28)
        .wrapping_add(root_position)
        .wrapping_add(case_offset.wrapping_mul((lane + 1) as u64))
        .wrapping_add((position as u64).wrapping_mul(7))
        .wrapping_add((lane * 3) as u64)
        % 28;

    let swap_radicals = schedule.root_sum
        .wrapping_add(weight)
        .wrapping_add(position as u64)
        .wrapping_add(case_index as u64)
        % 2 != 0;

    (multiplier, shift as u8, swap_radicals)
}

fn inverse_mod_28(multiplier: u8) -> Option<u8> {
    (1u8..28).find(|candidate| (u16::from(*candidate) * u16::from(multiplier)) % 28 == 1)
}

fn alphabet_index(character: u16) -> Option<u8> {
    MORPH_ABJAD_ALPHABET.iter()
        .position(|candidate| *candidate as u32 == u32::from(character))
        .and_then(|index| u8::try_from(index).ok())
}

/// كل بايت يتحول إلى راديكاليْن أساس 28، ثم إلى حرفين أبجديين مشفّرين.
/// الناتج UTF-16LE للأحرف العربية، وأربع بايتات لكل بايت أصلي.
pub fn encrypt_morphological(bytes: &[u8], key_root: &[char]) -> Result<Vec<u8>, String> {
    let schedule = build_morphological_schedule(key_root)?;
    let capacity = bytes.len().checked_mul(4)
        .ok_or_else(|| "حجم ناتج التشفير الصرفي تجاوز المجال.".to_owned())?;
    let mut encoded = Vec::with_capacity(capacity);

    for (position, byte) in bytes.iter().copied().enumerate() {
        let mut radicals = [byte / 28, byte % 28];
        let (_, _, swap_radicals) = morphological_position(&schedule, position, 0);

        if swap_radicals {
            radicals.swap(0, 1);
        }

        for lane in 0..2 {
            let (multiplier, shift, _) = morphological_position(&schedule, position, lane);
            let substituted = (
                u16::from(radicals[lane]) * u16::from(multiplier) + u16::from(shift)
            ) % 28;
            let letter = MORPH_ABJAD_ALPHABET[substituted as usize] as u32;
            encoded.extend_from_slice(&(letter as u16).to_le_bytes());
        }
    }

    Ok(encoded)
}

/// فك الإبدال وإعادة ترتيب الراديكاليْن ثم استعادة البايت الأصلي.
pub fn decrypt_morphological(encoded: &[u8], key_root: &[char]) -> Result<Vec<u8>, String> {
    if encoded.len() % 4 != 0 {
        return Err("سلسلة الرموز الصرفية مبتورة: طول UTF-16LE غير مكتمل.".to_owned());
    }

    let schedule = build_morphological_schedule(key_root)?;
    let mut decoded = Vec::with_capacity(encoded.len() / 4);

    for (position, pair) in encoded.chunks_exact(4).enumerate() {
        let first_code = u16::from_le_bytes([pair[0], pair[1]]);
        let second_code = u16::from_le_bytes([pair[2], pair[3]]);
        let encrypted_radicals = [
            alphabet_index(first_code).ok_or_else(|| "الحزمة تحتوي رمزاً خارج الأبجدية العربية.".to_owned())?,
            alphabet_index(second_code).ok_or_else(|| "الحزمة تحتوي رمزاً خارج الأبجدية العربية.".to_owned())?,
        ];

        let mut radicals = [0u8; 2];
        for lane in 0..2 {
            let (multiplier, shift, _) = morphological_position(&schedule, position, lane);
            let inverse = inverse_mod_28(multiplier)
                .ok_or_else(|| "تعذر عكس وزن الإبدال الصرفي.".to_owned())?;
            let shifted_back = (u16::from(encrypted_radicals[lane]) + 28 - u16::from(shift)) % 28;
            radicals[lane] = ((shifted_back * u16::from(inverse)) % 28) as u8;
        }

        let (_, _, swap_radicals) = morphological_position(&schedule, position, 0);
        if swap_radicals {
            radicals.swap(0, 1);
        }

        let value = u16::from(radicals[0]) * 28 + u16::from(radicals[1]);
        if value > u8::MAX as u16 {
            return Err("أنتج فك الإعراب قيمة تتجاوز مجال البايت.".to_owned());
        }
        decoded.push(value as u8);
    }

    Ok(decoded)
}

/// بصمة سلامة غير تشفيرية؛ وظيفتها كشف التلف، وليست إثباتاً لمتانة المفتاح.
fn checksum32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5u32, |hash, byte| {
        hash.rotate_left(5)
            .wrapping_add(u32::from(*byte))
            .wrapping_mul(0x0100_0193)
    })
}

/// 64-bit payload seal stored after the reversible Arabic symbol stream.
/// It detects accidental damage; it is not a cryptographic MAC.
fn checksum64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(*byte))
            .wrapping_mul(0x0000_0100_0000_01B3)
            .rotate_left(9)
    })
}

pub fn is_cipher_payload(bytes: &[u8]) -> bool {
    bytes.starts_with(CIPHER_MAGIC)
}

/// إنشاء حزمة صرفية ذات طول أصلي وبصمة سلامة؛ لا تحتوي على مفتاح الجذر.
pub fn seal_payload(payload: &[u8], key_root: &[char]) -> Result<Vec<u8>, String> {
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| "حجم البرنامج أكبر من مجال حزمة Burhan Cipher.".to_owned())?;
    let encrypted = encrypt_morphological(payload, key_root)?;

    let mut envelope = Vec::with_capacity(CIPHER_HEADER_SIZE + encrypted.len() + CIPHER_TRAILER_SIZE);
    envelope.extend_from_slice(CIPHER_MAGIC);
    envelope.push(CIPHER_VERSION);
    envelope.extend_from_slice(&payload_len.to_le_bytes());
    envelope.extend_from_slice(&checksum32(payload).to_le_bytes());
    envelope.extend_from_slice(&encrypted);
    envelope.extend_from_slice(&checksum64(payload).to_le_bytes());
    Ok(envelope)
}

/// فك الحزمة باستخدام جذر يقدمه المستخدم؛ None تعني حمولة عادية.
pub fn unseal_payload(
    envelope: &[u8],
    key_root: &[char],
) -> Result<Option<Vec<u8>>, String> {
    if !is_cipher_payload(envelope) {
        return Ok(None);
    }
    if envelope.len() < CIPHER_HEADER_SIZE {
        return Err("ترويسة Burhan Cipher مبتورة.".to_owned());
    }
    if envelope[4] != CIPHER_VERSION {
        return Err(format!("إصدار Burhan Cipher غير مدعوم: {}.", envelope[4]));
    }

    let payload_len = u32::from_le_bytes(
        envelope[5..9].try_into().map_err(|_| "حقل الطول تالف.".to_owned())?,
    ) as usize;
    let expected_checksum = u32::from_le_bytes(
        envelope[9..13].try_into().map_err(|_| "حقل البصمة تالف.".to_owned())?,
    );
    let expected_cipher_len = payload_len.checked_mul(4)
        .ok_or_else(|| "طول الحمولة الصرفية تجاوز المجال.".to_owned())?;
    let expected_total = CIPHER_HEADER_SIZE
        .checked_add(expected_cipher_len)
        .and_then(|size| size.checked_add(CIPHER_TRAILER_SIZE))
        .ok_or_else(|| "طول حزمة Burhan Cipher تجاوز المجال.".to_owned())?;
    if envelope.len() != expected_total {
        return Err("طول حزمة Burhan Cipher لا يطابق الطول المسجل.".to_owned());
    }

    let cipher_end = CIPHER_HEADER_SIZE + expected_cipher_len;
    let expected_trailer = u64::from_le_bytes(
        envelope[cipher_end..expected_total]
            .try_into()
            .map_err(|_| "بصمة نهاية الحزمة مبتورة.".to_owned())?,
    );
    let decoded = decrypt_morphological(&envelope[CIPHER_HEADER_SIZE..cipher_end], key_root)?;
    if decoded.len() != payload_len
        || checksum32(&decoded) != expected_checksum
        || checksum64(&decoded) != expected_trailer
    {
        return Err("فشلت بصمة الحزمة الصرفية؛ المفتاح خاطئ أو البيانات تالفة.".to_owned());
    }

    Ok(Some(decoded))
}

#[derive(Debug, Clone, Copy)]
struct OpcodeSpec {
    mnemonic: &'static str,
    opcode: &'static [u8],
    extension: Option<u8>,
    has_immediate: bool,
}

/// جدول ترميز التعليمات ذات الصيغة العامة في هذا الإصدار.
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

/// تحويل تعليمة Intel واحدة إلى بايتات x86_64 خام.
pub fn encode_to_bytes(asm_instruction: &str) -> Result<Vec<u8>, String> {
    let instruction = asm_instruction.trim();
    if instruction.is_empty() {
        return Err("تعليمة Assembly فارغة.".to_owned());
    }

    let mnemonic = instruction
        .split_whitespace()
        .next()
        .ok_or_else(|| "تعليمة Assembly فارغة.".to_owned())?
        .to_ascii_uppercase();

    // Software interrupt: INT accepts an unsigned 8-bit vector.
    if mnemonic == "INT" {
        let vector_text = instruction[mnemonic.len()..].trim();
        let vector = parse_signed_imm32(vector_text)?;
        let vector = u8::try_from(vector)
            .map_err(|_| format!("متجه INT خارج المجال 0..255: «{vector_text}»."))?;
        return Ok(vec![0xCD, vector]);
    }

    // The initial stack instruction set exposes the accumulator register.
    if mnemonic == "PUSH" || mnemonic == "POP" {
        let register = instruction[mnemonic.len()..].trim().to_ascii_uppercase();
        if register != "RAX" {
            return Err(format!("التعليمة {mnemonic} تدعم RAX فقط في هذا الإصدار."));
        }
        if mnemonic == "PUSH" {
            return Ok(vec![0x50]);
        }
        return Ok(vec![0x58]);
    }

    // Direct near CALL: rel32 is relative to the next instruction.
    if mnemonic == "CALL" {
        let displacement_text = instruction[mnemonic.len()..].trim();
        let displacement = parse_signed_imm32(displacement_text)?;
        let mut bytes = vec![0xE8];
        bytes.extend_from_slice(&displacement.to_le_bytes());
        return Ok(bytes);
    }

    // Register-register arithmetic encodings requested by the runtime.
    if mnemonic == "ADD" || mnemonic == "SUB" {
        let operands = instruction[mnemonic.len()..].trim();
        if operands.eq_ignore_ascii_case("RAX, RBX") {
            return Ok(if mnemonic == "ADD" {
                vec![0x48, 0x01, 0xD8]
            } else {
                vec![0x48, 0x29, 0xD8]
            });
        }
    }

    // RIP-relative LEA: the displacement is measured from the next instruction.
    if mnemonic == "LEA" {
        let operands = instruction[mnemonic.len()..].trim();
        let (destination, address) = operands
            .split_once(',')
            .ok_or_else(|| "صيغة LEA تتطلب مسجلاً وعنواناً.".to_owned())?;
        let destination = destination.trim().to_ascii_uppercase();
        let destination_code = register_code(&destination)?;
        let address = address.trim();
        let inner = address
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .ok_or_else(|| "صيغة LEA المدعومة هي [RIP + displacement].".to_owned())?
            .trim();
        let displacement_text = inner
            .strip_prefix("RIP")
            .ok_or_else(|| "صيغة LEA المدعومة تستخدم RIP-relative addressing.".to_owned())?
            .trim()
            .strip_prefix('+')
            .map(str::trim)
            .unwrap_or_else(|| inner.strip_prefix("RIP").unwrap().trim());
        let displacement = parse_signed_imm32(displacement_text)?;
        let modrm = (destination_code << 3) | 0b101;
        let mut bytes = vec![0x48, 0x8D, modrm];
        bytes.extend_from_slice(&displacement.to_le_bytes());
        return Ok(bytes);
    }

    // Register-to-register and the two memory forms used by the variable runtime.
    if mnemonic == "MOV" {
        let operands = instruction[mnemonic.len()..].trim();
        let (destination, source) = operands
            .split_once(',')
            .ok_or_else(|| "صيغة MOV تتطلب معاملين مفصولين بفاصلة.".to_owned())?;
        let destination = destination.trim().to_ascii_uppercase();
        let source = source.trim().to_ascii_uppercase();

        match (destination.as_str(), source.as_str()) {
            ("[RAX]", "RBX") => return Ok(vec![0x48, 0x89, 0x18]),
            ("RBX", "[RAX]") => return Ok(vec![0x48, 0x8B, 0x18]),
            ("[0XB8000]", "RAX") => {
                // Legacy 64-bit text-cell store kept for the ELF compatibility path.
                return Ok(vec![0x48, 0x89, 0x04, 0x25, 0x00, 0x80, 0x0B, 0x00]);
            }
            ("[0XA0000]", "AL") => {
                // Absolute SIB addressing is valid in both 32-bit and 64-bit modes.
                // MOV byte ptr [0xA0000], AL.
                return Ok(vec![0x88, 0x04, 0x25, 0x00, 0x00, 0x0A, 0x00]);
            }
            _ => {}
        }

        if let (Ok(destination_code), Ok(source_code)) =
            (register_code(&destination), register_code(&source))
        {
            // MOV r/m64, r64: ModRM.mod=11, reg=source, r/m=destination.
            let modrm = 0b11_000_000 | (source_code << 3) | destination_code;
            return Ok(vec![0x48, 0x89, modrm]);
        }
    }

    // CMP RAX, imm32 uses the accumulator-specific encoding.
    // Other supported registers use group-1 opcode 81 /7 with ModRM.
    if mnemonic == "CMP" {
        let operands = instruction[mnemonic.len()..].trim();
        let (register, immediate) = operands
            .split_once(',')
            .ok_or_else(|| "صيغة CMP تتطلب مسجلاً وقيمة فورية.".to_owned())?;

        let register = register.trim().to_ascii_uppercase();
        let register_code = register_code(&register)?;
        let immediate = parse_signed_imm32(immediate.trim())?;

        if register == "RAX" {
            let mut bytes = vec![0x48, 0x3D];
            bytes.extend_from_slice(&immediate.to_le_bytes());
            return Ok(bytes);
        }

        let modrm = 0b11_111_000 | register_code;
        let mut bytes = vec![0x48, 0x81, modrm];
        bytes.extend_from_slice(&immediate.to_le_bytes());
        return Ok(bytes);
    }

    // Conditional branches use a signed rel32 displacement from the next instruction.
    let conditional_opcodes: &[(&str, &[u8])] = &[
        ("JE", &[0x0F, 0x84]),
        ("JNE", &[0x0F, 0x85]),
        ("JG", &[0x0F, 0x8F]),
        ("JL", &[0x0F, 0x8C]),
    ];
    let mut conditional_opcode: Option<&[u8]> = None;
    for (name, opcode) in conditional_opcodes {
        if *name == mnemonic.as_str() {
            conditional_opcode = Some(*opcode);
            break;
        }
    }
    if let Some(opcode) = conditional_opcode {
        let displacement = instruction[mnemonic.len()..].trim();
        let displacement = parse_signed_imm32(displacement)?;
        let mut bytes = opcode.to_vec();
        bytes.extend_from_slice(&displacement.to_le_bytes());
        return Ok(bytes);
    }

    // JMP rel32: the operand is a signed displacement from the next instruction.
    if mnemonic == "JMP" {
        let displacement = instruction[mnemonic.len()..].trim();
        if displacement.is_empty() || displacement.contains(char::is_whitespace) {
            return Err("صيغة JMP تتطلب إزاحة نسبية rel32 رقمية.".to_owned());
        }

        let displacement = parse_signed_imm32(displacement)?;
        let mut bytes = vec![0xE9];
        bytes.extend_from_slice(&displacement.to_le_bytes());
        return Ok(bytes);
    }

    // The first encoder revision intentionally implements only XOR RAX, RAX.
    if mnemonic == "XOR" {
        if instruction.eq_ignore_ascii_case("XOR RAX, RAX") {
            return Ok(vec![0x48, 0x31, 0xC0]);
        }
        return Err("الترميز الحالي يدعم XOR RAX, RAX فقط.".to_owned());
    }

    let spec = OPCODE_TABLE
        .iter()
        .find(|spec| spec.mnemonic == mnemonic)
        .ok_or_else(|| format!("لا يوجد ترميز لل opcode «{mnemonic}» في الجدول الحالي."))?;

    if !spec.has_immediate {
        if instruction != spec.mnemonic
            && !instruction.eq_ignore_ascii_case(spec.mnemonic)
        {
            return Err(format!("التعليمة {} لا تقبل معاملات.", spec.mnemonic));
        }
        return Ok(spec.opcode.to_vec());
    }

    let operands = instruction[mnemonic.len()..].trim();
    let (register, immediate) = operands
        .split_once(',')
        .ok_or_else(|| format!("صيغة {mnemonic} تتطلب مسجلاً وقيمة مفصولة بفاصلة."))?;

    let register = register.trim().to_ascii_uppercase();
    let register_code = register_code(&register)?;

    let immediate_text = immediate.trim();
    let immediate = match parse_signed_imm32(immediate_text) {
        Ok(value) => value,
        Err(error) if mnemonic == "MOV" => {
            let value = parse_unsigned_imm64(immediate_text).ok_or(error)?;
            // MOV r64, imm64: REX.W + B8+rd + imm64.
            let mut bytes = vec![0x48, 0xB8 + register_code];
            bytes.extend_from_slice(&value.to_le_bytes());
            return Ok(bytes);
        }
        Err(error) => return Err(error),
    };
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

fn register_code(register: &str) -> Result<u8, String> {
    match register {
        "RAX" => Ok(0b000),
        "RCX" => Ok(0b001),
        "RDX" => Ok(0b010),
        "RBX" => Ok(0b011),
        "RSP" => Ok(0b100),
        "RBP" => Ok(0b101),
        "RSI" => Ok(0b110),
        "RDI" => Ok(0b111),
        _ => Err(format!("المسجل «{register}» غير مدعوم في هذا الترميز.")),
    }
}

fn parse_unsigned_imm64(value: &str) -> Option<u64> {
    if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        if hex.is_empty() {
            return None;
        }
        u64::from_str_radix(hex, 16).ok()
    } else {
        value.parse::<u64>().ok()
    }
}

fn parse_signed_imm32(value: &str) -> Result<i32, String> {
    let parsed = if let Some(hex) = value.strip_prefix("-0x").or_else(|| value.strip_prefix("-0X")) {
        let magnitude = i64::from_str_radix(hex, 16)
            .map_err(|_| format!("قيمة فورية غير صحيحة «{value}»."))?;
        -magnitude
    } else if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16)
            .map_err(|_| format!("قيمة فورية غير صحيحة «{value}»."))?
    } else {
        value
            .parse::<i64>()
            .map_err(|_| format!("قيمة فورية غير صحيحة «{value}»."))?
    };

    i32::try_from(parsed).map_err(|_| {
        format!(
            "القيمة «{value}» خارج مجال immediate/displacement الموقّع 32-bit."
        )
    })
}

#[cfg(all(test, feature = "unit-tests"))]
mod resolver_tests {
    use super::Resolver;

    #[test]
    fn resolves_file_offsets_for_ascii_and_arabic_labels() {
        let mut resolver = Resolver::new();
        resolver.define_label("start", 0x1000).unwrap();
        resolver.define_label("رسالة", 0x2000).unwrap();

        assert_eq!(resolver.resolve_label("start"), Some(0x1000));
        assert_eq!(resolver.resolve_label("رسالة"), Some(0x2000));
        assert_eq!(resolver.resolve_label("missing"), None);
    }

    #[test]
    fn rejects_duplicate_labels() {
        let mut resolver = Resolver::new();
        resolver.define_label("نهاية", 64).unwrap();
        assert!(resolver.define_label("نهاية", 128).is_err());
    }
}

#[cfg(all(test, feature = "unit-tests"))]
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
    fn encodes_linux_write_syscall_register_arguments() {
        assert_eq!(
            encode_to_bytes("MOV RDI, 1").unwrap(),
            vec![0x48, 0xC7, 0xC7, 0x01, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            encode_to_bytes("MOV RSI, 4202496").unwrap(),
            vec![0x48, 0xC7, 0xC6, 0x00, 0x20, 0x40, 0x00]
        );
        assert_eq!(
            encode_to_bytes("MOV RDX, 27").unwrap(),
            vec![0x48, 0xC7, 0xC2, 0x1B, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_mode13h_framebuffer_byte_store() {
        assert_eq!(
            encode_to_bytes("MOV [0xA0000], AL").unwrap(),
            vec![0x88, 0x04, 0x25, 0x00, 0x00, 0x0A, 0x00]
        );
    }

    #[test]
    fn encodes_memory_load_and_store_exactly() {
        assert_eq!(
            encode_to_bytes("MOV [RAX], RBX").unwrap(),
            vec![0x48, 0x89, 0x18]
        );
        assert_eq!(
            encode_to_bytes("MOV RBX, [RAX]").unwrap(),
            vec![0x48, 0x8B, 0x18]
        );
    }

    #[test]
    fn encodes_rip_relative_lea_and_register_moves() {
        assert_eq!(
            encode_to_bytes("LEA RAX, [RIP + 0]").unwrap(),
            vec![0x48, 0x8D, 0x05, 0, 0, 0, 0]
        );
        assert_eq!(encode_to_bytes("MOV RSI, RAX").unwrap(), vec![0x48, 0x89, 0xC6]);
        assert_eq!(encode_to_bytes("MOV RBX, RAX").unwrap(), vec![0x48, 0x89, 0xC3]);
        assert_eq!(encode_to_bytes("MOV RDX, RBX").unwrap(), vec![0x48, 0x89, 0xDA]);
    }

    #[test]
    fn encodes_full_width_register_immediates() {
        assert_eq!(
            encode_to_bytes("MOV RBX, 0x8877665544332211").unwrap(),
            vec![0x48, 0xBB, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]
        );
    }

    #[test]
    fn encodes_stack_call_and_register_arithmetic() {
        assert_eq!(encode_to_bytes("PUSH RAX").unwrap(), vec![0x50]);
        assert_eq!(encode_to_bytes("POP RAX").unwrap(), vec![0x58]);
        assert_eq!(
            encode_to_bytes("CALL -16").unwrap(),
            vec![0xE8, 0xF0, 0xFF, 0xFF, 0xFF]
        );
        assert_eq!(encode_to_bytes("RET").unwrap(), vec![0xC3]);
        assert_eq!(
            encode_to_bytes("ADD RAX, RBX").unwrap(),
            vec![0x48, 0x01, 0xD8]
        );
        assert_eq!(
            encode_to_bytes("SUB RAX, RBX").unwrap(),
            vec![0x48, 0x29, 0xD8]
        );
    }

    #[test]
    fn encodes_cmp_rax_imm32() {
        assert_eq!(
            encode_to_bytes("CMP RAX, 5").unwrap(),
            vec![0x48, 0x3D, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_jmp_forward_rel32() {
        assert_eq!(
            encode_to_bytes("JMP 8").unwrap(),
            vec![0xE9, 0x08, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_je_rel32() {
        assert_eq!(
            encode_to_bytes("JE 8").unwrap(),
            vec![0x0F, 0x84, 0x08, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_jne_rel32() {
        assert_eq!(
            encode_to_bytes("JNE -6").unwrap(),
            vec![0x0F, 0x85, 0xFA, 0xFF, 0xFF, 0xFF]
        );
    }

    #[test]
    fn encodes_jg_and_jl_rel32() {
        assert_eq!(
            encode_to_bytes("JG -50").unwrap(),
            vec![0x0F, 0x8F, 0xCE, 0xFF, 0xFF, 0xFF]
        );
        assert_eq!(
            encode_to_bytes("JL 12").unwrap(),
            vec![0x0F, 0x8C, 0x0C, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn encodes_cmp_rbx_immediate() {
        assert_eq!(
            encode_to_bytes("CMP RBX, 0").unwrap(),
            vec![0x48, 0x81, 0xFB, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn refuses_syscall_and_encodes_direct_vga_store() {
        assert!(encode_to_bytes("SYSCALL").is_err());
        assert_eq!(
            encode_to_bytes("MOV [0xB8000], RAX").unwrap(),
            vec![0x48, 0x89, 0x04, 0x25, 0x00, 0x80, 0x0B, 0x00]
        );
    }

    #[test]
    fn encodes_xor_rax_rax() {
        assert_eq!(
            encode_to_bytes("XOR RAX, RAX").unwrap(),
            vec![0x48, 0x31, 0xC0]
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
        assert!(encode_to_bytes("MOV R8, 1").is_err());
        assert_eq!(
            encode_to_bytes("MOV RAX, 2147483648").unwrap(),
            vec![0x48, 0xB8, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00]
        );
        assert!(encode_to_bytes("ADD RAX, 2147483648").is_err());
        assert!(encode_to_bytes("RET 1").is_err());
        assert!(encode_to_bytes("XOR RBX, RBX").is_err());
        assert!(encode_to_bytes("CMP R8, 1").is_err());
        assert!(encode_to_bytes("JMP some_label").is_err());
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod burhan_cipher_tests {
    use super::{decrypt_morphological, encrypt_morphological, seal_payload, unseal_payload};

    #[test]
    fn morphological_cipher_round_trips_binary_and_arabic_payloads() {
        let original = b"Burhan: \xd8\xa8\xd8\xb1\xd9\x87\xd8\xa7\xd9\x86";
        let encrypted = encrypt_morphological(original, &['ح', 'ي', 'ي']).unwrap();
        assert_eq!(encrypted.len(), original.len() * 4);
        assert_ne!(encrypted, original);
        assert_eq!(decrypt_morphological(&encrypted, &['ح', 'ي', 'ي']).unwrap(), original);
    }

    #[test]
    fn reversible_morphology_covers_every_possible_byte_value() {
        let original: Vec<u8> = (0u8..=u8::MAX).collect();
        let encrypted = encrypt_morphological(&original, &['ح', 'ي', 'ي']).unwrap();
        assert_eq!(encrypted.len(), original.len() * 4);
        assert_eq!(decrypt_morphological(&encrypted, &['ح', 'ي', 'ي']).unwrap(), original);
    }

    #[test]
    fn derived_root_and_position_change_the_morphological_code() {
        let original = [0, 1, 2, 27, 28, 127, 128, 254, 255];
        let first = encrypt_morphological(&original, &['ح', 'ي', 'ي']).unwrap();
        let second = encrypt_morphological(&original, &['ك', 'ت', 'ب']).unwrap();
        assert_ne!(first, second);
        assert_eq!(decrypt_morphological(&first, &['ح', 'ي', 'ي']).unwrap(), original);
        assert_eq!(decrypt_morphological(&second, &['ك', 'ت', 'ب']).unwrap(), original);
    }

    #[test]
    fn encrypted_envelope_requires_the_same_root_and_rejects_tampering() {
        let original = [0xB8, 7, 0, 0, 0, 0xCD, 0x20];
        let envelope = seal_payload(&original, &['ح', 'ي', 'ي']).unwrap();
        assert!(unseal_payload(&envelope, &['ك', 'ت', 'ب']).is_err());
        assert_eq!(
            unseal_payload(&envelope, &['ح', 'ي', 'ي']).unwrap().unwrap(),
            original
        );

        let mut damaged = envelope;
        let last = damaged.len() - 2;
        let symbol = u16::from_le_bytes([damaged[last], damaged[last + 1]]);
        let next_symbol = if symbol == 'غ' as u16 { 'ا' as u16 } else { symbol + 1 };
        damaged[last..last + 2].copy_from_slice(&next_symbol.to_le_bytes());
        assert!(unseal_payload(&damaged, &['ح', 'ي', 'ي']).is_err());
    }

    #[test]
    fn refuses_non_triliteral_or_non_arabic_roots() {
        assert!(encrypt_morphological(&[1, 2], &['ا', 'ب']).is_err());
        assert!(encrypt_morphological(&[1, 2], &['a', 'b', 'c']).is_err());
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod hell_encoding_tests {
    use super::encode_to_bytes;

    #[test]
    fn encodes_the_hell_interrupt_vector() {
        assert_eq!(encode_to_bytes("INT 0x99").unwrap(), vec![0xCD, 0x99]);
        assert_eq!(encode_to_bytes("INT 32").unwrap(), vec![0xCD, 0x20]);
        assert!(encode_to_bytes("INT 256").is_err());
    }
}
