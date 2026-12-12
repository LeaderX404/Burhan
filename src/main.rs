//! نقطة تشغيل صدفة برهان وبناء صورة قرص IDE قابلة للإقلاع عبر ATA PIO.

use burhan_web::compiler;

use compiler::athar::ProofStatus;
use compiler::boot_sector::build_bootable_image;
use compiler::iraab::IraabState;
use compiler::mantiq::istidlal;
use compiler::mujammi::{compile_baremetal_program, compile_bootstrap_compiler, translate_to_asm};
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
            let emulator_args = &cli_args[1..];
            let scan_codes = match parse_scan_codes(emulator_args) {
                Ok(codes) => codes,
                Err(error) => {
                    eprintln!("{error}");
                    eprintln!("الاستخدام: cargo run -- emulate [--keys 0x21,0x1c] أو --type \"احفظ احمد مرحبا\\nافتح احمد\\n\"");
                    std::process::exit(2);
                }
            };
            run_direct_payload_emulator(&scan_codes);
        }
        Some("logic") => run_logic_engine(),
        Some("build") => {
            // All build flags are consumed here; only file contents reach the compiler.
            if let Err(error) = build_source_file(&cli_args[1..]) {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        Some("boot-smoke-test") => build_vga_smoke_test_image(),
        None => build_boot_image(BARE_METAL_PROGRAM),
        Some(other) => {
            eprintln!("أمر غير معروف «{other}». استخدم build أو boot-smoke-test أو emulate أو asm أو logic.");
            std::process::exit(2);
        }
    }
}

fn run_direct_payload_emulator(scan_codes: &[u8]) {
    println!("برهان — المحاكي المباشر للحمولة (x86-32 subset)");
    let code = match compile_baremetal_program(BARE_METAL_PROGRAM) {
        Ok(code) => code,
        Err(error) => { eprintln!("فشل توليد الحمولة: {error}"); std::process::exit(2); }
    };
    let mut image = build_bootable_image(code.clone());

    // Preserve the BFS data partition when rebuilding the boot payload.
    if let Ok(previous) = std::fs::read("burhan.img") {
        let signature_ok = previous.len() == image.len()
            && previous.get(510..512) == Some(&[0x55, 0xAA][..]);
        if signature_ok {
            let data_offset = compiler::bfs::BFS_DATA_LBA_BASE as usize
                * compiler::boot_sector::SECTOR_SIZE;
            image[data_offset..].copy_from_slice(&previous[data_offset..]);
            println!("تم الاحتفاظ ببيانات BFS السابقة في قرص RAM.");
        }
    }

    if let Err(error) = std::fs::write("burhan.img", &image) {
        eprintln!("تعذرت كتابة burhan.img: {error}"); std::process::exit(1);
    }
    println!("صورة burhan.img بُنيت ({} bytes). تشغيل payload مباشرة عند 0x100000.", image.len());
    if !scan_codes.is_empty() {
        println!("حقن {} scan code عبر IRQ1 المحاكى: {:02X?}", scan_codes.len(), scan_codes);
    }
    let virtual_disk = match compiler::emulator::VirtualDisk::from_image(&image) {
        Ok(disk) => disk,
        Err(error) => {
            eprintln!("تعذر تهيئة قرص RAM الافتراضي من burhan.img: {error}");
            std::process::exit(1);
        }
    };
    let emu = compiler::emulator::BurhanEmulator::run_kernel_with_scan_codes_and_disk(
        &code,
        scan_codes,
        virtual_disk,
    );
    println!("توقف المحاكي: {:?} | خطوات: {}", emu.stop_reason, emu.steps);

    // Commit the RAM-disk contents back into the raw image for the next run.
    if let Err(error) = std::fs::write("burhan.img", emu.virtual_disk.as_bytes()) {
        eprintln!("تعذرت كتابة تغييرات قرص RAM إلى burhan.img: {error}");
        std::process::exit(1);
    }
    println!("تم حفظ حالة قرص RAM في burhan.img.");

    println!("النص المستخرج من VGA:");
    compiler::emulator::print_screen_preview(&emu.vga);
    println!("معاينة البكسلات:");
    print!("{}", emu.render_ascii());
}

