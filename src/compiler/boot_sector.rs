//! ATA PIO hard-disk image builder for Burhan.
//!
//! BIOS loads this 512-byte stage one. Stage one reads one second-stage
//! sector from primary-master ATA LBA 1 into 0x8000. The 32-bit second stage
//! then streams the kernel from LBA 2 to 1 MiB using ATA PIO LBA28.

pub const DISK_IMAGE_SIZE: usize = 10 * 1024 * 1024;
/// Backward-compatible name; this is no longer a floppy image.
pub const FLOPPY_IMAGE_SIZE: usize = DISK_IMAGE_SIZE;
pub const SECTOR_SIZE: usize = 512;
pub const BOOT_SIGNATURE: [u8; 2] = [0x55, 0xAA];
pub const STAGE2_LOAD_ADDRESS: u32 = 0x0000_8000;
pub const PAYLOAD_LOAD_ADDRESS: u32 = 0x0010_0000;
pub const STAGE2_LBA: u32 = 1;
pub const PAYLOAD_LBA: u32 = 2;
pub const ATA_DATA_PORT: u16 = 0x1F0;
pub const ATA_ERROR_FEATURES_PORT: u16 = 0x1F1;
pub const ATA_SECTOR_COUNT_PORT: u16 = 0x1F2;
pub const ATA_LBA_LOW_PORT: u16 = 0x1F3;
pub const ATA_LBA_MID_PORT: u16 = 0x1F4;
pub const ATA_LBA_HIGH_PORT: u16 = 0x1F5;
pub const ATA_DRIVE_HEAD_PORT: u16 = 0x1F6;
pub const ATA_STATUS_COMMAND_PORT: u16 = 0x1F7;
pub const ATA_READ_SECTORS: u8 = 0x20;
pub const VGA_MODE: u8 = 0x13;
pub const FRAMEBUFFER_ADDRESS: u32 = 0x000A_0000;
pub const SCREEN_WIDTH: usize = 320;
pub const SCREEN_HEIGHT: usize = 200;
pub const BYTES_PER_PIXEL: usize = 1;
/// Keep all sectors before the BFS partition exclusively for the boot stages and kernel.
pub const BFS_RESERVED_BASE_LBA: usize = super::bfs::BFS_DATA_LBA_BASE as usize;
pub const MAX_PAYLOAD_SIZE: usize = (BFS_RESERVED_BASE_LBA - PAYLOAD_LBA as usize) * SECTOR_SIZE;
pub const MAX_LBA28_SECTORS: usize = 0x0FFF_FFFF;

const STAGE2_BYTES: usize = 512;


/// مهلة مصادقة الإقلاع: قرابة خمس ثوانٍ وفق عداد BIOS ذي 18.2 نبضة/ثانية.
pub const BOOT_AUTH_TIMEOUT_SECONDS: u32 = 5;
pub const BOOT_AUTH_TIMEOUT_TICKS: u32 = 91;

/// حالة بوابة الإقلاع الآمنة. انتهاء المهلة يوقف الإقلاع ولا يعدّل وسيط التخزين.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootAuthState {
    AwaitingKey,
    Authenticated,
    HaltedWithoutDiskMutation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootAuthenticationGate {
    start_tick: u32,
    state: BootAuthState,
}

impl BootAuthenticationGate {
    pub fn new(start_bios_tick: u32) -> Self {
        Self {
            start_tick: start_bios_tick,
            state: BootAuthState::AwaitingKey,
        }
    }

    /// التحقق من المفتاح مع مراعاة التفاف عداد BIOS ذي 32 بت.
    pub fn submit_key(
        &mut self,
        candidate: &str,
        expected: &str,
        current_bios_tick: u32,
    ) -> BootAuthState {
        if self.poll(current_bios_tick) == BootAuthState::HaltedWithoutDiskMutation {
            return self.state;
        }
        if candidate == expected {
            self.state = BootAuthState::Authenticated;
        }
        self.state
    }

    pub fn poll(&mut self, current_bios_tick: u32) -> BootAuthState {
        if self.state != BootAuthState::AwaitingKey {
            return self.state;
        }
        let elapsed = current_bios_tick.wrapping_sub(self.start_tick);
        if elapsed >= BOOT_AUTH_TIMEOUT_TICKS {
            self.state = BootAuthState::HaltedWithoutDiskMutation;
        }
        self.state
    }

    pub fn state(&self) -> BootAuthState {
        self.state
    }
}

