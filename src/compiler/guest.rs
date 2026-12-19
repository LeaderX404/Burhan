//! Run the self-hosted compiler and validate its BRH1 record.
use super::emulator::{
    BurhanEmulator, StopReason, STAGE1_MAX_OUTPUT_SIZE, STAGE1_MAX_SOURCE_SIZE, STAGE1_OUTPUT_BASE,
    STAGE1_OUTPUT_LIMIT, STAGE1_RESULT_BASE, STAGE1_RESULT_MAGIC, STAGE1_RESULT_STATUS_SUCCESS,
};

pub const SEED_MISSING: &str = "البذرة الأولى مفقودة. لا يمكن إعادة البناء بدونها.";
pub const SEED_FILE: &str = "src/bin/bootstrap_compiler.bin";

/// Read the release artifact, never fall back to an embedded or generated seed.
pub fn load_seed() -> Result<Vec<u8>, String> {
    use std::io::Read;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SEED_FILE);
    let file = std::fs::File::open(&path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            SEED_MISSING.to_owned()
        } else {
            format!("تعذرت قراءة {}: {error}", path.display())
        }
    })?;
    let limit = super::boot_sector::MAX_BOOT_PAYLOAD_SIZE;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)
        .map_err(|error| format!("تعذرت قراءة {}: {error}", path.display()))?;
    if bytes.is_empty() || bytes.len() > limit {
        return Err(format!("حجم بذرة x86 غير صالح ({} بايت).", bytes.len()));
    }
    Ok(bytes)
}

/// Interactive Stage-1 entry points accept a final line without Enter.
/// The compiler's raw byte interface and seed reproduction stay unchanged.
pub fn line_terminated_source(source: &str) -> std::borrow::Cow<'_, str> {
    if source.ends_with('\n') {
        source.into()
    } else {
        format!("{source}\n").into()
    }
}

/// Compile source bytes with an explicitly supplied Stage-1 seed.
pub fn compile_guest_source_with_payload(
    source: &[u8],
    compiler_payload: &[u8],
    step_limit: usize,
) -> Result<Vec<u8>, String> {
    if source.len() > STAGE1_MAX_SOURCE_SIZE {
        return Err(format!(
            "حجم المصدر {} بايت يتجاوز حد Stage 1 البالغ {} بايت.",
            source.len(),
            STAGE1_MAX_SOURCE_SIZE,
        ));
    }

    if source.contains(&0) {
        return Err("مصدر Stage 1 لا يمكن أن يحتوي على محرف NUL.".to_owned());
    }

    let compilation =
        BurhanEmulator::run_kernel_with_memory_input(compiler_payload, source, step_limit);
    if compilation.stop_reason != Some(StopReason::Halted) {
        return Err(format!(
            "لم ينهِ مترجم الضيف عمله بنجاح: {:?}.",
            compilation.stop_reason,
        ));
    }

    let read_result = |offset: usize| -> Result<u32, String> {
        let address = STAGE1_RESULT_BASE
            .checked_add(offset)
            .and_then(|value| value.checked_add(4).map(|end| (value, end)))
            .ok_or_else(|| "عنوان سجل نتيجة Stage 1 تجاوز المجال.".to_owned())?;
        let bytes = compilation
            .ram
            .get(address.0..address.1)
            .ok_or_else(|| "سجل نتيجة Stage 1 خارج RAM المحاكي.".to_owned())?;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("four-byte result field"),
        ))
    };
    let magic = read_result(0)?;
    if magic != STAGE1_RESULT_MAGIC {
        return Err(format!(
            "مترجم Stage 1 لم يعلن بروتوكول النتيجة BRH1 (0x{magic:08X})؛ رُفض الخرج."
        ));
    }

    let status = read_result(4)?;
    let reported_len = read_result(8)? as usize;
    let error_offset = read_result(12)?;
    let error_code = read_result(16)?;
    if status != STAGE1_RESULT_STATUS_SUCCESS {
        let offset = usize::try_from(error_offset)
            .map_err(|_| "إزاحة خطأ Stage 1 لا يمكن تمثيلها على المضيف.".to_owned())?;
        if offset > source.len() {
            return Err(format!(
                "بروتوكول خطأ Stage 1 غير صالح: source_offset={error_offset} خارج مصدر بطول {} بايت.",
                source.len()
            ));
        }
        let line = source[..offset]
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count()
            + 1;
        let line_start = source[..offset]
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |position| position + 1);
        let column = source[line_start..offset]
            .iter()
            .filter(|&&byte| byte & 0xC0 != 0x80)
            .count()
            + 1;
        let end = source[offset..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(source.len(), |relative| offset + relative);
        let row = String::from_utf8_lossy(&source[line_start..end]);
        let (symbol, expected, example) = rejection_hint(&row, error_code);
        return Err(format!(
            "رفض مترجم Stage 1 المصدر (السطر {line}، العمود {column}): الرمز «{symbol}». توقعت: {expected}. مثال: {example} [status={status}, error_code={error_code}, source_offset={error_offset} ]"
        ));
    }
    if error_offset != u32::MAX || error_code != 0 {
        return Err("تناقض بروتوكول Stage 1: نتيجة نجاح تحمل بيانات خطأ.".to_owned());
    }
    if reported_len < 2 {
        return Err(format!(
            "مترجم Stage 1 أعلن نجاحاً بطول خرج غير صالح: {reported_len}."
        ));
    }
    if reported_len > STAGE1_MAX_OUTPUT_SIZE {
        return Err(format!(
            "خرج Stage 1 ({reported_len} بايت) يتجاوز المساحة الآمنة البالغة {STAGE1_MAX_OUTPUT_SIZE} بايت."
        ));
    }

    let output_start = STAGE1_OUTPUT_BASE;
    let output_end_exclusive = output_start
        .checked_add(reported_len)
        .ok_or_else(|| "نطاق تعليمات Stage 1 تجاوز المجال.".to_owned())?;
    if output_end_exclusive > STAGE1_OUTPUT_LIMIT {
        return Err("خرج Stage 1 تجاوز الحد السابق لذاكرة VGA.".to_owned());
    }
    let expected_edi = output_start
        .checked_add(reported_len - 2)
        .ok_or_else(|| "مؤشر خرج Stage 1 تجاوز المجال.".to_owned())?;
    let actual_edi = compilation.registers[5] as usize;
    if actual_edi != expected_edi {
        return Err(format!(
            "تناقض بروتوكول Stage 1: EDI=0x{actual_edi:X}، والطول المعلن يتطلب 0x{expected_edi:X}."
        ));
    }

    let generated = compilation
        .ram
        .get(output_start..output_end_exclusive)
        .ok_or_else(|| "خرج مترجم الضيف يقع خارج RAM المحاكي.".to_owned())?;
    if generated[generated.len() - 2..] != [0xCD, 0x20] {
        return Err("خرج مترجم الضيف لا ينتهي بتعليمة INT 20h.".to_owned());
    }

    Ok(generated.to_vec())
}

