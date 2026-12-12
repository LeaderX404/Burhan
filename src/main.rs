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
    let mut args = std::env::args().skip(1);

    match args.next().as_deref() {
        Some("asm") | Some("assembler") => {
            let supplied_code: Vec<String> = args.collect();
            let source = if supplied_code.is_empty() {
                BARE_METAL_PROGRAM.to_owned()
            } else {
                supplied_code.join(" ")
            };
            run_baremetal_assembler(&source);
        }
        Some("emulate") => {
            let emulator_args: Vec<String> = args.collect();
            let scan_codes = match parse_scan_codes(&emulator_args) {
                Ok(codes) => codes,
                Err(error) => {
                    eprintln!("{error}");
                    eprintln!("الاستخدام: cargo run -- emulate [--keys 0x21,0x1c] أو --type \"احفظ احمد مرحبا\\nافتح احمد\\n\"");
                    std::process::exit(2);
                }
            };
            run_direct_payload_emulator(&scan_codes);
        },
        Some("logic") => run_logic_engine(),
        Some("build") => {
            let build_args: Vec<String> = args.collect();
            if build_args.iter().any(|arg| arg == "-f" || arg == "--file") {
                if let Err(error) = build_source_file(&build_args) {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            } else {
                let source = if build_args.is_empty() {
                    BARE_METAL_PROGRAM.to_owned()
                } else {
                    build_args.join(" ")
                };
                build_boot_image(&source);
            }
        }
        None => build_boot_image(BARE_METAL_PROGRAM),
        Some(other) => {
            eprintln!("أمر غير معروف «{other}». استخدم build أو emulate أو asm أو logic.");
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
    println!("تم بناء burhan.img — يمكنك تشغيله على QEMU أو حقيقي");
}

/// Compile a Burhan source file into a raw, bootable x86 disk image.
fn build_source_file(args: &[String]) -> Result<(), String> {
    let mut input_path: Option<std::path::PathBuf> = None;
    let mut output_path: Option<std::path::PathBuf> = None;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "-f" | "--file" => {
                index += 1;
                let value = args.get(index)
                    .ok_or_else(|| "الخيار -f يحتاج إلى مسار ملف.".to_owned())?;
                if input_path.replace(std::path::PathBuf::from(value)).is_some() {
                    return Err("يمكن تحديد ملف مصدر واحد فقط.".to_owned());
                }
            }
            "-o" | "--output" => {
                index += 1;
                let value = args.get(index)
                    .ok_or_else(|| "الخيار -o يحتاج إلى مسار إخراج.".to_owned())?;
                output_path = Some(std::path::PathBuf::from(value));
            }
            other => {
                return Err(format!(
                    "خيار بناء غير معروف «{other}». الاستخدام: cargo run -- build -f source.burhan [-o output.img]"
                ));
            }
        }
        index += 1;
    }

    let input_path = input_path
        .ok_or_else(|| "لم يُحدّد ملف مصدر؛ استخدم -f examples/hello.burhan.".to_owned())?;
    let source = std::fs::read_to_string(&input_path)
        .map_err(|error| format!("تعذرت قراءة {}: {error}", input_path.display()))?;
    let default_output_name = input_path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("burhan");
    let output_path = output_path.unwrap_or_else(|| {
        std::path::PathBuf::from(format!("{default_output_name}.img"))
    });

    if output_path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("elf"))
    {
        return Err("هدف برهان هنا Bare-Metal؛ استخدم امتداد .img بدلاً من .elf.".to_owned());
    }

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
}
