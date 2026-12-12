//! Legacy-BIOS loader: a 16-bit BIOS shim enters a real 32-bit protected-mode stage.
//!
//! BIOS services are only available before PE is enabled. Stage 1 therefore loads
//! this small Stage-2 loader in real mode. Stage 2 uses EDD reads in bounded chunks,
//! enables A20, installs a flat GDT, enters 32-bit protected mode, copies the kernel
//! from low memory to 0x00100000, paints a direct-VGA "B32OK" marker, and jumps to it.

pub const DISK_IMAGE_SIZE: usize = 10 * 1024 * 1024;
pub const FLOPPY_IMAGE_SIZE: usize = DISK_IMAGE_SIZE;
pub const SECTOR_SIZE: usize = 512;
pub const BOOT_SIGNATURE: [u8; 2] = [0x55, 0xAA];

/// Stage 1 loads two sectors containing the real-mode portion of Stage 2.
pub const STAGE2_SECTOR_COUNT: usize = 2;
pub const STAGE2_LBA: u32 = 1;
pub const STAGE2_LOAD_ADDRESS: u32 = 0x0001_0000;

/// The payload follows the two-sector Stage-2 reservation.
pub const BOOT_PAYLOAD_LBA: u32 = STAGE2_LBA + STAGE2_SECTOR_COUNT as u32;

/// BIOS EDD transfers are limited to at most 127 sectors per request.
/// Stage 2 performs additional requests when the payload is larger.
pub const MAX_BIOS_TRANSFER_SECTORS: u16 = 127;
pub const MIN_PAYLOAD_SECTORS: usize = 100 - STAGE2_SECTOR_COUNT;

/// Payload staging is kept below VGA memory and the real-mode stack.
pub const BIOS_STAGING_ADDRESS: u32 = 0x0002_0000;
pub const BIOS_STAGING_END: u32 = 0x0009_0000;
pub const MAX_BOOT_PAYLOAD_SIZE: usize =
    (BIOS_STAGING_END - BIOS_STAGING_ADDRESS) as usize;
pub const MAX_STAGING_SECTORS: usize = MAX_BOOT_PAYLOAD_SIZE / SECTOR_SIZE;

/// Minimum total sectors read after the boot sector: Stage 2 plus at least 98
/// payload sectors. The BIOS boot sector itself is the first sector on disk.
pub const BIOS_TOTAL_BOOT_SECTORS: usize =
    1 + STAGE2_SECTOR_COUNT + MIN_PAYLOAD_SECTORS;

/// Kept for callers that used this name for the first BIOS transfer.
pub const DISK_LOAD_SECTOR_COUNT: u8 = STAGE2_SECTOR_COUNT as u8;

pub const PAYLOAD_LBA: u32 = BOOT_PAYLOAD_LBA;
pub const PAYLOAD_LOAD_ADDRESS: u32 = 0x0010_0000;
pub const MAX_PAYLOAD_SIZE: usize = MAX_BOOT_PAYLOAD_SIZE;

pub const BFS_RESERVED_BASE_LBA: usize = super::bfs::BFS_DATA_LBA_BASE as usize;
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

/// A tiny 32-bit idle kernel used by the bare boot-image smoke path.
/// Stage 2 paints the direct-VGA "B32OK" marker before transferring control.
pub fn build_hello_world_kernel() -> Vec<u8> {
    vec![
        0xFA,             // CLI: no IDT is installed by this tiny smoke kernel.
        0xF4,             // HLT
        0xEB, 0xFD,       // JMP back to HLT.
    ]
}

fn patch_rel8(code: &mut [u8], displacement_index: usize, target: usize) -> Result<(), String> {
    let next = displacement_index
        .checked_add(1)
        .ok_or_else(|| "عنوان القفزة القصيرة تجاوز المجال.".to_owned())?;
    let displacement = i8::try_from(target as i64 - next as i64)
        .map_err(|_| "قفزة BIOS القصيرة خارج مجال rel8.".to_owned())?;
    code[displacement_index] = displacement as u8;
    Ok(())
}