// The guest owns the decision to reject. The host presents its offset and
// error code as a bounded, readable hint without expanding the seed's strings.
fn rejection_hint(row: &str, code: u32) -> (String, &'static str, &'static str) {
    let row = row.trim();
    let mut words = row.split_whitespace();
    let command = words.next().unwrap_or("");
    let tail = || row.split_whitespace().last().unwrap_or(command);
    let (symbol, expected, example) = match code {
        3 => (
            row.strip_prefix("اطبع").unwrap_or(row).trim(),
            "نصًا بين علامتي اقتباس",
            "اطبع \"مرحبًا\"",
        ),
        4 => (tail(), "اسم علامة معرّفة في البرنامج", "بداية:"),
        _ => match command {
            "اطبع" => (tail(), "نصًا بين علامتي اقتباس", "اطبع \"مرحبًا\""),
            "اجعل" => (
                tail(),
                "اسم متغير = عدد صحيح من 32 بت، أو تحديث متغير معرّف",
                "اجعل عدد = 5",
            ),
            "احمل" | "اجمع" | "اطرح" => (
                row.strip_prefix(command).unwrap_or(row).trim(),
                "عددًا أو سجلًا ثم «في» واسم سجل صالح",
                "احمل 5 في المسجل_الأول",
            ),
            "اقفز" | "نادِ" => (tail(), "«إلى» واسم علامة معرّفة، أو اسم الدالة بعد «نادِ»", "اقفز إلى بداية"),
            "إن" | "طالما" => (row, "اسم متغير، ثم مقارنة وقيمة، ثم «نهاية» للكتلة", "إن عدد > 0"),
            "إذا" => (row, "«تساوى» أو «اختلف» أو مقارنة، ثم قفز إلى علامة", "إذا تساوى اقفز إلى بداية"),
            "نهاية" | "وإلا" => (command, "كتلة مفتوحة قبل هذا الأمر", "إن عدد > 0"),
            _ => (command, "اجعل، اطبع، احمل، إذا، إن، طالما، أو تعريف علامة مثل «بداية:»", "اطبع \"مرحبًا\""),
        },
    };
    let symbol = if symbol.is_empty() { "نهاية السطر" } else { symbol };
    let mut chars = symbol.chars();
    let mut excerpt: String = chars.by_ref().take(60).map(|ch| if ch.is_control() { '�' } else { ch }).collect();
    if chars.next().is_some() {
        excerpt.push('…');
    }
    (excerpt, expected, example)
}
