use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use burhan_web::compiler::emulator::{screen_text_preview, BurhanEmulator, StopReason};
use burhan_web::compiler::boot_sector::{
    build_bootable_image, BOOT_PAYLOAD_LBA, DISK_IMAGE_SIZE, MAX_BOOT_PAYLOAD_SIZE,
    SECTOR_SIZE,
};
use burhan_web::compiler::mujammi::{
    compile_bootstrap_baremetal, compile_bootstrap_compiler,
};

const DEFAULT_SOURCE: &str = "compiler.burhan";
const DEFAULT_OUTPUT: &str = "compiler.img";

/// Compile one UTF-8 Burhan source file and package its machine code in a BIOS disk image.
///
/// Stage 2 enters 32-bit protected mode, stages the payload below 0x90000,
/// and copies it to the compiler's fixed 0x100000 load address.
fn compile_source_to_image(source_path: &Path, output_path: &Path) -> Result<usize, String> {
    if source_path == output_path {
        return Err("يجب أن يختلف مسار المصدر عن مسار صورة الإخراج.".to_owned());
    }

    let source = fs::read_to_string(source_path)
        .map_err(|error| format!("تعذرت قراءة مصدر UTF-8 {}: {error}", source_path.display()))?;

    // Stage 0 builds the bootstrap compiler source through its dedicated gate.
    // Other programs use the same 32-bit backend without the compiler-fixture check.
    let is_compiler_source = source_path.file_name()
        .and_then(|name| name.to_str()) == Some(DEFAULT_SOURCE);
    let payload = if is_compiler_source {
        compile_bootstrap_compiler(&source)?
    } else {
        compile_bootstrap_baremetal(&source)?
    };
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

    let image = build_bootable_image(payload.clone());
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
    if image.get(payload_offset..payload_end) != Some(payload.as_slice()) {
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

    println!("تمت ترجمة {}.", source_path.display());
    println!("الحمولة: {} بايت.", payload.len());
    println!("صورة القرص: {} ({} بايت).", output_path.display(), image.len());
    println!("المحمّل: BIOS EDD → A20/GDT → Protected Mode 32-bit → 0x100000");

    Ok(payload.len())
}

/// Build hello.img through Stage 0 from examples/hello.burhan.
///
/// compiler.burhan now contains a narrow runtime compiler for one embedded
/// ASCII "اطبع" literal. This command remains the independent Stage-0 path
/// for compiling the separate hello.burhan file; it does not feed that file
/// through compiler.img or imply general self-hosting.
fn compile_hello_example() -> Result<(), String> {
    compile_source_to_image(
        Path::new("examples/hello.burhan"),
        Path::new("hello.img"),
    )?;
    Ok(())
}


/// Result of compiling a UTF-8 source file and executing its x86-32 payload.
#[derive(Debug)]
struct EmulationReport {
    payload_size: usize,
    steps: usize,
    eax: u32,
    stop_reason: StopReason,
    screen: String,
}

/// Read a real source file, compile it with the shared Burhan parser/code generator,
/// then immediately execute the generated payload in the Rust x86-32 emulator.
fn compile_and_emulate_file(source_path: &Path) -> Result<EmulationReport, String> {
    let source = fs::read_to_string(source_path)
        .map_err(|error| format!("تعذرت قراءة مصدر UTF-8 {}: {error}", source_path.display()))?;

    let payload = compile_bootstrap_baremetal(&source)?;
    if payload.is_empty() {
        return Err("لم ينتج المترجم أي تعليمات قابلة للتنفيذ.".to_owned());
    }

    let execution = BurhanEmulator::run_kernel(&payload);
    let stop_reason = execution.stop_reason.clone().ok_or_else(|| {
        "انتهى المحاكي دون تسجيل سبب توقف.".to_owned()
    })?;

    match &stop_reason {
        StopReason::Halted | StopReason::WaitingForInput => {}
        reason => {
            return Err(format!(
                "توقّف تنفيذ {} قبل بلوغ حالة نجاح: {reason:?}.",
                source_path.display()
            ));
        }
    }

    let screen = screen_text_preview(&execution.vga);
    if screen.trim().is_empty() {
        return Err(format!(
            "اكتمل التنفيذ، لكن المحاكي لم يرصد نصاً على شاشة VGA لملف {}.",
            source_path.display()
        ));
    }

    Ok(EmulationReport {
        payload_size: payload.len(),
        steps: execution.steps,
        eax: execution.registers[0],
        stop_reason,
        screen,
    })
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mode = args.next();

    match mode.as_deref() {
        None => {
            compile_source_to_image(
                Path::new(DEFAULT_SOURCE),
                Path::new(DEFAULT_OUTPUT),
            )?;
            Ok(())
        }
        Some("--run") => {
            let source = args
                .next()
                .ok_or_else(|| {
                    "الاستخدام: cargo run --bin burhan_bootstrap -- --run <source.burhan>"
                        .to_owned()
                })?;
            if args.next().is_some() {
                return Err("الأمر --run يقبل ملف مصدر واحداً فقط.".to_owned());
            }

            let source_path = PathBuf::from(source);
            let report = compile_and_emulate_file(&source_path)?;
            println!("نجح تنفيذ {} داخل محاكي x86-32.", source_path.display());
            println!("حجم الكود المولّد: {} بايت.", report.payload_size);
            println!("تعليمات المعالج المنفذة: {}.", report.steps);
            println!("EAX بعد التنفيذ: {:#010X}.", report.eax);
            println!("سبب التوقف: {:?}.", report.stop_reason);
            println!("--- شاشة VGA (Mode 13h) ---");
            println!("{}", report.screen);
            Ok(())
        }
        Some("--compile") => {
            let source = args
                .next()
                .ok_or_else(|| {
                    "الاستخدام: cargo run --bin burhan_bootstrap -- --compile <source.burhan> [output.img]"
                        .to_owned()
                })?;
            let source_path = PathBuf::from(source);
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let stem = source_path
                        .file_stem()
                        .and_then(|value| value.to_str())
                        .unwrap_or("burhan-output");
                    PathBuf::from(format!("{stem}.img"))
                });

            if args.next().is_some() {
                return Err(
                    "عدد الوسائط زائد. استخدم --compile <source.burhan> [output.img]."
                        .to_owned(),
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
            println!("Burhan Stage-0 bootstrap compiler");
            println!("  cargo run --bin burhan_bootstrap");
            println!("      compiler.burhan -> compiler.img");
            println!("  cargo run --bin burhan_bootstrap -- --compile <source.burhan> [output.img]");
            println!("  cargo run --bin burhan_bootstrap -- --run <source.burhan>");
            println!("  cargo run --bin burhan_bootstrap -- --hello");
            println!("--run reads a source file, compiles it, and executes the x86-32 payload in the Rust emulator.");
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

    use burhan_web::compiler::boot_sector::{BOOT_PAYLOAD_LBA, SECTOR_SIZE};
    use burhan_web::compiler::emulator::{BurhanEmulator, StopReason};
    use burhan_web::compiler::mujammi::{
        compile_bootstrap_baremetal, compile_bootstrap_compiler,
    };

    #[test]
    fn reads_hello_source_file_compiles_it_and_executes_its_vga_output() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/hello.burhan");
        let report = super::compile_and_emulate_file(&path).unwrap();

        assert_eq!(report.stop_reason, StopReason::WaitingForInput);
        assert!(report.steps > 0);
        assert!(report.payload_size > 0);
        assert!(report.screen.contains("التحية"), "VGA output: {:?}", report.screen);
    }

    #[test]
    fn parses_load_add_and_jump_from_a_file_and_executes_the_generated_code() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/compiler_features.burhan");
        let report = super::compile_and_emulate_file(&path).unwrap();

        assert_eq!(report.eax, 12, "MOV 7 followed by ADD 5 must leave EAX=12");
        assert!(report.screen.contains("نجاح برهان"), "VGA output: {:?}", report.screen);
        assert!(
            !report.screen.contains("يجب تجاوز هذا السطر"),
            "JMP must skip the unreachable print statement: {:?}",
            report.screen
        );
        assert!(matches!(
            report.stop_reason,
            StopReason::WaitingForInput | StopReason::Halted
        ));
    }

    #[test]
    fn compiler_image_contains_the_stage_one_runtime_payload() {
        let compiler_source = include_str!("../../compiler.burhan");
        let compiler_payload = compile_bootstrap_compiler(compiler_source).unwrap();
        let image = burhan_web::compiler::boot_sector::build_bootable_image(
            compiler_payload.clone(),
        );
        let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
        let embedded = &image[payload_offset..payload_offset + compiler_payload.len()];
        assert_eq!(embedded, compiler_payload.as_slice());

        // This interpreter starts at the 32-bit kernel entry; it is not a BIOS emulator.
        let execution = BurhanEmulator::run_kernel(embedded);
        assert!(execution.steps > 0);

        // Keep the hello fixture independent: Stage 0 compiles it today.
        // This assertion is deliberately not presented as Stage-1 self-hosting.
        let hello_source = include_str!("../../examples/hello.burhan");
        let hello_payload = compile_bootstrap_baremetal(hello_source).unwrap();
        assert!(!hello_payload.is_empty());
    }
}
