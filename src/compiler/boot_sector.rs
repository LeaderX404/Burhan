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
/// Bounded polling budget for each protected-mode ATA status wait.
pub const ATA_PIO_POLL_LIMIT: u32 = 1_000_000;
pub const VGA_MODE: u8 = 0x13;
pub const FRAMEBUFFER_ADDRESS: u32 = 0x000A_0000;
pub const SCREEN_WIDTH: usize = 320;
pub const SCREEN_HEIGHT: usize = 200;
pub const BYTES_PER_PIXEL: usize = 1;
/// Keep all sectors before the BFS partition exclusively for the boot stages and kernel.
pub const BFS_RESERVED_BASE_LBA: usize = super::bfs::BFS_DATA_LBA_BASE as usize;
pub const MAX_PAYLOAD_SIZE: usize = (BFS_RESERVED_BASE_LBA - PAYLOAD_LBA as usize) * SECTOR_SIZE;
pub const MAX_LBA28_SECTORS: usize = 0x0FFF_FFFF;

/// Bootstrap paging: 16 MiB identity-mapped with 4 KiB supervisor pages.
pub const X86_PAGE_SIZE: u32 = 4096;
pub const PAGE_DIRECTORY_PHYSICAL: u32 = 0x0007_0000;
pub const PAGE_TABLES_PHYSICAL: u32 = 0x0007_1000;
pub const PAGE_TABLE_COUNT: u32 = 4;
/// One extra PTE page backs the dedicated 0x40000000 Abjad virtual window.
pub const ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL: u32 = 0x0007_5000;
pub const ABJAD_KERNEL_VIRTUAL_BASE: u32 = 0x4000_0000;
pub const ABJAD_VIRTUAL_PAGE_COUNT: u32 = 1024;
pub const IDENTITY_MAPPED_BYTES: u32 = X86_PAGE_SIZE * 1024 * PAGE_TABLE_COUNT;
/// The initial demonstration PIN is intentionally configurable at image-build time.
pub const DEFAULT_BOOT_PIN: &str = "2048";
const BOOT_LOCK_MESSAGE: &[u8] = b"BURHAN PROTECTED\0";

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

/// Build a 10 MiB raw IDE disk image with the development PIN.
pub fn build_bootable_image(code_bytes: Vec<u8>) -> Vec<u8> {
    build_bootable_image_with_pin(code_bytes, DEFAULT_BOOT_PIN)
}

/// Build a disk image with a caller-selected numeric boot PIN.
pub fn build_bootable_image_with_pin(code_bytes: Vec<u8>, pin: &str) -> Vec<u8> {
    assert!(
        code_bytes.len() <= MAX_PAYLOAD_SIZE,
        "Kernel payload overlaps the reserved BFS data partition or exceeds the image capacity."
    );

    let payload_sectors = (code_bytes.len().max(1) + SECTOR_SIZE - 1) / SECTOR_SIZE;
    assert!(
        payload_sectors <= MAX_LBA28_SECTORS,
        "Kernel payload exceeds the ATA LBA28 address range."
    );

    let boot_sector = build_boot_sector_with_pin(pin);
    let stage2 = build_second_stage_loader(payload_sectors as u32);
    let mut image = vec![0u8; DISK_IMAGE_SIZE];
    image[..SECTOR_SIZE].copy_from_slice(&boot_sector);
    image[SECTOR_SIZE..SECTOR_SIZE + STAGE2_BYTES].copy_from_slice(&stage2);
    let payload_offset = PAYLOAD_LBA as usize * SECTOR_SIZE;
    image[payload_offset..payload_offset + code_bytes.len()].copy_from_slice(&code_bytes);
    image
}

