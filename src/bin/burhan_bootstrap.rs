use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use burhan_web::compiler::boot_sector::{
    build_bootable_image, build_stage1_bootable_image, BOOT_PAYLOAD_LBA, DISK_IMAGE_SIZE,
    MAX_BOOT_PAYLOAD_SIZE, SECTOR_SIZE,
};
use burhan_web::compiler::emulator::{
    BurhanEmulator, StopReason, DEFAULT_STEP_LIMIT, STAGE1_MAX_OUTPUT_SIZE,
    STAGE1_MAX_SOURCE_SIZE, STAGE1_OUTPUT_BASE, STAGE1_OUTPUT_LIMIT,
    STAGE1_RESULT_BASE, STAGE1_RESULT_MAGIC, STAGE1_RESULT_STATUS_SUCCESS,
};

const DEFAULT_OUTPUT: &str = "compiler.img";
const SELF_HOST_STEP_LIMIT: usize = 100_000_000;
const SELF_HOST_DEFAULT_OUTPUT: &str = "bootstrap_compiler_v2.bin";

/// Package an x86-32 payload in a BIOS disk image.
///
/// Stage 2 enters 32-bit protected mode, stages the payload below 0x90000,
/// and copies it to the compiler's fixed 0x100000 load address.
fn write_payload_to_image(payload: &[u8], output_path: &Path) -> Result<usize, String> {
    if payload.is_empty() {
        return Err("أنتج مترجم برهان حمولة فارغة.".to_owned());
    }

    // The Stage-2 EDD loader stages up to 896 sectors below 0x90000.
    if payload.len() > MAX_BOOT_PAYLOAD_SIZE {
        return Err(format!(
            "الحمولة {} بايت تتجاوز مخزن التحميل منخفض الذاكرة ({} بايت / {} قطاعاً).",
            payload.len(),
            MAX_BOOT_PAYLOAD_SIZE,
            MAX_BOOT_PAYLOAD_SIZE / SECTOR_SIZE,
        ));
    }

    let image = build_bootable_image(payload.to_vec());
    if image.len() != DISK_IMAGE_SIZE {
        return Err(format!(
            "حجم صورة BIOS غير صحيح: {} بدلاً من {} بايت.",
            image.len(),
            DISK_IMAGE_SIZE,
        ));
    }

    let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
    let payload_end = payload_offset
        .checked_add(payload.len())
        .ok_or_else(|| "نطاق الحمولة داخل الصورة تجاوز المجال.".to_owned())?;
    if image.get(payload_offset..payload_end) != Some(payload) {
        return Err("لم تُحفظ الحمولة في موضع القطاعات الذي يتوقعه محمّل BIOS.".to_owned());
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("تعذر إنشاء {}: {error}", parent.display()))?;
        }
    }

    fs::write(output_path, &image)
        .map_err(|error| format!("تعذرت كتابة {}: {error}", output_path.display()))?;

    Ok(payload.len())
}

/// Compile a source file with the guest compiler and package its generated code.
fn compile_source_to_image(source_path: &Path, output_path: &Path) -> Result<usize, String> {
    if source_path == output_path {
        return Err("يجب أن يختلف مسار المصدر عن مسار صورة الإخراج.".to_owned());
    }

    let payload = compile_guest_source(source_path)?;
    let payload_len = write_payload_to_image(&payload, output_path)?;
    println!("تمت ترجمة {} بواسطة مترجم الضيف.", source_path.display());
    println!("الحمولة: {} بايت.", payload_len);
    println!(
        "صورة القرص: {} ({} بايت).",
        output_path.display(),
        DISK_IMAGE_SIZE
    );
    println!("المحمّل: BIOS EDD → A20/GDT → Protected Mode 32-bit → 0x100000");
    Ok(payload_len)
}

/// Boot the same compiler and input as the QEMU self-hosting check.
/// A raw seed alone has neither a source buffer nor an INT 20h handler.
fn compile_seed_image() -> Result<(), String> {
    let image = build_stage1_bootable_image(include_bytes!("../../compiler.burhan"))?;
    fs::write(DEFAULT_OUTPUT, &image)
        .map_err(|error| format!("تعذرت كتابة {DEFAULT_OUTPUT}: {error}"))?;
    println!("تم إنشاء {DEFAULT_OUTPUT} من البذرة ومصدر المترجم ({} بايت).", image.len());
    Ok(())
}

/// Rebuild the embedded Stage-1 seed from compiler.burhan using the existing Stage-0 compiler.
fn rebuild_bootstrap_seed() -> Result<(), String> {
    let stage1_source = include_str!("../../compiler.burhan");
    let payload = burhan_web::compiler::mujammi::compile_bootstrap_compiler(stage1_source)?;
    if payload.is_empty() {
        return Err("أنتج Stage-0 بذرة Stage-1 فارغة.".to_owned());
    }

    let output_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/bin/bootstrap_compiler.bin");
    fs::write(&output_path, &payload)
        .map_err(|error| format!("تعذرت إعادة توليد بذرة Stage-1: {error}"))?;
    println!(
        "أُعيد توليد bootstrap_compiler.bin من compiler.burhan عبر Stage-0 ({} بايت).",
        payload.len()
    );
    Ok(())
}