/// Build a 10 MiB raw IDE disk image: boot sector, ATA loader, then kernel.
pub fn build_bootable_image(code_bytes: Vec<u8>) -> Vec<u8> {
    assert!(
        code_bytes.len() <= MAX_PAYLOAD_SIZE,
        "Kernel payload overlaps the reserved BFS data partition or exceeds the image capacity."
    );

    let payload_sectors = (code_bytes.len().max(1) + SECTOR_SIZE - 1) / SECTOR_SIZE;
    assert!(
        payload_sectors <= MAX_LBA28_SECTORS,
        "Kernel payload exceeds the ATA LBA28 address range."
    );

    let boot_sector = build_boot_sector();
    let stage2 = build_second_stage_loader(payload_sectors as u32);
    let mut image = vec![0u8; DISK_IMAGE_SIZE];
    image[..SECTOR_SIZE].copy_from_slice(&boot_sector);
    image[SECTOR_SIZE..SECTOR_SIZE + STAGE2_BYTES].copy_from_slice(&stage2);
    let payload_offset = PAYLOAD_LBA as usize * SECTOR_SIZE;
    image[payload_offset..payload_offset + code_bytes.len()].copy_from_slice(&code_bytes);
    image
}

/// Build the real-mode first stage. It always addresses primary-master ATA.
pub fn build_boot_sector() -> Vec<u8> {
    let mut boot = Vec::<u8>::with_capacity(SECTOR_SIZE);

    // Real-mode entry and a known stack/segment layout.
    boot.extend_from_slice(&[
        0xFA,                   // CLI
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0x7C,       // MOV SP, 7C00h
    ]);

    // Wait for the primary ATA device to leave BSY.
    boot.extend_from_slice(&[
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
    ]);
    let first_wait = boot.len();
    boot.extend_from_slice(&[
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST AL, 80h
        0x75, 0x00,             // JNZ wait
    ]);
    let first_wait_displacement = boot.len() - 1;
    patch_rel8(&mut boot, first_wait_displacement, first_wait);

    // Select primary master, LBA 1, one sector, READ SECTORS.
    boot.extend_from_slice(&[
        0xBA, 0xF6, 0x01, 0xB0, 0xE0, 0xEE, // drive/head = E0h
        0xBA, 0xF6, 0x03, 0xEC, 0xEC, 0xEC, 0xEC, // 400ns device-select delay
        0xBA, 0xF2, 0x01, 0xB0, 0x01, 0xEE, // sector count = 1
        0xBA, 0xF3, 0x01, 0xB0, 0x01, 0xEE, // LBA low = 1
        0xBA, 0xF4, 0x01, 0x30, 0xC0, 0xEE, // LBA mid = 0
        0xBA, 0xF5, 0x01, 0x30, 0xC0, 0xEE, // LBA high = 0
        0xBA, 0xF7, 0x01, 0xB0, 0x20, 0xEE, // command = READ SECTORS
    ]);

    // Wait for DRQ; stop on ERR/DF instead of executing an invalid stage two.
    let data_wait = boot.len();
    boot.extend_from_slice(&[
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST AL, BSY
        0x75, 0x00,             // JNZ data_wait
    ]);
    let data_wait_busy_displacement = boot.len() - 1;
    patch_rel8(&mut boot, data_wait_busy_displacement, data_wait);
    boot.extend_from_slice(&[
        0xA8, 0x21,             // TEST AL, ERR | DF
        0x75, 0x00,             // JNZ disk_error
    ]);
    let disk_error_branch = boot.len() - 1;
    boot.extend_from_slice(&[
        0xA8, 0x08,             // TEST AL, DRQ
        0x74, 0x00,             // JZ data_wait
    ]);
    let data_wait_drq_displacement = boot.len() - 1;
    patch_rel8(&mut boot, data_wait_drq_displacement, data_wait);
    boot.extend_from_slice(&[
        0xBA, 0xF0, 0x01,       // MOV DX, 1F0h
        0xBF, 0x00, 0x80,       // MOV DI, 8000h
        0xB9, 0x00, 0x01,       // MOV CX, 256 words
        0xFC,                   // CLD
        0xF3, 0x6D,             // REP INSW -> ES:DI
    ]);

    // Enter Mode 13h before switching to protected mode.
    boot.extend_from_slice(&[
        0xB8, 0x13, 0x00,       // MOV AX, 0013h
        0xCD, 0x10,             // INT 10h
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
    ]);

    // Enable A20 using the fast gate, then load the flat GDT.
    boot.extend_from_slice(&[
        0xE4, 0x92,             // IN AL, 92h
        0x24, 0xFE,             // AND AL, FEh
        0x0C, 0x02,             // OR AL, 02h
        0xE6, 0x92,             // OUT 92h, AL
        0xFA,                   // CLI
        0x0F, 0x01, 0x16, 0, 0, // LGDT [gdtr] (patched)
    ]);
    let gdtr_operand = boot.len() - 2;

    // Set PE and far-jump into a 32-bit code segment.
    boot.extend_from_slice(&[
        0x66, 0x0F, 0x20, 0xC0, // MOV EAX, CR0
        0x66, 0x83, 0xC8, 0x01, // OR EAX, 1
        0x66, 0x0F, 0x22, 0xC0, // MOV CR0, EAX
        0x66, 0xEA, 0, 0, 0, 0, 0x08, 0x00, // JMP FAR 08h:protected_entry
    ]);
    let protected_jump_operand = boot.len() - 6;
    let protected_entry_offset = boot.len();

    // Protected-mode entry: flat data segments, stack, then stage two at 8000h.
    boot.extend_from_slice(&[
        0x66, 0xB8, 0x10, 0x00, // MOV AX, 10h
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0xF0, 0x09, 0x00, // MOV ESP, 9F000h
        0xEA, 0x00, 0x80, 0x00, 0x00, 0x08, 0x00, // JMP FAR 08h:8000h
    ]);

    // Null, flat 4 GiB code, flat 4 GiB data descriptors.
    let gdt_offset = boot.len();
    boot.extend_from_slice(&[
        0, 0, 0, 0, 0, 0, 0, 0,
        0xFF, 0xFF, 0, 0, 0, 0x9A, 0xCF, 0,
        0xFF, 0xFF, 0, 0, 0, 0x92, 0xCF, 0,
    ]);
    let gdtr_offset = boot.len();
    boot.extend_from_slice(&[0x17, 0x00, 0, 0, 0, 0]);

    let physical = |offset: usize| -> u16 {
        u16::try_from(0x7C00usize + offset).expect("stage-one labels fit in real mode")
    };
    boot[gdtr_operand..gdtr_operand + 2]
        .copy_from_slice(&physical(gdtr_offset).to_le_bytes());
    boot[gdtr_offset + 2..gdtr_offset + 6]
        .copy_from_slice(&(0x7C00u32 + gdt_offset as u32).to_le_bytes());
    boot[protected_jump_operand..protected_jump_operand + 4]
        .copy_from_slice(&(0x7C00u32 + protected_entry_offset as u32).to_le_bytes());

    // The disk error target is a short, terminal loop appended after the GDT.
    let disk_error_offset = boot.len();
    boot.extend_from_slice(&[0xFA, 0xF4, 0xEB, 0xFD]);
    let branch_next = disk_error_branch + 1;
    let rel = i8::try_from(disk_error_offset as isize - branch_next as isize)
        .expect("disk error branch fits rel8");
    boot[disk_error_branch] = rel as u8;

    assert!(boot.len() <= SECTOR_SIZE - 2, "ATA boot sector exceeds 510 bytes");
    boot.resize(SECTOR_SIZE - 2, 0);
    boot.extend_from_slice(&BOOT_SIGNATURE);
    boot
}