fn parse_scan_codes(args: &[String]) -> Result<Vec<u8>, String> {
    if args.is_empty() {
        return Ok(Vec::new());
    }
    if args.len() != 2 {
        return Err("وسائط emulate غير صحيحة؛ استخدم --keys أو --type متبوعاً بقيمة واحدة.".to_owned());
    }

    match args[0].as_str() {
        "--keys" => args[1]
            .split(',')
            .map(|item| {
                let value = item.trim();
                if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
                    u8::from_str_radix(hex, 16)
                        .map_err(|_| format!("رمز لوحة مفاتيح غير صالح: {value}"))
                } else {
                    value.parse::<u8>()
                        .map_err(|_| format!("رمز لوحة مفاتيح غير صالح: {value}"))
                }
            })
            .collect(),
        "--type" => {
            let text = args[1].replace("\\n", "\n").replace("\\r", "\r");
            text.chars()
                .map(|character| {
                    compiler::keyboard::KEY_MAP
                        .iter()
                        .find(|entry| entry.arabic == character)
                        .map(|entry| entry.scan_code)
                        .ok_or_else(|| format!("لا يوجد مفتاح Set-1 للحرف «{character}»."))
                })
                .collect()
        }
        _ => Err("وسيط غير معروف؛ استخدم --keys أو --type.".to_owned()),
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

/// Write a one-sector VGA diagnostic image that bypasses ATA PIO and protected mode.
fn build_vga_smoke_test_image() {
    let image = compiler::boot_sector::build_vga_smoke_test_image();
    let output = "burhan-vga-smoke.img";

    if let Err(error) = std::fs::write(output, &image) {
        eprintln!("تعذرت كتابة {output}: {error}");
        std::process::exit(1);
    }

    println!("تم إنشاء صورة اختبار VGA: {output} ({} بايت).", image.len());
    println!("هذه الصورة تستخدم قطاع الإقلاع الأول فقط، وتعرض الحرف A في VGA Mode 13h.");
    println!(
        "التشغيل: qemu-system-x86_64 -drive format=raw,file={output},if=ide,index=0 -boot c -m 64M"
    );
}

fn build_boot_image(source: &str) {
    println!("برهان — بناء صورة إقلاع مستقلة");

    let code = match compile_baremetal_program(source) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("فشل تجميع برنامج bare-metal: {error}");
            std::process::exit(2);
        }
    };

    if code.len() > compiler::boot_sector::MAX_PAYLOAD_SIZE {
        eprintln!(
            "حجم الحمولة {} بايت يتجاوز الحد الحالي {} بايت.",
            code.len(),
            compiler::boot_sector::MAX_PAYLOAD_SIZE
        );
        std::process::exit(2);
    }

    let image = build_bootable_image(code.clone());
    if let Err(error) = std::fs::write("burhan.img", &image) {
        eprintln!("تعذرت كتابة burhan.img: {error}");
        std::process::exit(1);
    }

    println!("حجم كود برهان: {} بايت", code.len());
    println!("حجم صورة القرص: {} بايت", image.len());
    println!("حجم القطاع الأول: 512 بايت");
    println!("واجهة القرص: ATA PIO primary master (LBA28)");
    println!("عنوان تحميل النواة: 0x00100000");
    println!("توقيع الإقلاع: 0xAA55 (البايتات على القرص: 55 AA)");
    println!("رمز الإقلاع الافتراضي لصورة التطوير: {}", compiler::boot_sector::DEFAULT_BOOT_PIN);
    println!("تم بناء burhan.img — يمكنك تشغيله على QEMU أو حقيقي");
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

/// Compile a Burhan source file into a raw, bootable x86 disk image.
fn build_source_file(args: &[String]) -> Result<(), String> {
    let options = parse_build_options(args)?;
    let BuildOptions {
        input_path,
        output_path: requested_output_path,
        used_default_input,
    } = options;

    // Read the file before invoking the compiler. CLI flags never enter this string.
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
    println!("الهدف: x86 32-bit Bare-Metal | VGA Mode 13h | framebuffer 0xA0000");
    println!("نوع الصورة: raw IDE disk | الحجم: {} بايت", image.len());
    println!("توقيع BIOS: 0xAA55 (55 AA على القرص)");
    println!("رمز الإقلاع الافتراضي لصورة التطوير: {}", compiler::boot_sector::DEFAULT_BOOT_PIN);
    println!(
        "التشغيل: qemu-system-i386 -drive format=raw,file=\"{}\"" ,
        output_path.display()
    );
    Ok(())
}

