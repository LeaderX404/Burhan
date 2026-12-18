//! Legacy-BIOS entry shim followed by a genuine 32-bit protected-mode loader.
//!
//! BIOS services are available only before PE is enabled. The 512-byte sector
//! loads a two-sector Stage 2 through EDD. Stage 2 reads the kernel in bounded
//! EDD chunks into low memory, enables A20, installs a flat GDT, enters 32-bit
//! protected mode, copies the payload to 0x00100000, paints VGA Mode 13h memory,
//! then jumps to the kernel. The 16-bit code is strictly the BIOS compatibility
//! bridge; the kernel itself is never entered in real mode.

pub const DISK_IMAGE_SIZE: usize = 10 * 1024 * 1024;
pub const FLOPPY_IMAGE_SIZE: usize = DISK_IMAGE_SIZE;
pub const SECTOR_SIZE: usize = 512;
pub const BOOT_SIGNATURE: [u8; 2] = [0x55, 0xAA];

pub const STAGE2_SECTOR_COUNT: usize = 2;
pub const STAGE2_LBA: u32 = 1;
pub const STAGE2_LOAD_ADDRESS: u32 = 0x0001_0000;
pub const BOOT_PAYLOAD_LBA: u32 = STAGE2_LBA + STAGE2_SECTOR_COUNT as u32;

/// A single EDD transfer may contain at most 127 sectors.
pub const MAX_BIOS_TRANSFER_SECTORS: u16 = 127;
/// Read at least 100 sectors in total after the boot sector: 2 Stage-2 sectors
/// plus at least 98 sectors for the kernel payload.
pub const MIN_PAYLOAD_SECTORS: usize = 100 - STAGE2_SECTOR_COUNT;
pub const BIOS_TOTAL_BOOT_SECTORS: usize =
    1 + STAGE2_SECTOR_COUNT + MIN_PAYLOAD_SECTORS;

/// The temporary buffer is below VGA/ROM space and below the protected-mode stack.
pub const BIOS_STAGING_ADDRESS: u32 = 0x0002_0000;
pub const BIOS_STAGING_END: u32 = 0x0009_0000;
pub const MAX_BOOT_PAYLOAD_SIZE: usize =
    (BIOS_STAGING_END - BIOS_STAGING_ADDRESS) as usize;
pub const MAX_STAGING_SECTORS: usize = MAX_BOOT_PAYLOAD_SIZE / SECTOR_SIZE;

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

/// Minimal 32-bit kernel used by the BIOS image smoke path.
pub fn build_hello_world_kernel() -> Vec<u8> {
    vec![0xFA, 0xF4, 0xEB, 0xFD] // CLI; HLT; JMP HLT.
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

fn patch_u16(code: &mut [u8], operand_index: usize, value: usize) -> Result<(), String> {
    let value = u16::try_from(value)
        .map_err(|_| "عنوان متغير BIOS تجاوز مجال 16-bit.".to_owned())?;
    let target = code
        .get_mut(operand_index..operand_index + 2)
        .ok_or_else(|| "موضع معامل BIOS خارج قطاع الإقلاع.".to_owned())?;
    target.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn patch_rel32(code: &mut [u8], displacement_index: usize, target: usize) -> Result<(), String> {
    let next = displacement_index
        .checked_add(4)
        .ok_or_else(|| "عنوان القفزة النسبية تجاوز المجال.".to_owned())?;
    let displacement = i32::try_from(target as i64 - next as i64)
        .map_err(|_| "قفزة BIOS النسبية خارج مجال rel32.".to_owned())?;
    let target = code
        .get_mut(displacement_index..displacement_index + 4)
        .ok_or_else(|| "موضع معامل القفزة خارج الحمولة.".to_owned())?;
    target.copy_from_slice(&displacement.to_le_bytes());
    Ok(())
}

/// Build the 512-byte BIOS entry sector. This 16-bit shim is necessary because
/// the BIOS disk interface is a real-mode service; it hands execution to Stage 2.
pub fn build_boot_sector() -> Vec<u8> {
    let mut boot = vec![
        0xFA,                         // CLI
        0x31, 0xC0,                   // XOR AX, AX
        0x8E, 0xD8,                   // MOV DS, AX
        0x8E, 0xD0,                   // MOV SS, AX
        0xBC, 0x00, 0x7C,             // MOV SP, 7C00h
        0xFB,                         // STI
        0x88, 0x16, 0x00, 0x00,       // MOV [boot_drive], DL
    ];
    let boot_drive_refs = vec![boot.len() - 2];

    boot.extend_from_slice(&[
        0xBB, 0xAA, 0x55,             // MOV BX, 55AAh
        0xB4, 0x41,                   // MOV AH, 41h: EDD installation check
        0x8A, 0x16, 0x00, 0x00,       // MOV DL, [boot_drive]
    ]);
    let drive_ref_check = boot.len() - 2;
    boot.extend_from_slice(&[0xCD, 0x13]); // INT 13h
    // Preserve the EDD result flags while restoring DS=0 for absolute DAP references.
    boot.extend_from_slice(&[0xB8, 0x00, 0x00, 0x8E, 0xD8]); // MOV AX,0; MOV DS,AX

    let mut error_branches = Vec::new();
    boot.extend_from_slice(&[0x72, 0x00]); // JC disk_error
    error_branches.push(boot.len() - 1);
    boot.extend_from_slice(&[
        0x81, 0xFB, 0x55, 0xAA,         // CMP BX, AA55h
        0x75, 0x00,                     // JNE disk_error
    ]);
    error_branches.push(boot.len() - 1);
    boot.extend_from_slice(&[
        0xF7, 0xC1, 0x01, 0x00,         // TEST CX, 1 (EDD read supported)
        0x74, 0x00,                     // JZ disk_error
    ]);
    error_branches.push(boot.len() - 1);

    boot.extend_from_slice(&[0xBE, 0x00, 0x00]); // MOV SI, DAP
    let dap_ref = boot.len() - 2;
    boot.extend_from_slice(&[
        0xB4, 0x42,                     // MOV AH, 42h: EDD extended read
        0x8A, 0x16, 0x00, 0x00,         // MOV DL, [boot_drive]
    ]);
    let drive_ref_read = boot.len() - 2;
    boot.extend_from_slice(&[0xCD, 0x13]); // INT 13h
    // MOV does not alter CF, so the BIOS success flag remains valid for JC.
    boot.extend_from_slice(&[0xB8, 0x00, 0x00, 0x8E, 0xD8]); // Restore DS=0
    boot.extend_from_slice(&[0x72, 0x00]); // JC disk_error
    error_branches.push(boot.len() - 1);
    // BIOS calls may clobber DL/DS; restore the saved drive number and DS=0
    // before handing control to Stage 2.
    boot.extend_from_slice(&[0x31, 0xC0, 0x8E, 0xD8, 0x8A, 0x16, 0x00, 0x00]);
    let drive_ref_handoff = boot.len() - 2;
    boot.extend_from_slice(&[
        0xEA, 0x00, 0x00, 0x00, 0x10, // JMP FAR 1000:0000
    ]);

    let error_label = boot.len();
    boot.extend_from_slice(&[
        0xB4, 0x0E,                     // MOV AH, 0Eh
        0xB0, b'E',                     // MOV AL, 'E'
        0x31, 0xDB,                     // XOR BX, BX
        0xCD, 0x10,                     // BIOS teletype error marker
        0xFA, 0xF4, 0xEB, 0xFD,         // CLI; HLT; JMP $.
    ]);

    let drive_offset = boot.len();
    boot.push(0);
    // The EDD Disk Address Packet must be 4-byte aligned.
    while boot.len() % 4 != 0 {
        boot.push(0);
    }
    let dap_offset = boot.len();
    boot.extend_from_slice(&[
        0x10, 0x00,                         // DAP size and reserved byte
        STAGE2_SECTOR_COUNT as u8, 0x00,    // Number of sectors
        0x00, 0x00,                         // Buffer offset
        0x00, 0x10,                         // Buffer segment = 1000h
        STAGE2_LBA as u8, 0x00, 0x00, 0x00, // LBA low dword
        0x00, 0x00, 0x00, 0x00,             // LBA high dword
    ]);

    // DS is zero in the BIOS sector, so data references are physical offsets
    // relative to the sector's 0x7C00 load address.
    let drive_address = 0x7C00usize + drive_offset;
    let dap_address = 0x7C00usize + dap_offset;
    for reference in boot_drive_refs
        .into_iter()
        .chain([drive_ref_check, drive_ref_read, drive_ref_handoff])
    {
        patch_u16(&mut boot, reference, drive_address)
            .expect("boot-drive reference fits in the BIOS sector");
    }
    patch_u16(&mut boot, dap_ref, dap_address)
        .expect("DAP reference fits in the BIOS sector");

    for displacement in error_branches {
        patch_rel8(&mut boot, displacement, error_label)
            .expect("BIOS error branch fits inside the boot sector");
    }

    assert!(boot.len() <= SECTOR_SIZE - 2, "BIOS boot sector exceeds 510 bytes");
    boot.resize(SECTOR_SIZE - 2, 0);
    boot.extend_from_slice(&BOOT_SIGNATURE);
    boot
}

/// Draw a small "B32OK" confirmation directly into the Mode 13h framebuffer.
/// This code is emitted for 32-bit protected mode; no BIOS video call is used.
fn append_vga_confirmation(code: &mut Vec<u8>) {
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
                code.push(0x0F); // White palette index
            }
        }
    }
}