/// 32-bit second stage: transfer the complete kernel from ATA LBA 2 to 1 MiB.
pub fn build_second_stage_loader(payload_sectors: u32) -> Vec<u8> {
    let sectors = payload_sectors.max(1);
    let mut code = Vec::<u8>::with_capacity(128);

    code.extend_from_slice(&[
        0x66, 0xB8, 0x10, 0x00, // MOV AX, 10h
        0x8E, 0xC0,             // MOV ES, AX
        0xBF, 0x00, 0x00, 0x10, 0x00, // MOV EDI, 00100000h
        0xBE, 0x02, 0x00, 0x00, 0x00, // MOV ESI, LBA 2
        0xBD, 0, 0, 0, 0,      // MOV EBP, sector_count (patched)
    ]);
    code[17..21].copy_from_slice(&sectors.to_le_bytes());

    let sector_loop = code.len();
    code.extend_from_slice(&[
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
    ]);
    let busy_wait = code.len();
    code.extend_from_slice(&[
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST AL, BSY
        0x75, 0x00,             // JNZ busy_wait
    ]);
    let busy_wait_displacement = code.len() - 1;
    patch_rel8(&mut code, busy_wait_displacement, busy_wait);

    // Select LBA28 from the current ESI address.
    code.extend_from_slice(&[
        0x89, 0xF0,             // MOV EAX, ESI
        0xC1, 0xE8, 0x18,       // SHR EAX, 24
        0x24, 0x0F,             // AND AL, 0Fh
        0x0C, 0xE0,             // OR AL, E0h (primary master, LBA mode)
        0xBA, 0xF6, 0x01,       // MOV DX, 1F6h
        0xEE,                   // OUT DX, AL
        0xBA, 0xF6, 0x03,       // MOV DX, alternate status/control (3F6h)
        0xEC, 0xEC, 0xEC, 0xEC, // 400ns device-select delay
        0xBA, 0xF2, 0x01,       // MOV DX, 1F2h
        0xB0, 0x01,             // MOV AL, 1 sector
        0xEE,
        0x89, 0xF0,             // MOV EAX, ESI
        0xBA, 0xF3, 0x01,       // MOV DX, 1F3h
        0xEE,                   // LBA low
        0xC1, 0xE8, 0x08,       // SHR EAX, 8
        0x42, 0xEE,             // INC DX; OUT DX, AL (LBA mid)
        0xC1, 0xE8, 0x08,
        0x42, 0xEE,             // INC DX; OUT DX, AL (LBA high)
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
        0xB0, 0x20, 0xEE,       // READ SECTORS
    ]);

    let drq_wait = code.len();
    code.extend_from_slice(&[
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST BSY
        0x75, 0x00,             // JNZ drq_wait
    ]);
    let drq_wait_busy_displacement = code.len() - 1;
    patch_rel8(&mut code, drq_wait_busy_displacement, drq_wait);
    code.extend_from_slice(&[
        0xA8, 0x21,             // TEST ERR | DF before waiting for DRQ
        0x75, 0x00,             // JNZ disk_error
    ]);
    let error_branch = code.len() - 1;
    code.extend_from_slice(&[
        0xA8, 0x08,             // TEST DRQ
        0x74, 0x00,             // JZ drq_wait
    ]);
    let drq_wait_drq_displacement = code.len() - 1;
    patch_rel8(&mut code, drq_wait_drq_displacement, drq_wait);

    code.extend_from_slice(&[
        0xBA, 0xF0, 0x01,       // MOV DX, 1F0h
        0xB9, 0x00, 0x01, 0, 0, // MOV ECX, 256
        0xFC,                   // CLD
        0x66, 0xF3, 0x6D,       // REP INSW (16-bit words, 32-bit EDI address)
        0x46,                   // INC ESI (next LBA)
        0x4D,                   // DEC EBP (sectors left)
        0x75, 0x00,             // JNZ sector_loop
    ]);
    let sector_loop_displacement = code.len() - 1;
    patch_rel8(&mut code, sector_loop_displacement, sector_loop);

    code.extend_from_slice(&[
        0xB8, 0x00, 0x00, 0x10, 0x00, // MOV EAX, 00100000h
        0xFF, 0xE0,                   // JMP EAX
    ]);
    let error_label = code.len();
    code.extend_from_slice(&[0xFA, 0xF4, 0xEB, 0xFD]);
    let rel = i8::try_from(error_label as isize - (error_branch + 1) as isize)
        .expect("second-stage disk error branch fits rel8");
    code[error_branch] = rel as u8;

    assert!(code.len() <= STAGE2_BYTES, "ATA second stage exceeds one sector");
    code.resize(STAGE2_BYTES, 0);
    code
}

