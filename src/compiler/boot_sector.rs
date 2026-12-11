//! BIOS floppy image builder for the Burhan 32-bit protected-mode payload.
//!
//! The first stage loads sectors 2..18 of a 1.44 MiB floppy into physical
//! address 0x10000, enables A20, enters flat 32-bit protected mode, then jumps
//! to the payload. The current first stage therefore supports at most 8704
//! payload bytes and deliberately keeps the boot path small and auditable.

pub const FLOPPY_IMAGE_SIZE: usize = 1_474_560;
pub const SECTOR_SIZE: usize = 512;
pub const BOOT_SIGNATURE: [u8; 2] = [0x55, 0xAA];
pub const PAYLOAD_LOAD_ADDRESS: u32 = 0x0001_0000;
pub const PAYLOAD_SECTORS: usize = 17;
pub const VGA_MODE: u8 = 0x13;
pub const FRAMEBUFFER_ADDRESS: u32 = 0x000A_0000;
pub const SCREEN_WIDTH: usize = 320;
pub const SCREEN_HEIGHT: usize = 200;
pub const BYTES_PER_PIXEL: usize = 1;
pub const MAX_PAYLOAD_SIZE: usize = PAYLOAD_SECTORS * SECTOR_SIZE;

/// Build a 1.44 MiB BIOS floppy image with a 16-bit boot sector and a 32-bit payload.
///
/// The BIOS reads the first sector at 0x7C00. The boot sector then reads the
/// next 17 sectors (one track remainder) to 0x10000 and jumps there after
/// installing a flat GDT and switching CR0.PE on.
pub fn build_bootable_image(code_bytes: Vec<u8>) -> Vec<u8> {
    assert!(
        code_bytes.len() <= MAX_PAYLOAD_SIZE,
        "Bare-metal payload exceeds {} bytes; this bootloader currently reads 17 sectors.",
        MAX_PAYLOAD_SIZE
    );

    let boot_sector = build_boot_sector();
    let mut image = vec![0u8; FLOPPY_IMAGE_SIZE];
    image[..SECTOR_SIZE].copy_from_slice(&boot_sector);
    image[SECTOR_SIZE..SECTOR_SIZE + code_bytes.len()].copy_from_slice(&code_bytes);
    image
}

/// Construct the BIOS boot sector directly from machine-code bytes.
///
/// The boot sector is intentionally not Rust- or OS-dependent at runtime.
pub fn build_boot_sector() -> Vec<u8> {
    let mut boot = Vec::<u8>::with_capacity(SECTOR_SIZE);

    // 16-bit real-mode entry. Normalize data/stack segments and preserve DL.
    boot.extend_from_slice(&[
        0xFA,                   // CLI
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0x7C,       // MOV SP, 0x7C00
        0xFB,                   // STI
        0x88, 0x16, 0x00, 0x00, // MOV [boot_drive], DL (patched below)
    ]);
    let boot_drive_operand = boot.len() - 2;

    // Read sectors 2..18 from cylinder 0 / head 0 to 0x1000:0000.
    boot.extend_from_slice(&[
        0xB8, 0x00, 0x10,       // MOV AX, 0x1000
        0x8E, 0xC0,             // MOV ES, AX
        0x31, 0xDB,             // XOR BX, BX
        0xB4, 0x02,             // MOV AH, 02h (BIOS disk read)
        0xB0, PAYLOAD_SECTORS as u8, // MOV AL, 17 sectors
        0xB5, 0x00,             // MOV CH, 0
        0xB1, 0x02,             // MOV CL, 2 (first sector after boot sector)
        0xB6, 0x00,             // MOV DH, 0
        0x8A, 0x16, 0x00, 0x00, // MOV DL, [boot_drive] (patched below)
    ]);
    let read_drive_operand = boot.len() - 2;
    boot.extend_from_slice(&[0xCD, 0x13]); // INT 13h

    // A failed disk read halts instead of jumping into uninitialized memory.
    boot.extend_from_slice(&[0x73, 0x00]); // JNC load_ok (short displacement patched)
    let load_ok_branch = boot.len() - 1;
    boot.extend_from_slice(&[
        0xFA,                   // CLI
        0xF4,                   // HLT
        0xEB, 0xFD,             // JMP back to HLT
    ]);
    let load_ok = boot.len();
    let load_ok_rel = (load_ok as isize - (load_ok_branch + 1) as isize) as i8;
    boot[load_ok_branch] = load_ok_rel as u8;

    // Re-establish DS after the BIOS disk call before absolute references.
    boot.extend_from_slice(&[
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
    ]);

    // Ask the BIOS to enter VGA Mode 13h: 320x200 indexed color, one byte per pixel.
    boot.extend_from_slice(&[
        0xB8, 0x13, 0x00,       // MOV AX, 0013h
        0xCD, 0x10,             // INT 10h, set VGA Mode 13h
        0x31, 0xC0,             // XOR AX, AX (BIOS may clobber DS)
        0x8E, 0xD8,             // MOV DS, AX
    ]);

    // Enable the A20 gate through the fast A20 port.
    boot.extend_from_slice(&[
        0xE4, 0x92,             // IN AL, 92h
        0x24, 0xFE,             // AND AL, 0FEh (do not assert fast-reset bit)
        0x0C, 0x02,             // OR AL, 2 (enable A20)
        0xE6, 0x92,             // OUT 92h, AL
        0xFA,                   // CLI
        0x0F, 0x01, 0x16, 0, 0, // LGDT [gdt_descriptor] (patched below)
    ]);
    let gdtr_operand = boot.len() - 2;

    // Set CR0.PE, then perform a 32-bit far jump into the flat code segment.
    boot.extend_from_slice(&[
        0x66, 0x0F, 0x20, 0xC0, // MOV EAX, CR0
        0x66, 0x83, 0xC8, 0x01, // OR EAX, 1
        0x66, 0x0F, 0x22, 0xC0, // MOV CR0, EAX
        0x66, 0xEA, 0, 0, 0, 0, 0x08, 0x00, // JMP FAR 08h:protected_entry
    ]);
    let protected_jump_operand = boot.len() - 6;

    // The following bytes execute with 32-bit default operand/address sizes.
    let protected_entry_offset = boot.len();
    boot.extend_from_slice(&[
        0x66, 0xB8, 0x10, 0x00, // MOV AX, 10h
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0xF0, 0x09, 0x00, // MOV ESP, 0x9F000
        0xEA, 0x00, 0x00, 0x01, 0x00, 0x08, 0x00, // JMP FAR 08h:0x10000
    ]);

    // Flat GDT: null, 4 GiB code, 4 GiB data.
    let gdt_offset = boot.len();
    boot.extend_from_slice(&[
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0xFF, 0xFF, 0x00, 0x00, 0x00, 0x9A, 0xCF, 0x00,
        0xFF, 0xFF, 0x00, 0x00, 0x00, 0x92, 0xCF, 0x00,
    ]);

    // 16-bit LGDT descriptor: limit + 32-bit base (base remains below 1 MiB).
    let gdtr_offset = boot.len();
    boot.extend_from_slice(&[0x17, 0x00, 0, 0, 0, 0]);

    let boot_drive_offset = boot.len();
    boot.push(0);

    let physical = |offset: usize| -> u16 {
        u16::try_from(0x7C00usize + offset).expect("boot sector labels fit in 16-bit real mode")
    };

    boot[boot_drive_operand..boot_drive_operand + 2]
        .copy_from_slice(&physical(boot_drive_offset).to_le_bytes());
    boot[read_drive_operand..read_drive_operand + 2]
        .copy_from_slice(&physical(boot_drive_offset).to_le_bytes());
    boot[gdtr_operand..gdtr_operand + 2]
        .copy_from_slice(&physical(gdtr_offset).to_le_bytes());

    let gdt_base = (0x7C00u32 + gdt_offset as u32).to_le_bytes();
    boot[gdtr_offset + 2..gdtr_offset + 6].copy_from_slice(&gdt_base);

    let protected_entry = (0x7C00u32 + protected_entry_offset as u32).to_le_bytes();
    boot[protected_jump_operand..protected_jump_operand + 4]
        .copy_from_slice(&protected_entry);

    assert!(boot.len() <= SECTOR_SIZE - 2, "bootloader code does not fit in one sector");
    boot.resize(SECTOR_SIZE - 2, 0);
    boot.extend_from_slice(&BOOT_SIGNATURE);
    boot
}