/// Compile the source with the native Burhan backend and verify its boot image.
fn compile_source_file_image(
    source: &str,
    input_path: &std::path::Path,
) -> Result<Vec<u8>, String> {
    let is_bootstrap_compiler = input_path.file_name()
        .and_then(|name| name.to_str()) == Some("compiler.burhan");

    let code = if is_bootstrap_compiler {
        compile_bootstrap_compiler(source)?
    } else {
        compiler::mujammi::compile_bootstrap_baremetal(source)?
    };

    if code.len() > compiler::boot_sector::MAX_PAYLOAD_SIZE {
        return Err(format!(
            "حجم الحمولة {} بايت يتجاوز السعة المتاحة {} بايت.",
            code.len(),
            compiler::boot_sector::MAX_PAYLOAD_SIZE
        ));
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
        return Err("صورة الإقلاع لا تحمل توقيع BIOS ‏0xAA55.".to_owned());
    }

    let payload_offset = compiler::boot_sector::PAYLOAD_LBA as usize
        * compiler::boot_sector::SECTOR_SIZE;
    let payload_end = payload_offset + code.len();
    if image.get(payload_offset..payload_end) != Some(code.as_slice()) {
        return Err("لم تُحفظ حمولة النواة في موضعها الصحيح داخل صورة القرص.".to_owned());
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
    use super::BARE_METAL_PROGRAM;
    use crate::compiler::boot_sector::{
        build_bootable_image, BOOT_SIGNATURE, DISK_IMAGE_SIZE, PAYLOAD_LBA,
        SECTOR_SIZE, STAGE2_LOAD_ADDRESS,
    };
    use crate::compiler::mujammi::compile_baremetal_program;
    use std::path::Path;

    #[test]
    fn source_file_build_emits_a_vga_bare_metal_image_with_boot_signature() {
        let source = include_str!("../examples/hello.burhan");
        let image = super::compile_source_file_image(source, Path::new("examples/hello.burhan"))
            .unwrap();
        let code = compile_baremetal_program(source).unwrap();
        let payload_offset = PAYLOAD_LBA as usize * SECTOR_SIZE;

        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &BOOT_SIGNATURE);
        assert_eq!(
            &image[payload_offset..payload_offset + code.len()],
            code.as_slice()
        );
        assert!(code.windows(5).any(|bytes| bytes == [0x05, 0x00, 0x00, 0x0A, 0x00]));
        assert!(!code.windows(2).any(|bytes| bytes == [0x0F, 0x05]));
    }

    #[test]
    fn compiler_burhan_builds_as_a_bootable_stage_zero_lexer_seed() {
        let source = include_str!("../compiler.burhan");
        let image = super::compile_source_file_image(source, Path::new("compiler.burhan")).unwrap();

        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &BOOT_SIGNATURE);
        assert_eq!(image.len(), DISK_IMAGE_SIZE);
    }

    #[test]
    fn parses_arabic_text_into_set1_scan_codes_for_emulation() {
        let args = vec!["--type".to_owned(), "احفظ احمد مرحبا\\n".to_owned()];
        let codes = super::parse_scan_codes(&args).unwrap();
        assert_eq!(codes.last(), Some(&0x1C));
        assert_eq!(codes.len(), "احفظ احمد مرحبا\n".chars().count());
    }

    #[test]
    fn builds_a_ten_megabyte_ata_disk_with_the_55aa_signature() {
        let code = compile_baremetal_program(BARE_METAL_PROGRAM).unwrap();
        let image = build_bootable_image(code.clone());
        let payload_offset = PAYLOAD_LBA as usize * SECTOR_SIZE;

        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &BOOT_SIGNATURE);
        assert_eq!(&image[SECTOR_SIZE..SECTOR_SIZE + 4], &[0x66, 0xB8, 0x10, 0x00]);
        assert_eq!(STAGE2_LOAD_ADDRESS, 0x8000);
        assert_eq!(&image[payload_offset..payload_offset + code.len()], code.as_slice());
    }

    #[test]
    fn default_program_starts_in_the_arabic_shell_not_a_static_demo() {
        assert_eq!(BARE_METAL_PROGRAM, crate::compiler::shell::default_kernel_program());
        assert!(BARE_METAL_PROGRAM.contains("برهان>"));
    }

    #[test]
    fn bare_metal_shell_prompt_uses_mode13h_framebuffer_without_syscalls() {
        let code = compile_baremetal_program(BARE_METAL_PROGRAM).unwrap();

        assert!(code.starts_with(&[0xBF, 0x00, 0x00, 0x0A, 0x00]));
        assert!(code.windows(5).any(|bytes| bytes == [0x05, 0x00, 0x00, 0x0A, 0x00]));
        assert!(code.windows(2).any(|bytes| bytes == [0xE4, 0x60]));
        assert!(!code.windows(2).any(|bytes| bytes == [0x0F, 0x05]));
        assert!(code.contains(&0xE8));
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
    fn build_cli_uses_hello_source_when_file_flag_is_missing() {
        let parsed = super::parse_build_options(&[]).unwrap();
        assert_eq!(parsed.input_path, Path::new("examples/hello.burhan"));
        assert!(parsed.output_path.is_none());
        assert!(parsed.used_default_input);
    }

}
