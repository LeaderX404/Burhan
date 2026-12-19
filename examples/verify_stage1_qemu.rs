//! Independent BIOS check: boot real x86-32 instructions under QEMU TCG.
//! Run with cargo run --example verify_stage1_qemu.
use burhan_web::compiler::boot_sector::{
    build_stage1_bootable_image, SCREEN_WIDTH, STAGE1_EXECUTION_BASE, STAGE1_RUNTIME_STATE,
};
use burhan_web::compiler::emulator::{
    RAM_SIZE, STAGE1_OUTPUT_BASE, STAGE1_RESULT_BASE, STAGE1_RESULT_MAGIC,
    STAGE1_RESULT_STATUS_SOURCE_ERROR, STAGE1_RESULT_STATUS_SUCCESS, VGA_BASE,
};
use burhan_web::compiler::font::shape_text;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn word(ram: &[u8], address: usize) -> u32 {
    u32::from_le_bytes(ram[address..address + 4].try_into().unwrap())
}

fn boot(source: &[u8]) -> io::Result<Vec<u8>> {
    let image = build_stage1_bootable_image(source).map_err(io::Error::other)?;
    let dir = std::env::temp_dir().join(format!("burhan-qemu-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let result = (|| {
        fs::write(dir.join("disk.img"), image)?;
        let mut vm = Command::new("qemu-system-i386")
            .current_dir(&dir)
            .args(["-machine", "pc,accel=tcg", "-m", "64M", "-nic", "none"])
            .args(["-drive", "file=disk.img,format=raw,if=ide,snapshot=on"])
            .args(["-display", "none", "-no-reboot", "-qmp", "stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let result = (|| {
            let input = vm.stdin.as_mut().unwrap();
            let mut replies = BufReader::new(vm.stdout.take().unwrap()).lines();
            // No outstanding requests: skip the greeting and asynchronous events.
            let mut send = |request: &str| -> io::Result<()> {
                writeln!(input, "{request}")?;
                for line in replies.by_ref() {
                    let line = line?;
                    if line.contains("\"error\"") {
                        return Err(io::Error::other(line));
                    }
                    if line.contains("\"return\"") {
                        return Ok(());
                    }
                }
                Err(io::Error::other("QEMU exited before replying"))
            };
            send(r#"{"execute":"qmp_capabilities"}"#)?;
            let deadline = Instant::now() + Duration::from_secs(20);
            let dump = format!(
                r#"{{"execute":"pmemsave","arguments":{{"val":0,"size":{RAM_SIZE},"filename":"ram.bin"}}}}"#
            );
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
                send(&dump)?;
                let ram = fs::read(dir.join("ram.bin"))?;
                if ram.len() == RAM_SIZE && matches!(ram[STAGE1_RUNTIME_STATE as usize], 2 | 3) {
                    // Take a fresh snapshot after the completion marker. An earlier
                    // page in the previous dump could have changed during the copy.
                    send(r#"{"execute":"stop"}"#)?;
                    send(&dump)?;
                    return fs::read(dir.join("ram.bin"));
                }
            }
            Err(io::Error::other(
                "Stage 1 boot did not finish in 20 seconds",
            ))
        })();
        let _ = vm.kill();
        vm.wait()?;
        result
    })();
    fs::remove_dir_all(dir)?;
    let ram = result?;
    assert_eq!(word(&ram, STAGE1_RESULT_BASE), STAGE1_RESULT_MAGIC);
    Ok(ram)
}

fn check_success(ram: &[u8]) {
    assert_eq!(ram[STAGE1_RUNTIME_STATE as usize], 2);
    assert_eq!(
        word(ram, STAGE1_RESULT_BASE + 4),
        STAGE1_RESULT_STATUS_SUCCESS
    );
    assert_eq!(word(ram, STAGE1_RESULT_BASE + 12), u32::MAX);
    assert_eq!(word(ram, STAGE1_RESULT_BASE + 16), 0);
}

fn main() -> io::Result<()> {
    let seed = burhan_web::compiler::guest::load_seed().map_err(io::Error::other)?;
    let ram = boot(include_bytes!("../compiler.burhan"))?;
    check_success(&ram);
    let second = STAGE1_EXECUTION_BASE as usize;
    assert_eq!(word(&ram, STAGE1_RESULT_BASE + 8) as usize, seed.len());
    assert!(&ram[second..second + seed.len()] == seed, "Seed-2 differs");
    assert!(
        &ram[STAGE1_OUTPUT_BASE..STAGE1_OUTPUT_BASE + seed.len()] == seed,
        "Seed-3 differs"
    );
    println!("QEMU BIOS: Seed-1 = Seed-2 = Seed-3 ({} bytes)", seed.len());

    let ram = boot(include_bytes!("sovereign.burhan"))?;
    check_success(&ram);
    assert_eq!(word(&ram, 0x1F0000), 3);
    let glyphs = shape_text("سيادة");
    for (i, glyph) in glyphs.iter().cycle().take(3 * glyphs.len()).enumerate() {
        for (row, bits) in glyph.bitmap.iter().enumerate() {
            let start = VGA_BASE + (40 + row) * SCREEN_WIDTH + SCREEN_WIDTH - (i + 1) * 8;
            for column in 0..8 {
                let color = if bits & (0x80 >> column) == 0 { 0 } else { 15 };
                assert_eq!(
                    ram[start + column],
                    color,
                    "VGA glyph {i}, row {row}, column {column}"
                );
            }
        }
    }
    println!("QEMU BIOS: VGA = سيادةسيادةسيادة, counter = 3");

    let ram = boot("اجعل عداد = 9\nمجهول\n".as_bytes())?;
    assert_eq!(ram[STAGE1_RUNTIME_STATE as usize], 3);
    assert_eq!(
        word(&ram, STAGE1_RESULT_BASE + 4),
        STAGE1_RESULT_STATUS_SOURCE_ERROR
    );
    assert_eq!(word(&ram, STAGE1_RESULT_BASE + 8), 0);
    assert_eq!(
        word(&ram, STAGE1_RESULT_BASE + 12) as usize,
        "اجعل عداد = 9\n".len()
    );
    assert_eq!(word(&ram, STAGE1_RESULT_BASE + 16), 1);
    assert_eq!(word(&ram, 0x1F0000), 0);
    println!("QEMU BIOS: invalid source rejected before execution");
    Ok(())
}
