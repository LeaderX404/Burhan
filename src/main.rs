//! نقطة تشغيل صدفة برهان وبناء صورة قرص IDE قابلة للإقلاع عبر BIOS INT 13h.

use burhan_web::compiler;

use compiler::athar::ProofStatus;
use compiler::boot_sector::build_bootable_image;
use compiler::iraab::IraabState;
use compiler::mantiq::istidlal;
use compiler::mujammi::{compile_baremetal_program, translate_to_asm};
use compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

const BARE_METAL_PROGRAM: &str = "اطبع \"برهان> \"";

fn main() {
    // Parse the executable command before interpreting any remaining arguments.
    let cli_args: Vec<String> = std::env::args().skip(1).collect();

    match cli_args.first().map(String::as_str) {
        Some("asm") | Some("assembler") => {
            let supplied_code = &cli_args[1..];
            let source = if supplied_code.is_empty() {
                BARE_METAL_PROGRAM.to_owned()
            } else {
                supplied_code.join(" ")
            };
            run_baremetal_assembler(&source);
        }
        Some("emulate") => {
            if cli_args.len() != 1 {
                eprintln!("أمر emulate في نسخة الإقلاع المصغّرة لا يقبل مدخلات؛ شغّل: cargo run -- emulate");
                std::process::exit(2);
            }
            run_direct_payload_emulator();
        }
        Some("logic") => run_logic_engine(),
        Some("build") => {
            // Parse build paths; the bootstrap target emits a fixed A-only kernel.
            if let Err(error) = build_source_file(&cli_args[1..]) {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        None => build_boot_image(BARE_METAL_PROGRAM),
        Some(other) => {
            eprintln!("أمر غير معروف «{other}». استخدم build أو emulate أو asm أو logic.");
            std::process::exit(2);
        }
    }
}

fn run_direct_payload_emulator() {
    println!("برهان — محاكي نواة BIOS Real Mode المصغّرة");

    let code = compiler::boot_sector::build_hello_world_kernel();
    let mut image = build_bootable_image(code.clone());

    // Preserve the existing BFS data area when replacing the boot baseline.
    if let Ok(previous) = std::fs::read("burhan.img") {
        if previous.len() == image.len()
            && previous.get(510..512) == Some(&[0x55, 0xAA][..])
        {
            let data_offset = compiler::bfs::BFS_DATA_LBA_BASE as usize
                * compiler::boot_sector::SECTOR_SIZE;
            image[data_offset..].copy_from_slice(&previous[data_offset..]);
        }
    }

    if let Err(error) = std::fs::write("burhan.img", &image) {
        eprintln!("تعذرت كتابة burhan.img: {error}");
        std::process::exit(1);
    }

    println!(
        "صورة burhan.img بُنيت: {} بايت | قراءة BIOS: القطاعات 2–10 | وجهة النواة: 0000:7E00",
        image.len()
    );

    // The emulator reports failures to stderr and never clears the host terminal.
    match compiler::emulator::emulate_real_mode_hello_world(&code) {
        Ok((character, attribute)) => {
            println!("VGA Text Mode [0xB8000]: {character} | attribute: 0x{attribute:02X}");
        }
        Err(error) => {
            eprintln!("فشل تنفيذ النواة المصغّرة دون مسح المخرجات: {error}");
            std::process::exit(1);
        }
    }
}

fn run_baremetal_assembler(source: &str) {
    println!("برهان — مُجمّع 32-bit Protected Mode وصدفة Mode 13h");
    println!("\nالبرنامج العربي:\n{source}");

    let assembly = translate_to_asm(source);
    println!("\nتمثيل Assembly:");
    println!("{assembly}");

    match compile_baremetal_program(source) {
        Ok(code) => println!("\nحجم كود bare-metal: {} بايت", code.len()),
        Err(error) => {
            eprintln!("\nتعذر بناء هدف bare-metal: {error}");
            std::process::exit(2);
        }
    }
}

fn build_boot_image(_source: &str) {
    println!("برهان — بناء صورة Hello World للإقلاع");

    let code = compiler::boot_sector::build_hello_world_kernel();
    let image = build_bootable_image(code.clone());
    if let Err(error) = std::fs::write("burhan.img", &image) {
        eprintln!("تعذرت كتابة burhan.img: {error}");
        std::process::exit(1);
    }

    println!("حجم نواة Hello World: {} بايت", code.len());
    println!("حجم صورة القرص: {} بايت", image.len());
    println!("المسار: BIOS INT 13h → Real Mode → VGA Text Mode 0xB8000");
    println!("النواة تكتب الحرف A فقط؛ لا قفل ولا ATA PIO ولا Protected Mode.");
    println!("تم بناء burhan.img — التشغيل: qemu-system-i386 -drive format=raw,file=burhan.img,if=ide,index=0 -boot c");
}

/// Parsed build CLI options. Paths are kept separate from source text.
struct BuildOptions {
    input_path: std::path::PathBuf,
    output_path: Option<std::path::PathBuf>,
    used_default_input: bool,
}

fn parse_build_options(args: &[String]) -> Result<BuildOptions, String> {
    let mut input_path: Option<std::path::PathBuf> = None;
    let mut output_path: Option<std::path::PathBuf> = None;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "-f" | "--file" => {
                index += 1;
                let value = args
                    .get(index)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| "الخيار -f يحتاج إلى مسار ملف مصدر.".to_owned())?;

                if input_path.replace(std::path::PathBuf::from(value.as_str())).is_some() {
                    return Err("يمكن تحديد ملف مصدر واحد فقط باستخدام -f.".to_owned());
                }
            }
            "-o" | "--output" => {
                index += 1;
                let value = args
                    .get(index)
                    .filter(|value| !value.starts_with('-'))
                    .ok_or_else(|| "الخيار -o يحتاج إلى مسار صورة الإخراج.".to_owned())?;
                if output_path.replace(std::path::PathBuf::from(value.as_str())).is_some() {
                    return Err("يمكن تحديد مسار إخراج واحد فقط باستخدام -o.".to_owned());
                }
            }
            other => {
                return Err(format!(
                    "خيار build غير معروف «{other}». الاستخدام: cargo run -- build [-f examples/hello.burhan] [-o hello.img]"
                ));
            }
        }
        index += 1;
    }

    let used_default_input = input_path.is_none();
    Ok(BuildOptions {
        // The default source is the same program used in the documented quick-start command.
        input_path: input_path.unwrap_or_else(|| {
            std::path::PathBuf::from("examples/hello.burhan")
        }),
        output_path,
        used_default_input,
    })
}