/// Build the first 512-byte BIOS sector.
///
/// The only 16-bit code here is the unavoidable BIOS entry shim: verify EDD,
/// load the two Stage-2 sectors at 0000:1000, then far-jump to 1000:0000.
pub fn build_boot_sector() -> Vec<u8> {
    let mut boot = vec![
        0xFA,                         // CLI
        0x31, 0xC0,                   // XOR AX, AX
        0x8E, 0xD8,                   // MOV DS, AX
        0x8E, 0xD0,                   // MOV SS, AX
        0xBC, 0x00, 0x7C,             // MOV SP, 0x7C00
        0xFB,                         // STI
        0x88, 0x16, 0x00, 0x00,       // MOV [boot_drive], DL
        0xBB, 0xAA, 0x55,             // MOV BX, 55AAh
        0xB4, 0x41,                   // MOV AH, 41h: EDD installation check
        0x8A, 0x16, 0x00, 0x00,       // MOV DL, [boot_drive]
        0xCD, 0x13,                   // INT 13h
        0x72, 0x00,                   // JC disk_error
        0x81, 0xFB, 0x55, 0xAA,       // CMP BX, AA55h
        0x75, 0x00,                   // JNE disk_error
        0xF7, 0xC1, 0x01, 0x00,       // TEST CX, 1 (extended read supported)
        0x74, 0x00,                   // JZ disk_error
        0xBE, 0x00, 0x00,             // MOV SI, disk_address_packet
        0xB4, 0x42,                   // MOV AH, 42h: EDD extended read
        0x8A, 0x16, 0x00, 0x00,       // MOV DL, [boot_drive]
        0xCD, 0x13,                   // INT 13h
        0x72, 0x00,                   // JC disk_error
        0xEA, 0x00, 0x00, 0x00, 0x10, // JMP FAR 1000:0000
    ];

    let error_label = boot.len();
    boot.extend_from_slice(&[
        0xB4, 0x0E,                   // MOV AH, 0Eh
        0xB0, b'E',                   // MOV AL, 'E'
        0x31, 0xDB,                   // XOR BX, BX
        0xCD, 0x10,                   // BIOS teletype error marker
        0xFA, 0xF4, 0xEB, 0xFD,       // CLI; HLT; JMP $
    ]);

    // Resolve every short branch to the shared disk_error path.
    for displacement_index in [26usize, 32, 40, 53] {
        patch_rel8(&mut boot, displacement_index, error_label)
            .expect("BIOS error branch fits inside the boot sector");
    }

    let drive_offset = boot.len();
    boot.push(0);
    let dap_offset = boot.len();
    boot.extend_from_slice(&[
        0x10, 0x00,                               // DAP size and reserved byte
        STAGE2_SECTOR_COUNT as u8, 0x00,          // Sector count
        0x00, 0x00,                               // Buffer offset
        0x00, 0x10,                               // Buffer segment = 0x1000
        STAGE2_LBA as u8, 0x00, 0x00, 0x00,       // LBA low dword
        0x00, 0x00, 0x00, 0x00,                   // LBA high dword
    ]);

    // Patch the drive and DAP addresses after their offsets are known.
    for index in [12usize, 22, 45] {
        boot[index..index + 2].copy_from_slice(&(drive_offset as u16).to_le_bytes());
    }
    boot[36..38].copy_from_slice(&(dap_offset as u16).to_le_bytes());

    assert!(boot.len() <= SECTOR_SIZE - 2, "BIOS boot sector exceeds 510 bytes");
    boot.resize(SECTOR_SIZE - 2, 0);
    boot.extend_from_slice(&BOOT_SIGNATURE);
    boot
}

fn append_vga_confirmation(code: &mut Vec<u8>) {
    // A compact 3x5 bitmap spells B32OK directly into Mode 13h framebuffer RAM.
    let glyphs: [[u8; 5]; 5] = [
        [0b110, 0b101, 0b110, 0b101, 0b110], // B
        [0b110, 0b001, 0b010, 0b001, 0b110], // 3
        [0b110, 0b001, 0b110, 0b100, 0b111], // 2
        [0b111, 0b101, 0b101, 0b101, 0b111], // O
        [0b101, 0b110, 0b100, 0b110, 0b101], // K
    ];

    let origin_x = 16u32;
    let origin_y = 16u32;
    for (glyph_index, rows) in glyphs.iter().enumerate() {
        for (row_index, bits) in rows.iter().copied().enumerate() {
            for column in 0..3u32 {
                if bits & (1 << (2 - column)) == 0 {
                    continue;
                }
                let x = origin_x + glyph_index as u32 * 4 + column;
                let y = origin_y + row_index as u32;
                let address = FRAMEBUFFER_ADDRESS + y * SCREEN_WIDTH as u32 + x;
                code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [absolute], imm8
                code.extend_from_slice(&address.to_le_bytes());
                code.push(0x0F); // white palette index
            }
        }
    }
}

