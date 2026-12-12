use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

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

/// Derive hello.img from examples/hello.burhan using the same Rust stage-0 API.
///
/// This is a stage-0 compile, not execution of compiler.img as a runtime compiler.
/// The current compiler.burhan is a lexer bootstrap demonstration, not yet a
/// self-hosting compiler that can compile arbitrary source files by itself.
fn compile_hello_example() -> Result<(), String> {
    compile_source_to_image(
        Path::new("examples/hello.burhan"),
        Path::new("hello.img"),
    )?;
    Ok(())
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
            println!("  cargo run --bin burhan_bootstrap -- --hello");
            println!("The current compiler.burhan lexer fixture is not yet a self-hosted runtime compiler.");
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
    use super::{compile_source_to_image, DEFAULT_OUTPUT};
    use burhan_web::compiler::boot_sector::{BOOT_PAYLOAD_LBA, SECTOR_SIZE};
    use burhan_web::compiler::emulator::BurhanEmulator;
    use burhan_web::compiler::mujammi::{
        compile_bootstrap_baremetal, compile_bootstrap_compiler,
    };
    use std::path::Path;

    #[test]
    fn compiler_image_payload_runs_in_the_32_bit_payload_interpreter() {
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

    #[test]
    fn compiler_command_writes_a_bios_image_with_the_compiled_source_payload() {
        let compiler_source = include_str!("../../compiler.burhan");
        let image = compile_source_to_image(
            Path::new("compiler.burhan"),
            Path::new(DEFAULT_OUTPUT),
        );
        assert!(image.is_ok(), "Stage-0 compiler image generation: {image:?}");
        let _ = compiler_source;
    }
}