/// Construct a real-mode Stage-2 loader and its flat 32-bit protected-mode entry.
/// The BIOS loads Stage 2 into 0x10000. Stage 2 reads at least 98 payload sectors
/// into 0x20000, with a maximum of 127 sectors per EDD request. It then enables
/// A20, loads a flat GDT, enables CR0.PE and transfers to 32-bit code. In protected
/// mode it copies exactly payload_len bytes to 0x100000, draws B32OK in VRAM,
/// and jumps to the kernel.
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
        0xBC, 0xFE, 0xFF,             // MOV SP, FFFEh
        0x88, 0x16, 0x00, 0x00,       // MOV [boot_drive], DL
    ];
    let drive_store_ref = code.len() - 2;

    // The EDD loop reads at most 127 sectors per request. Each buffer segment
    // increment advances by count * 512 bytes while keeping the offset at zero.
    let load_loop = code.len();
    code.extend_from_slice(&[0xA1, 0x00, 0x00]); // MOV AX, [remaining_sectors]
    let remaining_read_ref = code.len() - 2;
    code.extend_from_slice(&[
        0x3D, 0x7F, 0x00,             // CMP AX, 127
        0x76, 0x00,                   // JBE count_ready
    ]);
    let count_ready_branch = code.len() - 1;
    code.extend_from_slice(&[0xB8, 0x7F, 0x00]); // MOV AX, 127

    let count_ready = code.len();
    // EDD transfers must not cross a 64 KiB physical boundary on legacy BIOSes.
    // When the current segment is ...:0xFE0, only one 512-byte sector remains
    // before the next aligned 64 KiB boundary. Read that sector, then continue.
    code.extend_from_slice(&[0x8B, 0x1E, 0x00, 0x00]); // MOV BX, [DAP.buffer_segment]
    let buffer_segment_ref = code.len() - 2;
    code.extend_from_slice(&[0x81, 0xE3, 0xFF, 0x0F]); // AND BX, 0x0FFF
    code.extend_from_slice(&[0x81, 0xFB, 0xE0, 0x0F]); // CMP BX, 0x0FE0
    code.extend_from_slice(&[0x75, 0x00]); // JNE transfer_count_ready
    let no_boundary_fragment_branch = code.len() - 1;
    code.extend_from_slice(&[0x83, 0xF8, 0x01]); // CMP AX, 1
    code.extend_from_slice(&[0x76, 0x00]); // JBE transfer_count_ready
    let one_sector_already_branch = code.len() - 1;
    code.extend_from_slice(&[0xB8, 0x01, 0x00]); // MOV AX, 1

    let transfer_count_ready = code.len();
    code.extend_from_slice(&[0xA3, 0x00, 0x00]); // MOV [DAP.count], AX
    let dap_count_write_ref = code.len() - 2;
    code.extend_from_slice(&[0xBE, 0x00, 0x00]); // MOV SI, DAP
    let dap_pointer_ref = code.len() - 2;
    code.extend_from_slice(&[0x8A, 0x16, 0x00, 0x00]); // MOV DL, [boot_drive]
    let drive_read_ref = code.len() - 2;
    code.extend_from_slice(&[0xB4, 0x42, 0xCD, 0x13]); // INT 13h/AH=42h
    code.extend_from_slice(&[0x72, 0x00]); // JC disk_error
    let disk_error_branch = code.len() - 1;

    code.extend_from_slice(&[0xB8, 0x00, 0x10, 0x8E, 0xD8]); // Restore DS=1000h
    code.extend_from_slice(&[0xA1, 0x00, 0x00]); // MOV AX, [DAP.count]
    let dap_count_read_ref = code.len() - 2;
    code.extend_from_slice(&[0x29, 0x06, 0x00, 0x00]); // SUB [remaining], AX
    let remaining_sub_ref = code.len() - 2;
    code.extend_from_slice(&[0x01, 0x06, 0x00, 0x00]); // ADD [DAP.LBA.low], AX
    let lba_update_ref = code.len() - 2;
    code.extend_from_slice(&[0xC1, 0xE0, 0x05]); // SHL AX, 5 (paragraphs per sector)
    code.extend_from_slice(&[0x01, 0x06, 0x00, 0x00]); // ADD [DAP.buffer_segment], AX
    let segment_update_ref = code.len() - 2;
    code.extend_from_slice(&[0x83, 0x3E, 0x00, 0x00, 0x00]); // CMP word [remaining], 0
    let remaining_compare_ref = code.len() - 3;
    code.extend_from_slice(&[0x75, 0x00]); // JNE load_loop
    let load_loop_branch = code.len() - 1;
    code.extend_from_slice(&[0xEB, 0x00]); // JMP load_done
    let load_done_branch = code.len() - 1;

    let disk_error = code.len();
    code.extend_from_slice(&[
        0xB4, 0x0E, 0xB0, b'E', 0x31, 0xDB, 0xCD, 0x10,
        0xFA, 0xF4, 0xEB, 0xFD,
    ]);

    let load_done = code.len();
    // BIOS sets Mode 13h while still in real mode. Protected-mode code below
    // writes pixels directly at 0xA0000 without invoking any BIOS service.
    code.extend_from_slice(&[0xB8, 0x13, 0x00, 0xCD, 0x10]);
    code.extend_from_slice(&[0xB8, 0x00, 0x10, 0x8E, 0xD8]); // Restore DS=1000h

    // Enable A20 using the fast gate at port 92h.
    code.extend_from_slice(&[0xE4, 0x92, 0x0C, 0x02, 0x24, 0xFE, 0xE6, 0x92]);

    // LGDT [gdtr], then set CR0.PE and far-jump to a 32-bit code descriptor.
    code.extend_from_slice(&[0x66, 0x0F, 0x01, 0x16, 0x00, 0x00]);
    let gdtr_operand = code.len() - 2;
    code.extend_from_slice(&[0x0F, 0x20, 0xC0]); // MOV EAX, CR0
    code.extend_from_slice(&[0x66, 0x83, 0xC8, 0x01]); // OR EAX, 1
    code.extend_from_slice(&[0x0F, 0x22, 0xC0]); // MOV CR0, EAX
    code.extend_from_slice(&[0x66, 0xEA, 0, 0, 0, 0, 0x08, 0x00]);
    let protected_jump_operand = code.len() - 6;

    let protected_entry = code.len();
    code.extend_from_slice(&[
        0x66, 0xB8, 0x10, 0x00,       // MOV AX, 10h
        0x8E, 0xD8,                   // MOV DS, AX
        0x8E, 0xC0,                   // MOV ES, AX
        0x8E, 0xE0,                   // MOV FS, AX
        0x8E, 0xE8,                   // MOV GS, AX
        0x8E, 0xD0,                   // MOV SS, AX
        0xBC, 0x00, 0xF0, 0x09, 0x00, // MOV ESP, 9F000h
        0xBE, 0x00, 0x00, 0x02, 0x00, // MOV ESI, 20000h
        0xBF, 0x00, 0x00, 0x10, 0x00, // MOV EDI, 100000h
        0xB9, 0, 0, 0, 0,             // MOV ECX, payload_len
        0xFC,                         // CLD
        0xF3, 0xA4,                   // REP MOVSB
    ]);
    let payload_length_operand = code.len() - 7;

    append_vga_confirmation(&mut code);
    code.extend_from_slice(&[
        0xB8, 0x00, 0x00, 0x10, 0x00, // MOV EAX, 100000h
        0xFF, 0xE0,                   // JMP EAX
    ]);

    // Flat GDT: null, 4 GiB code segment, 4 GiB data segment.
    while code.len() % 8 != 0 {
        code.push(0);
    }
    let gdt_offset = code.len();
    code.extend_from_slice(&[0; 8]);
    code.extend_from_slice(&[
        0xFF, 0xFF, 0x00, 0x00, 0x00, 0x9A, 0xCF, 0x00,
        0xFF, 0xFF, 0x00, 0x00, 0x00, 0x92, 0xCF, 0x00,
    ]);
    let gdtr_offset = code.len();
    code.extend_from_slice(&23u16.to_le_bytes());
    code.extend_from_slice(&(STAGE2_LOAD_ADDRESS + gdt_offset as u32).to_le_bytes());

    // EDD Disk Address Packet: initially points to sector 3 and physical 0x20000.
    while code.len() % 4 != 0 {
        code.push(0);
    }
    let dap_offset = code.len();
    code.extend_from_slice(&[
        0x10, 0x00,
        MAX_BIOS_TRANSFER_SECTORS as u8, 0x00,
        0x00, 0x00,
        0x00, 0x20,
        BOOT_PAYLOAD_LBA as u8, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00,
    ]);
    let remaining_offset = code.len();
    code.extend_from_slice(&(sectors_to_read as u16).to_le_bytes());
    let drive_offset = code.len();
    code.push(0);

    // Bind all real-mode operands to the generated local offsets, not magic indices.
    for reference in [drive_store_ref, drive_read_ref] {
        patch_u16(&mut code, reference, drive_offset)?;
    }
    for reference in [remaining_read_ref, remaining_sub_ref, remaining_compare_ref] {
        patch_u16(&mut code, reference, remaining_offset)?;
    }
    patch_u16(&mut code, dap_count_write_ref, dap_offset + 2)?;
    patch_u16(&mut code, dap_count_read_ref, dap_offset + 2)?;
    patch_u16(&mut code, dap_pointer_ref, dap_offset)?;
    patch_u16(&mut code, buffer_segment_ref, dap_offset + 6)?;
    patch_u16(&mut code, lba_update_ref, dap_offset + 8)?;
    patch_u16(&mut code, segment_update_ref, dap_offset + 6)?;
    patch_u16(&mut code, gdtr_operand, gdtr_offset)?;
    code[protected_jump_operand..protected_jump_operand + 4]
        .copy_from_slice(&(STAGE2_LOAD_ADDRESS + protected_entry as u32).to_le_bytes());
    code[payload_length_operand..payload_length_operand + 4]
        .copy_from_slice(&(payload_len as u32).to_le_bytes());

    patch_rel8(&mut code, count_ready_branch, count_ready)?;
    patch_rel8(&mut code, no_boundary_fragment_branch, transfer_count_ready)?;
    patch_rel8(&mut code, one_sector_already_branch, transfer_count_ready)?;
    patch_rel8(&mut code, disk_error_branch, disk_error)?;
    patch_rel8(&mut code, load_loop_branch, load_loop)?;
    patch_rel8(&mut code, load_done_branch, load_done)?;

    if code.len() > STAGE2_SECTOR_COUNT * SECTOR_SIZE {
        return Err(format!(
            "شيفرة Stage 2 بلغت {} بايت وتتجاوز مساحة المرحلة ({}) بايت.",
            code.len(),
            STAGE2_SECTOR_COUNT * SECTOR_SIZE
        ));
    }
    Ok(code)
}