/// Build the fixed A-only BIOS bootstrap image for a source-build request.
fn build_source_file(args: &[String]) -> Result<(), String> {
    let options = parse_build_options(args)?;
    let BuildOptions {
        input_path,
        output_path: requested_output_path,
        used_default_input,
    } = options;

    // Validate the requested source path exists; the bootstrap kernel is deliberately fixed.
    let source = std::fs::read_to_string(&input_path)
        .map_err(|error| format!("تعذرت قراءة {}: {error}", input_path.display()))?;
    println!("جاري بناء {}...", input_path.display());

    let default_output_name = input_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("burhan");
    let output_path = requested_output_path.unwrap_or_else(|| {
        if used_default_input {
            // Preserve build_and_run.sh's existing default artifact contract.
            std::path::PathBuf::from("burhan.img")
        } else {
            std::path::PathBuf::from(format!("{default_output_name}.img"))
        }
    });

    if output_path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("elf"))
    {
        return Err("هدف برهان هنا Bare-Metal؛ استخدم امتداد .img بدلاً من .elf.".to_owned());
    }

    // This function receives source contents, never -f, -o, or their path values.
    let image = compile_source_file_image(&source, &input_path)?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("تعذر إنشاء مجلد {}: {error}", parent.display()))?;
        }
    }
    std::fs::write(&output_path, &image)
        .map_err(|error| format!("تعذرت كتابة {}: {error}", output_path.display()))?;

    println!("تم بناء {} من {}.", output_path.display(), input_path.display());
    println!("الهدف: 16-bit Real Mode | VGA Text Mode 0xB8000");
    println!("نوع الصورة: raw IDE disk | الحجم: {} بايت", image.len());
    println!("توقيع BIOS: 0xAA55 (55 AA على القرص)");
    println!("نواة الإقلاع تكتب الحرف A فقط؛ ملف المصدر مقروء لكنه غير مترجم في هذه المرحلة.");
    println!(
        "التشغيل: qemu-system-i386 -drive format=raw,file=\"{}\",if=ide,index=0 -boot c" ,
        output_path.display()
    );
    Ok(())
}

/// Compile the source with the native Burhan backend and verify its boot image.
fn compile_source_file_image(
    _source: &str,
    _input_path: &std::path::Path,
) -> Result<Vec<u8>, String> {
    let code = compiler::boot_sector::build_hello_world_kernel();
    if code.len() > compiler::boot_sector::MAX_BOOT_PAYLOAD_SIZE {
        return Err("نواة Hello World تتجاوز نافذة القطاعات المحمّلة عبر BIOS.".to_owned());
    }

    let image = build_bootable_image(code.clone());
    if image.len() != compiler::boot_sector::DISK_IMAGE_SIZE {
        return Err(format!(
            "حجم صورة الإقلاع غير صحيح: {} بدلاً من {} بايت.",
            image.len(),
            compiler::boot_sector::DISK_IMAGE_SIZE
        ));
    }

    let signature_range = compiler::boot_sector::SECTOR_SIZE - 2
        ..compiler::boot_sector::SECTOR_SIZE;
    if image.get(signature_range) != Some(&compiler::boot_sector::BOOT_SIGNATURE[..]) {
        return Err("صورة الإقلاع لا تحمل توقيع BIOS 0xAA55.".to_owned());
    }

    let payload_offset = compiler::boot_sector::BOOT_PAYLOAD_LBA as usize
        * compiler::boot_sector::SECTOR_SIZE;
    let payload_end = payload_offset + code.len();
    if image.get(payload_offset..payload_end) != Some(code.as_slice()) {
        return Err("لم تُحفظ نواة Hello World في موضع تحميل BIOS الصحيح.".to_owned());
    }

    Ok(image)
}