/// Build hello.img by running the guest compiler on examples/hello.burhan.
///
/// compiler.burhan now reads a NUL-terminated source buffer supplied by its
/// guest runtime environment and emits the compiled x86-32 payload.
fn compile_hello_example() -> Result<(), String> {
    compile_source_to_image(Path::new("examples/hello.burhan"), Path::new("hello.img"))?;
    Ok(())
}

/// Compile source bytes with an explicitly supplied Stage-1 seed.
fn compile_guest_source_with_payload(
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
        let bytes = compilation.ram
            .get(address.0..address.1)
            .ok_or_else(|| "سجل نتيجة Stage 1 خارج RAM المحاكي.".to_owned())?;
        Ok(u32::from_le_bytes(bytes.try_into().expect("four-byte result field")))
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
        let line = source[..offset].iter().filter(|&&byte| byte == b'\n').count() + 1;
        let line_start = source[..offset]
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |position| position + 1);
        let column = source[line_start..offset]
            .iter()
            .filter(|&&byte| byte & 0xC0 != 0x80)
            .count() + 1;
        return Err(format!(
            "رفض مترجم Stage 1 المصدر: status={status}, error_code={error_code}, source_offset={error_offset} (السطر {line}، العمود {column})."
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

    let generated = compilation.ram
        .get(output_start..output_end_exclusive)
        .ok_or_else(|| "خرج مترجم الضيف يقع خارج RAM المحاكي.".to_owned())?;
    if generated[generated.len() - 2..] != [0xCD, 0x20] {
        return Err("خرج مترجم الضيف لا ينتهي بتعليمة INT 20h.".to_owned());
    }

    Ok(generated.to_vec())
}

/// Load a source file into the currently embedded Stage-1 compiler.
fn compile_guest_source(source_path: &Path) -> Result<Vec<u8>, String> {
    let source = fs::read(source_path)
        .map_err(|error| format!("تعذرت قراءة المصدر {}: {error}", source_path.display()))?;
    compile_guest_source_with_payload(
        &source,
        include_bytes!("bootstrap_compiler.bin"),
        DEFAULT_STEP_LIMIT,
    )
}

/// Refuse self-hosting until the guest parser covers the compiler's actual source language.
fn validate_stage1_self_host_surface(source: &str) -> Result<(), String> {
    use std::collections::BTreeMap;
    let mut unsupported = BTreeMap::<String, (usize, usize, String)>::new();
    for (line_index, raw_line) in source.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        if let Some(label) = line.strip_suffix(':') {
            if !(1..=63).contains(&label.len()) {
                return Err(format!(
                    "السطر {}: طول العلامة {} بايت، والمسموح من 1 إلى 63 بايت.",
                    line_index + 1, label.len()
                ));
            }
            continue;
        }
        let command = line.split_whitespace().next().unwrap_or("");
        let unsupported_form = match command {
            "احمل" => None,
            "اجمع" => None,
            "اطبع" | "اقفز" | "إذا" | "نادِ" | "ارجع" | "مقاطعة" | "صفّر" | "خزّن" | "قارن" | "قناع" | "اطرح" | "زد" | "أزح" | "ضم" => None,
            _ => Some(command),
        };
        if let Some(label) = unsupported_form {
            let entry = unsupported.entry(label.to_owned()).or_insert((0, line_index + 1, line.to_owned()));
            entry.0 += 1;
        }
    }
    if unsupported.is_empty() { return Ok(()); }
    let details = unsupported.iter().map(|(name, (count, line, example))|
        format!("{name} ({count} موضعاً؛ أول ظهور في السطر {line}: {example})")
    ).collect::<Vec<_>>().join("\n");
    Err(format!("الاستضافة الذاتية موقوفة بأمان: محلل Stage 1 لا يغطي لغة compiler.burhan بعد.\nالتعليمات/الصيغ غير المدعومة:\n{details}"))
}