fn patch_rel8(code: &mut [u8], displacement_index: usize, target_offset: usize) {
    let next = displacement_index + 1;
    let displacement = i8::try_from(target_offset as isize - next as isize)
        .expect("ATA boot-stage short branch fits rel8");
    code[displacement_index] = displacement as u8;
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        build_boot_sector, build_bootable_image, build_second_stage_loader,
        ATA_DATA_PORT, ATA_ERROR_FEATURES_PORT, ATA_DRIVE_HEAD_PORT, ATA_LBA_HIGH_PORT, ATA_LBA_LOW_PORT,
        ATA_LBA_MID_PORT, ATA_SECTOR_COUNT_PORT, ATA_STATUS_COMMAND_PORT,
        BOOT_SIGNATURE, DISK_IMAGE_SIZE, PAYLOAD_LBA, PAYLOAD_LOAD_ADDRESS,
        SECTOR_SIZE, STAGE2_LOAD_ADDRESS, MAX_PAYLOAD_SIZE,
    };

    #[test]
    fn boot_authentication_timeout_halts_without_mutating_storage() {
        use super::{BootAuthState, BootAuthenticationGate, BOOT_AUTH_TIMEOUT_TICKS};

        let boot_before = build_boot_sector();
        let mut gate = BootAuthenticationGate::new(100);
        assert_eq!(gate.submit_key("غلط", "صحيح", 110), BootAuthState::AwaitingKey);
        assert_eq!(
            gate.poll(100u32.wrapping_add(BOOT_AUTH_TIMEOUT_TICKS)),
            BootAuthState::HaltedWithoutDiskMutation,
        );
        assert_eq!(build_boot_sector(), boot_before);
    }

    #[test]
    fn boot_authentication_accepts_a_valid_key_before_timeout_and_handles_tick_wrap() {
        use super::{BootAuthState, BootAuthenticationGate, BOOT_AUTH_TIMEOUT_TICKS};

        let start = u32::MAX - 20;
        let mut gate = BootAuthenticationGate::new(start);
        assert_eq!(
            gate.submit_key("جذر", "جذر", start.wrapping_add(BOOT_AUTH_TIMEOUT_TICKS - 1)),
            BootAuthState::Authenticated,
        );
        assert_eq!(gate.state(), BootAuthState::Authenticated);
    }

    #[test]
    fn boot_sector_has_a_bios_signature_and_reads_stage_two_via_ata_pio() {
        let boot = build_boot_sector();
        assert_eq!(boot.len(), SECTOR_SIZE);
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
        assert!(boot.windows(3).any(|w| w == [0xBA, 0xF0, 0x01]));
        assert!(boot.windows(3).any(|w| w == [0xBA, 0xF7, 0x01]));
        assert!(boot.windows(2).any(|w| w == [0xF3, 0x6D]));
        for port in [0xF0u8, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7] {
            assert!(boot.windows(3).any(|w| w == [0xBA, port, 0x01]));
        }
        assert_eq!(STAGE2_LOAD_ADDRESS, 0x8000);
    }

    #[test]
    fn stage_two_uses_ata_lba28_and_reads_multiple_sectors_into_one_megabyte() {
        let maximum_sectors = (MAX_PAYLOAD_SIZE / SECTOR_SIZE) as u32;
        let stage2 = build_second_stage_loader(maximum_sectors);
        assert_eq!(&stage2[17..21], &maximum_sectors.to_le_bytes());
        assert!(stage2.windows(3).any(|w| w == [0xBA, 0xF0, 0x01]));
        assert!(stage2.windows(3).any(|w| w == [0xBA, 0xF7, 0x01]));
        assert!(stage2.windows(3).any(|w| w == [0x66, 0xF3, 0x6D]));
        assert!(stage2.windows(5).any(|w| w == [0xBF, 0x00, 0x00, 0x10, 0x00]));
        assert_eq!(PAYLOAD_LOAD_ADDRESS, 0x100000);
    }

    #[test]
    fn creates_a_ten_megabyte_ide_image_with_kernel_at_lba_two() {
        let payload = vec![0x90, 0xF4, 0xEB, 0xFD];
        let image = build_bootable_image(payload.clone());
        let offset = PAYLOAD_LBA as usize * SECTOR_SIZE;
        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[..2], &[0xFA, 0x31]);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &[0x55, 0xAA]);
        assert_eq!(&image[SECTOR_SIZE..SECTOR_SIZE + 4], &[0x66, 0xB8, 0x10, 0x00]);
        assert_eq!(&image[offset..offset + payload.len()], payload.as_slice());
        assert!(image[offset + payload.len()..].iter().all(|b| *b == 0));
    }

    #[test]
    fn rejects_payloads_that_would_overlap_the_reserved_bfs_partition() {
        let too_large = vec![0x90; super::MAX_PAYLOAD_SIZE + 1];
        assert!(std::panic::catch_unwind(|| build_bootable_image(too_large)).is_err());
        assert_eq!(
            super::MAX_PAYLOAD_SIZE,
            (super::BFS_RESERVED_BASE_LBA - super::PAYLOAD_LBA as usize) * SECTOR_SIZE
        );
    }

    #[test]
    fn publishes_standard_ata_port_constants() {
        assert_eq!(ATA_DATA_PORT, 0x1F0);
        assert_eq!(ATA_ERROR_FEATURES_PORT, 0x1F1);
        assert_eq!(ATA_SECTOR_COUNT_PORT, 0x1F2);
        assert_eq!(ATA_LBA_LOW_PORT, 0x1F3);
        assert_eq!(ATA_LBA_MID_PORT, 0x1F4);
        assert_eq!(ATA_LBA_HIGH_PORT, 0x1F5);
        assert_eq!(ATA_DRIVE_HEAD_PORT, 0x1F6);
        assert_eq!(ATA_STATUS_COMMAND_PORT, 0x1F7);
    }
}
