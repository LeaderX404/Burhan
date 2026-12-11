//! باني ملفات ELF64 التنفيذية مع مقاطع كود وبيانات وذاكرة غير مهيأة.
//!
//! .text بصلاحيات RX، و.بيانات بصلاحية R، و.bss بصلاحيات RW.

pub const ELF_HEADER_SIZE: usize = 64;
pub const ELF_PROGRAM_HEADER_SIZE: usize = 56;
pub const ELF_SECTION_HEADER_SIZE: usize = 64;
pub const ELF_CODE_FILE_OFFSET: usize = 0x1000;
pub const ELF_IMAGE_BASE: u64 = 0x0040_0000;
pub const ELF_PAGE_SIZE: usize = 0x1000;
pub const ELF_ENTRY_POINT: u64 = ELF_IMAGE_BASE + ELF_CODE_FILE_OFFSET as u64;

const PROGRAM_HEADER_COUNT: u16 = 4;
const SECTION_HEADER_COUNT: u16 = 5;

/// إزاحة مقطع البيانات بعد محاذاة نهاية مقطع الكود إلى صفحة جديدة.
pub fn data_file_offset(code_size: usize) -> usize {
    align_up(ELF_CODE_FILE_OFFSET + code_size, ELF_PAGE_SIZE)
}

/// إزاحة بداية .bss بعد مقطع البيانات، بمحاذاة صفحة الذاكرة.
pub fn bss_file_offset(code_size: usize, data_size: usize) -> usize {
    align_up(
        data_file_offset(code_size) + data_size,
        ELF_PAGE_SIZE,
    )
}

/// تحويل إزاحة ملفية إلى عنوان افتراضي وفق تخطيط هذا الملف.
pub fn file_offset_to_vaddr(file_offset: usize) -> u64 {
    ELF_IMAGE_BASE + file_offset as u64
}

/// واجهة التوافق السابقة: بناء ELF دون مساحة .bss.
pub fn build_elf(code_bytes: Vec<u8>, data_bytes: Vec<u8>) -> Vec<u8> {
    build_elf_with_bss(code_bytes, data_bytes, 0)
}