/// Compile compiler.burhan through successive guest compiler generations and verify behaviour.
fn build_self_hosted_seed(output_path: &Path) -> Result<(), String> {
    if output_path.file_name().and_then(|name| name.to_str()) == Some("bootstrap_compiler.bin") {
        return Err(
            "لن يستبدل --self-host البذرة الحالية؛ اختر اسماً مثل bootstrap_compiler_v2.bin."
                .to_owned(),
        );
    }

    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let compiler_source_path = repository_root.join("compiler.burhan");
    let compiler_source = fs::read(&compiler_source_path)
        .map_err(|error| format!("تعذرت قراءة {}: {error}", compiler_source_path.display()))?;
    let compiler_source_text = std::str::from_utf8(&compiler_source)
        .map_err(|error| format!("compiler.burhan ليس UTF-8 صالحاً: {error}"))?;
    validate_stage1_self_host_surface(compiler_source_text)?;
    let generation_one = include_bytes!("bootstrap_compiler.bin");

    println!(
        "الاستضافة الذاتية: ترجمة compiler.burhan ({} بايت) بالجيل الأول...",
        compiler_source.len()
    );
    let generation_two = compile_guest_source_with_payload(
        &compiler_source,
        generation_one,
        SELF_HOST_STEP_LIMIT,
    )?;
    if generation_two.len() > MAX_BOOT_PAYLOAD_SIZE {
        return Err(format!(
            "بذرة الجيل الثاني {} بايت تتجاوز حد حمولة BIOS البالغ {} بايت.",
            generation_two.len(),
            MAX_BOOT_PAYLOAD_SIZE,
        ));
    }

    println!("الاستضافة الذاتية: إعادة ترجمة compiler.burhan بالجيل الثاني...");
    let generation_three = compile_guest_source_with_payload(
        &compiler_source,
        &generation_two,
        SELF_HOST_STEP_LIMIT,
    )?;

    require_identical_seed("Seed-1", generation_one, "Seed-2", &generation_two)?;
    require_identical_seed("Seed-2", &generation_two, "Seed-3", &generation_three)?;

    // Actually run the final compiler on its own source, independently of the samples.
    let reproduced = compile_guest_source_with_payload(
        &compiler_source,
        &generation_three,
        SELF_HOST_STEP_LIMIT,
    )?;
    require_identical_seed("Seed-3", &generation_three, "إعادة بناء Seed-3", &reproduced)?;

    verify_seed_generations(
        generation_one,
        &generation_two,
        &generation_three,
        repository_root,
    )?;

    fs::write(output_path, &generation_two)
        .map_err(|error| format!("تعذرت كتابة {}: {error}", output_path.display()))?;

    println!(
        "نجحت الاستضافة الذاتية: {} ({} بايت).",
        output_path.display(),
        generation_two.len()
    );
    Ok(())
}

fn require_identical_seed(
    left_name: &str,
    left: &[u8],
    right_name: &str,
    right: &[u8],
) -> Result<(), String> {
    if left != right {
        let first_difference = left.iter().zip(right).position(|(a, b)| a != b)
            .unwrap_or(left.len().min(right.len()));
        return Err(format!(
            "اختلف {left_name} ({} بايت) و{right_name} ({} بايت) عند الإزاحة {first_difference}.",
            left.len(), right.len()
        ));
    }
    println!("تطابق بايتي: {left_name} = {right_name} ({} بايت)", left.len());
    Ok(())
}

/// Compare three compiler generations on the same programs and their observable state.
fn verify_seed_generations(
    generation_one: &[u8],
    generation_two: &[u8],
    generation_three: &[u8],
    repository_root: &Path,
) -> Result<(), String> {
    const COUNTER_ADDRESS: usize = 0x001F_0000;
    const CASES: [(&str, &str, u32); 4] = [
        ("examples/stage1_variable.burhan", "", 3),
        ("examples/sovereign.burhan", "سيادةسيادةسيادة", 3),
        ("examples/stage1_control_flow.burhan", "مسأبنصثطس", 1),
        ("examples/first_release.burhan", "دوردوردوردوردوراكتمل", 5),
    ];
    let generations: [(&str, &[u8]); 3] = [
        ("الجيل الأول", generation_one),
        ("الجيل الثاني", generation_two),
        ("الجيل الثالث", generation_three),
    ];

    for (example, expected_output, expected_counter) in CASES {
        let source_path = repository_root.join(example);
        let source = fs::read(&source_path).map_err(|error| {
            format!(
                "تعذرت قراءة مثال التكافؤ {}: {error}",
                source_path.display()
            )
        })?;

        for (generation_name, compiler_payload) in generations {
            let generated =
                compile_guest_source_with_payload(&source, compiler_payload, DEFAULT_STEP_LIMIT)
                    .map_err(|error| format!("{generation_name} فشل مع {example}: {error}"))?;
            let execution = BurhanEmulator::run_kernel(&generated);
            if execution.stop_reason != Some(StopReason::Halted) {
                return Err(format!(
                    "{generation_name} لم يتوقف بنجاح مع {example}: {:?}",
                    execution.stop_reason
                ));
            }

            let actual_output = String::from_utf8(execution.console_output).map_err(|error| {
                format!("{generation_name} أنتج UTF-8 غير صالح مع {example}: {error}")
            })?;
            if actual_output != expected_output {
                return Err(format!(
                    "{generation_name}: خرج غير مطابق في {example}: المتوقع {expected_output:?}، الفعلي {actual_output:?}"
                ));
            }

            let counter = u32::from_le_bytes(
                execution.ram[COUNTER_ADDRESS..COUNTER_ADDRESS + 4]
                    .try_into()
                    .map_err(|_| {
                        format!("{generation_name} لم ينتج قيمة العداد في {example}")
                    })?,
            );
            if counter != expected_counter {
                return Err(format!(
                    "{generation_name}: قيمة العداد غير مطابقة في {example}: المتوقع {expected_counter}، الفعلي {counter}"
                ));
            }
        }
        println!(
            "نجحت الأجيال الثلاثة مع {example}: الخرج {expected_output:?}، العداد {expected_counter}."
        );
    }

    Ok(())
}

