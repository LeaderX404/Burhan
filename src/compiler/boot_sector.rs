//! Minimal BIOS/real-mode boot image for the Burhan Hello World baseline.
//!
//! BIOS loads sector 1 (the boot sector) at 0000:7C00. Stage one then uses
//! INT 13h/AH=02h to load the following nine sectors (disk sectors 2..10)
//! at 0000:7E00 and far-jumps there. The payload remains in 16-bit real mode.

pub const DISK_IMAGE_SIZE: usize = 10 * 1024 * 1024;
/// Kept for callers that historically used this name for the raw image size.
pub const FLOPPY_IMAGE_SIZE: usize = DISK_IMAGE_SIZE;
pub const SECTOR_SIZE: usize = 512;
pub const BOOT_SIGNATURE: [u8; 2] = [0x55, 0xAA];

/// BIOS already loaded sector 1. Stage one loads sectors 2 through 10.
pub const DISK_LOAD_SECTOR_COUNT: u8 = 9;
pub const BIOS_TOTAL_BOOT_SECTORS: usize = 1 + DISK_LOAD_SECTOR_COUNT as usize;
pub const STAGE2_LBA: u32 = 1;
/// Direct real-mode kernel location in this reduced boot path.
pub const BOOT_PAYLOAD_LBA: u32 = 1;
pub const STAGE2_LOAD_ADDRESS: u32 = 0x0000_7E00;

/// Legacy compiler backend placement is retained for its independent tests;
/// the minimal BIOS image does not use this 32-bit load address.
pub const PAYLOAD_LBA: u32 = 2;
pub const PAYLOAD_LOAD_ADDRESS: u32 = 0x0010_0000;

/// Maximum payload for the minimal BIOS loader: nine sectors after the boot sector.
pub const MAX_BOOT_PAYLOAD_SIZE: usize = DISK_LOAD_SECTOR_COUNT as usize * SECTOR_SIZE;

/// Legacy compiler backend capacity, kept separate from the BIOS bootstrap window.
pub const BFS_RESERVED_BASE_LBA: usize = super::bfs::BFS_DATA_LBA_BASE as usize;
pub const MAX_PAYLOAD_SIZE: usize = (BFS_RESERVED_BASE_LBA - PAYLOAD_LBA as usize) * SECTOR_SIZE;

/// Constants still consumed by the dormant 32-bit compiler backend. They do not
/// participate in the minimal BIOS boot path below.
pub const VGA_MODE: u8 = 0x13;
pub const FRAMEBUFFER_ADDRESS: u32 = 0x000A_0000;
pub const SCREEN_WIDTH: usize = 320;
pub const SCREEN_HEIGHT: usize = 200;
pub const BYTES_PER_PIXEL: usize = 1;
pub const X86_PAGE_SIZE: u32 = 4096;
pub const PAGE_DIRECTORY_PHYSICAL: u32 = 0x0007_0000;
pub const PAGE_TABLES_PHYSICAL: u32 = 0x0007_1000;
pub const PAGE_TABLE_COUNT: u32 = 4;
pub const ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL: u32 = 0x0007_5000;
pub const ABJAD_KERNEL_VIRTUAL_BASE: u32 = 0x4000_0000;
pub const ABJAD_VIRTUAL_PAGE_COUNT: u32 = 1024;
pub const IDENTITY_MAPPED_BYTES: u32 = X86_PAGE_SIZE * 1024 * PAGE_TABLE_COUNT;

/// The first kernel used to validate the boot chain: write one white 'A'
/// into the first VGA text cell, then halt. No mode switch or screen clear.
pub fn build_hello_world_kernel() -> Vec<u8> {
    vec![
        0xB8, 0x00, 0xB8,             // MOV AX, 0xB800
        0x8E, 0xC0,                   // MOV ES, AX
        0x26, 0xC7, 0x06, 0x00, 0x00, // MOV WORD [ES:0000], 0x0F41
        0x41, 0x0F,                   // 'A', white-on-black attribute
        0xF4,                         // HLT
        0xEB, 0xFD,                   // JMP back to HLT after an interrupt
    ]
}

/// Build the 512-byte first-stage boot sector.
///
/// It relies only on BIOS INT 13h CHS read (AH=02h), not ATA port I/O.
/// On a read error it prints 'E' through BIOS INT 10h and halts, leaving
/// the failure visible rather than switching video modes or clearing screen.
pub fn build_boot_sector() -> Vec<u8> {
    let mut boot = vec![
        0xFA,                         // CLI
        0x31, 0xC0,                   // XOR AX, AX
        0x8E, 0xD8,                   // MOV DS, AX
        0x8E, 0xC0,                   // MOV ES, AX
        0x8E, 0xD0,                   // MOV SS, AX
        0xBC, 0x00, 0x7C,             // MOV SP, 0x7C00
        0xFB,                         // STI
        0xB4, 0x02,                   // MOV AH, 02h: BIOS read sectors
        0xB0, DISK_LOAD_SECTOR_COUNT, // MOV AL, 9 sectors
        0xB5, 0x00,                   // MOV CH, cylinder 0
        0xB1, 0x02,                   // MOV CL, sector 2
        0xB6, 0x00,                   // MOV DH, head 0
        0xBB, 0x00, 0x7E,             // MOV BX, 0x7E00
        0xCD, 0x13,                   // INT 13h
        0x72, 0x05,                   // JC disk_error
        0xEA, 0x00, 0x7E, 0x00, 0x00, // JMP FAR 0000:7E00
        0xB4, 0x0E,                   // disk_error: MOV AH, 0Eh
        0xB0, b'E',                   // MOV AL, 'E'
        0x31, 0xDB,                   // XOR BX, BX: select BIOS text page zero
        0xCD, 0x10,                   // INT 10h: display BIOS disk-read error
        0xFA, 0xF4, 0xEB, 0xFD,       // CLI; HLT; JMP $
    ];

    assert!(boot.len() <= SECTOR_SIZE - 2, "BIOS boot sector exceeds 510 bytes");
    boot.resize(SECTOR_SIZE - 2, 0);
    boot.extend_from_slice(&BOOT_SIGNATURE);
    boot
}

