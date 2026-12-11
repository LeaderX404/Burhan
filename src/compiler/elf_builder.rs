//! باني ملفات ELF64 التنفيذية لمعمارية x86_64.
//!
//! ينشئ ملف ELF ثابتاً بلا مقاطع ديناميكية:
//! ترويسة ELF64 + مدخل PT_LOAD واحد + صفحة كود عند العنوان 0x401000.

const ELF_HEADER_SIZE: usize = 64;
const PROGRAM_HEADER_SIZE: usize = 56;
const PROGRAM_HEADER_COUNT: u16 = 2;
const CODE_FILE_OFFSET: usize = 0x1000;
const IMAGE_BASE: u64 = 0x0040_0000;
const ENTRY_POINT: u64 = IMAGE_BASE + CODE_FILE_OFFSET as u64;
const PAGE_ALIGNMENT: u64 = 0x1000;

/// بناء ملف ELF64 تنفيذي خام من شيفرة x86_64.
///
/// الملف الناتج مخصص لـ Linux x86_64، ويحتوي على مقطع تحميل واحد
/// بصلاحيات القراءة والتنفيذ، ونقطة دخول عند بداية البايتات المرفقة.
pub fn build_elf(code_bytes: Vec<u8>) -> Vec<u8> {
    let file_size = CODE_FILE_OFFSET + code_bytes.len();
    let file_size_u64 = file_size as u64;

    let mut elf = vec![0u8; CODE_FILE_OFFSET];
    elf[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);

    // ELF identification.
    elf[4] = 2; // ELFCLASS64
    elf[5] = 1; // ELFDATA2LSB
    elf[6] = 1; // EV_CURRENT
    elf[7] = 0; // ELFOSABI_SYSV

    // ELF64 header, little-endian.
    write_u16(&mut elf, 16, 2); // ET_EXEC
    write_u16(&mut elf, 18, 0x003E); // EM_X86_64
    write_u32(&mut elf, 20, 1); // EV_CURRENT
    write_u64(&mut elf, 24, ENTRY_POINT);
    write_u64(&mut elf, 32, ELF_HEADER_SIZE as u64); // e_phoff
    write_u64(&mut elf, 40, 0); // no section header table
    write_u32(&mut elf, 48, 0); // e_flags
    write_u16(&mut elf, 52, ELF_HEADER_SIZE as u16);
    write_u16(&mut elf, 54, PROGRAM_HEADER_SIZE as u16);
    write_u16(&mut elf, 56, PROGRAM_HEADER_COUNT); // PT_LOAD + PT_GNU_STACK
    write_u16(&mut elf, 58, 0); // e_shentsize
    write_u16(&mut elf, 60, 0); // e_shnum
    write_u16(&mut elf, 62, 0); // e_shstrndx

    // PT_LOAD program header at file offset 64.
    let ph = ELF_HEADER_SIZE;
    write_u32(&mut elf, ph, 1); // PT_LOAD
    write_u32(&mut elf, ph + 4, 0x5); // PF_R | PF_X
    write_u64(&mut elf, ph + 8, 0); // p_offset
    write_u64(&mut elf, ph + 16, IMAGE_BASE); // p_vaddr
    write_u64(&mut elf, ph + 24, IMAGE_BASE); // p_paddr
    write_u64(&mut elf, ph + 32, file_size_u64); // p_filesz
    write_u64(&mut elf, ph + 40, file_size_u64); // p_memsz
    write_u64(&mut elf, ph + 48, PAGE_ALIGNMENT); // p_align

    // PT_GNU_STACK: readable/writable, explicitly non-executable stack.
    let stack_ph = ph + PROGRAM_HEADER_SIZE;
    write_u32(&mut elf, stack_ph, 0x6474_E551); // PT_GNU_STACK
    write_u32(&mut elf, stack_ph + 4, 0x6); // PF_R | PF_W
    write_u64(&mut elf, stack_ph + 48, 0x10); // p_align

    // The code begins at a page boundary, matching ENTRY_POINT.
    elf.extend_from_slice(&code_bytes);
    elf
}

fn write_u16(buffer: &mut [u8], offset: usize, value: u16) {
    buffer[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(buffer: &mut [u8], offset: usize, value: u32) {
    buffer[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_u64(buffer: &mut [u8], offset: usize, value: u64) {
    buffer[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::{build_elf, CODE_FILE_OFFSET, ENTRY_POINT};

    #[test]
    fn begins_with_elf_magic() {
        let elf = build_elf(vec![0xC3]);
        assert_eq!(&elf[0..4], &[0x7F, 0x45, 0x4C, 0x46]);
    }

    #[test]
    fn creates_elf64_x86_64_executable_header() {
        let elf = build_elf(vec![0xC3]);

        assert_eq!(elf[4], 2); // ELF64
        assert_eq!(elf[5], 1); // little-endian
        assert_eq!(u16::from_le_bytes([elf[16], elf[17]]), 2); // ET_EXEC
        assert_eq!(u16::from_le_bytes([elf[18], elf[19]]), 0x003E); // x86_64
        assert_eq!(
            u64::from_le_bytes(elf[24..32].try_into().unwrap()),
            ENTRY_POINT
        );
        assert_eq!(
            u64::from_le_bytes(elf[32..40].try_into().unwrap()),
            64
        );
    }

    #[test]
    fn declares_a_non_executable_stack() {
        let elf = build_elf(vec![0xC3]);
        let stack_ph = 64 + 56;

        assert_eq!(
            u32::from_le_bytes(elf[stack_ph..stack_ph + 4].try_into().unwrap()),
            0x6474_E551
        );
        assert_eq!(
            u32::from_le_bytes(elf[stack_ph + 4..stack_ph + 8].try_into().unwrap()),
            0x6
        );
    }

    #[test]
    fn places_machine_code_at_the_entry_point_offset() {
        let code = vec![0x48, 0xC7, 0xC0, 0x05, 0, 0, 0];
        let elf = build_elf(code.clone());

        assert_eq!(&elf[CODE_FILE_OFFSET..], code.as_slice());
        assert_eq!(elf.len(), CODE_FILE_OFFSET + code.len());
    }

    #[test]
    fn program_header_maps_the_file_as_read_execute() {
        let elf = build_elf(vec![0xC3]);
        let ph = 64;

        assert_eq!(u32::from_le_bytes(elf[ph..ph + 4].try_into().unwrap()), 1);
        assert_eq!(
            u32::from_le_bytes(elf[ph + 4..ph + 8].try_into().unwrap()),
            5
        );
        assert_eq!(
            u64::from_le_bytes(elf[ph + 48..ph + 56].try_into().unwrap()),
            0x1000
        );
    }
}