/// Construct a real-mode Stage-2 loader followed by its flat 32-bit protected-mode entry.
///
/// Stage 2 reads at least 98 payload sectors (100 sectors including its own two
/// sectors) and continues in EDD chunks of no more than 127 sectors. Payload is
/// staged at 0x20000, then copied to 0x100000 after A20/GDT/PE setup.
fn build_stage2_loader(payload_len: usize) -> Result<Vec<u8>, String> {
    if payload_len == 0 {
        return Err("حمولة النواة فارغة.".to_owned());
    }
    if payload_len > MAX_BOOT_PAYLOAD_SIZE {
        return Err(format!(
            "حمولة النواة {payload_len} بايت تتجاوز مخزن BIOS الآمن {MAX_BOOT_PAYLOAD_SIZE} بايت."
        ));
    }

    let required_sectors = payload_len
        .checked_add(SECTOR_SIZE - 1)
        .ok_or_else(|| "حساب عدد قطاعات الحمولة تجاوز المجال.".to_owned())?
        / SECTOR_SIZE;
    let sectors_to_read = required_sectors.max(MIN_PAYLOAD_SECTORS);
    if sectors_to_read > MAX_STAGING_SECTORS {
        return Err("عدد قطاعات الحمولة يتجاوز نطاق الذاكرة المنخفضة.".to_owned());
    }

    let mut code = vec![
        0xFA,                         // CLI
        0xB8, 0x00, 0x10,             // MOV AX, 1000h
        0x8E, 0xD8,                   // MOV DS, AX
        0x8E, 0xD0,                   // MOV SS, AX
        0xBC, 0xFE, 0xFF,             // MOV SP, FFFEh (stack below 20000h)
        0x88, 0x16, 0x00, 0x00,       // MOV [boot_drive], DL
    ];

    // Read the payload using EDD packets; each transfer is <=127 sectors.
    let loop_start = code.len();
    code.extend_from_slice(&[0xA1, 0x00, 0x00]); // MOV AX, [remaining_sectors]
    code.extend_from_slice(&[0x3D, 0x7F, 0x00]); // CMP AX, 127
    code.extend_from_slice(&[0x76, 0x00]);       // JBE count_ready
    let count_ready_branch = code.len() - 1;
    code.extend_from_slice(&[0xB8, 0x7F, 0x00]); // MOV AX, 127
    let count_ready = code.len();
    code.extend_from_slice(&[0xA3, 0x00, 0x00]); // MOV [DAP.count], AX
    code.extend_from_slice(&[0xBE, 0x00, 0x00]); // MOV SI, DAP
    code.extend_from_slice(&[0x8A, 0x16, 0x00, 0x00]); // MOV DL, [boot_drive]
    code.extend_from_slice(&[0xB4, 0x42, 0xCD, 0x13]); // INT 13h/AH=42h
    code.extend_from_slice(&[0x72, 0x00]); // JC disk_error
    let disk_error_branch = code.len() - 1;
    code.extend_from_slice(&[0xB8, 0x00, 0x10, 0x8E, 0xD8]); // Restore DS=1000h
    code.extend_from_slice(&[0xA1, 0x00, 0x00]); // MOV AX, [DAP.count]
    code.extend_from_slice(&[0x29, 0x06, 0x00, 0x00]); // SUB [remaining_sectors], AX
    code.extend_from_slice(&[0x01, 0x06, 0x00, 0x00]); // ADD [DAP.LBA.low], AX
    code.extend_from_slice(&[0xC1, 0xE0, 0x05]); // SHL AX, 5 (paragraphs per sector)
    code.extend_from_slice(&[0x01, 0x06, 0x00, 0x00]); // ADD [DAP.buffer_segment], AX
    code.extend_from_slice(&[0x83, 0x3E, 0x00, 0x00, 0x00]); // CMP word [remaining], 0
    code.extend_from_slice(&[0x75, 0x00]); // JNE load_loop
    let loop_branch = code.len() - 1;
    code.extend_from_slice(&[0xEB, 0x00]); // JMP load_done (skip error handler)
    let done_branch = code.len() - 1;

    let disk_error = code.len();
    code.extend_from_slice(&[
        0xB4, 0x0E, 0xB0, b'E', 0x31, 0xDB, 0xCD, 0x10,
        0xFA, 0xF4, 0xEB, 0xFD,
    ]);
    let load_done = code.len();

    // BIOS switches to VGA Mode 13h while still in real mode.
    code.extend_from_slice(&[0xB8, 0x13, 0x00, 0xCD, 0x10]);
    code.extend_from_slice(&[0xB8, 0x00, 0x10, 0x8E, 0xD8]); // Restore DS=1000h

    // Enable A20 through the fast A20 gate (port 92h).
    code.extend_from_slice(&[0xE4, 0x92, 0x0C, 0x02, 0x24, 0xFE, 0xE6, 0x92]);

    // LGDT uses a 32-bit base even though the CPU is still in 16-bit real mode.
    code.extend_from_slice(&[0x66, 0x0F, 0x01, 0x16, 0x00, 0x00]);
    let gdtr_operand = code.len() - 2;
    code.extend_from_slice(&[0x0F, 0x20, 0xC0]); // MOV EAX, CR0
    code.extend_from_slice(&[0x66, 0x83, 0xC8, 0x01]); // OR EAX, 1
    code.extend_from_slice(&[0x0F, 0x22, 0xC0]); // MOV CR0, EAX
    code.extend_from_slice(&[0x66, 0xEA, 0, 0, 0, 0, 0x08, 0x00]); // JMP FAR protected_entry
    let protected_jump_operand = code.len() - 6;

    // 32-bit flat protected-mode entry.
    let protected_entry = code.len();
    code.extend_from_slice(&[
        0x66, 0xB8, 0x10, 0x00,       // MOV AX, data selector
        0x8E, 0xD8,                   // MOV DS, AX
        0x8E, 0xC0,                   // MOV ES, AX
        0x8E, 0xE0,                   // MOV FS, AX
        0x8E, 0xE8,                   // MOV GS, AX
        0x8E, 0xD0,                   // MOV SS, AX
        0xBC, 0x00, 0xF0, 0x09,       // MOV ESP, 0x9F000
        0xBE, 0x00, 0x00, 0x02, 0x00, // MOV ESI, 0x20000
        0xBF, 0x00, 0x00, 0x10, 0x00, // MOV EDI, 0x100000
        0xB9, 0, 0, 0, 0,             // MOV ECX, payload length
        0xFC,                         // CLD
        0xF3, 0xA4,                   // REP MOVSB
    ]);
    let payload_length_operand = code.len() - 5;

    append_vga_confirmation(&mut code);
    code.extend_from_slice(&[
        0xB8, 0x00, 0x00, 0x10, 0x00, // MOV EAX, 0x100000
        0xFF, 0xE0,                   // JMP EAX
    ]);

    // Place the GDT and its descriptor in the same Stage-2 segment.
    while code.len() % 8 != 0 {
        code.push(0);
    }
    let gdt_offset = code.len();
    code.extend_from_slice(&[0; 8]); // Null descriptor
    code.extend_from_slice(&[
        0xFF, 0xFF, 0x00, 0x00, 0x00, 0x9A, 0xCF, 0x00, // Flat 32-bit code
        0xFF, 0xFF, 0x00, 0x00, 0x00, 0x92, 0xCF, 0x00, // Flat 32-bit data
    ]);
    let gdtr_offset = code.len();
    code.extend_from_slice(&23u16.to_le_bytes());
    code.extend_from_slice(&(STAGE2_LOAD_ADDRESS + gdt_offset as u32).to_le_bytes());

    // The DAP begins at a 4-byte-aligned offset and stages data at 0x20000.
    while code.len() % 4 != 0 {
        code.push(0);
    }
    let dap_offset = code.len();
    code.extend_from_slice(&[
        0x10, 0x00,                               // Size, reserved
        MAX_BIOS_TRANSFER_SECTORS as u8, 0x00,   // Transfer count
        0x00, 0x00,                               // Buffer offset
        0x00, 0x20,                               // Buffer segment = 0x2000
        BOOT_PAYLOAD_LBA as u8, 0x00, 0x00, 0x00, // LBA low dword (10 MiB disk)
        0x00, 0x00, 0x00, 0x00,                   // LBA high dword
    ]);
    let remaining_offset = code.len();
    code.extend_from_slice(&(sectors_to_read as u16).to_le_bytes());
    let drive_offset = code.len();
    code.push(0);

    // Resolve Stage-2 real-mode references.
    for index in [14usize, 43, 57, 78] {
        code[index..index + 2].copy_from_slice(&(drive_offset as u16).to_le_bytes());
    }
    code[16..18].copy_from_slice(&(remaining_offset as u16).to_le_bytes());
    code[34..36].copy_from_slice(&(dap_offset as u16).to_le_bytes());
    code[40..42].copy_from_slice(&((dap_offset + 2) as u16).to_le_bytes());
    code[49..51].copy_from_slice(&(remaining_offset as u16).to_le_bytes());
    code[53..55].copy_from_slice(&((dap_offset + 8) as u16).to_le_bytes());
    code[61..63].copy_from_slice(&((dap_offset + 6) as u16).to_le_bytes());
    code[66..68].copy_from_slice(&(remaining_offset as u16).to_le_bytes());
    code[gdtr_operand..gdtr_operand + 2]
        .copy_from_slice(&(gdtr_offset as u16).to_le_bytes());
    code[protected_jump_operand..protected_jump_operand + 4]
        .copy_from_slice(&(STAGE2_LOAD_ADDRESS + protected_entry as u32).to_le_bytes());
    code[payload_length_operand..payload_length_operand + 4]
        .copy_from_slice(&(payload_len as u32).to_le_bytes());

    patch_rel8(&mut code, count_ready_branch, count_ready)?;
    patch_rel8(&mut code, disk_error_branch, disk_error)?;
    patch_rel8(&mut code, loop_branch, loop_start)?;
    patch_rel8(&mut code, done_branch, load_done)?;

    if code.len() > STAGE2_SECTOR_COUNT * SECTOR_SIZE {
        return Err(format!(
            "شيفرة Stage 2 بلغت {} بايت وتتجاوز مساحة المرحلة ({}) بايت.",
            code.len(),
            STAGE2_SECTOR_COUNT * SECTOR_SIZE
        ));
    }

    Ok(code)
}

