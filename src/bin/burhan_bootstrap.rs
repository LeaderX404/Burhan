use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;

/// Compile a Burhan bootstrap source into a flat bare-metal machine-code payload.
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let source_path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("compiler.burhan"));
    let output_path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("compiler.img"));

    if args.next().is_some() {
        return Err(
            "الاستخدام: cargo run --bin burhan-bootstrap -- [compiler.burhan] [compiler.img]"
                .to_owned(),
        );
    }

    if source_path == output_path {
        return Err("يجب أن يختلف مسار المصدر عن مسار الحمولة الناتجة.".to_owned());
    }

    let source = fs::read_to_string(&source_path)
        .map_err(|error| format!("تعذرت قراءة {}: {error}", source_path.display()))?;

    // Use the existing Rust stage-0 compiler entry point for Burhan bootstrap sources.
    let payload = burhan_web::compiler::mujammi::compile_bootstrap_compiler(&source)?;

    if payload.is_empty() {
        return Err("أنتج مترجم برهان حمولة فارغة.".to_owned());
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("تعذر إنشاء المجلد {}: {error}", parent.display())
            })?;
        }
    }

    fs::write(&output_path, &payload)
        .map_err(|error| format!("تعذرت كتابة {}: {error}", output_path.display()))?;

    println!("اكتملت ترجمة {}.", source_path.display());
    println!("الحمولة الخام: {} ({} بايت).", output_path.display(), payload.len());
    println!("الصيغة: flat x86 bare-metal payload — ليست صورة قرص BIOS مستقلة.");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("فشل التمهيد: {error}");
        process::exit(1);
    }
}