#[cfg(test)]
mod tests {
    use super::{
        build_boot_sector, build_bootable_image, BOOT_SIGNATURE, FLOPPY_IMAGE_SIZE,
        MAX_PAYLOAD_SIZE, SECTOR_SIZE,
    };

    #[test]
    fn emits_a_512_byte_boot_sector_with_the_bios_signature() {
        let boot = build_boot_sector();
        assert_eq!(boot.len(), SECTOR_SIZE);
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
    }

    #[test]
    fn boot_sector_reads_payload_and_switches_to_flat_protected_mode() {
        let boot = build_boot_sector();
        assert!(boot.windows(2).any(|bytes| bytes == [0xCD, 0x13]));
        assert!(boot.windows(3).any(|bytes| bytes == [0x0F, 0x01, 0x16]));
        assert!(boot.windows(4).any(|bytes| bytes == [0x66, 0x0F, 0x22, 0xC0]));
        assert!(boot.windows(2).any(|bytes| bytes == [0x66, 0xEA]));
        assert!(boot.windows(7).any(|bytes| bytes == [0xEA, 0x00, 0x00, 0x01, 0x00, 0x08, 0x00]));
    }

    #[test]
    fn initializes_vga_mode_13h_before_entering_protected_mode() {
        let boot = build_boot_sector();
        assert!(boot.windows(9).any(|bytes| bytes == [0xB8, 0x13, 0x00, 0xCD, 0x10, 0x31, 0xC0, 0x8E, 0xD8]));
        assert!(boot.windows(4).any(|bytes| bytes == [0xE4, 0x92, 0x24, 0xFE]));
        assert_eq!(super::FRAMEBUFFER_ADDRESS, 0xA0000);
        assert_eq!(super::SCREEN_WIDTH * super::SCREEN_HEIGHT * super::BYTES_PER_PIXEL, 64_000);
    }

    #[test]
    fn builds_a_144_mib_floppy_image_and_places_payload_after_sector_zero() {
        let payload = vec![0x90, 0xF4, 0xEB, 0xFD];
        let image = build_bootable_image(payload.clone());

        assert_eq!(image.len(), FLOPPY_IMAGE_SIZE);
        assert_eq!(&image[..4], &[0xFA, 0x31, 0xC0, 0x8E]);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &[0x55, 0xAA]);
        assert_eq!(&image[SECTOR_SIZE..SECTOR_SIZE + payload.len()], payload.as_slice());
        assert!(image[SECTOR_SIZE + payload.len()..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn rejects_payloads_larger_than_the_current_chs_read_window() {
        let too_large = vec![0x90; MAX_PAYLOAD_SIZE + 1];
        assert!(std::panic::catch_unwind(|| build_bootable_image(too_large)).is_err());
    }
}
