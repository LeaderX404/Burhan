use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use burhan_web::compiler::boot_sector::{
    build_bootable_image, BOOT_PAYLOAD_LBA, DISK_IMAGE_SIZE, MAX_BOOT_PAYLOAD_SIZE, SECTOR_SIZE,
};
use burhan_web::compiler::emulator::{
    BurhanEmulator, StopReason, DEFAULT_STEP_LIMIT, STAGE1_MAX_OUTPUT_SIZE,
    STAGE1_MAX_SOURCE_SIZE, STAGE1_OUTPUT_BASE, STAGE1_OUTPUT_LIMIT,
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

/// Write the precompiled guest compiler seed as compiler.img.
fn compile_seed_image() -> Result<(), String> {
    let payload = include_bytes!("bootstrap_compiler.bin");
    let payload_len = write_payload_to_image(payload, Path::new(DEFAULT_OUTPUT))?;
    println!("تم إنشاء صورة المترجم من حمولة Stage 1 المضمّنة.");
    println!("الحمولة: {} بايت.", payload_len);
    println!("صورة القرص: {} ({} بايت).", DEFAULT_OUTPUT, DISK_IMAGE_SIZE);
    println!("المحمّل: BIOS EDD → A20/GDT → Protected Mode 32-bit → 0x100000");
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

    let compilation =
        BurhanEmulator::run_kernel_with_memory_input(compiler_payload, source, step_limit);
    if compilation.stop_reason != Some(StopReason::Halted) {
        return Err(format!(
            "لم ينهِ مترجم الضيف عمله بنجاح: {:?}.",
            compilation.stop_reason,
        ));
    }

    let output_end = compilation.registers[5] as usize; // EDI points at INT 20h.
    let output_start = STAGE1_OUTPUT_BASE;
    let output_len = output_end
        .checked_sub(output_start)
        .and_then(|length| length.checked_add(2))
        .ok_or_else(|| "مؤشر خرج Stage 1 لا يشير إلى مخزن التعليمات.".to_owned())?;
    if output_len > STAGE1_MAX_OUTPUT_SIZE {
        return Err(format!(
            "خرج Stage 1 ({output_len} بايت) يتجاوز المساحة الآمنة البالغة {STAGE1_MAX_OUTPUT_SIZE} بايت."
        ));
    }
    let output_end_exclusive = output_start
        .checked_add(output_len)
        .ok_or_else(|| "نطاق تعليمات Stage 1 تجاوز المجال.".to_owned())?;
    if output_end_exclusive > STAGE1_OUTPUT_LIMIT {
        return Err("خرج Stage 1 تجاوز الحد السابق لذاكرة VGA.".to_owned());
    }
    let generated = compilation
        .ram
        .get(output_start..output_end_exclusive)
        .ok_or_else(|| "خرج مترجم الضيف يقع خارج RAM المحاكي.".to_owned())?;
    if generated.len() < 2 || generated[generated.len() - 2..] != [0xCD, 0x20] {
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
    println!(
        "التطابق البايتي بين الجيلين الثاني والثالث: {}",
        if generation_two == generation_three { "نعم" } else { "لا؛ التكافؤ الوظيفي ناجح" }
    );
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
        println!("تم التحقق من التكافؤ الوظيفي: {example}");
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
            println!("      compiler.burhan -> compiler.img");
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

        let generated = super::compile_guest_source(&source_path).unwrap();
        let _ = std::fs::remove_file(&source_path);
        let execution = BurhanEmulator::run_kernel(&generated);

        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        let output = String::from_utf8(execution.console_output).unwrap();
        assert!(
            output.contains("خطأ"),
            "expected an Arabic error message, got: {output:?}"
        );
    }

    #[test]
    fn guest_compiler_handles_multiple_prints_and_skips_comment_lines() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/stage1_guest_reader.burhan");
        let output = super::run_guest_stage1_file(&path).unwrap();
        assert_eq!(output, "مرحبا برهان");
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