/// Build a raw 10 MiB IDE image: boot sector, two Stage-2 sectors, then the kernel.
pub fn build_bootable_image(code_bytes: Vec<u8>) -> Vec<u8> {
    assert!(
        !code_bytes.is_empty(),
        "Kernel payload must not be empty."
    );
    assert!(
        code_bytes.len() <= MAX_BOOT_PAYLOAD_SIZE,
        "Kernel payload exceeds the safe BIOS staging buffer."
    );

    let boot_sector = build_boot_sector();
    let stage2 = build_stage2_loader(code_bytes.len())
        .expect("validated kernel payload must produce a valid Stage-2 loader");
    let mut image = vec![0u8; DISK_IMAGE_SIZE];
    image[..SECTOR_SIZE].copy_from_slice(&boot_sector);

    let stage2_offset = STAGE2_LBA as usize * SECTOR_SIZE;
    let stage2_end = stage2_offset + STAGE2_SECTOR_COUNT * SECTOR_SIZE;
    image[stage2_offset..stage2_offset + stage2.len()].copy_from_slice(&stage2);

    let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
    let payload_end = payload_offset
        .checked_add(code_bytes.len())
        .expect("validated kernel payload range must fit usize");
    image[payload_offset..payload_end].copy_from_slice(&code_bytes);

    debug_assert_eq!(stage2_end, payload_offset);
    image
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        build_boot_sector, build_bootable_image, build_hello_world_kernel, build_stage2_loader,
        BIOS_STAGING_ADDRESS, BIOS_STAGING_END, BIOS_TOTAL_BOOT_SECTORS, BOOT_PAYLOAD_LBA,
        BOOT_SIGNATURE, DISK_IMAGE_SIZE, MAX_BOOT_PAYLOAD_SIZE, MAX_BIOS_TRANSFER_SECTORS,
        MIN_PAYLOAD_SECTORS, PAYLOAD_LOAD_ADDRESS, SECTOR_SIZE, STAGE2_LOAD_ADDRESS,
        STAGE2_SECTOR_COUNT,
    };

    #[test]
    fn boot_sector_uses_edd_and_loads_the_stage2_sectors() {
        let boot = build_boot_sector();
        assert_eq!(boot.len(), SECTOR_SIZE);
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
        assert!(boot.windows(2).any(|bytes| bytes == [0xCD, 0x13]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xB4, 0x41]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xB4, 0x42]));
        assert!(boot.windows(5).any(|bytes| bytes == [0xEA, 0x00, 0x00, 0x00, 0x10]));
        assert_eq!(STAGE2_LOAD_ADDRESS, 0x10000);
        assert_eq!(STAGE2_SECTOR_COUNT, 2);
    }

    #[test]
    fn stage2_contains_a20_gdt_protected_mode_and_vga_setup() {
        let stage2 = build_stage2_loader(4096).unwrap();
        assert!(stage2.windows(8).any(|bytes| bytes == [0xE4, 0x92, 0x0C, 0x02, 0x24, 0xFE, 0xE6, 0x92]));
        assert!(stage2.windows(4).any(|bytes| bytes == [0x66, 0x0F, 0x01, 0x16]));
        assert!(stage2.windows(3).any(|bytes| bytes == [0x0F, 0x20, 0xC0]));
        assert!(stage2.windows(3).any(|bytes| bytes == [0x0F, 0x22, 0xC0]));
        assert!(stage2.windows(2).any(|bytes| bytes == [0xF3, 0xA4]));
        assert!(stage2.windows(2).any(|bytes| bytes == [0xCD, 0x10]));
        assert!(stage2.windows(2).any(|bytes| bytes == [0xC6, 0x05]));
        assert_eq!(PAYLOAD_LOAD_ADDRESS, 0x100000);
    }

    #[test]
    fn image_places_stage2_and_kernel_at_the_addresses_used_by_the_loader() {
        let kernel = build_hello_world_kernel();
        let image = build_bootable_image(kernel.clone());
        let stage2_offset = SECTOR_SIZE;
        let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;

        assert_eq!(image.len(), DISK_IMAGE_SIZE);
        assert_eq!(&image[SECTOR_SIZE - 2..SECTOR_SIZE], &BOOT_SIGNATURE);
        assert_eq!(payload_offset, 3 * SECTOR_SIZE);
        assert_eq!(&image[payload_offset..payload_offset + kernel.len()], kernel.as_slice());
        assert!(image[stage2_offset..payload_offset].iter().any(|byte| *byte != 0));
        assert_eq!(BIOS_STAGING_ADDRESS, 0x20000);
        assert_eq!(BIOS_STAGING_END, 0x90000);
    }

    #[test]
    fn stage2_reads_at_least_one_hundred_sectors_and_scales_to_the_staging_limit() {
        let stage2 = build_stage2_loader(4096).unwrap();
        assert_eq!(MIN_PAYLOAD_SECTORS, 98);
        assert_eq!(BIOS_TOTAL_BOOT_SECTORS, 101);
        assert_eq!(MAX_BIOS_TRANSFER_SECTORS, 127);
        assert_eq!(MAX_BOOT_PAYLOAD_SIZE, 896 * SECTOR_SIZE);
        assert!(stage2.len() <= STAGE2_SECTOR_COUNT * SECTOR_SIZE);
        assert!(build_stage2_loader(MAX_BOOT_PAYLOAD_SIZE).is_ok());
        assert!(build_stage2_loader(MAX_BOOT_PAYLOAD_SIZE + 1).is_err());
    }
}