/// Build a tiny VGA-only diagnostic boot sector. BIOS loads this single sector,
/// switches to Mode 13h, draws a white 5x7 'A', and halts. It deliberately avoids
/// ATA PIO and protected mode so it isolates BIOS boot + VGA initialization.
pub fn build_vga_smoke_test_boot_sector() -> Vec<u8> {
    let mut boot = Vec::<u8>::with_capacity(SECTOR_SIZE);

    boot.extend_from_slice(&[
        0xFA,                   // CLI
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0x7C,       // MOV SP, 7C00h
        0xFB,                   // STI before the BIOS video-mode call
        0xB8, 0x13, 0x00,       // MOV AX, 0013h
        0xCD, 0x10,             // INT 10h: VGA Mode 13h
        0xB8, 0x00, 0xA0,       // MOV AX, 0A000h
        0x8E, 0xC0,             // MOV ES, AX
    ]);

    // A centered 5x7 glyph. A one-byte pixel write is enough to validate the
    // BIOS video-mode switch and the 0xA0000 VGA framebuffer.
    const GLYPH_A: [[u8; 5]; 7] = [
        [0, 1, 1, 1, 0],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [1, 1, 1, 1, 1],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
        [1, 0, 0, 0, 1],
    ];
    let origin_x = 158usize;
    let origin_y = 96usize;
    for (row, pixels) in GLYPH_A.iter().enumerate() {
        for (column, pixel) in pixels.iter().enumerate() {
            if *pixel == 0 {
                continue;
            }
            let offset = (origin_y + row) * SCREEN_WIDTH + origin_x + column;
            let offset = u16::try_from(offset).expect("VGA smoke-test pixel fits DI");
            boot.extend_from_slice(&[
                0xBF, // MOV DI, imm16
                offset as u8,
                (offset >> 8) as u8,
                0x26, 0xC6, 0x05, 0x0F, // MOV BYTE ES:[DI], 0Fh (bright white)
            ]);
        }
    }

    boot.extend_from_slice(&[
        0xFA, 0xF4, 0xEB, 0xFD, // CLI; HLT; JMP $ (leave the diagnostic on screen)
    ]);
    assert!(boot.len() <= SECTOR_SIZE - 2, "VGA smoke-test boot sector exceeds 510 bytes");
    boot.resize(SECTOR_SIZE - 2, 0);
    boot.extend_from_slice(&BOOT_SIGNATURE);
    boot
}

/// Build a raw disk image containing only the VGA smoke-test boot sector.
pub fn build_vga_smoke_test_image() -> Vec<u8> {
    let boot_sector = build_vga_smoke_test_boot_sector();
    let mut image = vec![0u8; DISK_IMAGE_SIZE];
    image[..SECTOR_SIZE].copy_from_slice(&boot_sector);
    image
}

/// Build the real-mode first stage with the development PIN.
pub fn build_boot_sector() -> Vec<u8> {
    build_boot_sector_with_pin(DEFAULT_BOOT_PIN)
}

