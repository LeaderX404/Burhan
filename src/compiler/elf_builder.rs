//! باني ملفات ELF64 التنفيذية مع مقطعي كود وبيانات منفصلين.
//!
//! .text داخل PT_LOAD بصلاحيات القراءة والتنفيذ، و.بيانات داخل PT_LOAD للقراءة فقط.

pub const ELF_HEADER_SIZE: usize = 64;
pub const ELF_PROGRAM_HEADER_SIZE: usize = 56;
pub const ELF_SECTION_HEADER_SIZE: usize = 64;
pub const ELF_CODE_FILE_OFFSET: usize = 0x1000;
pub const ELF_IMAGE_BASE: u64 = 0x0040_0000;
pub const ELF_PAGE_SIZE: usize = 0x1000;
pub const ELF_ENTRY_POINT: u64 = ELF_IMAGE_BASE + ELF_CODE_FILE_OFFSET as u64;

const PROGRAM_HEADER_COUNT: u16 = 3;
const SECTION_HEADER_COUNT: u16 = 4;

/// إزاحة مقطع البيانات بعد محاذاة نهاية مقطع الكود إلى صفحة جديدة.
pub fn data_file_offset(code_size: usize) -> usize {
    align_up(ELF_CODE_FILE_OFFSET + code_size, ELF_PAGE_SIZE)
}

/// تحويل إزاحة ملفية إلى عنوان افتراضي وفق تخطيط هذا الملف.
pub fn file_offset_to_vaddr(file_offset: usize) -> u64 {
    ELF_IMAGE_BASE + file_offset as u64
}