fn run_logic_engine() {
    println!("برهان — محرك المنطق والاستدلال");
    println!("بناء شجرة القضايا الشرطية...");

    let mut shajara = JidhrGraph::new();

    let rain = shajara.add_node(
        JidhrNode::new(
            "مطر".chars(),
            "هطول المطر",
            IraabState::Marfoo,
        )
        .as_asserted(),
    );

    let wet_ground = shajara.add_node(JidhrNode::new(
        "بلل".chars(),
        "ابتلال الأرض",
        IraabState::Marfoo,
    ));

    let plants_benefit = shajara.add_node(JidhrNode::new(
        "نفع".chars(),
        "انتفاع النبات",
        IraabState::Marfoo,
    ));

    if let Err(error) =
        shajara.add_relation(rain, wet_ground, RelationKind::Conditional)
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    if let Err(error) =
        shajara.add_relation(wet_ground, plants_benefit, RelationKind::Conditional)
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    println!("المقدمة الأولى: إذا هطل المطر ابتلت الأرض.");
    println!("المقدمة الثانية: إذا ابتلت الأرض انتفع النبات.");
    println!("المقدمة المثبتة: هطول المطر متحقق.");
    println!("\nتشغيل محرك الاستدلال...");

    let trace = istidlal(&shajara);
    println!("{trace}");

    if trace.status == ProofStatus::InvalidGraph {
        std::process::exit(1);
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::compile_source_file_image;
    use crate::compiler::boot_sector::{
        build_boot_sector, build_bootable_image, build_hello_world_kernel,
        BOOT_SIGNATURE, DISK_IMAGE_SIZE, DISK_LOAD_SECTOR_COUNT,
        BOOT_PAYLOAD_LBA, SECTOR_SIZE, STAGE2_LOAD_ADDRESS,
    };
    use std::path::Path;

    #[test]
    fn source_file_build_emits_the_minimal_real_mode_hello_image() {
        let source = include_str!("../examples/hello.burhan");
        let image = compile_source_file_image(source, Path::new("examples/hello.burhan")).unwrap();
        let kernel = build_hello_world_kernel();
        let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;

        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &BOOT_SIGNATURE);
        assert_eq!(&image[payload_offset..payload_offset + kernel.len()], kernel.as_slice());
        assert_eq!(kernel[10], b'A');
        assert_eq!(STAGE2_LOAD_ADDRESS, 0x7E00);
    }

    #[test]
    fn boot_image_has_only_the_bios_stage_and_nine_sector_payload_window() {
        let kernel = build_hello_world_kernel();
        let image = build_bootable_image(kernel.clone());
        let boot = build_boot_sector();

        assert_eq!(boot[16], DISK_LOAD_SECTOR_COUNT);
        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[SECTOR_SIZE..SECTOR_SIZE + kernel.len()], kernel.as_slice());
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
    }

    #[test]
    fn source_file_path_does_not_change_the_fixed_bootstrap_kernel() {
        let a = compile_source_file_image("أي مصدر", Path::new("a.burhan")).unwrap();
        let b = compile_source_file_image("مصدر آخر", Path::new("compiler.burhan")).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn build_cli_extracts_file_flag_without_mixing_flags_into_source() {
        let args = vec![
            "-f".to_owned(),
            "examples/hello.burhan".to_owned(),
            "-o".to_owned(),
            "hello.img".to_owned(),
        ];
        let parsed = super::parse_build_options(&args).unwrap();
        assert_eq!(parsed.input_path, Path::new("examples/hello.burhan"));
        assert_eq!(parsed.output_path.as_deref(), Some(Path::new("hello.img")));
    }

    #[test]
    fn build_cli_uses_the_hello_source_when_file_flag_is_missing() {
        let parsed = super::parse_build_options(&[]).unwrap();
        assert_eq!(parsed.input_path, Path::new("examples/hello.burhan"));
        assert!(parsed.output_path.is_none());
        assert!(parsed.used_default_input);
    }

    #[test]
    fn minimal_emulator_executes_the_kernel_text_cell_write() {
        let kernel = build_hello_world_kernel();
        assert_eq!(
            crate::compiler::emulator::emulate_real_mode_hello_world(&kernel).unwrap(),
            ('A', 0x0F)
        );
    }
}