/// Build a 10 MiB raw IDE image. The payload begins at disk sector 2 and is
/// loaded directly to 0000:7E00 by the first-stage BIOS read.
pub fn build_bootable_image(code_bytes: Vec<u8>) -> Vec<u8> {
    assert!(
        code_bytes.len() <= MAX_BOOT_PAYLOAD_SIZE,
        "Kernel payload exceeds the nine sectors loaded by the BIOS boot stage."
    );

    let boot_sector = build_boot_sector();
    let mut image = vec![0u8; DISK_IMAGE_SIZE];
    image[..SECTOR_SIZE].copy_from_slice(&boot_sector);

    let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
    image[payload_offset..payload_offset + code_bytes.len()].copy_from_slice(&code_bytes);
    image
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        build_boot_sector, build_bootable_image, build_hello_world_kernel,
        BIOS_TOTAL_BOOT_SECTORS, BOOT_SIGNATURE, DISK_IMAGE_SIZE, DISK_LOAD_SECTOR_COUNT,
        BOOT_PAYLOAD_LBA, MAX_BOOT_PAYLOAD_SIZE, SECTOR_SIZE,
        STAGE2_LOAD_ADDRESS,
    };

    #[test]
    fn boot_sector_uses_bios_int13_chs_and_jumps_to_real_mode_stage_two() {
        let boot = build_boot_sector();

        assert_eq!(boot.len(), SECTOR_SIZE);
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
        assert_eq!(boot[16], DISK_LOAD_SECTOR_COUNT);
        assert!(boot.windows(2).any(|bytes| bytes == [0xCD, 0x13]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xB4, 0x02]));
        assert!(boot.windows(5).any(|bytes| bytes == [0xBB, 0x00, 0x7E, 0xCD, 0x13]));
        assert!(boot.windows(5).any(|bytes| bytes == [0xEA, 0x00, 0x7E, 0x00, 0x00]));
        assert!(!boot.windows(2).any(|bytes| bytes == [0xCD, 0x16]));
        assert!(!boot.windows(3).any(|bytes| bytes == [0xBA, 0xF0, 0x01]));
        assert!(!boot.windows(2).any(|bytes| bytes == [0x0F, 0x22]));
        assert_eq!(BIOS_TOTAL_BOOT_SECTORS, 10);
        assert_eq!(STAGE2_LOAD_ADDRESS, 0x7E00);
    }

    #[test]
    fn hello_kernel_writes_only_one_vga_text_cell_and_stays_in_real_mode() {
        let kernel = build_hello_world_kernel();

        assert_eq!(
            kernel,
            [
                0xB8, 0x00, 0xB8, 0x8E, 0xC0, 0x26, 0xC7, 0x06,
                0x00, 0x00, 0x41, 0x0F, 0xF4, 0xEB, 0xFD
            ]
        );
        assert!(!kernel.windows(2).any(|bytes| bytes == [0x0F, 0x01]));
        assert!(!kernel.windows(2).any(|bytes| bytes == [0xCD, 0x10]));
    }

    #[test]
    fn image_places_kernel_in_the_bios_loaded_sector_window() {
        let kernel = build_hello_world_kernel();
        let image = build_bootable_image(kernel.clone());
        let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;

        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &BOOT_SIGNATURE);
        assert_eq!(payload_offset, SECTOR_SIZE);
        assert_eq!(
            &image[payload_offset..payload_offset + kernel.len()],
            kernel.as_slice()
        );
        assert!(image[payload_offset + kernel.len()..BIOS_TOTAL_BOOT_SECTORS * SECTOR_SIZE]
            .iter()
            .all(|byte| *byte == 0));
        assert_eq!(BOOT_PAYLOAD_LBA, 1);
        assert_eq!(MAX_BOOT_PAYLOAD_SIZE, 9 * SECTOR_SIZE);
    }

    #[test]
    fn rejects_payloads_larger_than_the_nine_bios_read_sectors() {
        let oversized = vec![0x90; MAX_BOOT_PAYLOAD_SIZE + 1];
        assert!(std::panic::catch_unwind(|| build_bootable_image(oversized)).is_err());
    }
}