/// Export raw x86-32 bytes emitted by the Stage-1 guest compiler.
fn emit_stage1_file(source_path: &Path, output_path: &Path) -> Result<(), String> {
    let generated = compile_guest_source(source_path)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("تعذر إنشاء {}: {error}", parent.display()))?;
        }
    }
    fs::write(output_path, &generated)
        .map_err(|error| format!("تعذرت كتابة {}: {error}", output_path.display()))?;
    println!(
        "تم تصدير {} بايت من {} إلى {}.",
        generated.len(),
        source_path.display(),
        output_path.display()
    );
    Ok(())
}

/// Run compiler.burhan as a guest compiler, then execute the x86 bytes it emitted.
fn run_guest_stage1_file(source_path: &Path) -> Result<String, String> {
    let generated = compile_guest_source(source_path)?;
    println!(
        "بايتات Stage-1 من البذرة ({}): {}",
        generated.len(),
        generated.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
    );

    // Execute the exact x86-32 bytes written by compiler.burhan.
    let execution = BurhanEmulator::run_kernel(&generated);
    if execution.stop_reason != Some(StopReason::Halted) {
        return Err(format!(
            "فشل البرنامج المولّد أثناء التنفيذ: {:?}.",
            execution.stop_reason,
        ));
    }
    String::from_utf8(execution.console_output)
        .map_err(|error| format!("خرج الطرفية ليس UTF-8 صالحاً: {error}"))
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mode = args.next();

    match mode.as_deref() {
        None => compile_seed_image(),
        Some("--rebuild-seed") => {
            if args.next().is_some() {
                return Err("--rebuild-seed لا يقبل وسائط إضافية.".to_owned());
            }
            rebuild_bootstrap_seed()
        }
        Some("--run-stage1") => {
            let source = args.next().ok_or_else(|| {
                "الاستخدام: cargo run --bin burhan_bootstrap -- --run-stage1 <source.burhan>"
                    .to_owned()
            })?;
            if args.next().is_some() {
                return Err("--run-stage1 يقبل ملف مصدر واحداً فقط.".to_owned());
            }
            let source_path = PathBuf::from(source);
            let output = run_guest_stage1_file(&source_path)?;
            println!(
                "نجح مترجم الضيف في قراءة {} وتوليد x86-32.",
                source_path.display()
            );
            println!("--- خرج البرنامج المنفّذ في محاكي Rust ---");
            print!("{output}");
            Ok(())
        }
        Some("--emit-stage1") => {
            let source = args.next().ok_or_else(|| {
                "الاستخدام: cargo run --bin burhan_bootstrap -- --emit-stage1 <source.burhan> <output.bin>"
                    .to_owned()
            })?;
            let output = args.next().ok_or_else(|| {
                "الاستخدام: cargo run --bin burhan_bootstrap -- --emit-stage1 <source.burhan> <output.bin>"
                    .to_owned()
            })?;
            if args.next().is_some() {
                return Err("--emit-stage1 يقبل ملف مصدر وملف خرج فقط.".to_owned());
            }
            emit_stage1_file(&PathBuf::from(source), &PathBuf::from(output)).map(|_| ())
        }
        Some("--self-host") => {
            let output = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(SELF_HOST_DEFAULT_OUTPUT));
            if args.next().is_some() {
                return Err("--self-host يقبل مسار ملف خرج واحداً اختيارياً.".to_owned());
            }
            build_self_hosted_seed(&output)
        }
        Some("--compile") => {
            let source = args
                .next()
                .ok_or_else(|| {
                    "الاستخدام: cargo run --bin burhan_bootstrap -- --compile <source.burhan> [output.img]"
                        .to_owned()
                })?;
            let source_path = PathBuf::from(source);
            let output_path = args.next().map(PathBuf::from).unwrap_or_else(|| {
                let stem = source_path
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("burhan-output");
                PathBuf::from(format!("{stem}.img"))
            });

            if args.next().is_some() {
                return Err(
                    "عدد الوسائط زائد. استخدم --compile <source.burhan> [output.img].".to_owned(),
                );
            }

            compile_source_to_image(&source_path, &output_path)?;
            Ok(())
        }
        Some("--hello") => {
            if args.next().is_some() {
                return Err("الأمر --hello لا يقبل وسائط إضافية.".to_owned());
            }
            compile_hello_example()
        }
        Some("--help") | Some("-h") => {
            println!("Burhan Stage-1 guest compiler");
            println!("  cargo run --bin burhan_bootstrap");
            println!("  cargo run --bin burhan_bootstrap -- --rebuild-seed");
            println!("      compiler.burhan -> src/bin/bootstrap_compiler.bin");
            println!(
                "  cargo run --bin burhan_bootstrap -- --compile <source.burhan> [output.img]"
            );
            println!("  cargo run --bin burhan_bootstrap -- --run-stage1 <source.burhan>");
            println!("  cargo run --bin burhan_bootstrap -- --emit-stage1 <source.burhan> <output.bin>");
            println!("  cargo run --bin burhan_bootstrap -- --self-host [output.bin]");
            println!("  cargo run --bin burhan_bootstrap -- --hello");
            println!("The precompiled compiler.burhan seed parses source bytes in guest memory and emits x86-32.");
            Ok(())
        }
        Some(other) => Err(format!(
            "خيار غير معروف «{other}». استخدم --help لعرض أوامر التمهيد."
        )),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("فشل مترجم التمهيد: {error}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use burhan_web::compiler::boot_sector::{build_bootable_image, BOOT_PAYLOAD_LBA, SECTOR_SIZE};
    use burhan_web::compiler::emulator::{BurhanEmulator, StopReason};

    fn mock_stage1_result_compiler(status: u32, output_len: u32, error_offset: u32, set_output: bool) -> Vec<u8> {
        use burhan_web::compiler::emulator::{STAGE1_OUTPUT_BASE, STAGE1_RESULT_BASE, STAGE1_RESULT_MAGIC};
        let mut code = Vec::new();
        if set_output {
            code.push(0xBF);
            code.extend_from_slice(&(STAGE1_OUTPUT_BASE as u32).to_le_bytes());
            code.extend_from_slice(&[0xC7, 0x07, 0xCD, 0x20, 0x00, 0x00]);
        }
        for (offset, value) in [(0usize, STAGE1_RESULT_MAGIC), (4, status), (8, output_len), (12, error_offset), (16, 0u32)] {
            code.push(0xB8);
            code.extend_from_slice(&value.to_le_bytes());
            code.push(0xA3);
            code.extend_from_slice(&((STAGE1_RESULT_BASE + offset) as u32).to_le_bytes());
        }
        code.extend_from_slice(&[0xCD, 0x20]);
        code
    }

    fn compile_with_seed(source: &str) -> Result<Vec<u8>, String> {
        super::compile_guest_source_with_payload(
            source.as_bytes(),
            include_bytes!("bootstrap_compiler.bin"),
            super::DEFAULT_STEP_LIMIT,
        )
    }

    #[test]
    fn identical_seed_check_rejects_changes_and_truncation() {
        assert!(super::require_identical_seed("a", &[1, 2], "b", &[1, 3]).is_err());
        assert!(super::require_identical_seed("a", &[1, 2], "b", &[1]).is_err());
    }

    #[test]
    fn embedded_seed_matches_stage_zero() {
        let rebuilt = burhan_web::compiler::mujammi::compile_bootstrap_compiler(
            include_str!("../../compiler.burhan"),
        ).unwrap();
        super::require_identical_seed(
            "Stage-0", &rebuilt, "Seed-1", include_bytes!("bootstrap_compiler.bin"),
        ).unwrap();
    }

    #[test]
    fn guest_seed_rejects_truncated_sources_and_reports_real_error_fields() {
        let prefix = "اطبع \"أ\"\n";
        let error = compile_with_seed(&format!("{prefix}مجهول\n")).unwrap_err();
        assert!(error.contains("status=2, error_code=1"), "{error}");
        assert!(error.contains(&format!("source_offset={} ", prefix.len())), "{error}");
        assert!(error.contains("السطر 2، العمود 1"), "{error}");
        assert!(compile_with_seed("صفّر\0ارجع").unwrap_err().contains("NUL"));
    }

    #[test]
    fn guest_seed_preserves_long_utf8_labels_and_rejects_byte_64() {
        // Same first 62 bytes. The final byte distinguishes the two targets.
        let prefix = "س".repeat(31);
        let source = format!(
            "اقفز إلى {prefix}b\n{prefix}a:\nاطبع \"خ\"\n{prefix}b:\nاطبع \"ص\"\n"
        );
        let execution = BurhanEmulator::run_kernel(&compile_with_seed(&source).unwrap());
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(execution.console_output, "ص".as_bytes());
        let too_long = format!("{prefix}س:\n");
        assert!(super::validate_stage1_self_host_surface(&too_long).is_err());
        let error = compile_with_seed(&too_long).unwrap_err();
        assert!(error.contains("status=2, error_code=1"), "{error}");
    }

    #[test]
    fn guest_seed_emits_signed_conditional_branches_in_both_directions() {
        for (condition, opcode) in [
            ("تساوى", 0x84), ("اختلف", 0x85), ("كان أكبر", 0x8F), ("كان أصغر", 0x8C),
        ] {
            let source = format!(
                "بداية:\nإذا {condition} اقفز إلى نهاية\nارجع\nنهاية:\nإذا {condition} اقفز إلى بداية\n"
            );
            let code = compile_with_seed(&source).unwrap();
            assert_eq!(code, [
                0x0F, opcode, 1, 0, 0, 0, 0xC3,
                0x0F, opcode, 0xF3, 0xFF, 0xFF, 0xFF, 0xCD, 0x20,
            ]);
        }
        let error = compile_with_seed("إذا تساوى اقفز إلى مفقود\n").unwrap_err();
        assert!(error.contains("status=2, error_code=1"), "{error}");
    }

    #[test]
    fn first_pass_rejects_text_that_would_overwrite_vga() {
        let text = "a".repeat(super::STAGE1_MAX_OUTPUT_SIZE / 4);
        let error = compile_with_seed(&format!("اطبع \"{text}\"\n")).unwrap_err();
        assert!(error.contains("status=2, error_code=1"), "{error}");
    }

    #[test]
    fn guest_seed_rejects_halted_payload_without_result_protocol() {
        let error = super::compile_guest_source_with_payload(b"x", &[0xCD, 0x20], 100).unwrap_err();
        assert!(error.contains("لم يعلن بروتوكول النتيجة"));
    }

    #[test]
    fn guest_seed_rejects_explicit_parse_error_even_when_payload_halts() {
        let payload = mock_stage1_result_compiler(2, 0, 0, false);
        let error = super::compile_guest_source_with_payload(b"x", &payload, 100).unwrap_err();
        assert!(error.contains("status=2"));
        assert!(error.contains("source_offset"));
    }

    #[test]
    fn guest_seed_reports_error_source_line_and_column() {
        let payload = mock_stage1_result_compiler(2, 0, 5, false);
        let error = super::compile_guest_source_with_payload(b"one\ntwo", &payload, 100)
            .unwrap_err();
        assert!(error.contains("السطر 2، العمود 2"), "{error}");
    }

    #[test]
    fn guest_seed_rejects_error_offset_outside_source() {
        let payload = mock_stage1_result_compiler(2, 0, 2, false);
        let error = super::compile_guest_source_with_payload(b"x", &payload, 100).unwrap_err();
        assert!(error.contains("source_offset=2"));
        assert!(error.contains("خارج مصدر"));
    }

    #[test]
    fn guest_seed_accepts_only_consistent_success_metadata() {
        let payload = mock_stage1_result_compiler(1, 2, u32::MAX, true);
        let generated = super::compile_guest_source_with_payload(b"x", &payload, 100).unwrap();
        assert_eq!(generated, [0xCD, 0x20]);
    }

    #[test]
    fn guest_seed_rejects_success_written_to_error_offset() {
        let payload = mock_stage1_result_compiler(1, 2, 1, true);
        let error = super::compile_guest_source_with_payload(b"x", &payload, 100).unwrap_err();
        assert!(error.contains("بيانات خطأ"));
    }

    #[test]
    fn guest_seed_rejects_output_length_that_disagrees_with_edi() {
        let payload = mock_stage1_result_compiler(1, 3, u32::MAX, true);
        let error = super::compile_guest_source_with_payload(b"x", &payload, 100).unwrap_err();
        assert!(error.contains("تناقض بروتوكول Stage 1"));
    }

    #[test]
    fn self_host_preflight_reports_unknown_instruction_families() {
        let source = "احمل [المسجل_الثالث] في المسجل_الأول\nخزّن المسجل_الأول في [المسجل_الثالث]\nنادِ دالة\nتعليمة_غير_مدعومة 7\n";
        let error = super::validate_stage1_self_host_surface(source).unwrap_err();
        assert!(error.contains("تعليمة_غير_مدعومة"));
        assert!(!error.contains("احمل"));
        assert!(!error.contains("خزّن"));
        assert!(!error.contains("نادِ"));
    }

    #[test]
    fn compiler_source_preflight_accepts_all_instruction_families() {
        let source = include_str!("../../compiler.burhan");
        super::validate_stage1_self_host_surface(source).unwrap();
    }

    #[test]
    fn compiler_source_fits_stage1_memory_window() {
        let source = include_bytes!("../../compiler.burhan");
        assert!(source.len() <= super::STAGE1_MAX_SOURCE_SIZE);
    }

    #[test]
    fn guest_seed_emits_absolute_mov_for_arabic_integer_variable() {
        const VARIABLE_ADDRESS: usize = 0x001F_0000;
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-variable-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "اجعل عداد = 3\n").unwrap();

        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);

        let expected: [u8; 10] = [0xC7, 0x05, 0x00, 0x00, 0x1F, 0x00, 0x03, 0x00, 0x00, 0x00];
        let encoded = generated
            .windows(expected.len())
            .find(|window| *window == expected.as_slice())
            .unwrap_or_else(|| {
                let machine_code = generated
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                panic!(
                    "the guest seed must emit C7 05 <0x001F0000> 03 00 00 00; generated x86-32={machine_code}"
                );
            });
        println!(
            "Stage-1 bytes: {}",
            encoded.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
        );

        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(
            execution.ram[VARIABLE_ADDRESS..VARIABLE_ADDRESS + 4],
            [0x03, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn guest_seed_reports_signed_32_bit_overflow_in_arabic() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-variable-overflow-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "اجعل عدد = 2147483648\n").unwrap();

        let error = super::compile_guest_source(&source_path).unwrap_err();
        let _ = std::fs::remove_file(&source_path);
        assert!(error.contains("رفض مترجم") && error.contains("status=3, error_code=2"), "{error}");
        assert!(error.contains("السطر 1"), "{error}");
    }

    #[test]
    fn guest_compiler_handles_multiple_prints_and_skips_comment_lines() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/stage1_guest_reader.burhan");
        let output = super::run_guest_stage1_file(&path).unwrap();
        assert_eq!(output, "مرحبا برهان");
    }

    #[test]
    fn guest_seed_resolves_forward_calls_and_returns() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-call-{}.burhan",
            std::process::id()
        ));
        std::fs::write(
            &source_path,
            "نادِ وظيفة\nاقفز إلى نهاية\nوظيفة:\nاطبع \"أ\"\nارجع\nنهاية:\n",
        )
        .unwrap();

        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(String::from_utf8(execution.console_output).unwrap(), "أ");
    }

    #[test]
    fn guest_seed_emits_immediate_register_and_indirect_mov_forms() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-mov-forms-{}.burhan",
            std::process::id()
        ));
        std::fs::write(
            &source_path,
            "احمل 0x12345678 في المسجل_السادس\nاحمل المسجل_السادس في المسجل_الثالث\nاحمل [المسجل_الثالث] في المسجل_الرابع\nاحمل 1 في المسجل_الأول\nاحمل 2 في المسجل_الثاني\nاحمل 3 في المسجل_الخامس\n",
        )
        .unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(5).any(|bytes| bytes == [0xBF, 0x78, 0x56, 0x34, 0x12]));
        assert!(generated.windows(5).any(|bytes| bytes == [0xB8, 1, 0, 0, 0]));
        assert!(generated.windows(5).any(|bytes| bytes == [0xBB, 2, 0, 0, 0]));
        assert!(generated.windows(5).any(|bytes| bytes == [0xBE, 3, 0, 0, 0]));
        assert!(generated.windows(2).any(|bytes| bytes == [0x89, 0xF9]));
        assert!(generated.windows(2).any(|bytes| bytes == [0x8B, 0x11]));
    }

    #[test]
    fn guest_seed_emits_register_inc_opcode() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-inc-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "زد المسجل_السادس\n").unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(3).any(|bytes| bytes == [0x47, 0xCD, 0x20]));
    }

    #[test]
    fn guest_seed_emits_immediate_shift_opcode() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-shl-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "أزح 3 في المسجل_الثالث\n").unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(3).any(|bytes| bytes == [0xC1, 0xE1, 0x03]));
    }

    #[test]
    fn guest_seed_emits_immediate_or_opcode() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-or-immediate-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "ضم 0xC009 في المسجل_الأول\n").unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(6).any(|bytes| bytes == [0x81, 0xC8, 0x09, 0xC0, 0x00, 0x00]));
    }

    #[test]
    fn guest_seed_emits_register_or_opcode() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-or-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "ضم المسجل_الأول في المسجل_الثالث\n").unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(2).any(|bytes| bytes == [0x09, 0xC1]));
    }

    #[test]
    fn guest_seed_emits_immediate_and_register_sub_forms() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-sub-forms-{}.burhan",
            std::process::id()
        ));
        std::fs::write(
            &source_path,
            "اطرح 0x10 من المسجل_الثالث\nاطرح المسجل_الأول من المسجل_الثالث\nاطبع \"SUB\"\n",
        )
        .unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(6).any(|bytes| bytes == [0x81, 0xE9, 0x10, 0x00, 0x00, 0x00]));
        assert!(generated.windows(2).any(|bytes| bytes == [0x29, 0xC1]));
        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(String::from_utf8(execution.console_output).unwrap(), "SUB");
    }

    #[test]
    fn guest_seed_emits_immediate_and_for_any_register() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-and-forms-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "قناع 0xFF في المسجل_السادس\n").unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(6).any(|bytes| bytes == [0x81, 0xE7, 0xFF, 0x00, 0x00, 0x00]));
    }

    #[test]
    fn guest_seed_emits_register_and_immediate_cmp_forms() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-cmp-forms-{}.burhan",
            std::process::id()
        ));
        std::fs::write(
            &source_path,
            "قارن المسجل_الأول بـ 0x12345678\nقارن المسجل_الثالث بـ المسجل_الثاني\n",
        )
        .unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(6).any(|bytes| bytes == [0x81, 0xF8, 0x78, 0x56, 0x34, 0x12]));
        assert!(generated.windows(2).any(|bytes| bytes == [0x39, 0xD9]));
    }

    #[test]
    fn guest_seed_emits_immediate_and_register_add_forms() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-add-forms-{}.burhan",
            std::process::id()
        ));
        std::fs::write(
            &source_path,
            "اجمع 0x10 في المسجل_الثالث\nاجمع المسجل_الأول في المسجل_الثالث\n",
        )
        .unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(6).any(|bytes| bytes == [0x81, 0xC1, 0x10, 0x00, 0x00, 0x00]));
        assert!(generated.windows(2).any(|bytes| bytes == [0x01, 0xC1]));
    }

    #[test]
    fn guest_seed_emits_indirect_register_store() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-store-{}.burhan",
            std::process::id()
        ));
        std::fs::write(
            &source_path,
            "خزّن المسجل_الأول في [المسجل_الثالث]\n",
        )
        .unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(
            generated.windows(2).any(|bytes| bytes == [0x89, 0x01]),
            "missing MOV [ECX], EAX encoding"
        );
    }

    #[test]
    fn guest_seed_emits_zero_and_interrupt_opcodes() {
        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-opcodes-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "صفّر\nمقاطعة 0x20\n").unwrap();
        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        assert!(generated.windows(4).any(|bytes| bytes == [0x31, 0xC0, 0xCD, 0x20]));
        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
    }

    #[test]
    fn guest_seed_executes_the_sovereign_loop_condition() {
        const COUNTER_ADDRESS: usize = 0x001F_0000;
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sovereign.burhan");
        let generated = super::compile_guest_source(&path).unwrap();
        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));

        let output = String::from_utf8(execution.console_output).unwrap();
        let counter = u32::from_le_bytes(
            execution.ram[COUNTER_ADDRESS..COUNTER_ADDRESS + 4]
                .try_into()
                .unwrap(),
        );
        let machine_code = generated
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ");

        assert_eq!(
            output,
            "سيادةسيادةسيادة",
            "guest loop diagnostic: counter={counter}; generated x86-32={machine_code}"
        );
        assert_eq!(
            counter, 3,
            "guest loop must leave its counter at 3; output={output:?}; generated x86-32={machine_code}"
        );
    }

    #[test]
    fn compiler_image_reads_external_source_and_executes_its_generated_program() {
        let hello_source_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/hello.burhan");
        let payload = super::compile_guest_source(&hello_source_path).unwrap();
        let image = build_bootable_image(payload.clone());
        let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
        let embedded = &image[payload_offset..payload_offset + payload.len()];
        assert_eq!(embedded, payload.as_slice());

        // Execute the exact x86-32 bytes emitted by the guest compiler.
        let execution = BurhanEmulator::run_kernel(embedded);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(execution.console_output, "التحية".as_bytes());
    }
    #[test]
    fn guest_seed_preserves_integer_literal_before_line_ending() {
        const VARIABLE_ADDRESS: usize = 0x001F_0000;
        const MOV_PREFIX: [u8; 6] = [0xC7, 0x05, 0x00, 0x00, 0x1F, 0x00];

        let source_path = std::env::temp_dir().join(format!(
            "burhan-stage1-integer-literal-{}.burhan",
            std::process::id()
        ));
        std::fs::write(&source_path, "اجعل عداد = 3\n").unwrap();

        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);

        let mov_offset = generated
            .windows(MOV_PREFIX.len())
            .position(|window| window == MOV_PREFIX.as_slice())
            .unwrap_or_else(|| {
                let machine_code = generated
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                panic!(
                    "missing C7 05 <0x001F0000> instruction; generated x86-32={machine_code}"
                );
            });

        let value_offset = mov_offset + MOV_PREFIX.len();
        let value = generated
            .get(value_offset..value_offset + 4)
            .expect("truncated immediate value after C7 05 address");

        assert_ne!(
            value,
            &[0x0A, 0x00, 0x00, 0x00],
            "the integer literal was replaced by the line-ending byte 0x0A"
        );
        assert_eq!(
            value,
            &[0x03, 0x00, 0x00, 0x00],
            "expected C7 05 <0x001F0000> 03 00 00 00"
        );

        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(
            &execution.ram[VARIABLE_ADDRESS..VARIABLE_ADDRESS + 4],
            &[0x03, 0x00, 0x00, 0x00]
        );
    }

}
