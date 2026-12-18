//! BFS: Burhan File System, a deterministic one-sector-per-name format.
//!
//! A file's logical sector is its classical Abjad sum. Physical LBA is offset
//! by BFS_DATA_LBA_BASE so user files can never alias the boot stages or kernel.
//! Records store the complete UTF-32 filename, allowing collision detection.

use super::encoder::calculate_abjad;

pub const BFS_MAGIC: [u8; 4] = *b"BFS1";
pub const BFS_VERSION: u32 = 1;
pub const BFS_DATA_LBA_BASE: u32 = 4096;
pub const BFS_SECTOR_BUFFER_ADDRESS: u32 = 0x0002_3000;
pub const BFS_NAME_LENGTH_TEMP_ADDRESS: u32 = 0x0002_3400;
pub const BFS_TEXT_LENGTH_TEMP_ADDRESS: u32 = 0x0002_3404;
pub const BFS_ABJAD_TEMP_ADDRESS: u32 = 0x0002_3408;
pub const BFS_DISK_SECTORS: u32 = 20_480;
pub const BFS_HEADER_SIZE: usize = 20;
pub const SECTOR_SIZE: usize = 512;
pub const MAX_FILE_NAME_CHARS: usize = 32;
pub const MAX_FILE_TEXT_CHARS: usize = (SECTOR_SIZE - BFS_HEADER_SIZE) / 4 - MAX_FILE_NAME_CHARS;
pub const MIN_DISK_SECTORS: u32 = BFS_DATA_LBA_BASE + 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BfsError {
    InvalidFileName,
    EmptyAbjadName,
    AbjadOutOfRange,
    FileTooLarge,
    DiskTooSmall,
    SectorOccupied { lba: u32 },
    NameCollision { lba: u32, existing_name: String },
    NotFound,
    CorruptRecord,
    Device(String),
}

impl std::fmt::Display for BfsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFileName => write!(f, "اسم الملف يجب أن يتكون من حروف عربية ذات قيمة أبجدية."),
            Self::EmptyAbjadName => write!(f, "اسم الملف لا ينتج قيمة جُمّل صالحة."),
            Self::AbjadOutOfRange => write!(f, "قيمة الجُمّل تقع خارج مساحة قطاعات BFS."),
            Self::FileTooLarge => write!(f, "الملف أكبر من سعة القطاع الواحد في BFS."),
            Self::DiskTooSmall => write!(f, "صورة القرص لا تحتوي مساحة BFS المحجوزة."),
            Self::SectorOccupied { lba } => write!(f, "قطاع BFS رقم {lba} مشغول بسجل غير معروف."),
            Self::NameCollision { lba, existing_name } => {
                write!(f, "تصادم جُمّل في القطاع {lba} مع الملف «{existing_name}».")
            }
            Self::NotFound => write!(f, "الملف غير موجود."),
            Self::CorruptRecord => write!(f, "سجل BFS تالف أو غير متوافق."),
            Self::Device(message) => write!(f, "خطأ جهاز التخزين: {message}"),
        }
    }
}

impl std::error::Error for BfsError {}

/// Minimal sector device contract; ATA PIO and host-backed disks share it.
pub trait SectorDevice {
    fn sector_count(&self) -> u32;
    fn read_sector(&mut self, lba: u32) -> Result<[u8; SECTOR_SIZE], BfsError>;
    fn write_sector(&mut self, lba: u32, sector: &[u8; SECTOR_SIZE]) -> Result<(), BfsError>;
}

#[derive(Debug, Clone)]
pub struct MemoryDisk {
    sectors: Vec<[u8; SECTOR_SIZE]>,
}

impl MemoryDisk {
    pub fn new(sector_count: usize) -> Self {
        Self {
            sectors: vec![[0; SECTOR_SIZE]; sector_count],
        }
    }

    pub fn into_sectors(self) -> Vec<[u8; SECTOR_SIZE]> {
        self.sectors
    }
}

impl SectorDevice for MemoryDisk {
    fn sector_count(&self) -> u32 {
        self.sectors.len().min(u32::MAX as usize) as u32
    }

    fn read_sector(&mut self, lba: u32) -> Result<[u8; SECTOR_SIZE], BfsError> {
        self.sectors
            .get(lba as usize)
            .copied()
            .ok_or_else(|| BfsError::Device(format!("LBA {lba} خارج القرص.")))
    }