/// Build stage one with a non-destructive BIOS keyboard lock.
/// The PIN is embedded in the image; this gate is a boot deterrent, not disk encryption.
pub fn build_boot_sector_with_pin(pin: &str) -> Vec<u8> {
    assert!(
        (4..=8).contains(&pin.len()) && pin.bytes().all(|byte| byte.is_ascii_digit()),
        "Boot PIN must contain 4 to 8 ASCII digits."
    );
    let mut boot = Vec::<u8>::with_capacity(SECTOR_SIZE);
    let physical = |offset: usize| -> u16 {
        u16::try_from(0x7C00usize + offset).expect("stage-one labels fit in real mode")
    };

    // Real-mode entry and a known stack/segment layout.
    boot.extend_from_slice(&[
        0xFA,                   // CLI
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0x7C,       // MOV SP, 7C00h
    ]);

    // BIOS text prompt (the early real-mode screen uses the firmware text font).
    boot.extend_from_slice(&[
        0xB4, 0x0E, 0xB0, b'P', 0xCD, 0x10,
        0xB4, 0x0E, 0xB0, b'I', 0xCD, 0x10,
        0xB4, 0x0E, 0xB0, b'N', 0xCD, 0x10,
        0xB4, 0x0E, 0xB0, b':', 0xCD, 0x10,
        0xB4, 0x0E, 0xB0, b' ', 0xCD, 0x10,
    ]);

    // Save the full BIOS tick count (CX:DX) at 0x500, handling midnight wrap.
    boot.extend_from_slice(&[
        0xB4, 0x00, 0xCD, 0x1A,
        0x66, 0x0F, 0xB7, 0xC9, // MOVZX ECX, CX
        0x66, 0xC1, 0xE1, 0x10, // SHL ECX, 16
        0x66, 0x0F, 0xB7, 0xD2, // MOVZX EDX, DX
        0x66, 0x09, 0xD1,       // OR ECX, EDX
        0x66, 0x89, 0x0E, 0x00, 0x05, // MOV [0500h], ECX
        0xBE, 0x00, 0x00,       // MOV SI, PIN_STRING (patched)
    ]);
    let pin_pointer_operand = boot.len() - 2;
    boot.extend_from_slice(&[0xBF, pin.len() as u8, 0x00]); // MOV DI, PIN length
    boot.push(0xFB); // STI: allow the BIOS IRQ1 handler to fill its keyboard buffer.
    let auth_poll = boot.len();
    boot.extend_from_slice(&[
        0xB4, 0x00, 0xCD, 0x1A,
        0x66, 0x0F, 0xB7, 0xC9,
        0x66, 0xC1, 0xE1, 0x10,
        0x66, 0x0F, 0xB7, 0xD2,
        0x66, 0x09, 0xD1,
        0x66, 0x8B, 0x16, 0x00, 0x05, // MOV EDX, [0500h] (start tick)
        0x66, 0x39, 0xD1,             // CMP ECX, EDX
        0x73, 0x07,                   // JAE elapsed_without_midnight_wrap
        0x66, 0x81, 0xC1, 0xB0, 0x00, 0x18, 0x00, // ADD ECX, BIOS ticks/day
        0x66, 0x29, 0xD1,             // SUB ECX, EDX
        0x66, 0x83, 0xF9, BOOT_AUTH_TIMEOUT_TICKS as u8, // CMP elapsed, 91 ticks
        0x73, 0x00,                   // JAE auth_failed
    ]);
    let auth_timeout_branch = boot.len() - 1;
    boot.extend_from_slice(&[
        0xB4, 0x01, 0xCD, 0x16, // BIOS key status
        0x74, 0x00,             // JZ auth_poll (no key available)
    ]);
    let auth_poll_branch = boot.len() - 1;
    let poll_rel = i8::try_from(auth_poll as isize - (auth_poll_branch + 1) as isize)
        .expect("BIOS key polling branch fits rel8");
    boot[auth_poll_branch] = poll_rel as u8;
    boot.extend_from_slice(&[
        0xB4, 0x00, 0xCD, 0x16, // Read key into AL
        0x3A, 0x04,             // CMP AL, [SI]
        0x75, 0x00,             // JNE auth_failed
    ]);
    let auth_mismatch_branch = boot.len() - 1;
    boot.extend_from_slice(&[
        0xB4, 0x0E, 0xB0, b'*', 0xCD, 0x10, // Masked key echo
        0x46,                   // INC SI
        0x4F,                   // DEC DI
        0x75, 0x00,             // JNZ auth_poll
    ]);
    let auth_continue_branch = boot.len() - 1;
    boot.push(0xEB);
    boot.push(0x00); // On success, jump over the lock screen.
    let auth_success_branch = boot.len() - 1;
    let auth_failed = boot.len();
    for branch in [auth_timeout_branch, auth_mismatch_branch] {
        let rel = i8::try_from(auth_failed as isize - (branch + 1) as isize)
            .expect("BIOS authentication failure branch fits rel8");
        boot[branch] = rel as u8;
    }
    let continue_rel = i8::try_from(auth_poll as isize - (auth_continue_branch + 1) as isize)
        .expect("BIOS authentication digit loop fits rel8");
    boot[auth_continue_branch] = continue_rel as u8;

    // Timeout or wrong PIN: red screen, non-destructive halt; no ATA write command is issued.
    boot.extend_from_slice(&[
        0xB8, 0x00, 0x06,       // MOV AX, 0600h (scroll/fill screen)
        0xBB, 0x00, 0x4F,       // MOV BX, 4F00h (white on red)
        0xB9, 0x00, 0x00,       // MOV CX, 0
        0xBA, 0x4F, 0x18,       // MOV DX, 184Fh
        0xCD, 0x10,
        0xBE, 0x00, 0x00,       // MOV SI, lock message (patched)
    ]);
    let lock_message_operand = boot.len() - 2;
    let lock_print_loop = boot.len();
    boot.extend_from_slice(&[
        0xAC,                   // LODSB
        0x84, 0xC0,             // TEST AL, AL
        0x74, 0x00,             // JZ lock_halt
        0xB4, 0x0E, 0xCD, 0x10, // Teletype character
        0xEB, 0x00,             // JMP lock_print_loop
    ]);
    let lock_done_branch = lock_print_loop + 4;
    let lock_print_branch = boot.len() - 1;
    let lock_halt = boot.len();
    boot.extend_from_slice(&[0xFA, 0xF4, 0xEB, 0xFD]);
    let lock_done_rel = i8::try_from(lock_halt as isize - (lock_done_branch + 1) as isize)
        .expect("lock-screen completion branch fits rel8");
    boot[lock_done_branch] = lock_done_rel as u8;
    let lock_loop_rel = i8::try_from(lock_print_loop as isize - (lock_print_branch + 1) as isize)
        .expect("lock-screen print loop fits rel8");
    boot[lock_print_branch] = lock_loop_rel as u8;
    let auth_success = boot.len();
    let success_rel = i8::try_from(auth_success as isize - (auth_success_branch + 1) as isize)
        .expect("authentication success branch fits rel8");
    boot[auth_success_branch] = success_rel as u8;

    // BIOS keyboard services may alter ES/DI; restore the stage-two transfer target.
    boot.extend_from_slice(&[
        0x31, 0xC0,             // XOR AX, AX
        0x8E, 0xD8,             // MOV DS, AX
        0x8E, 0xC0,             // MOV ES, AX
        0x8E, 0xD0,             // MOV SS, AX
        0xBC, 0x00, 0x7C,       // MOV SP, 7C00h
        0xBF, 0x00, 0x80,       // MOV DI, 8000h
    ]);

    // Select primary master first, then wait for that selected device to become ready.
    boot.extend_from_slice(&[
        0xBA, 0xF6, 0x01, 0xB0, 0xE0, 0xEE, // drive/head = E0h
        0xBA, 0xF6, 0x03, 0xEC, 0xEC, 0xEC, 0xEC, // 400ns device-select delay
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
        0xB9, 0x00, 0x00,       // MOV CX, 0 (65536 bounded status polls)
    ]);
    let first_wait = boot.len();
    boot.extend_from_slice(&[
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST AL, BSY
        0x74, 0x00,             // JZ device_ready
        0xE2, 0x00,             // LOOP first_wait
        0xFA, 0xF4, 0xEB, 0xFD, // CLI; HLT; JMP $ on timeout
    ]);
    let first_ready_displacement = first_wait + 4;
    let first_ready = boot.len();
    patch_rel8(&mut boot, first_ready_displacement, first_ready);
    let first_timeout_loop_displacement = first_wait + 6;
    patch_rel8(&mut boot, first_timeout_loop_displacement, first_wait);

    // LBA 1, one sector, READ SECTORS.
    boot.extend_from_slice(&[
        0xBA, 0xF2, 0x01, 0xB0, 0x01, 0xEE, // sector count = 1
        0xBA, 0xF3, 0x01, 0xB0, 0x01, 0xEE, // LBA low = 1
        0xBA, 0xF4, 0x01, 0x30, 0xC0, 0xEE, // LBA mid = 0
        0xBA, 0xF5, 0x01, 0x30, 0xC0, 0xEE, // LBA high = 0
        0xBA, 0xF7, 0x01, 0xB0, 0x20, 0xEE, // command = READ SECTORS
        0xB9, 0x00, 0x00,       // MOV CX, 0 (bounded DRQ wait)
    ]);

    // Poll status until !BSY && DRQ, and stop on ERR/DF or timeout.
    let data_wait = boot.len();
    boot.extend_from_slice(&[
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST AL, BSY
        0x75, 0x00,             // JNZ retry_status
        0xA8, 0x21,             // TEST AL, ERR | DF
        0x75, 0x00,             // JNZ device_error
        0xA8, 0x08,             // TEST AL, DRQ
        0x75, 0x00,             // JNZ data_ready
        0xE2, 0x00,             // LOOP data_wait
        0xFA, 0xF4, 0xEB, 0xFD, // CLI; HLT; JMP $ on timeout/error
    ]);
    let retry_status_displacement = data_wait + 7;
    let device_error_displacement = data_wait + 11;
    let data_ready_displacement = data_wait + 15;
    let data_wait_loop_displacement = data_wait + 17;
    let retry_status = data_wait + 16;
    let device_error = data_wait + 18;
    let data_ready = data_wait + 22;
    patch_rel8(&mut boot, retry_status_displacement, retry_status);
    patch_rel8(&mut boot, device_error_displacement, device_error);
    patch_rel8(&mut boot, data_ready_displacement, data_ready);
    patch_rel8(&mut boot, data_wait_loop_displacement, data_wait);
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
        0xE6, 0x92,             // OUT 92h, AL (enable A20)
        0xE4, 0x80, 0xE4, 0x80, // I/O wait after changing the A20 gate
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

    boot[gdtr_operand..gdtr_operand + 2]
        .copy_from_slice(&physical(gdtr_offset).to_le_bytes());
    boot[gdtr_offset + 2..gdtr_offset + 6]
        .copy_from_slice(&(0x7C00u32 + gdt_offset as u32).to_le_bytes());
    boot[protected_jump_operand..protected_jump_operand + 4]
        .copy_from_slice(&(0x7C00u32 + protected_entry_offset as u32).to_le_bytes());

    // The lock text and PIN are data in the boot sector, not writes to the disk.
    let lock_message_offset = boot.len();
    boot.extend_from_slice(BOOT_LOCK_MESSAGE);
    let pin_offset = boot.len();
    boot.extend_from_slice(pin.as_bytes());
    boot[pin_pointer_operand..pin_pointer_operand + 2]
        .copy_from_slice(&physical(pin_offset).to_le_bytes());
    boot[lock_message_operand..lock_message_operand + 2]
        .copy_from_slice(&physical(lock_message_offset).to_le_bytes());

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

    // Select LBA28 from the current ESI address before polling this device.
    code.extend_from_slice(&[
        0x89, 0xF0,             // MOV EAX, ESI
        0xC1, 0xE8, 0x18,       // SHR EAX, 24
        0x24, 0x0F,             // AND AL, 0Fh
        0x0C, 0xE0,             // OR AL, E0h (primary master, LBA mode)
        0xBA, 0xF6, 0x01,       // MOV DX, 1F6h
        0xEE,                   // OUT DX, AL
        0xBA, 0xF6, 0x03,       // MOV DX, alternate status/control (3F6h)
        0xEC, 0xEC, 0xEC, 0xEC, // 400ns device-select delay
    ]);
    code.push(0xB9); // MOV ECX, ATA_PIO_POLL_LIMIT
    code.extend_from_slice(&ATA_PIO_POLL_LIMIT.to_le_bytes());

    let busy_wait = code.len();
    code.extend_from_slice(&[
        0xBA, 0xF7, 0x01,       // MOV DX, 1F7h
        0xEC,                   // IN AL, DX
        0xA8, 0x80,             // TEST AL, BSY
        0x74, 0x00,             // JZ device_ready
        0xE2, 0x00,             // LOOP busy_wait
        0xFA, 0xF4, 0xEB, 0xFD, // CLI; HLT; JMP $ on timeout
    ]);
    let device_ready = code.len();
    patch_rel8(&mut code, busy_wait + 7, device_ready);
    patch_rel8(&mut code, busy_wait + 9, busy_wait);

    code.extend_from_slice(&[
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

    code.push(0xB9); // MOV ECX, ATA_PIO_POLL_LIMIT
    code.extend_from_slice(&ATA_PIO_POLL_LIMIT.to_le_bytes());

    let drq_wait = code.len();
    code.extend_from_slice(&[
        0xEC,                   // IN AL, DX (DX remains 1F7h after READ command)
        0xA8, 0x80,             // TEST AL, BSY
        0x75, 0x00,             // JNZ retry_status
        0xA8, 0x21,             // TEST AL, ERR | DF
        0x75, 0x00,             // JNZ device_error
        0xA8, 0x08,             // TEST AL, DRQ
        0x75, 0x00,             // JNZ data_ready
        0xE2, 0x00,             // LOOP drq_wait
        0xFA, 0xF4, 0xEB, 0xFD, // CLI; HLT; JMP $ on timeout/error
    ]);
    let retry_status = drq_wait + 13;
    let device_error = drq_wait + 15;
    let data_ready = drq_wait + 19;
    patch_rel8(&mut code, drq_wait + 4, retry_status);
    patch_rel8(&mut code, drq_wait + 8, device_error);
    patch_rel8(&mut code, drq_wait + 12, data_ready);
    patch_rel8(&mut code, drq_wait + 14, drq_wait);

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

    // Install a real 32-bit x86 page directory/page tables before entering the kernel.
    code.extend_from_slice(&build_identity_paging_init());
    code.extend_from_slice(&[
        0xB8, 0x00, 0x00, 0x10, 0x00, // MOV EAX, 00100000h
        0xFF, 0xE0,                   // JMP EAX
    ]);
    assert!(code.len() <= STAGE2_BYTES, "ATA second stage exceeds one sector");
    code.resize(STAGE2_BYTES, 0);
    code
}

/// Generate 32-bit protected-mode code that creates four identity tables and
/// one dedicated Abjad virtual table, maps 0..16 MiB identity, then enables CR0.PG.
/// Reserved physical range: 0x70000..0x75FFF (directory + four identity tables + Abjad table).
pub fn build_identity_paging_init() -> Vec<u8> {
    let mut code = Vec::with_capacity(112);

    code.extend_from_slice(&[
        0xBF, 0x00, 0x00, 0x07, 0x00, // MOV EDI, 0x70000 (page directory)
        0x31, 0xC0,                   // XOR EAX, EAX
        0xB9, 0x00, 0x04, 0x00, 0x00, // MOV ECX, 1024
        0xFC, 0xF3, 0xAB,             // CLD; REP STOSD (clear directory)
        0xBF, 0x00, 0x10, 0x07, 0x00, // MOV EDI, 0x71000 (page tables)
        0xB8, 0x03, 0x00, 0x00, 0x00, // MOV EAX, 0x3 (present | writable)
        0xB9, 0x00, 0x10, 0x00, 0x00, // MOV ECX, 4096 PTEs
    ]);
    let fill_loop = code.len();
    code.extend_from_slice(&[
        0x89, 0x07,                   // MOV [EDI], EAX
        0x05, 0x00, 0x10, 0x00, 0x00, // ADD EAX, 4096
        0x83, 0xC7, 0x04,             // ADD EDI, 4
        0xE2, 0x00,                   // LOOP fill_loop
    ]);
    let fill_loop_displacement = code.len() - 1;
    patch_rel8(&mut code, fill_loop_displacement, fill_loop);

    // Clear the additional page table reserved for the Abjad virtual window.
    code.extend_from_slice(&[
        0xBF, 0x00, 0x50, 0x07, 0x00, // MOV EDI, 0x75000
        0x31, 0xC0,                   // XOR EAX, EAX
        0xB9, 0x00, 0x04, 0x00, 0x00, // MOV ECX, 1024
        0xFC, 0xF3, 0xAB,             // CLD; REP STOSD
    ]);

    for index in 0..PAGE_TABLE_COUNT {
        let directory_entry = PAGE_TABLES_PHYSICAL + index * X86_PAGE_SIZE | 0x03;
        code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [PD + index*4], table | P | RW
        code.extend_from_slice(&(PAGE_DIRECTORY_PHYSICAL + index * 4).to_le_bytes());
        code.extend_from_slice(&directory_entry.to_le_bytes());
    }
    // PDE[256] maps the 0x40000000..0x403FFFFF Abjad virtual window.
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&(PAGE_DIRECTORY_PHYSICAL + 256 * 4).to_le_bytes());
    code.extend_from_slice(&(ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL | 0x03).to_le_bytes());

    code.extend_from_slice(&[
        0xB8, 0x00, 0x00, 0x07, 0x00, // MOV EAX, page-directory physical address
        0x0F, 0x22, 0xD8,             // MOV CR3, EAX
        0x0F, 0x20, 0xC0,             // MOV EAX, CR0
        0x0D, 0x00, 0x00, 0x00, 0x80, // OR EAX, CR0.PG
        0x0F, 0x22, 0xC0,             // MOV CR0, EAX
    ]);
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
        build_vga_smoke_test_boot_sector, build_vga_smoke_test_image,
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
        let select = stage2.windows(3).position(|w| w == [0xBA, 0xF6, 0x01]).unwrap();
        let status = stage2.windows(3).position(|w| w == [0xBA, 0xF7, 0x01]).unwrap();
        assert!(select < status, "Stage 2 must select the disk before polling its status");
        assert!(stage2.windows(2).any(|w| w == [0xA8, 0x80]));
        assert!(stage2.windows(2).any(|w| w == [0xA8, 0x21]));
        assert!(stage2.windows(2).any(|w| w == [0xA8, 0x08]));
        assert!(stage2.windows(5).any(|w| w == [0xB9, 0x40, 0x42, 0x0F, 0x00]));
        assert!(stage2.windows(5).any(|w| w == [0xBF, 0x00, 0x00, 0x10, 0x00]));
        assert_eq!(PAYLOAD_LOAD_ADDRESS, 0x100000);
    }

    #[test]
    fn stage_one_selects_the_ata_device_before_waiting_for_bsy_and_reloads_es_di() {
        let boot = build_boot_sector();
        let select = boot.windows(6)
            .position(|bytes| bytes == [0xBA, 0xF6, 0x01, 0xB0, 0xE0, 0xEE])
            .unwrap();
        let status = boot.windows(3)
            .position(|bytes| bytes == [0xBA, 0xF7, 0x01])
            .unwrap();
        assert!(select < status);
        assert!(boot.windows(14).any(|bytes| bytes == [
            0x31, 0xC0, 0x8E, 0xD8, 0x8E, 0xC0, 0x8E, 0xD0,
            0xBC, 0x00, 0x7C, 0xBF, 0x00, 0x80
        ]));
        assert!(boot.windows(5).any(|bytes| bytes == [0xBA, 0xF7, 0x01, 0xB9, 0x00]));
    }

    #[test]
    fn protected_mode_and_stage_two_use_explicit_far_jumps() {
        let boot = build_boot_sector();

        let protected_jump = boot.windows(2)
            .position(|bytes| bytes == [0x66, 0xEA])
            .expect("real-mode to 32-bit protected-mode far jump");
        let protected_offset = u32::from_le_bytes(
            boot[protected_jump + 2..protected_jump + 6].try_into().unwrap()
        );
        let protected_selector = u16::from_le_bytes(
            boot[protected_jump + 6..protected_jump + 8].try_into().unwrap()
        );
        assert!((0x7C00..0x7E00).contains(&protected_offset));
        assert_eq!(protected_selector, 0x08);

        assert!(boot.windows(7).any(|bytes| {
            bytes == [0xEA, 0x00, 0x80, 0x00, 0x00, 0x08, 0x00]
        }), "protected mode must far-jump to stage two at 0000:8000");
    }

    #[test]
    fn stage_one_waits_for_drq_and_has_a_bounded_timeout() {
        let boot = build_boot_sector();
        assert!(boot.windows(2).any(|bytes| bytes == [0xA8, 0x80]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xA8, 0x21]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xA8, 0x08]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xE2, 0xEE]));
    }

    #[test]
    fn a20_gate_has_io_delay_before_loading_the_gdt() {
        let boot = build_boot_sector();
        let enable = boot.windows(2).position(|bytes| bytes == [0xE6, 0x92]).unwrap();
        assert_eq!(&boot[enable + 2..enable + 6], &[0xE4, 0x80, 0xE4, 0x80]);
        assert!(boot[enable + 6..].windows(3).any(|bytes| bytes == [0x0F, 0x01, 0x16]));
    }

    #[test]
    fn diagnostic_sector_draws_a_white_a_in_mode_13h_without_ata_or_protected_mode() {
        let boot = build_vga_smoke_test_boot_sector();
        let image = build_vga_smoke_test_image();
        assert_eq!(boot.len(), SECTOR_SIZE);
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[..SECTOR_SIZE], boot.as_slice());
        assert!(boot.windows(5).any(|bytes| bytes == [0xB8, 0x13, 0x00, 0xCD, 0x10]));
        assert!(boot.windows(5).any(|bytes| bytes == [0xB8, 0x00, 0xA0, 0x8E, 0xC0]));
        assert_eq!(boot.windows(4).filter(|bytes| *bytes == [0x26, 0xC6, 0x05, 0x0F]).count(), 18);
        assert!(image[SECTOR_SIZE..].iter().all(|byte| *byte == 0));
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