fn write_idt_gate(idt: &mut [u8], vector: usize, handler: u32) {
    let offset = vector * 8;
    let gate = &mut idt[offset..offset + 8];
    gate[..2].copy_from_slice(&(handler as u16).to_le_bytes());
    gate[2..4].copy_from_slice(&8u16.to_le_bytes());
    gate[5] = 0x8E;
    gate[6..8].copy_from_slice(&((handler >> 16) as u16).to_le_bytes());
}

const STAGE1_TEXT: &str = "سيادة";
const TEXT_RIGHT_EDGE_X: u32 = SCREEN_WIDTH as u32 - 8;
const STAGE1_TEXT_TOP_Y: u32 = 40;
const TEXT_GLYPH_WIDTH: u32 = 8;
const TEXT_GLYPH_HEIGHT: u32 = 16;
const TEXT_ROW_PADDING: u32 = SCREEN_WIDTH as u32 - TEXT_GLYPH_WIDTH;

#[cfg(all(test, feature = "unit-tests"))]
fn glyph_pixel_writes(bitmap: &[u8; 16], x: u32, y: u32) -> Result<Vec<(u32, u8)>, String> {
    if x > SCREEN_WIDTH as u32 - 8 || y > SCREEN_HEIGHT as u32 - 16 {
        return Err("موضع محرف Stage 1 يتجاوز إطار VGA Mode 13h.".to_owned());
    }

    let mut writes = Vec::with_capacity(16 * 8);
    for (row, bits) in bitmap.iter().copied().enumerate() {
        for column in 0..8u32 {
            let pixel = if bits & (0x80 >> column) != 0 {
                0x0F
            } else {
                0x00
            };
            let address = FRAMEBUFFER_ADDRESS + (y + row as u32) * SCREEN_WIDTH as u32 + x + column;
            writes.push((address, pixel));
        }
    }
    Ok(writes)
}

#[cfg(all(test, feature = "unit-tests"))]
fn append_glyph_pixels(
    code: &mut Vec<u8>,
    bitmap: &[u8; 16],
    x: u32,
    y: u32,
) -> Result<(), String> {
    for (address, pixel) in glyph_pixel_writes(bitmap, x, y)? {
        code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [absolute], imm8
        code.extend_from_slice(&address.to_le_bytes());
        code.push(pixel);
    }
    Ok(())
}

#[cfg(all(test, feature = "unit-tests"))]
fn simulate_glyph_draw_loop(
    bitmap: &[u8; 16],
    x: u32,
    y: u32,
    row_padding: u32,
) -> Vec<(u32, u8)> {
    let mut edi = FRAMEBUFFER_ADDRESS + y * SCREEN_WIDTH as u32 + x;
    let mut writes = Vec::with_capacity(16 * 8);

    for bits in bitmap {
        let mut ebx = 0x80;
        while ebx != 0 {
            writes.push((edi, if bits & ebx != 0 { 0x0F } else { 0x00 }));
            edi += 1;
            ebx >>= 1;
        }
        edi += row_padding;
    }

    writes
}