    fn write_sector(&mut self, lba: u32, sector: &[u8; SECTOR_SIZE]) -> Result<(), BfsError> {
        let target = self
            .sectors
            .get_mut(lba as usize)
            .ok_or_else(|| BfsError::Device(format!("LBA {lba} خارج القرص.")))?;
        *target = *sector;
        Ok(())
    }
}

/// Primary-master ATA PIO device. Construction is unsafe because I/O port
/// instructions require ring-0 execution and exclusive ownership of the IDE
/// channel. QEMU's `if=ide` primary master uses this same register layout.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub struct AtaPioSectorDevice {
    sectors: u32,
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
impl AtaPioSectorDevice {
    /// # Safety
    /// The caller must be executing at CPL0, own the primary IDE channel, and
    /// ensure the device has at least `sectors` addressable LBA28 sectors.
    pub unsafe fn new(sectors: u32) -> Result<Self, BfsError> {
        if sectors < MIN_DISK_SECTORS {
            return Err(BfsError::DiskTooSmall);
        }
        Ok(Self { sectors })
    }

    #[inline]
    unsafe fn outb(port: u16, value: u8) {
        #[cfg(target_arch = "x86_64")]
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") value,
            options(nomem, nostack, preserves_flags)
        );
        #[cfg(target_arch = "x86")]
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") value,
            options(nomem, nostack, preserves_flags)
        );
    }

    #[inline]
    unsafe fn inb(port: u16) -> u8 {
        let value: u8;
        #[cfg(target_arch = "x86_64")]
        core::arch::asm!(
            "in al, dx",
            in("dx") port,
            out("al") value,
            options(nomem, nostack, preserves_flags)
        );
        #[cfg(target_arch = "x86")]
        core::arch::asm!(
            "in al, dx",
            in("dx") port,
            out("al") value,
            options(nomem, nostack, preserves_flags)
        );
        value
    }

    #[inline]
    unsafe fn inw(port: u16) -> u16 {
        let value: u16;
        core::arch::asm!(
            "in ax, dx",
            in("dx") port,
            out("ax") value,
            options(nomem, nostack, preserves_flags)
        );
        value
    }

    #[inline]
    unsafe fn outw(port: u16, value: u16) {
        core::arch::asm!(
            "out dx, ax",
            in("dx") port,
            in("ax") value,
            options(nomem, nostack, preserves_flags)
        );
    }

    unsafe fn select_sector(&self, lba: u32, command: u8) -> Result<(), BfsError> {
        if lba >= self.sectors || lba > 0x0FFF_FFFF {
            return Err(BfsError::AbjadOutOfRange);
        }
        Self::wait_not_busy()?;
        Self::outb(0x1F6, 0xE0 | ((lba >> 24) as u8 & 0x0F));
        for _ in 0..4 {
            let _ = Self::inb(0x3F6); // ATA's 400 ns device-select delay.
        }
        Self::outb(0x1F2, 1);
        Self::outb(0x1F3, lba as u8);
        Self::outb(0x1F4, (lba >> 8) as u8);
        Self::outb(0x1F5, (lba >> 16) as u8);
        Self::outb(0x1F7, command);
        Ok(())
    }

    unsafe fn wait_not_busy() -> Result<u8, BfsError> {
        for _ in 0..1_000_000 {
            let status = Self::inb(0x1F7);
            if status == 0 || status == 0xFF {
                return Err(BfsError::Device("لا يوجد جهاز ATA على القناة الأساسية.".into()));
            }
            if status & 0x80 == 0 {
                if status & 0x21 != 0 {
                    return Err(BfsError::Device(format!("ATA status error: 0x{status:02X}")));
                }
                return Ok(status);
            }
            core::hint::spin_loop();
        }
        Err(BfsError::Device("انتهت مهلة انتظار ATA BSY.".into()))
    }

    unsafe fn wait_data_request() -> Result<(), BfsError> {
        for _ in 0..1_000_000 {
            let status = Self::inb(0x1F7);
            if status == 0 || status == 0xFF {
                return Err(BfsError::Device("اختفى جهاز ATA أثناء النقل.".into()));
            }
            if status & 0x80 == 0 {
                if status & 0x21 != 0 {
                    return Err(BfsError::Device(format!("ATA data error: 0x{status:02X}")));
                }
                if status & 0x08 != 0 {
                    return Ok(());
                }
            }
            core::hint::spin_loop();
        }
        Err(BfsError::Device("انتهت مهلة انتظار ATA DRQ.".into()))
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
impl SectorDevice for AtaPioSectorDevice {
    fn sector_count(&self) -> u32 {
        self.sectors
    }

    fn read_sector(&mut self, lba: u32) -> Result<[u8; SECTOR_SIZE], BfsError> {
        let mut sector = [0u8; SECTOR_SIZE];
        unsafe {
            self.select_sector(lba, 0x20)?;
            Self::wait_data_request()?;
            for word in sector.chunks_exact_mut(2) {
                let value = Self::inw(0x1F0).to_le_bytes();
                word.copy_from_slice(&value);
            }
            let _ = Self::wait_not_busy()?;
        }
        Ok(sector)
    }

    fn write_sector(&mut self, lba: u32, sector: &[u8; SECTOR_SIZE]) -> Result<(), BfsError> {
        unsafe {
            self.select_sector(lba, 0x30)?;
            Self::wait_data_request()?;
            for word in sector.chunks_exact(2) {
                Self::outw(0x1F0, u16::from_le_bytes([word[0], word[1]]));
            }
            let _ = Self::wait_not_busy()?;
            Self::outb(0x1F7, 0xE7); // FLUSH CACHE: make the sector durable.
            let _ = Self::wait_not_busy()?;
        }
        Ok(())
    }
}


#[derive(Debug, Clone)]
pub struct BurhanFileSystem<D> {
    device: D,
}

impl<D: SectorDevice> BurhanFileSystem<D> {
    pub fn new(device: D) -> Result<Self, BfsError> {
        if device.sector_count() < MIN_DISK_SECTORS {
            return Err(BfsError::DiskTooSmall);
        }
        Ok(Self { device })
    }

    pub fn device(&self) -> &D {
        &self.device
    }

    pub fn device_mut(&mut self) -> &mut D {
        &mut self.device
    }

    pub fn into_device(self) -> D {
        self.device
    }

    pub fn logical_abjad(name: &str) -> Result<u32, BfsError> {
        validate_name(name)?;
        let value = calculate_abjad(name);
        if value == 0 {
            return Err(BfsError::EmptyAbjadName);
        }
        u32::try_from(value).map_err(|_| BfsError::AbjadOutOfRange)
    }

    pub fn physical_lba(&self, name: &str) -> Result<u32, BfsError> {
        let abjad = Self::logical_abjad(name)?;
        let lba = BFS_DATA_LBA_BASE
            .checked_add(abjad)
            .ok_or(BfsError::AbjadOutOfRange)?;
        if lba >= self.device.sector_count() {
            return Err(BfsError::AbjadOutOfRange);
        }
        Ok(lba)
    }

    /// Save a UTF-32 record to the sector selected by its Abjad sum.
    /// A colliding name is rejected instead of silently replacing another file.
    pub fn save(&mut self, name: &str, text: &str) -> Result<u32, BfsError> {
        validate_name(name)?;
        let name_chars: Vec<char> = name.chars().collect();
        let text_chars: Vec<char> = text.chars().collect();
        if name_chars.len() + text_chars.len() > (SECTOR_SIZE - BFS_HEADER_SIZE) / 4 {
            return Err(BfsError::FileTooLarge);
        }

        let lba = self.physical_lba(name)?;
        let previous = self.device.read_sector(lba)?;
        if previous.iter().any(|byte| *byte != 0) {
            let (existing_name, _) = match decode_record(&previous) {
                Ok(Some(record)) => record,
                Ok(None) | Err(_) => return Err(BfsError::SectorOccupied { lba }),
            };
            if existing_name != name {
                return Err(BfsError::NameCollision {
                    lba,
                    existing_name,
                });
            }
        }

        let sector = encode_record(name, text)?;
        self.device.write_sector(lba, &sector)?;
        Ok(lba)
    }

    /// Read a record and verify its full name, not only its Abjad address.
    pub fn open(&mut self, name: &str) -> Result<String, BfsError> {
        let lba = self.physical_lba(name)?;
        let sector = self.device.read_sector(lba)?;
        let Some((stored_name, text)) = decode_record(&sector)? else {
            return Err(BfsError::NotFound);
        };
        if stored_name != name {
            return Err(BfsError::NameCollision {
                lba,
                existing_name: stored_name,
            });
        }
        Ok(text)
    }
}

fn validate_name(name: &str) -> Result<(), BfsError> {
    if name.is_empty() || name.chars().count() > MAX_FILE_NAME_CHARS {
        return Err(BfsError::InvalidFileName);
    }
    if name.chars().any(|character| {
        character.is_whitespace()
            || character.is_control()
            || calculate_abjad(&character.to_string()) == 0
    }) {
        return Err(BfsError::InvalidFileName);
    }
    Ok(())
}

fn encode_record(name: &str, text: &str) -> Result<[u8; SECTOR_SIZE], BfsError> {
    let name_chars: Vec<char> = name.chars().collect();
    let text_chars: Vec<char> = text.chars().collect();
    if name_chars.len() + text_chars.len() > (SECTOR_SIZE - BFS_HEADER_SIZE) / 4 {
        return Err(BfsError::FileTooLarge);
    }

    let abjad = u32::try_from(calculate_abjad(name)).map_err(|_| BfsError::AbjadOutOfRange)?;
    let mut sector = [0u8; SECTOR_SIZE];
    sector[0..4].copy_from_slice(&BFS_MAGIC);
    sector[4..8].copy_from_slice(&BFS_VERSION.to_le_bytes());
    sector[8..12].copy_from_slice(&abjad.to_le_bytes());
    sector[12..16].copy_from_slice(&(name_chars.len() as u32).to_le_bytes());
    sector[16..20].copy_from_slice(&(text_chars.len() as u32).to_le_bytes());

    let mut cursor = BFS_HEADER_SIZE;
    for character in name_chars.into_iter().chain(text_chars) {
        sector[cursor..cursor + 4].copy_from_slice(&(character as u32).to_le_bytes());
        cursor += 4;
    }
    Ok(sector)
}

fn decode_record(sector: &[u8; SECTOR_SIZE]) -> Result<Option<(String, String)>, BfsError> {
    if sector.iter().all(|byte| *byte == 0) {
        return Ok(None);
    }
    if sector[0..4] != BFS_MAGIC[..] {
        return Err(BfsError::CorruptRecord);
    }
    let version = u32::from_le_bytes(sector[4..8].try_into().unwrap());
    let name_len = u32::from_le_bytes(sector[12..16].try_into().unwrap()) as usize;
    let text_len = u32::from_le_bytes(sector[16..20].try_into().unwrap()) as usize;
    if version != BFS_VERSION
        || name_len == 0
        || name_len > MAX_FILE_NAME_CHARS
        || name_len + text_len > (SECTOR_SIZE - BFS_HEADER_SIZE) / 4
    {
        return Err(BfsError::CorruptRecord);
    }

    let mut cursor = BFS_HEADER_SIZE;
    let mut name = String::new();
    for _ in 0..name_len {
        let codepoint = u32::from_le_bytes(sector[cursor..cursor + 4].try_into().unwrap());
        let character = char::from_u32(codepoint).ok_or(BfsError::CorruptRecord)?;
        name.push(character);
        cursor += 4;
    }

    let stored_abjad = u32::from_le_bytes(sector[8..12].try_into().unwrap());
    if calculate_abjad(&name) != stored_abjad as u64 {
        return Err(BfsError::CorruptRecord);
    }

    let mut text = String::new();
    for _ in 0..text_len {
        let codepoint = u32::from_le_bytes(sector[cursor..cursor + 4].try_into().unwrap());
        let character = char::from_u32(codepoint).ok_or(BfsError::CorruptRecord)?;
        text.push(character);
        cursor += 4;
    }
    Ok(Some((name, text)))
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        BurhanFileSystem, BfsError, MemoryDisk, SectorDevice, BFS_DATA_LBA_BASE,
        BFS_HEADER_SIZE, MAX_FILE_TEXT_CHARS, MAX_FILE_NAME_CHARS, SECTOR_SIZE,
        BFS_SECTOR_BUFFER_ADDRESS, BFS_NAME_LENGTH_TEMP_ADDRESS,
        BFS_TEXT_LENGTH_TEMP_ADDRESS, BFS_ABJAD_TEMP_ADDRESS, BFS_DISK_SECTORS,
    };

    fn filesystem() -> BurhanFileSystem<MemoryDisk> {
        BurhanFileSystem::new(MemoryDisk::new(20_480)).unwrap()
    }

    #[test]
    fn rejects_a_disk_with_no_first_abjad_data_sector() {
        assert!(matches!(
            BurhanFileSystem::new(MemoryDisk::new((super::MIN_DISK_SECTORS - 1) as usize)),
            Err(BfsError::DiskTooSmall)
        ));
        assert!(BurhanFileSystem::new(MemoryDisk::new(super::MIN_DISK_SECTORS as usize)).is_ok());
    }

    #[test]
    fn saves_and_opens_a_file_in_its_abjad_sector() {
        let mut bfs = filesystem();
        let expected_lba = BFS_DATA_LBA_BASE + 53; // أحمد = 53.
        let lba = bfs.save("أحمد", "مرحباً ببرهان").unwrap();
        assert_eq!(lba, expected_lba);
        assert_eq!(bfs.open("أحمد").unwrap(), "مرحباً ببرهان");

        let stored = bfs.device_mut().read_sector(lba).unwrap();
        assert_eq!(&stored[..4], b"BFS1");
        assert_eq!(u32::from_le_bytes(stored[8..12].try_into().unwrap()), 53);
    }

    #[test]
    fn rejects_abjad_collisions_without_overwriting_existing_files() {
        let mut bfs = filesystem();
        let first = bfs.save("أب", "الأول").unwrap();
        assert_eq!(BurhanFileSystem::<MemoryDisk>::logical_abjad("ج").unwrap(), 3);
        assert_eq!(first, BFS_DATA_LBA_BASE + 3);
        assert!(matches!(
            bfs.save("ج", "الثاني"),
            Err(BfsError::NameCollision { .. })
        ));
        assert_eq!(bfs.open("أب").unwrap(), "الأول");
    }

    #[test]
    fn rejects_invalid_names_and_oversized_one_sector_files() {
        let mut bfs = filesystem();
        assert_eq!(bfs.save("ملف 1", "نص"), Err(BfsError::InvalidFileName));
        assert_eq!(
             bfs.save("ملف", &"ن".repeat(MAX_FILE_TEXT_CHARS + (MAX_FILE_NAME_CHARS - 3) + 1)),
            Err(BfsError::FileTooLarge)
        );
    }

    #[test]
    fn refuses_to_overwrite_non_bfs_data_in_a_target_sector() {
        let mut bfs = filesystem();
        let lba = BFS_DATA_LBA_BASE + 3;
        let foreign_data = [0xA5u8; SECTOR_SIZE];
        bfs.device_mut().write_sector(lba, &foreign_data).unwrap();

        assert_eq!(
            bfs.save("ج", "محفوظ"),
            Err(BfsError::SectorOccupied { lba })
        );
        assert_eq!(
            bfs.device_mut().read_sector(lba).unwrap(),
            foreign_data
        );
    }

    #[test]
    fn empty_sectors_report_not_found() {
        let mut bfs = filesystem();
        assert_eq!(bfs.open("كتاب"), Err(BfsError::NotFound));
    }

    #[test]
    fn publishes_non_overlapping_bare_metal_bfs_scratch_addresses() {
        assert!(BFS_SECTOR_BUFFER_ADDRESS + SECTOR_SIZE as u32 <= BFS_NAME_LENGTH_TEMP_ADDRESS);
        assert_eq!(BFS_TEXT_LENGTH_TEMP_ADDRESS, BFS_NAME_LENGTH_TEMP_ADDRESS + 4);
        assert_eq!(BFS_ABJAD_TEMP_ADDRESS, BFS_TEXT_LENGTH_TEMP_ADDRESS + 4);
        assert!(BFS_DATA_LBA_BASE + 53 < BFS_DISK_SECTORS);
    }

    #[test]
    fn protects_reserved_lba_zero_through_lba_4096() {
        let mut bfs = filesystem();
        let lba = bfs.save("أ", "محمي").unwrap();
        assert_eq!(lba, BFS_DATA_LBA_BASE + 1);
        assert!(lba > 2);
        assert_eq!(SECTOR_SIZE, 512);
        assert_eq!(BFS_HEADER_SIZE, 20);
    }
}