#[cfg(all(test, feature = "unit-tests"))]
mod x86_paging_and_boot_lock_tests {
    use super::{
        build_boot_sector, build_boot_sector_with_pin, build_identity_paging_init,
        build_second_stage_loader, BOOT_SIGNATURE, DEFAULT_BOOT_PIN, IDENTITY_MAPPED_BYTES,
        ABJAD_KERNEL_VIRTUAL_BASE, ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL,
        PAGE_DIRECTORY_PHYSICAL, PAGE_TABLES_PHYSICAL, SECTOR_SIZE,
    };

    #[test]
    fn stage_two_installs_four_real_4k_identity_page_tables() {
        let paging = build_identity_paging_init();
        assert!(paging.windows(3).any(|bytes| bytes == [0x0F, 0x22, 0xD8])); // MOV CR3, EAX
        assert!(paging.windows(3).any(|bytes| bytes == [0x0F, 0x22, 0xC0])); // MOV CR0, EAX
        assert!(paging.windows(5).any(|bytes| bytes == [0x0D, 0x00, 0x00, 0x00, 0x80])); // CR0.PG
        assert_eq!(PAGE_DIRECTORY_PHYSICAL, 0x70000);
        assert_eq!(PAGE_TABLES_PHYSICAL, 0x71000);
        assert_eq!(ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL, 0x75000);
        assert_eq!(ABJAD_KERNEL_VIRTUAL_BASE, 0x4000_0000);
        assert_eq!(IDENTITY_MAPPED_BYTES, 16 * 1024 * 1024);
        let virtual_directory_entry = PAGE_DIRECTORY_PHYSICAL + 256 * 4;
        assert!(paging.windows(6).any(|bytes| {
            bytes[0] == 0xC7 && bytes[1] == 0x05
                && bytes[2..6] == virtual_directory_entry.to_le_bytes()
        }));
        let virtual_pde_value = (ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL | 0x03).to_le_bytes();
        assert!(paging.windows(4).any(|bytes| bytes == virtual_pde_value));
        assert!(paging.windows(5).any(|bytes| bytes == [0xBF, 0x00, 0x50, 0x07, 0x00]));

        let stage_two = build_second_stage_loader(8);
        assert!(stage_two.windows(3).any(|bytes| bytes == [0x0F, 0x22, 0xD8]));
        assert_eq!(stage_two.len(), SECTOR_SIZE);
    }