/// بناء ELF64 تنفيذي لـ Linux x86_64 مع كتلة .bss غير المهيأة.
///
/// يحوي:
/// - .text: PT_LOAD بصلاحيات PF_R | PF_X.
/// - .بيانات: PT_LOAD بصلاحية PF_R فقط.
/// - .bss: PT_LOAD بصلاحيات PF_R | PF_W، وSHT_NOBITS.
/// - PT_GNU_STACK: مكدس RW غير قابل للتنفيذ.
pub fn build_elf_with_bss(
    code_bytes: Vec<u8>,
    data_bytes: Vec<u8>,
    bss_size: usize,
) -> Vec<u8> {
    let data_offset = data_file_offset(code_bytes.len());
    let bss_offset = bss_file_offset(code_bytes.len(), data_bytes.len());
    let text_file_end = ELF_CODE_FILE_OFFSET + code_bytes.len();
    let data_file_end = data_offset + data_bytes.len();

    // .bss has no file payload: its PT_LOAD segment is zero-filled by the loader.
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
    write_u16(&mut elf, 62, 4); // .shstrtab is section 4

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

    // Program header 2: .bss, anonymous zero-filled read/write memory.
    let bss_ph = data_ph + ELF_PROGRAM_HEADER_SIZE;
    let bss_vaddr = file_offset_to_vaddr(bss_offset);
    write_u32(&mut elf, bss_ph, 1); // PT_LOAD
    write_u32(&mut elf, bss_ph + 4, 0x6); // PF_R | PF_W
    write_u64(&mut elf, bss_ph + 8, bss_offset as u64);
    write_u64(&mut elf, bss_ph + 16, bss_vaddr);
    write_u64(&mut elf, bss_ph + 24, bss_vaddr);
    write_u64(&mut elf, bss_ph + 32, 0); // p_filesz: no bytes stored in the ELF file
    write_u64(&mut elf, bss_ph + 40, bss_size as u64); // p_memsz
    write_u64(&mut elf, bss_ph + 48, ELF_PAGE_SIZE as u64);

    // Program header 3: PT_GNU_STACK, readable/writable but not executable.
    let stack_ph = bss_ph + ELF_PROGRAM_HEADER_SIZE;
    write_u32(&mut elf, stack_ph, 0x6474_E551); // PT_GNU_STACK
    write_u32(&mut elf, stack_ph + 4, 0x6); // PF_R | PF_W
    write_u64(&mut elf, stack_ph + 48, 0x10);

    // Section-name string table. ELF section names are stored as UTF-8 bytes.
    let mut section_names = vec![0u8];
    let text_name = section_names.len() as u32;
    section_names.extend_from_slice(b".text\0");
    let data_name = section_names.len() as u32;
    section_names.extend_from_slice(".بيانات".as_bytes());
    section_names.push(0);
    let bss_name = section_names.len() as u32;
    section_names.extend_from_slice(b".bss\0");
    let names_name = section_names.len() as u32;
    section_names.extend_from_slice(b".shstrtab\0");

    // Keep the SHT_NOBITS .bss offset at or before the section-header table.
    let section_table_offset = align_up(elf.len().max(bss_offset), 8);
    elf.resize(section_table_offset, 0);
    let section_table_size = ELF_SECTION_HEADER_SIZE * SECTION_HEADER_COUNT as usize;
    let names_offset = section_table_offset + section_table_size;
    let final_size = names_offset + section_names.len();
    elf.resize(final_size, 0);

    write_u64(&mut elf, 40, section_table_offset as u64); // e_shoff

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

    // Section 2: .بيانات (SHT_PROGBITS, SHF_ALLOC, not writable).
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

    // Section 3: .bss (SHT_NOBITS, SHF_ALLOC | SHF_WRITE).
    let bss_sh = section_table_offset + ELF_SECTION_HEADER_SIZE * 3;
    write_section_header(
        &mut elf,
        bss_sh,
        bss_name,
        8,
        0x3,
        bss_vaddr,
        bss_offset as u64,
        bss_size as u64,
        8,
    );

    // Section 4: .shstrtab (SHT_STRTAB).
    let names_sh = section_table_offset + ELF_SECTION_HEADER_SIZE * 4;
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

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        bss_file_offset, build_elf, build_elf_with_bss, data_file_offset,
        file_offset_to_vaddr, ELF_CODE_FILE_OFFSET, ELF_ENTRY_POINT,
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

        let data_ph = 64 + 56;
        assert_eq!(u32_at(&elf, data_ph), 1);
        assert_eq!(u32_at(&elf, data_ph + 4), 0x4);
        assert_eq!(u64_at(&elf, data_ph + 8), data_offset as u64);
        assert_eq!(u64_at(&elf, data_ph + 16), file_offset_to_vaddr(data_offset));
    }

    #[test]
    fn creates_a_writable_nobits_bss_segment() {
        let code = vec![0xC3];
        let data = b"read-only".to_vec();
        let bss_size = 128;
        let elf = build_elf_with_bss(code.clone(), data.clone(), bss_size);
        let bss_offset = bss_file_offset(code.len(), data.len());

        let bss_ph = 64 + 2 * 56;
        assert_eq!(u32_at(&elf, bss_ph), 1); // PT_LOAD
        assert_eq!(u32_at(&elf, bss_ph + 4), 0x6); // PF_R | PF_W
        assert_eq!(u64_at(&elf, bss_ph + 8), bss_offset as u64);
        assert_eq!(u64_at(&elf, bss_ph + 16), file_offset_to_vaddr(bss_offset));
        assert_eq!(u64_at(&elf, bss_ph + 32), 0); // No file payload.
        assert_eq!(u64_at(&elf, bss_ph + 40), bss_size as u64);

        let section_table = u64_at(&elf, 40) as usize;
        let bss_sh = section_table + 3 * 64;
        assert_eq!(u32_at(&elf, bss_sh + 4), 8); // SHT_NOBITS
        assert_eq!(u64_at(&elf, bss_sh + 8), 0x3); // SHF_ALLOC | SHF_WRITE
        assert_eq!(u64_at(&elf, bss_sh + 16), file_offset_to_vaddr(bss_offset));
        assert_eq!(u64_at(&elf, bss_sh + 24), bss_offset as u64);
        assert_eq!(u64_at(&elf, bss_sh + 32), bss_size as u64);
    }

    #[test]
    fn includes_data_bss_and_section_name_table_entries() {
        let elf = build_elf_with_bss(vec![0xC3], "نص".as_bytes().to_vec(), 64);

        assert!(elf.windows(".بيانات".as_bytes().len())
            .any(|window| window == ".بيانات".as_bytes()));
        assert!(elf.windows(b".bss".len()).any(|window| window == b".bss"));

        assert_eq!(u16::from_le_bytes([elf[60], elf[61]]), 5);
        assert_eq!(u16::from_le_bytes([elf[62], elf[63]]), 4);
    }

    #[test]
    fn bss_starts_on_a_page_boundary() {
        let code_size = 97;
        let data_size = 13;
        assert_eq!(
            bss_file_offset(code_size, data_size) % 0x1000,
            0
        );
    }

    #[test]
    fn section_table_follows_the_logical_bss_offset() {
        let elf = build_elf_with_bss(vec![0xC3], b"data".to_vec(), 96);
        let section_table = u64_at(&elf, 40) as usize;
        let bss_offset = bss_file_offset(1, 4);
        assert!(section_table >= bss_offset);
    }

    #[test]
    fn program_stack_is_non_executable() {
        let elf = build_elf_with_bss(vec![0xC3], Vec::new(), 32);
        let stack_ph = 64 + 3 * 56;

        assert_eq!(u32_at(&elf, stack_ph), 0x6474_E551);
        assert_eq!(u32_at(&elf, stack_ph + 4), 0x6);
    }
}