#[cfg(all(test, feature = "unit-tests"))]
fn layout_text_positions(text: &str) -> Vec<Option<(u32, u32)>> {
    let mut x = TEXT_RIGHT_EDGE_X as i64;
    let mut y = STAGE1_TEXT_TOP_Y;
    let mut positions = Vec::with_capacity(text.chars().count());

    for character in text.chars() {
        match character {
            '\n' => {
                x = TEXT_RIGHT_EDGE_X as i64;
                y = y.saturating_add(TEXT_GLYPH_HEIGHT);
                positions.push(None);
                continue;
            }
            '\r' => {
                x = TEXT_RIGHT_EDGE_X as i64;
                positions.push(None);
                continue;
            }
            _ => {}
        }

        if x < 0 {
            x = TEXT_RIGHT_EDGE_X as i64;
            y = y.saturating_add(TEXT_GLYPH_HEIGHT);
        }
        let position = (y <= SCREEN_HEIGHT as u32 - TEXT_GLYPH_HEIGHT)
            .then_some((x as u32, y));
        positions.push(position);
        x -= TEXT_GLYPH_WIDTH as i64;
    }

    positions
}

fn append_stage1_text_handler(
    code: &mut Vec<u8>,
    runtime_state: u32,
) -> Result<(usize, Vec<[u8; 16]>, Vec<usize>), String> {
    let handler_offset = code.len();
    code.push(0x60); // PUSHAD
    code.extend_from_slice(&[0x88, 0xD0]); // MOV AL, DL
    code.extend_from_slice(&[0x80, 0x3D]); // CMP byte [utf8_pending], 0
    code.extend_from_slice(&(runtime_state + 1).to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE continuation
    let continuation_branch = code.len() - 4;
    code.extend_from_slice(&[0xF6, 0xC0, 0x80]); // TEST AL, 80h
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNZ UTF-8 lead
    let lead_branch = code.len() - 4;
    code.extend_from_slice(&[0x0F, 0xB6, 0xC0]); // MOVZX EAX, AL
    code.push(0xE9); // JMP decoded code point
    let ascii_dispatch_branch = code.len();
    code.extend_from_slice(&[0; 4]);

    let lead_offset = code.len();
    patch_rel32(code, lead_branch, lead_offset)?;
    code.push(0xA2); // MOV [utf8_lead], AL
    code.extend_from_slice(&(runtime_state + 2).to_le_bytes());
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [utf8_pending], 1
    code.extend_from_slice(&(runtime_state + 1).to_le_bytes());
    code.push(1);
    code.extend_from_slice(&[0x61, 0xCF]); // POPAD; IRETD

    let continuation_offset = code.len();
    patch_rel32(code, continuation_branch, continuation_offset)?;
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [utf8_pending], 0
    code.extend_from_slice(&(runtime_state + 1).to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x0F, 0xB6, 0x05]); // MOVZX EAX, byte [utf8_lead]
    code.extend_from_slice(&(runtime_state + 2).to_le_bytes());
    code.extend_from_slice(&[0x83, 0xE0, 0x1F, 0xC1, 0xE0, 0x06]); // UTF-8 lead bits.
    code.extend_from_slice(&[0x0F, 0xB6, 0xDA, 0x83, 0xE3, 0x3F, 0x09, 0xD8]); // Add continuation bits.

    let dispatch_offset = code.len();
    patch_rel32(code, ascii_dispatch_branch, dispatch_offset)?;
    let mut handler_exit_branches = Vec::new();

    code.push(0x3D); // CMP EAX, newline
    code.extend_from_slice(&10u32.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE carriage return
    let newline_branch = code.len() - 4;
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [cursor_x], right edge
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.extend_from_slice(&TEXT_RIGHT_EDGE_X.to_le_bytes());
    code.extend_from_slice(&[0x83, 0x05]); // ADD dword [cursor_y], glyph height
    code.extend_from_slice(&(runtime_state + 8).to_le_bytes());
    code.push(TEXT_GLYPH_HEIGHT as u8);
    code.push(0xE9); // JMP handler exit
    handler_exit_branches.push(code.len());
    code.extend_from_slice(&[0; 4]);

    let carriage_return_offset = code.len();
    patch_rel32(code, newline_branch, carriage_return_offset)?;
    code.push(0x3D); // CMP EAX, carriage return
    code.extend_from_slice(&13u32.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE space
    let carriage_return_branch = code.len() - 4;
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [cursor_x], right edge
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.extend_from_slice(&TEXT_RIGHT_EDGE_X.to_le_bytes());
    code.push(0xE9); // JMP handler exit
    handler_exit_branches.push(code.len());
    code.extend_from_slice(&[0; 4]);

    let space_offset = code.len();
    patch_rel32(code, carriage_return_branch, space_offset)?;
    code.push(0x3D); // CMP EAX, space
    code.extend_from_slice(&32u32.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE glyph dispatch
    let space_branch = code.len() - 4;
    code.extend_from_slice(&[0x83, 0x2D]); // SUB dword [cursor_x], glyph width
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.push(TEXT_GLYPH_WIDTH as u8);
    code.push(0xE9); // JMP handler exit
    handler_exit_branches.push(code.len());
    code.extend_from_slice(&[0; 4]);

    let glyph_dispatch_offset = code.len();
    patch_rel32(code, space_branch, glyph_dispatch_offset)?;

    let mut glyphs = Vec::new();
    for (character, glyph) in STAGE1_TEXT.chars().zip(super::font::shape_text(STAGE1_TEXT)) {
        glyphs.push((character as u32, glyph.bitmap));
    }
    for character in super::font::ARABIC_LETTERS {
        if !STAGE1_TEXT.contains(character) {
            glyphs.push((
                character as u32,
                super::font::glyph_forms(character).isolated,
            ));
        }
    }
    for character in ['أ', 'إ', 'آ', 'ؤ', 'ئ', 'ى'] {
        glyphs.push((
            character as u32,
            super::font::glyph_forms(character).isolated,
        ));
    }

    let mut glyph_jumps = Vec::with_capacity(glyphs.len());
    let mut bitmap_address_operands = Vec::with_capacity(glyphs.len());
    let mut bitmaps = Vec::with_capacity(glyphs.len());
    for (codepoint, bitmap) in glyphs {
        code.push(0x3D); // CMP EAX, code point
        code.extend_from_slice(&codepoint.to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE next mapping
        let next_mapping_branch = code.len() - 4;
        code.push(0xBE); // MOV ESI, glyph bitmap
        bitmap_address_operands.push(code.len());
        code.extend_from_slice(&[0; 4]);
        code.push(0xE9); // JMP draw_glyph
        glyph_jumps.push(code.len());
        code.extend_from_slice(&[0; 4]);
        bitmaps.push(bitmap);
        let next_mapping_offset = code.len();
        patch_rel32(code, next_mapping_branch, next_mapping_offset)?;
    }

    code.extend_from_slice(&[0x83, 0x2D]); // Unsupported character: advance cursor.
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.push(TEXT_GLYPH_WIDTH as u8);
    code.push(0xE9); // JMP handler exit
    handler_exit_branches.push(code.len());
    code.extend_from_slice(&[0; 4]);

    let draw_glyph_offset = code.len();
    code.extend_from_slice(&[0x81, 0x3D]); // CMP dword [cursor_x], right edge
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.extend_from_slice(&TEXT_RIGHT_EDGE_X.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x86, 0, 0, 0, 0]); // JBE coordinates_valid
    let wrap_branch = code.len() - 4;
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [cursor_x], right edge
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.extend_from_slice(&TEXT_RIGHT_EDGE_X.to_le_bytes());
    code.extend_from_slice(&[0x83, 0x05]); // ADD dword [cursor_y], glyph height
    code.extend_from_slice(&(runtime_state + 8).to_le_bytes());
    code.push(TEXT_GLYPH_HEIGHT as u8);
    let coordinates_valid = code.len();
    patch_rel32(code, wrap_branch, coordinates_valid)?;

    code.extend_from_slice(&[0x81, 0x3D]); // CMP dword [cursor_y], last valid top row
    code.extend_from_slice(&(runtime_state + 8).to_le_bytes());
    code.extend_from_slice(&((SCREEN_HEIGHT as u32) - TEXT_GLYPH_HEIGHT).to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x87, 0, 0, 0, 0]); // JA skip_drawing
    let vertical_limit_branch = code.len() - 4;

    code.push(0xA1); // MOV EAX, [cursor_y]
    code.extend_from_slice(&(runtime_state + 8).to_le_bytes());
    code.extend_from_slice(&[0x69, 0xC0, 0x40, 0x01, 0x00, 0x00]); // IMUL EAX, EAX, 320
    code.extend_from_slice(&[0x8B, 0x1D]); // MOV EBX, [cursor_x]
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.extend_from_slice(&[0x01, 0xD8]); // ADD EAX, EBX
    code.extend_from_slice(&[0x05, 0x00, 0x00, 0x0A, 0x00]); // ADD EAX, A0000h
    code.extend_from_slice(&[0x89, 0xC7]); // MOV EDI, EAX
    code.extend_from_slice(&[0xB9, 0x10, 0x00, 0x00, 0x00]); // MOV ECX, 16 rows

    let row_loop = code.len();
    code.extend_from_slice(&[0x0F, 0xB6, 0x16]); // MOVZX EDX, byte [ESI]
    code.extend_from_slice(&[0xBB, 0x80, 0x00, 0x00, 0x00]); // MOV EBX, 80h
    let bit_loop = code.len();
    code.extend_from_slice(&[
        0x85, 0xDA,       // TEST EDX, EBX
        0x74, 0x05,       // JZ background pixel
        0xC6, 0x07, 0x0F, // MOV byte [EDI], white
        0xEB, 0x03,       // JMP next pixel
        0xC6, 0x07, 0x00, // MOV byte [EDI], black
        0x47,             // INC EDI
        0xD1, 0xEB,       // SHR EBX, 1
        0x75, 0x00,       // JNZ bit loop
    ]);
    let bit_loop_branch = code.len() - 1;
    code.extend_from_slice(&[
        0x81, 0xC7, // ADD EDI, screen width minus glyph width
    ]);
    code.extend_from_slice(&TEXT_ROW_PADDING.to_le_bytes());
    code.extend_from_slice(&[0x46, 0xE2, 0x00]); // INC ESI; LOOP row loop
    let row_loop_branch = code.len() - 1;

    let skip_drawing = code.len();
    code.extend_from_slice(&[0x83, 0x2D]); // SUB dword [cursor_x], glyph width
    code.extend_from_slice(&(runtime_state + 4).to_le_bytes());
    code.push(TEXT_GLYPH_WIDTH as u8);
    code.push(0xE9); // JMP handler exit
    handler_exit_branches.push(code.len());
    code.extend_from_slice(&[0; 4]);
    patch_rel32(code, vertical_limit_branch, skip_drawing)?;

    let handler_exit = code.len();
    code.extend_from_slice(&[0x61, 0xCF]); // POPAD; IRETD
    for branch in handler_exit_branches {
        patch_rel32(code, branch, handler_exit)?;
    }
    for jump in glyph_jumps {
        patch_rel32(code, jump, draw_glyph_offset)?;
    }
    let bit_displacement = i8::try_from(bit_loop as isize - (bit_loop_branch + 1) as isize)
        .map_err(|_| "حلقة رسم البكسل تتجاوز مجال rel8.".to_owned())?;
    code[bit_loop_branch] = bit_displacement as u8;
    let row_displacement = i8::try_from(row_loop as isize - (row_loop_branch + 1) as isize)
        .map_err(|_| "حلقة رسم السطر تتجاوز مجال rel8.".to_owned())?;
    code[row_loop_branch] = row_displacement as u8;

    Ok((handler_offset, bitmaps, bitmap_address_operands))
}

/// First byte is the boot phase: 0 compiling, 1 running, 2 completed, 3 rejected.
pub const STAGE1_RUNTIME_STATE: u32 = 0x0018_0000;
/// Above the compiler tables, below the variable slots at 0x1F0000.
pub const STAGE1_EXECUTION_BASE: u32 = 0x001B_0000;
const _: () = assert!(
    STAGE1_EXECUTION_BASE as usize + super::emulator::STAGE1_MAX_OUTPUT_SIZE <= 0x1F0000
);

fn build_stage1_boot_payload(source: &[u8]) -> Result<Vec<u8>, String> {
    use super::emulator::{
        STAGE1_MAX_SOURCE_SIZE, STAGE1_OUTPUT_BASE, STAGE1_OUTPUT_LIMIT, STAGE1_RESULT_BASE,
        STAGE1_RESULT_MAGIC, STAGE1_RESULT_STATUS_SUCCESS, STAGE1_SOURCE_BASE,
    };
    const SOURCE_BASE: u32 = STAGE1_SOURCE_BASE as u32;
    const OUTPUT_BASE: u32 = STAGE1_OUTPUT_BASE as u32;
    const RESULT: u32 = STAGE1_RESULT_BASE as u32;
    const RUNTIME_STATE: u32 = STAGE1_RUNTIME_STATE;
    const IDT_LIMIT: usize = 256 * 8 - 1;
    const MAX_SOURCE_SIZE: usize = STAGE1_MAX_SOURCE_SIZE;

    if source.is_empty() || source.len() > MAX_SOURCE_SIZE {
        return Err(format!(
            "حجم مصدر Stage 1 يجب أن يكون بين 1 و{MAX_SOURCE_SIZE} بايت."
        ));
    }
    if source.contains(&0) {
        return Err("مصدر Stage 1 لا يمكن أن يحتوي على محرف NUL.".to_owned());
    }

    let compiler_seed = include_bytes!("../bin/bootstrap_compiler.bin");
    // Stage 2's temporary stack at 0x9F000 overlaps the guest output window.
    let mut code = vec![0xFA, 0xBC]; // CLI; MOV ESP, top of guest RAM
    code.extend_from_slice(&((super::emulator::RAM_SIZE - 16) as u32).to_le_bytes());

    code.extend_from_slice(&[0x0F, 0x01, 0x1D]); // LIDT [idtr]
    let idtr_address_operand = code.len();
    code.extend_from_slice(&[0; 4]);

    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [phase], 0
    code.extend_from_slice(&RUNTIME_STATE.to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [utf8_pending], 0
    code.extend_from_slice(&(RUNTIME_STATE + 1).to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [cursor_x], right edge
    code.extend_from_slice(&(RUNTIME_STATE + 4).to_le_bytes());
    code.extend_from_slice(&TEXT_RIGHT_EDGE_X.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [cursor_y], top
    code.extend_from_slice(&(RUNTIME_STATE + 8).to_le_bytes());
    code.extend_from_slice(&STAGE1_TEXT_TOP_Y.to_le_bytes());

    code.push(0xBE); // MOV ESI, source
    let source_address_operand = code.len();
    code.extend_from_slice(&[0; 4]);
    code.push(0xBF); // MOV EDI, SOURCE_BASE
    code.extend_from_slice(&SOURCE_BASE.to_le_bytes());
    code.push(0xB9); // MOV ECX, source length
    code.extend_from_slice(&(source.len() as u32).to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xA4]); // CLD; REP MOVSB
    code.extend_from_slice(&[0xC6, 0x07, 0x00]); // NUL terminate source
    code.push(0xB8); // MOV EAX, compiler seed
    let compiler_address_operand = code.len();
    code.extend_from_slice(&[0; 4]);
    code.extend_from_slice(&[0xFF, 0xE0]); // JMP EAX

    let int20_handler_offset = code.len();
    code.extend_from_slice(&[0x80, 0x3D]); // CMP byte [phase], 0
    code.extend_from_slice(&RUNTIME_STATE.to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE completed
    let completed_branch = code.len() - 4;
    let mut reject_branches = Vec::new();

    // The first INT 20h may also mean a compilation error. Validate the
    // result before executing any bytes in the output window.
    for (address, expected) in [
        (RESULT, STAGE1_RESULT_MAGIC),
        (RESULT + 4, STAGE1_RESULT_STATUS_SUCCESS),
        (RESULT + 12, u32::MAX),
        (RESULT + 16, 0),
    ] {
        code.extend_from_slice(&[0x81, 0x3D]); // CMP dword [address], expected
        code.extend_from_slice(&address.to_le_bytes());
        code.extend_from_slice(&expected.to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE reject
        reject_branches.push(code.len() - 4);
    }
    for (limit, branch) in [(OUTPUT_BASE, 0x82), (STAGE1_OUTPUT_LIMIT as u32 - 2, 0x87)] {
        code.extend_from_slice(&[0x81, 0xFF]); // CMP EDI, limit
        code.extend_from_slice(&limit.to_le_bytes());
        code.extend_from_slice(&[0x0F, branch, 0, 0, 0, 0]); // JB / JA reject
        reject_branches.push(code.len() - 4);
    }
    code.extend_from_slice(&[0x89, 0xF8, 0x2D]); // MOV EAX, EDI; SUB EAX, OUTPUT_BASE - 2
    code.extend_from_slice(&(OUTPUT_BASE - 2).to_le_bytes());
    code.extend_from_slice(&[0x3B, 0x05]); // CMP EAX, [length]
    code.extend_from_slice(&(RESULT + 8).to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    reject_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x66, 0x81, 0x3F, 0xCD, 0x20]); // CMP word [EDI], 20CDh
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    reject_branches.push(code.len() - 4);
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [phase], 1
    code.extend_from_slice(&RUNTIME_STATE.to_le_bytes());
    code.push(1);
    code.extend_from_slice(&[0x83, 0xC4, 0x0C]); // Discard the INT frame.
    // A generated compiler writes into OUTPUT_BASE itself. Never run it
    // in place: even a matching build uses overlapping dword stores.
    code.extend_from_slice(&[0x89, 0xC1, 0xBE]); // MOV ECX, EAX (checked length); MOV ESI, source
    code.extend_from_slice(&OUTPUT_BASE.to_le_bytes());
    code.push(0xBF); // MOV EDI, destination
    code.extend_from_slice(&STAGE1_EXECUTION_BASE.to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xA4]); // CLD; REP MOVSB
    // Clear the previous stream so a failed rebuild cannot look identical.
    code.extend_from_slice(&[0x89, 0xC1, 0x31, 0xC0, 0xBF]); // MOV ECX,EAX; XOR EAX,EAX; MOV EDI,base
    code.extend_from_slice(&OUTPUT_BASE.to_le_bytes());
    code.extend_from_slice(&[0xF3, 0xAA, 0xB8]); // REP STOSB; MOV EAX, entry
    code.extend_from_slice(&STAGE1_EXECUTION_BASE.to_le_bytes());
    code.extend_from_slice(&[0xFF, 0xE0]); // JMP EAX
    let rejected_offset = code.len();
    for branch in reject_branches {
        patch_rel32(&mut code, branch, rejected_offset)?;
    }
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [phase], 3
    code.extend_from_slice(&RUNTIME_STATE.to_le_bytes());
    code.extend_from_slice(&[3, 0xEB, 0]); // JMP halt
    let halt_branch = code.len() - 1;
    let completed_offset = code.len();
    patch_rel32(&mut code, completed_branch, completed_offset)?;
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [phase], 2
    code.extend_from_slice(&RUNTIME_STATE.to_le_bytes());
    code.push(2);
    let halt_offset = code.len();
    code.extend_from_slice(&[0x83, 0xC4, 0x0C, 0xFA, 0xF4, 0xEB, 0xFD]); // HLT forever.
    patch_rel8(&mut code, halt_branch, halt_offset)?;

    let (int30_handler_offset, glyph_bitmaps, glyph_address_operands) =
        append_stage1_text_handler(&mut code, RUNTIME_STATE)?;

    let mut idt = vec![0; IDT_LIMIT + 1];
    write_idt_gate(
        &mut idt,
        0x20,
        PAYLOAD_LOAD_ADDRESS + int20_handler_offset as u32,
    );
    write_idt_gate(
        &mut idt,
        0x30,
        PAYLOAD_LOAD_ADDRESS + int30_handler_offset as u32,
    );
    let mut payload = code;
    for (index, bitmap) in glyph_bitmaps.into_iter().enumerate() {
        let bitmap_offset = payload.len();
        payload.extend_from_slice(&bitmap);
        let address_operand = glyph_address_operands[index];
        payload[address_operand..address_operand + 4]
            .copy_from_slice(&(PAYLOAD_LOAD_ADDRESS + bitmap_offset as u32).to_le_bytes());
    }
    let idt_offset = payload.len();
    payload.extend_from_slice(&idt);
    let idtr_offset = payload.len();
    payload.extend_from_slice(&(IDT_LIMIT as u16).to_le_bytes());
    payload.extend_from_slice(&(PAYLOAD_LOAD_ADDRESS + idt_offset as u32).to_le_bytes());
    let compiler_offset = payload.len();
    payload.extend_from_slice(compiler_seed);
    let source_offset = payload.len();
    payload.extend_from_slice(source);

    payload[idtr_address_operand..idtr_address_operand + 4]
        .copy_from_slice(&(PAYLOAD_LOAD_ADDRESS + idtr_offset as u32).to_le_bytes());
    payload[source_address_operand..source_address_operand + 4]
        .copy_from_slice(&(PAYLOAD_LOAD_ADDRESS + source_offset as u32).to_le_bytes());
    payload[compiler_address_operand..compiler_address_operand + 4]
        .copy_from_slice(&(PAYLOAD_LOAD_ADDRESS + compiler_offset as u32).to_le_bytes());

    if payload.len() > MAX_BOOT_PAYLOAD_SIZE {
        return Err(format!(
            "حمولة مترجم الضيف {} بايت تتجاوز الحد {} بايت.",
            payload.len(),
            MAX_BOOT_PAYLOAD_SIZE,
        ));
    }
    Ok(payload)
}

/// Build a boot image that executes the embedded guest compiler on source bytes.
pub fn build_stage1_bootable_image(source: &[u8]) -> Result<Vec<u8>, String> {
    let payload = build_stage1_boot_payload(source)?;
    Ok(build_bootable_image(payload))
}

/// Build a raw 10 MiB IDE image: BIOS sector, two Stage-2 sectors, then kernel.
pub fn build_bootable_image(code_bytes: Vec<u8>) -> Vec<u8> {
    assert!(!code_bytes.is_empty(), "Kernel payload must not be empty.");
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
    let payload_offset = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
    image[stage2_offset..stage2_offset + stage2.len()].copy_from_slice(&stage2);
    image[payload_offset..payload_offset + code_bytes.len()].copy_from_slice(&code_bytes);
    image
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        append_glyph_pixels, build_boot_sector, build_bootable_image, build_hello_world_kernel,
        build_stage1_boot_payload, build_stage1_bootable_image, build_stage2_loader,
        glyph_pixel_writes, layout_text_positions, BIOS_STAGING_ADDRESS, BIOS_STAGING_END,
        BIOS_TOTAL_BOOT_SECTORS, BOOT_PAYLOAD_LBA, BOOT_SIGNATURE, DISK_IMAGE_SIZE,
        FRAMEBUFFER_ADDRESS, MAX_BIOS_TRANSFER_SECTORS, MAX_BOOT_PAYLOAD_SIZE,
        MIN_PAYLOAD_SECTORS, PAYLOAD_LOAD_ADDRESS, SCREEN_HEIGHT, SCREEN_WIDTH, SECTOR_SIZE,
        STAGE2_LBA, STAGE2_LOAD_ADDRESS, STAGE2_SECTOR_COUNT, STAGE1_TEXT, STAGE1_TEXT_TOP_Y,
        TEXT_GLYPH_HEIGHT, TEXT_GLYPH_WIDTH, TEXT_RIGHT_EDGE_X,
    };

    #[test]
    fn glyph_pixel_stores_use_vga_byte_addresses_and_most_significant_bit_first() {
        let mut code = Vec::new();
        append_glyph_pixels(&mut code, &[0x80; 16], 4, 7).unwrap();

        assert_eq!(code.len(), 16 * 8 * 7);
        let first_address = FRAMEBUFFER_ADDRESS + 7 * SCREEN_WIDTH as u32 + 4;
        assert_eq!(&code[..2], &[0xC6, 0x05]);
        assert_eq!(
            u32::from_le_bytes(code[2..6].try_into().unwrap()),
            first_address
        );
        assert_eq!(code[6], 0x0F);
        assert_eq!(
            u32::from_le_bytes(code[9..13].try_into().unwrap()),
            first_address + 1
        );
        assert_eq!(code[13], 0x00);

        let next_row = 8 * 7;
        assert_eq!(
            u32::from_le_bytes(code[next_row + 2..next_row + 6].try_into().unwrap()),
            first_address + SCREEN_WIDTH as u32
        );
        assert!(append_glyph_pixels(&mut Vec::new(), &[0; 16], 313, 7).is_err());
    }

    #[test]
    fn sovereign_word_writes_the_exact_rtl_framebuffer_footprint() {
        const RUNTIME_STATE: u32 = 0x0018_0000;
        let glyphs = super::super::font::shape_text(STAGE1_TEXT);
        let positions = layout_text_positions(STAGE1_TEXT);
        assert_eq!(
            &positions[..],
            &[
                Some((312, 40)),
                Some((304, 40)),
                Some((296, 40)),
                Some((288, 40)),
                Some((280, 40)),
            ]
        );
        assert_eq!(glyphs.len(), positions.len());

        let mut handler = Vec::new();
        super::append_stage1_text_handler(&mut handler, RUNTIME_STATE).unwrap();
        let row_advance_instructions: Vec<_> = handler
            .windows(2)
            .enumerate()
            .filter_map(|(index, bytes)| (bytes == [0x81, 0xC7]).then_some(index))
            .collect();
        assert_eq!(row_advance_instructions.len(), 1);
        let row_advance_instruction = row_advance_instructions[0];
        let row_padding = u32::from_le_bytes(
            handler[row_advance_instruction + 2..row_advance_instruction + 6]
                .try_into()
                .unwrap(),
        );
        assert_eq!(row_padding, 312);
        assert_eq!(
            row_padding + TEXT_GLYPH_WIDTH,
            SCREEN_WIDTH as u32,
            "the emitted instruction must advance EDI by exactly one framebuffer row"
        );
        assert_eq!(handler[row_advance_instruction + 6], 0x46); // INC ESI
        assert_eq!(handler[row_advance_instruction + 7], 0xE2); // LOOP row_loop

        let mut framebuffer = vec![0xA5; SCREEN_WIDTH * SCREEN_HEIGHT];
        let framebuffer_end =
            FRAMEBUFFER_ADDRESS + (SCREEN_WIDTH * SCREEN_HEIGHT) as u32;
        let mut written_addresses = std::collections::BTreeSet::new();
        for (glyph, position) in glyphs.iter().zip(positions.iter().copied()) {
            let (x, y) = position.unwrap();
            let simulated_writes =
                super::simulate_glyph_draw_loop(&glyph.bitmap, x, y, row_padding);
            assert_eq!(
                simulated_writes,
                glyph_pixel_writes(&glyph.bitmap, x, y).unwrap(),
                "emitted row stride diverged for {}",
                glyph.character
            );
            for (address, pixel) in simulated_writes {
                assert!((FRAMEBUFFER_ADDRESS..framebuffer_end).contains(&address));
                assert!(
                    written_addresses.insert(address),
                    "overlapping glyph write at framebuffer address {address:#x}"
                );
                framebuffer[(address - FRAMEBUFFER_ADDRESS) as usize] = pixel;
            }
        }
        assert_eq!(written_addresses.len(), glyphs.len() * 16 * 8);

        let first_glyph = &glyphs[0].bitmap;
        // x=312 is the cell origin; x=319 is its rightmost pixel.
        assert_eq!(framebuffer[40 * SCREEN_WIDTH + 312], 0x00);
        assert_eq!(framebuffer[40 * SCREEN_WIDTH + 319], 0x00);
        assert_eq!(first_glyph[7], 0x02);
        assert_eq!(framebuffer[47 * SCREEN_WIDTH + 318], 0x0F);

        for y in 0..SCREEN_HEIGHT {
            for x in 0..SCREEN_WIDTH {
                let expected = if (STAGE1_TEXT_TOP_Y..STAGE1_TEXT_TOP_Y + 16).contains(&(y as u32))
                {
                    if let Some((glyph, left)) = glyphs
                        .iter()
                        .zip(positions.iter().copied())
                        .find(|(_, position)| {
                            position.is_some_and(|(left, _)| {
                                (x as u32) >= left && (x as u32) < left + TEXT_GLYPH_WIDTH
                            })
                        })
                    {
                        let row = (y as u32 - STAGE1_TEXT_TOP_Y) as usize;
                        let column = (x as u32 - left.unwrap().0) as usize;
                        if glyph.bitmap[row] & (0x80 >> column) != 0 {
                            0x0F
                        } else {
                            0x00
                        }
                    } else {
                        0xA5
                    }
                } else {
                    0xA5
                };
                assert_eq!(
                    framebuffer[y * SCREEN_WIDTH + x],
                    expected,
                    "unexpected VGA byte at ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn long_arabic_output_wraps_and_stays_inside_the_vga_framebuffer() {
        const RUNTIME_STATE: u32 = 0x0018_0000;
        let text = "سيادة".repeat(25);
        assert!(text.chars().count() > 100);

        let positions = layout_text_positions(&text);
        assert_eq!(positions.len(), text.chars().count());
        for (index, position) in positions.iter().enumerate() {
            let line = index / (SCREEN_WIDTH / TEXT_GLYPH_WIDTH as usize);
            let column = index % (SCREEN_WIDTH / TEXT_GLYPH_WIDTH as usize);
            assert_eq!(
                *position,
                Some((
                    TEXT_RIGHT_EDGE_X - column as u32 * TEXT_GLYPH_WIDTH,
                    STAGE1_TEXT_TOP_Y + line as u32 * TEXT_GLYPH_HEIGHT,
                ))
            );
        }

        let newline_positions = layout_text_positions(&format!("{}\nي", "س".repeat(40)));
        assert_eq!(newline_positions[39], Some((0, STAGE1_TEXT_TOP_Y)));
        assert_eq!(newline_positions[40], None);
        assert_eq!(
            newline_positions[41],
            Some((TEXT_RIGHT_EDGE_X, STAGE1_TEXT_TOP_Y + TEXT_GLYPH_HEIGHT))
        );
        assert!(layout_text_positions(&format!("{}\nس", "\n".repeat(10)))[11].is_none());

        let source = format!("اطبع \"{text}\\nسيادة\"");
        let compiled = super::super::guest::compile_guest_source_with_payload(
            source.as_bytes(),
            super::super::guest::SEED,
            200_000,
        )
        .unwrap();
        assert!(compiled.windows(2).any(|bytes| bytes == [0xCD, 0x30]));

        let payload = build_stage1_boot_payload(source.as_bytes()).unwrap();
        assert!(payload.ends_with(source.as_bytes()));
        let compiler = include_bytes!("../bin/bootstrap_compiler.bin");
        let compiler_offset = payload
            .windows(compiler.len())
            .position(|window| window == compiler)
            .unwrap();
        let idt_offset = compiler_offset - (256 * 8) - 6;
        let handler_and_bitmaps = &payload[..idt_offset];

        let mut wrap_compare = vec![0x81, 0x3D];
        wrap_compare.extend_from_slice(&(RUNTIME_STATE + 4).to_le_bytes());
        wrap_compare.extend_from_slice(&TEXT_RIGHT_EDGE_X.to_le_bytes());
        assert!(handler_and_bitmaps
            .windows(wrap_compare.len())
            .any(|window| window == wrap_compare));

        let mut newline_compare = vec![0x3D];
        newline_compare.extend_from_slice(&10u32.to_le_bytes());
        assert!(handler_and_bitmaps
            .windows(newline_compare.len())
            .any(|window| window == newline_compare));

        let mut vertical_limit = vec![0x81, 0x3D];
        vertical_limit.extend_from_slice(&(RUNTIME_STATE + 8).to_le_bytes());
        vertical_limit.extend_from_slice(
            &((SCREEN_HEIGHT as u32 - TEXT_GLYPH_HEIGHT) as u32).to_le_bytes(),
        );
        assert!(handler_and_bitmaps
            .windows(vertical_limit.len())
            .any(|window| window == vertical_limit));

        for (x, y) in positions.into_iter().flatten() {
            assert!(x <= TEXT_RIGHT_EDGE_X);
            assert!(y <= SCREEN_HEIGHT as u32 - TEXT_GLYPH_HEIGHT);
            for (address, _) in
                glyph_pixel_writes(&[0xFF; 16], x, y).expect("glyph remains within the screen")
            {
                assert!(address < FRAMEBUFFER_ADDRESS + (SCREEN_WIDTH * SCREEN_HEIGHT) as u32);
            }
        }
    }

    #[test]
    fn each_sovereign_glyph_matches_its_isolated_mock_framebuffer_grid() {
        const EXPECTED: [(char, [&str; 16]); 5] = [
            (
                'س',
                [
                    "........", "........", "........", "........", "........", "........",
                    "........", ".......#", "...#.#.#", "...#.#.#", ".#.####.", ".#..#...",
                    ".#..#...", "..##....", "........", "........",
                ],
            ),
            (
                'ي',
                [
                    "........", "........", "........", "........", "........", "........",
                    "........", "........", ".....#..", ".#..#.#.", ".#..#...", ".#...#..",
                    ".#....#.", "..####..", "........", "..#.#...",
                ],
            ),
            (
                'ا',
                [
                    "........", "........", "........", "....#...", "....#...", "....#...",
                    "....#...", "....#...", "....#...", "....#...", "....#...", "........",
                    "........", "........", "........", "........",
                ],
            ),
            (
                'د',
                [
                    "........", "........", "........", "........", "........", "........",
                    "....#...", ".....#..", "......#.", ".#....#.", ".#####..", "........",
                    "........", "........", "........", "........",
                ],
            ),
            (
                'ة',
                [
                    "........", "........", "........", "........", "..#..#..", "........",
                    "...#....", "...##...", "..#..#..", "..#..#..", "..####..", "........",
                    "........", "........", "........", "........",
                ],
            ),
        ];

        for (character, expected_grid) in EXPECTED {
            let bitmap = super::super::font::glyph_forms(character).isolated;
            let mut framebuffer = vec![0xA5; SCREEN_WIDTH * 16];
            for (address, pixel) in glyph_pixel_writes(&bitmap, 0, 0).unwrap() {
                framebuffer[(address - FRAMEBUFFER_ADDRESS) as usize] = pixel;
            }

            for (row, expected_pixels) in expected_grid.iter().enumerate() {
                for (column, expected_pixel) in expected_pixels.bytes().enumerate() {
                    let expected_color = if expected_pixel == b'#' { 0x0F } else { 0x00 };
                    assert_eq!(
                        framebuffer[row * SCREEN_WIDTH + column],
                        expected_color,
                        "wrong pixel for {character} at ({column}, {row})"
                    );
                    assert_eq!(
                        bitmap[row] & (0x80 >> column) != 0,
                        expected_pixel == b'#',
                        "wrong bitmap bit for {character} at ({column}, {row})"
                    );
                }
            }
        }
    }

    #[test]
    fn stage1_image_embeds_compiler_source_and_dispatch_idt() {
        let source = include_bytes!("../../examples/sovereign.burhan");
        let compiler = include_bytes!("../bin/bootstrap_compiler.bin");
        let payload = build_stage1_boot_payload(source).unwrap();
        let compiler_offset = payload
            .windows(compiler.len())
            .position(|window| window == compiler)
            .expect("compiler seed is embedded in the Stage 1 payload");
        let source_offset = compiler_offset + compiler.len();

        assert_eq!(&payload[source_offset..], source);
        assert!(payload[..compiler_offset]
            .windows(3)
            .any(|bytes| bytes == [0x0F, 0x01, 0x1D])); // LIDT

        let idt_offset = compiler_offset - (256 * 8) - 6;
        let idt = &payload[idt_offset..idt_offset + 256 * 8];
        for vector in [0x20, 0x30] {
            let gate = &idt[vector * 8..vector * 8 + 8];
            assert_eq!(u16::from_le_bytes([gate[2], gate[3]]), 8);
            assert_eq!(gate[5], 0x8E);
        }

        let image = build_stage1_bootable_image(source).unwrap();
        let payload_start = BOOT_PAYLOAD_LBA as usize * SECTOR_SIZE;
        assert_eq!(
            &image[payload_start..payload_start + payload.len()],
            payload.as_slice()
        );
        assert_eq!(image.len(), DISK_IMAGE_SIZE);
    }

    #[test]
    fn boot_sector_uses_edd_and_loads_stage2() {
        let boot = build_boot_sector();
        assert_eq!(boot.len(), SECTOR_SIZE);
        assert_eq!(&boot[SECTOR_SIZE - 2..], &BOOT_SIGNATURE);
        assert!(boot.windows(2).any(|bytes| bytes == [0xB4, 0x41]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xB4, 0x42]));
        assert!(boot.windows(2).any(|bytes| bytes == [0xCD, 0x13]));
        assert!(boot.windows(5).any(|bytes| bytes == [0xEA, 0x00, 0x00, 0x00, 0x10]));
        assert_eq!(STAGE2_LOAD_ADDRESS, 0x10000);
        assert_eq!(STAGE2_SECTOR_COUNT, 2);
    }

    #[test]
    fn stage2_contains_a20_gdt_protected_mode_copy_and_vga_writes() {
        let stage2 = build_stage2_loader(4096).unwrap();
        assert!(stage2.windows(8).any(|bytes| bytes == [0xE4, 0x92, 0x0C, 0x02, 0x24, 0xFE, 0xE6, 0x92]));
        assert!(stage2.windows(4).any(|bytes| bytes == [0x66, 0x0F, 0x01, 0x16]));
        assert!(stage2.windows(3).any(|bytes| bytes == [0x0F, 0x20, 0xC0]));
        assert!(stage2.windows(3).any(|bytes| bytes == [0x0F, 0x22, 0xC0]));
        assert!(stage2.windows(2).any(|bytes| bytes == [0xF3, 0xA4]));
        assert!(stage2.windows(5).any(|bytes| bytes == [0xBC, 0x00, 0xF0, 0x09, 0x00]));
        assert!(stage2.windows(2).any(|bytes| bytes == [0xC6, 0x05]));
        assert_eq!(PAYLOAD_LOAD_ADDRESS, 0x100000);
    }

    #[test]
    fn image_places_stage2_and_payload_in_the_expected_sectors() {
        let kernel = build_hello_world_kernel();
        let image = build_bootable_image(kernel.clone());
        let stage2_offset = STAGE2_LBA as usize * SECTOR_SIZE;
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
    fn stage2_reads_at_least_one_hundred_disk_sectors_and_scales_to_staging_limit() {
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