    #[test]
    fn boot_sector_enforces_a_custom_pin_and_shows_non_destructive_lock_text() {
        let default_sector = build_boot_sector();
        assert_eq!(default_sector.len(), SECTOR_SIZE);
        assert_eq!(&default_sector[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
        assert!(default_sector.windows(2).any(|bytes| bytes == [0xCD, 0x16]));
        assert!(default_sector.windows(2).any(|bytes| bytes == [0xCD, 0x1A]));
        assert!(default_sector.windows(5).any(|bytes| bytes == [0xFB, 0xB4, 0x00, 0xCD, 0x1A]));
        assert!(default_sector.windows(6).any(|bytes| bytes == [0xBA, 0xF7, 0x01, 0xB0, 0x20, 0xEE]));
        assert!(!default_sector.windows(6).any(|bytes| bytes == [0xBA, 0xF7, 0x01, 0xB0, 0x30, 0xEE]));
        assert!(default_sector.windows(b"BURHAN PROTECTED".len())
            .any(|bytes| bytes == b"BURHAN PROTECTED"));
        assert!(default_sector.windows(DEFAULT_BOOT_PIN.len())
            .any(|bytes| bytes == DEFAULT_BOOT_PIN.as_bytes()));

        let custom_sector = build_boot_sector_with_pin("5731");
        assert!(custom_sector.windows(4).any(|bytes| bytes == b"5731"));
        assert_eq!(&custom_sector[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
    }

    #[test]
    fn boot_pin_rejects_short_or_non_numeric_values() {
        assert!(std::panic::catch_unwind(|| build_boot_sector_with_pin("123")).is_err());
        assert!(std::panic::catch_unwind(|| build_boot_sector_with_pin("12a4")).is_err());
    }
}