/// بناء ELF64 تنفيذي لـ Linux x86_64.
///
/// يحوي:
/// - .text: مقطع PT_LOAD بصلاحيات PF_R | PF_X.
/// - .بيانات: مقطع PT_LOAD بصلاحية PF_R فقط.
/// - PT_GNU_STACK: مكدس RW غير قابل للتنفيذ.
/// - جدول أقسام ELF يتضمن .text و.بيانات و.shstrtab.
pub fn build_elf(code_bytes: Vec<u8>, data_bytes: Vec<u8>) -> Vec<u8> {
    let data_offset = data_file_offset(code_bytes.len());
    let text_file_end = ELF_CODE_FILE_OFFSET + code_bytes.len();
    let data_file_end = data_offset + data_bytes.len();

    let mut elf = vec![0u8; text_file_end.max(data_file_end)];
    elf[ELF_CODE_FILE_OFFSET..text_file_end].copy_from_slice(&code_bytes);
    elf[data_offset..data_file_end].copy_from_slice(&data_bytes);

    // ELF identification.
    elf[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
    elf[4] = 2; // ELFCLASS64
    elf[5] = 1; // ELFDATA2LSB
    elf[6] = 1; // EV_CURRENT
    elf[7] = 0; // ELFOSABI_SYSV

    // ELF64 executable header.
    write_u16(&mut elf, 16, 2); // ET_EXEC
    write_u16(&mut elf, 18, 0x003E); // EM_X86_64
    write_u32(&mut elf, 20, 1); // EV_CURRENT
    write_u64(&mut elf, 24, ELF_ENTRY_POINT);
    write_u64(&mut elf, 32, ELF_HEADER_SIZE as u64); // e_phoff
    write_u32(&mut elf, 48, 0); // e_flags
    write_u16(&mut elf, 52, ELF_HEADER_SIZE as u16);
    write_u16(&mut elf, 54, ELF_PROGRAM_HEADER_SIZE as u16);
    write_u16(&mut elf, 56, PROGRAM_HEADER_COUNT);
    write_u16(&mut elf, 58, ELF_SECTION_HEADER_SIZE as u16);
    write_u16(&mut elf, 60, SECTION_HEADER_COUNT);
    write_u16(&mut elf, 62, 3); // .shstrtab is section 3

    // Program header 0: .text, read + execute.
    let text_ph = ELF_HEADER_SIZE;
    write_u32(&mut elf, text_ph, 1); // PT_LOAD
    write_u32(&mut elf, text_ph + 4, 0x5); // PF_R | PF_X
    write_u64(&mut elf, text_ph + 8, ELF_CODE_FILE_OFFSET as u64);
    write_u64(&mut elf, text_ph + 16, ELF_ENTRY_POINT);
    write_u64(&mut elf, text_ph + 24, ELF_ENTRY_POINT);
    write_u64(&mut elf, text_ph + 32, code_bytes.len() as u64);
    write_u64(&mut elf, text_ph + 40, code_bytes.len() as u64);
    write_u64(&mut elf, text_ph + 48, ELF_PAGE_SIZE as u64);

    // Program header 1: .بيانات, read-only.
    let data_ph = text_ph + ELF_PROGRAM_HEADER_SIZE;
    let data_vaddr = file_offset_to_vaddr(data_offset);
    write_u32(&mut elf, data_ph, 1); // PT_LOAD
    write_u32(&mut elf, data_ph + 4, 0x4); // PF_R only
    write_u64(&mut elf, data_ph + 8, data_offset as u64);
    write_u64(&mut elf, data_ph + 16, data_vaddr);
    write_u64(&mut elf, data_ph + 24, data_vaddr);
    write_u64(&mut elf, data_ph + 32, data_bytes.len() as u64);
    write_u64(&mut elf, data_ph + 40, data_bytes.len() as u64);
    write_u64(&mut elf, data_ph + 48, ELF_PAGE_SIZE as u64);

    // Program header 2: PT_GNU_STACK, readable/writable but not executable.
    let stack_ph = data_ph + ELF_PROGRAM_HEADER_SIZE;
    write_u32(&mut elf, stack_ph, 0x6474_E551); // PT_GNU_STACK
    write_u32(&mut elf, stack_ph + 4, 0x6); // PF_R | PF_W
    write_u64(&mut elf, stack_ph + 48, 0x10);

    // Section-name string table. ELF section names are stored as UTF-8 bytes here.
    let mut section_names = vec![0u8];
    let text_name = section_names.len() as u32;
    section_names.extend_from_slice(b".text\0");
    let data_name = section_names.len() as u32;
    section_names.extend_from_slice(".بيانات".as_bytes());
    section_names.push(0);
    let names_name = section_names.len() as u32;
    section_names.extend_from_slice(b".shstrtab\0");

    let section_table_offset = align_up(elf.len(), 8);
    elf.resize(section_table_offset, 0);
    let section_table_size = ELF_SECTION_HEADER_SIZE * SECTION_HEADER_COUNT as usize;
    let names_offset = section_table_offset + section_table_size;
    let final_size = names_offset + section_names.len();
    elf.resize(final_size, 0);

    // e_shoff points to the four section headers.
    write_u64(&mut elf, 40, section_table_offset as u64);

    // Section 0 is the mandatory all-zero null section.
    // Section 1: .text (SHT_PROGBITS, SHF_ALLOC | SHF_EXECINSTR).
    let text_sh = section_table_offset + ELF_SECTION_HEADER_SIZE;
    write_section_header(
        &mut elf,
        text_sh,
        text_name,
        1,
        0x6,
        ELF_ENTRY_POINT,
        ELF_CODE_FILE_OFFSET as u64,
        code_bytes.len() as u64,
        16,
    );

    // Section 2: .بيانات (SHT_PROGBITS, SHF_ALLOC, no write flag).
    let data_sh = section_table_offset + ELF_SECTION_HEADER_SIZE * 2;
    write_section_header(
        &mut elf,
        data_sh,
        data_name,
        1,
        0x2,
        data_vaddr,
        data_offset as u64,
        data_bytes.len() as u64,
        1,
    );

    // Section 3: .shstrtab (SHT_STRTAB).
    let names_sh = section_table_offset + ELF_SECTION_HEADER_SIZE * 3;
    write_section_header(
        &mut elf,
        names_sh,
        names_name,
        3,
        0,
        0,
        names_offset as u64,
        section_names.len() as u64,
        1,
    );

    elf[names_offset..final_size].copy_from_slice(&section_names);
    elf
}

fn write_section_header(
    buffer: &mut [u8],
    offset: usize,
    name: u32,
    section_type: u32,
    flags: u64,
    address: u64,
    file_offset: u64,
    size: u64,
    alignment: u64,
) {
    write_u32(buffer, offset, name);
    write_u32(buffer, offset + 4, section_type);
    write_u64(buffer, offset + 8, flags);
    write_u64(buffer, offset + 16, address);
    write_u64(buffer, offset + 24, file_offset);
    write_u64(buffer, offset + 32, size);
    write_u64(buffer, offset + 48, alignment);
}

fn align_up(value: usize, alignment: usize) -> usize {
    (value + alignment - 1) & !(alignment - 1)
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
    use super::{
        build_elf, data_file_offset, file_offset_to_vaddr, ELF_CODE_FILE_OFFSET,
        ELF_ENTRY_POINT,
    };

    fn u32_at(data: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
    }

    fn u64_at(data: &[u8], offset: usize) -> u64 {
        u64::from_le_bytes(data[offset..offset + 8].try_into().unwrap())
    }

    #[test]
    fn begins_with_elf_magic_and_declares_x86_64() {
        let elf = build_elf(vec![0xC3], b"test".to_vec());
        assert_eq!(&elf[0..4], &[0x7F, 0x45, 0x4C, 0x46]);
        assert_eq!(elf[4], 2);
        assert_eq!(u16::from_le_bytes([elf[18], elf[19]]), 0x003E);
    }

    #[test]
    fn places_text_at_the_entry_point() {
        let code = vec![0xC3, 0x90];
        let elf = build_elf(code.clone(), Vec::new());

        assert_eq!(u64_at(&elf, 24), ELF_ENTRY_POINT);
        assert_eq!(
            &elf[ELF_CODE_FILE_OFFSET..ELF_CODE_FILE_OFFSET + code.len()],
            code.as_slice()
        );
    }

    #[test]
    fn writes_data_to_a_separate_read_only_load_segment() {
        let code = vec![0xC3];
        let data = "مرحباً بالعالم".as_bytes().to_vec();
        let elf = build_elf(code.clone(), data.clone());
        let data_offset = data_file_offset(code.len());

        assert_eq!(&elf[data_offset..data_offset + data.len()], data.as_slice());

        // Program header 1 is the data PT_LOAD and has PF_R only.
        let data_ph = 64 + 56;
        assert_eq!(u32_at(&elf, data_ph), 1);
        assert_eq!(u32_at(&elf, data_ph + 4), 0x4);
        assert_eq!(u64_at(&elf, data_ph + 8), data_offset as u64);
        assert_eq!(
            u64_at(&elf, data_ph + 16),
            file_offset_to_vaddr(data_offset)
        );
    }

    #[test]
    fn includes_the_utf8_data_section_name_and_section_table() {
        let elf = build_elf(vec![0xC3], "نص".as_bytes().to_vec());

        assert!(elf.windows(".بيانات".as_bytes().len())
            .any(|window| window == ".بيانات".as_bytes()));

        // ELF section table contains four entries including the null section.
        assert_eq!(u16::from_le_bytes([elf[60], elf[61]]), 4);
        assert_eq!(u16::from_le_bytes([elf[62], elf[63]]), 3);
    }

    #[test]
    fn section_flags_keep_data_non_writable() {
        let elf = build_elf(vec![0xC3], b"x".to_vec());
        let shoff = u64_at(&elf, 40) as usize;
        let data_section = shoff + 2 * 64;

        assert_eq!(u64_at(&elf, data_section + 8), 0x2); // SHF_ALLOC only
    }

    #[test]
    fn program_stack_is_non_executable() {
        let elf = build_elf(vec![0xC3], Vec::new());
        let stack_ph = 64 + 2 * 56;

        assert_eq!(u32_at(&elf, stack_ph), 0x6474_E551);
        assert_eq!(u32_at(&elf, stack_ph + 4), 0x6);
    }
}
