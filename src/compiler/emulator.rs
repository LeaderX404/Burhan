//! Dependency-free direct-payload interpreter for the x86-32 subset emitted by Burhan.
//!
//! This is deliberately not a PC/BIOS emulator. It starts at the kernel payload,
//! models flat 32-bit memory and Mode 13h VRAM, and stops at HLT/unsupported code.

pub const RAM_SIZE: usize = 2 * 1024 * 1024;
pub const PAYLOAD_BASE: usize = 0x10_0000;
pub const VGA_BASE: usize = 0xA0000;
pub const VGA_SIZE: usize = 320 * 200;
/// Disjoint guest buffers used by compiler.burhan for source input and x86 output.
pub const STAGE1_SOURCE_BASE: usize = 0x40000;
pub const STAGE1_OUTPUT_BASE: usize = 0x70000;
/// Keep the emitted x86 stream below the VGA framebuffer and the label table at 0x190000.
pub const STAGE1_OUTPUT_LIMIT: usize = VGA_BASE;
pub const STAGE1_MAX_SOURCE_SIZE: usize = STAGE1_OUTPUT_BASE - STAGE1_SOURCE_BASE - 1;
pub const STAGE1_MAX_OUTPUT_SIZE: usize = STAGE1_OUTPUT_LIMIT - STAGE1_OUTPUT_BASE;
/// Fixed result block written by compiler.burhan for the host-side loader.
pub const STAGE1_RESULT_BASE: usize = 0x001A_F000;
pub const STAGE1_RESULT_MAGIC: u32 = 0x3148_5242; // BRH1
pub const STAGE1_RESULT_SIZE: usize = 20;
pub const STAGE1_RESULT_STATUS_PENDING: u32 = 0;
pub const STAGE1_RESULT_STATUS_SUCCESS: u32 = 1;
pub const STAGE1_RESULT_STATUS_SOURCE_ERROR: u32 = 2;
pub const STAGE1_RESULT_STATUS_SEMANTIC_ERROR: u32 = 3;
pub const DEFAULT_STEP_LIMIT: usize = 2_000_000;
pub const VIRTUAL_DISK_SIZE: usize = 10 * 1024 * 1024;
pub const ATA_SECTOR_SIZE: usize = 512;

use super::bfs::{BfsError, SectorDevice};
use super::encoder::{is_cipher_payload, seal_payload, unseal_payload};

// x86 register encoding order is EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI.
// Public register storage keeps the requested order and translates at the boundary.
const X86_TO_SLOT: [usize; 8] = [0, 2, 3, 1, 6, 7, 4, 5];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    Halted,
    WaitingForInput,
    StepLimit,
    UnsupportedOpcode(u8),
    MemoryFault(usize),
    PasswordRequired,
    InvalidCiphertext,
    HellBurned,
}

#[derive(Debug, Clone, Copy)]
enum Operand {
    Register(u8),
    Memory(u32),
}

/// A raw 10 MiB, 20,480-sector disk shared by the ATA PIO model and BFS tests.
#[derive(Debug, Clone)]
pub struct VirtualDisk {
    bytes: Vec<u8>,
}

impl VirtualDisk {
    pub fn new() -> Self {
        Self { bytes: vec![0; VIRTUAL_DISK_SIZE] }
    }

    /// Initialize the virtual disk from an existing raw image of exactly 10 MiB.
    pub fn from_image(image: &[u8]) -> Result<Self, String> {
        if image.len() != VIRTUAL_DISK_SIZE {
            return Err(format!(
                "حجم صورة القرص {} بايت؛ المتوقع {} بايت.",
                image.len(),
                VIRTUAL_DISK_SIZE
            ));
        }
        Ok(Self { bytes: image.to_vec() })
    }

    pub fn len(&self) -> usize { self.bytes.len() }

    pub fn is_empty(&self) -> bool { self.bytes.is_empty() }

    pub fn as_bytes(&self) -> &[u8] { &self.bytes }

    pub fn read_sector(&self, lba: u32) -> Option<[u8; ATA_SECTOR_SIZE]> {
        let start = (lba as usize).checked_mul(ATA_SECTOR_SIZE)?;
        let bytes = self.bytes.get(start..start.checked_add(ATA_SECTOR_SIZE)?)?;
        let mut sector = [0u8; ATA_SECTOR_SIZE];
        sector.copy_from_slice(bytes);
        Some(sector)
    }

    pub fn write_sector(&mut self, lba: u32, sector: &[u8; ATA_SECTOR_SIZE]) -> bool {
        let Some(start) = (lba as usize).checked_mul(ATA_SECTOR_SIZE) else { return false; };
        let Some(target) = self.bytes.get_mut(start..start.saturating_add(ATA_SECTOR_SIZE)) else {
            return false;
        };
        target.copy_from_slice(sector);
        true
    }
}

impl Default for VirtualDisk {
    fn default() -> Self { Self::new() }
}

impl SectorDevice for VirtualDisk {
    fn sector_count(&self) -> u32 {
        (self.bytes.len() / ATA_SECTOR_SIZE).min(u32::MAX as usize) as u32
    }

    fn read_sector(&mut self, lba: u32) -> Result<[u8; ATA_SECTOR_SIZE], BfsError> {
        VirtualDisk::read_sector(self, lba)
            .ok_or_else(|| BfsError::Device(format!("LBA {lba} خارج قرص RAM.")))
    }

    fn write_sector(&mut self, lba: u32, sector: &[u8; ATA_SECTOR_SIZE]) -> Result<(), BfsError> {
        if VirtualDisk::write_sector(self, lba, sector) { Ok(()) }
        else { Err(BfsError::Device(format!("LBA {lba} خارج قرص RAM."))) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtaTransfer {
    Idle,
    Read,
    Write,
}

#[derive(Debug, Clone)]
pub struct BurhanEmulator {
    pub ram: Vec<u8>,
    /// Register order: EAX, EBX, ECX, EDX, ESI, EDI, ESP, EBP, EIP.
    pub registers: Vec<u32>,
    pub zero_flag: bool,
    pub carry_flag: bool,
    pub sign_flag: bool,
    pub overflow_flag: bool,
    pub vga: Vec<u8>,
    /// Bytes emitted by the guest terminal ABI (INT 30h, character in DL).
    pub console_output: Vec<u8>,
    pub virtual_disk: VirtualDisk,
    pub steps: usize,
    pub stop_reason: Option<StopReason>,
    /// حجم البرنامج الضيف بعد فك الحزمة، لا يشمل ترويسة التشفير.
    program_size: usize,
    /// مفتاح الجُمّل الذي قدّمه المستخدم لتشغيل الحزمة المشفّرة.
    hell_password: Option<String>,
    hell_active: bool,
    mutation_count: usize,
    direction_down: bool,
    pending_scan_codes: Vec<u8>,
    next_scan_code: usize,
    idtr_base: u32,
    idtr_limit: u16,
    interrupt_enabled: bool,
    ata_status: u8,
    ata_error: u8,
    ata_sector_count: u8,
    ata_lba_low: u8,
    ata_lba_mid: u8,
    ata_lba_high: u8,
    ata_drive_head: u8,
    ata_buffer: [u8; ATA_SECTOR_SIZE],
    ata_cursor: usize,
    ata_transfer: AtaTransfer,
}

impl Default for BurhanEmulator {
    fn default() -> Self {
        Self {
            ram: vec![0; RAM_SIZE],
            registers: vec![0; 9],
            zero_flag: false,
            carry_flag: false,
            sign_flag: false,
            overflow_flag: false,
            vga: vec![0; VGA_SIZE],
            console_output: Vec::new(),
            virtual_disk: VirtualDisk::new(),
            steps: 0,
            stop_reason: None,
            program_size: 0,
            hell_password: None,
            hell_active: false,
            mutation_count: 0,
            direction_down: false,
            pending_scan_codes: Vec::new(),
            next_scan_code: 0,
            idtr_base: 0,
            idtr_limit: 0,
            interrupt_enabled: false,
            ata_status: 0x40, // DRDY
            ata_error: 0,
            ata_sector_count: 1,
            ata_lba_low: 0,
            ata_lba_mid: 0,
            ata_lba_high: 0,
            ata_drive_head: 0xE0,
            ata_buffer: [0; ATA_SECTOR_SIZE],
            ata_cursor: 0,
            ata_transfer: AtaTransfer::Idle,
        }
    }
}

impl BurhanEmulator {
    pub fn run_kernel(payload: &[u8]) -> Self {
        Self::run_kernel_with_limit(payload, DEFAULT_STEP_LIMIT)
    }

    pub fn run_kernel_with_limit(payload: &[u8], step_limit: usize) -> Self {
        Self::run_kernel_with_scan_codes_and_limit(payload, &[], step_limit)
    }

    /// Run a guest compiler after loading a NUL-terminated UTF-8 source file at STAGE1_SOURCE_BASE.
    /// compiler.burhan reads the file from this guest RAM buffer and writes its x86-32 output
    /// at STAGE1_OUTPUT_BASE. The disjoint buffers keep input separate from output and VGA.
    /// The host only performs file-to-memory loading; parsing and emission happen in the guest.
    pub fn run_kernel_with_memory_input(payload: &[u8], input: &[u8], step_limit: usize) -> Self {
        let mut emu = Self::default();
        let Some(payload_end) = PAYLOAD_BASE.checked_add(payload.len()) else {
            emu.stop_reason = Some(StopReason::MemoryFault(usize::MAX));
            return emu;
        };
        let Some(input_end) = STAGE1_SOURCE_BASE.checked_add(input.len()) else {
            emu.stop_reason = Some(StopReason::MemoryFault(usize::MAX));
            return emu;
        };
        let input_end_with_nul = match input_end.checked_add(1) {
            Some(end) => end,
            None => {
                emu.stop_reason = Some(StopReason::MemoryFault(usize::MAX));
                return emu;
            }
        };

        if input.len() > STAGE1_MAX_SOURCE_SIZE
            || payload_end > emu.ram.len()
            || input_end_with_nul > STAGE1_OUTPUT_BASE
            || input_end_with_nul > emu.ram.len()
        {
            emu.stop_reason = Some(StopReason::MemoryFault(input_end_with_nul.max(payload_end)));
            return emu;
        }

        emu.ram[STAGE1_SOURCE_BASE..input_end].copy_from_slice(input);
        emu.ram[input_end] = 0;
        emu.ram[PAYLOAD_BASE..payload_end].copy_from_slice(payload);
        emu.program_size = payload.len();
        emu.set_reg(4, (RAM_SIZE - 16) as u32); // ESP
        emu.registers[8] = PAYLOAD_BASE as u32; // EIP
        emu.execute(step_limit);
        emu
    }

    /// Execute the payload and deliver the supplied Set-1 make scan codes through IRQ1.
    pub fn run_kernel_with_scan_codes(payload: &[u8], scan_codes: &[u8]) -> Self {
        Self::run_kernel_with_scan_codes_and_limit(payload, scan_codes, DEFAULT_STEP_LIMIT)
    }

    pub fn run_kernel_with_scan_codes_and_limit(
        payload: &[u8],
        scan_codes: &[u8],
        step_limit: usize,
    ) -> Self {
        Self::run_kernel_with_disk_and_limit(payload, scan_codes, VirtualDisk::new(), step_limit)
    }

    pub fn run_kernel_with_scan_codes_and_disk(
        payload: &[u8],
        scan_codes: &[u8],
        disk: VirtualDisk,
    ) -> Self {
        Self::run_kernel_with_disk_and_limit(payload, scan_codes, disk, DEFAULT_STEP_LIMIT)
    }

    /// تشغيل حزمة Burhan Cipher؛ يفك المحاكي الحزمة قبل نسخ التعليمات إلى RAM.
    pub fn run_kernel_with_key(payload: &[u8], key_root: &str) -> Self {
        Self::run_kernel_with_key_and_limit(payload, key_root, DEFAULT_STEP_LIMIT)
    }

    pub fn run_kernel_with_key_and_limit(
        payload: &[u8],
        key_root: &str,
        step_limit: usize,
    ) -> Self {
        Self::run_kernel_with_disk_and_key_and_limit(
            payload,
            &[],
            VirtualDisk::new(),
            Some(key_root),
            step_limit,
        )
    }

    pub fn run_kernel_with_scan_codes_and_key(
        payload: &[u8],
        scan_codes: &[u8],
        key_root: &str,
    ) -> Self {
        Self::run_kernel_with_disk_and_key_and_limit(
            payload,
            scan_codes,
            VirtualDisk::new(),
            Some(key_root),
            DEFAULT_STEP_LIMIT,
        )
    }

    pub fn run_kernel_with_disk_and_limit(
        payload: &[u8],
        scan_codes: &[u8],
        disk: VirtualDisk,
        step_limit: usize,
    ) -> Self {
        Self::run_kernel_with_disk_and_key_and_limit(
            payload,
            scan_codes,
            disk,
            None,
            step_limit,
        )
    }

    fn run_kernel_with_disk_and_key_and_limit(
        payload: &[u8],
        scan_codes: &[u8],
        disk: VirtualDisk,
        decryption_key: Option<&str>,
        step_limit: usize,
    ) -> Self {
        let mut emu = Self::default();
        emu.virtual_disk = disk;
        emu.pending_scan_codes = scan_codes.to_vec();
        let (decoded_payload, cipher_key) = if is_cipher_payload(payload) {
            let Some(key) = decryption_key else {
                emu.stop_reason = Some(StopReason::PasswordRequired);
                return emu;
            };
            let root: Vec<char> = key.chars().collect();
            match unseal_payload(payload, &root) {
                Ok(Some(decoded)) => (decoded, Some(key.to_owned())),
                Ok(None) | Err(_) => {
                    emu.stop_reason = Some(StopReason::InvalidCiphertext);
                    return emu;
                }
            }
        } else {
            (payload.to_vec(), None)
        };

        let Some(end) = PAYLOAD_BASE.checked_add(decoded_payload.len()) else {
            emu.stop_reason = Some(StopReason::MemoryFault(usize::MAX));
            return emu;
        };
        if end > emu.ram.len() {
            emu.stop_reason = Some(StopReason::MemoryFault(end));
            return emu;
        }

        emu.program_size = decoded_payload.len();
        emu.hell_password = cipher_key;
        emu.ram[PAYLOAD_BASE..end].copy_from_slice(&decoded_payload);
        emu.set_reg(4, (RAM_SIZE - 16) as u32); // ESP
        emu.registers[8] = PAYLOAD_BASE as u32;
        emu.execute(step_limit);
        emu
    }

    /// تصدير البرنامج الضيف الحالي كحزمة مشفّرة ذاتية الوصف.
    pub fn encrypt_current_program(&mut self, key_root: &str) -> Result<Vec<u8>, String> {
        if self.program_size == 0 {
            return Err("لا يوجد برنامج محمّل لتشفيره.".to_owned());
        }
        let end = PAYLOAD_BASE
            .checked_add(self.program_size)
            .ok_or_else(|| "نطاق البرنامج الضيف تجاوز الذاكرة.".to_owned())?;
        let program = self.ram
            .get(PAYLOAD_BASE..end)
            .ok_or_else(|| "نطاق البرنامج الضيف خارج RAM المحاكي.".to_owned())?;
        let root: Vec<char> = key_root.chars().collect();
        let sealed = seal_payload(program, &root)?;
        self.hell_password = Some(key_root.to_owned());
        Ok(sealed)
    }

    /// تبديل محدود لتعليمات معروفة داخل نطاق البرنامج الضيف فقط.
    /// لا يقرأ ولا يكتب خارج صورة البرنامج المحمّلة.
    pub fn mutate_instruction(&mut self, ip: usize) -> bool {
        let Some(program_end) = PAYLOAD_BASE.checked_add(self.program_size) else {
            return false;
        };
        if ip < PAYLOAD_BASE || ip >= program_end {
            return false;
        }

        let mut opcode_address = ip;
        for _ in 0..4 {
            if opcode_address >= program_end {
                return false;
            }
            let Some(prefix) = self.ram.get(opcode_address).copied() else {
                return false;
            };
            if prefix == 0x66 || prefix == 0xF3 {
                opcode_address += 1;
            } else {
                break;
            }
        }
        if opcode_address >= program_end {
            return false;
        }

        let replacement = match self.ram[opcode_address] {
            0x01 => 0x29, // ADD r/m32,r32 -> SUB r/m32,r32
            0x29 => 0x01,
            0x03 => 0x2B, // ADD r32,r/m32 -> SUB r32,r/m32
            0x2B => 0x03,
            0x89 => 0x31, // MOV r/m32,r32 -> XOR r/m32,r32
            0x31 => 0x89,
            0x8B => 0x33, // MOV r32,r/m32 -> XOR r32,r/m32
            0x33 => 0x8B,
            _ => return false,
        };
        self.ram[opcode_address] = replacement;
        self.mutation_count = self.mutation_count.saturating_add(1);
        true
    }

    /// None تعني أن البرنامج لم يضبط مفتاحاً؛ Some(false) تعني فشل المصادقة
    /// وقد نُفّذ المسح الافتراضي، وSome(true) تعني نجاحها.
    pub fn authenticate_hell_password(&mut self, candidate: &str) -> Option<bool> {
        let expected = self.hell_password.as_deref()?;
        if candidate == expected {
            Some(true)
        } else {
            self.burn_guest_memory();
            Some(false)
        }
    }

    /// «احرق» يمسح RAM المحاكي وذاكرة VGA الافتراضية فقط.
    /// لا يلمس ذاكرة المضيف أو ملفات النظام أو القرص الافتراضي.
    pub fn burn_guest_memory(&mut self) {
        self.ram.fill(0);
        self.vga.fill(0);
        self.registers.fill(0);
        self.pending_scan_codes.fill(0);
        self.ata_buffer.fill(0);
        self.program_size = 0;
        self.hell_password = None;
        self.hell_active = false;
        self.mutation_count = 0;
        self.next_scan_code = 0;
        self.steps = 0;
        self.zero_flag = false;
        self.carry_flag = false;
        self.sign_flag = false;
        self.overflow_flag = false;
        self.direction_down = false;
        self.interrupt_enabled = false;
        self.stop_reason = Some(StopReason::HellBurned);
    }

    pub fn is_hell_active(&self) -> bool {
        self.hell_active
    }

    pub fn mutation_count(&self) -> usize {
        self.mutation_count
    }

    #[inline]
    fn reg(&self, x86_index: u8) -> u32 {
        self.registers[X86_TO_SLOT[(x86_index & 7) as usize]]
    }

    #[inline]
    fn set_reg(&mut self, x86_index: u8, value: u32) {
        self.registers[X86_TO_SLOT[(x86_index & 7) as usize]] = value;
    }

    #[inline]
    fn eip(&self) -> u32 {
        self.registers[8]
    }

    #[inline]
    fn set_eip(&mut self, value: u32) {
        self.registers[8] = value;
    }

    fn fetch8(&mut self) -> Option<u8> {
        let address = self.eip() as usize;
        let value = *self.ram.get(address)?;
        self.set_eip(self.eip().wrapping_add(1));
        Some(value)
    }

    fn fetch16(&mut self) -> Option<u16> {
        let lo = self.fetch8()?;
        let hi = self.fetch8()?;
        Some(u16::from_le_bytes([lo, hi]))
    }

    fn fetch32(&mut self) -> Option<u32> {
        let bytes = [self.fetch8()?, self.fetch8()?, self.fetch8()?, self.fetch8()?];
        Some(u32::from_le_bytes(bytes))
    }

    fn read_u8(&self, address: u32) -> Option<u8> {
        self.ram.get(address as usize).copied()
    }

    fn read_u16(&self, address: u32) -> Option<u16> {
        let start = address as usize;
        let bytes = self.ram.get(start..start.checked_add(2)?)?;
        Some(u16::from_le_bytes(bytes.try_into().ok()?))
    }

    fn read_u32(&self, address: u32) -> Option<u32> {
        let start = address as usize;
        let bytes = self.ram.get(start..start.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn write_u16(&mut self, address: u32, value: u16) -> bool {
        let bytes = value.to_le_bytes();
        self.write_u8(address, bytes[0]) && self.write_u8(address.wrapping_add(1), bytes[1])
    }

    fn write_u8(&mut self, address: u32, value: u8) -> bool {
        let index = address as usize;
        let Some(cell) = self.ram.get_mut(index) else { return false; };
        *cell = value;
        if (VGA_BASE..VGA_BASE + VGA_SIZE).contains(&index) {
            self.vga[index - VGA_BASE] = value;
        }
        true
    }

    fn write_u32(&mut self, address: u32, value: u32) -> bool {
        let bytes = value.to_le_bytes();
        for (offset, byte) in bytes.into_iter().enumerate() {
            if !self.write_u8(address.wrapping_add(offset as u32), byte) {
                return false;
            }
        }
        true
    }

    fn read_reg8(&self, index: u8) -> u8 {
        let parent = if index < 4 { index } else { index - 4 };
        let shift = if index < 4 { 0 } else { 8 };
        (self.reg(parent) >> shift) as u8
    }

    fn write_reg8(&mut self, index: u8, value: u8) {
        let parent = if index < 4 { index } else { index - 4 };
        let shift = if index < 4 { 0 } else { 8 };
        let old = self.reg(parent);
        let mask = !(0xFFu32 << shift);
        self.set_reg(parent, (old & mask) | ((value as u32) << shift));
    }

    fn decode_rm(&mut self, modrm: u8) -> Option<Operand> {
        let mode = modrm >> 6;
        let rm = modrm & 7;
        if mode == 3 {
            return Some(Operand::Register(rm));
        }

        let mut base = 0u32;
        let mut has_base = true;
        if rm == 4 {
            let sib = self.fetch8()?;
            let scale = (sib >> 6) & 3;
            let index = (sib >> 3) & 7;
            let base_index = sib & 7;
            if index != 4 {
                base = base.wrapping_add(self.reg(index).wrapping_shl(scale as u32));
            }
            if mode == 0 && base_index == 5 {
                has_base = false;
            } else {
                base = base.wrapping_add(self.reg(base_index));
            }
        } else if mode == 0 && rm == 5 {
            has_base = false;
        } else {
            base = self.reg(rm);
        }

        let displacement = match mode {
            0 if !has_base => self.fetch32()? as i32,
            0 => 0,
            1 => self.fetch8()? as i8 as i32,
            2 => self.fetch32()? as i32,
            _ => return None,
        };
        Some(Operand::Memory(base.wrapping_add(displacement as u32)))
    }

    fn read_operand32(&self, operand: Operand) -> Option<u32> {
        match operand {
            Operand::Register(index) => Some(self.reg(index)),
            Operand::Memory(address) => self.read_u32(address),
        }
    }

    fn write_operand32(&mut self, operand: Operand, value: u32) -> bool {
        match operand {
            Operand::Register(index) => { self.set_reg(index, value); true }
            Operand::Memory(address) => self.write_u32(address, value),
        }
    }

    fn read_operand8(&self, operand: Operand) -> Option<u8> {
        match operand {
            Operand::Register(index) => Some(self.read_reg8(index)),
            Operand::Memory(address) => self.read_u8(address),
        }
    }

    fn write_operand8(&mut self, operand: Operand, value: u8) -> bool {
        match operand {
            Operand::Register(index) => { self.write_reg8(index, value); true }
            Operand::Memory(address) => self.write_u8(address, value),
        }
    }

    fn push(&mut self, value: u32) -> bool {
        let stack = self.reg(4).wrapping_sub(4);
        if !self.write_u32(stack, value) { return false; }
        self.set_reg(4, stack);
        true
    }

    fn pop(&mut self) -> Option<u32> {
        let stack = self.reg(4);
        let value = self.read_u32(stack)?;
        self.set_reg(4, stack.wrapping_add(4));
        Some(value)
    }

    fn set_logic_flags(&mut self, result: u32) {
        self.zero_flag = result == 0;
        self.sign_flag = result & 0x8000_0000 != 0;
        self.carry_flag = false;
        self.overflow_flag = false;
    }

    fn add32(&mut self, left: u32, right: u32) -> u32 {
        let (result, carry) = left.overflowing_add(right);
        self.carry_flag = carry;
        self.overflow_flag = (!(left ^ right) & (left ^ result)) & 0x8000_0000 != 0;
        self.zero_flag = result == 0;
        self.sign_flag = result & 0x8000_0000 != 0;
        result
    }

    fn sub32(&mut self, left: u32, right: u32) -> u32 {
        let (result, borrow) = left.overflowing_sub(right);
        self.carry_flag = borrow;
        self.overflow_flag = ((left ^ right) & (left ^ result)) & 0x8000_0000 != 0;
        self.zero_flag = result == 0;
        self.sign_flag = result & 0x8000_0000 != 0;
        result
    }

    fn condition(&self, condition: u8) -> bool {
        match condition & 0x0F {
            0x0 => self.overflow_flag,
            0x1 => !self.overflow_flag,
            0x2 => self.carry_flag,
            0x3 => !self.carry_flag,
            0x4 => self.zero_flag,
            0x5 => !self.zero_flag,
            0x6 => self.carry_flag || self.zero_flag,
            0x7 => !self.carry_flag && !self.zero_flag,
            0x8 => self.sign_flag,
            0x9 => !self.sign_flag,
            0xC => self.sign_flag != self.overflow_flag,
            0xD => self.sign_flag == self.overflow_flag,
            0xE => self.zero_flag || (self.sign_flag != self.overflow_flag),
            0xF => !self.zero_flag && (self.sign_flag == self.overflow_flag),
            _ => false,
        }
    }

    fn branch8(&mut self, displacement: u8) {
        self.set_eip(self.eip().wrapping_add((displacement as i8 as i32) as u32));
    }

    fn branch32(&mut self, displacement: u32) {
        self.set_eip(self.eip().wrapping_add(displacement));
    }

    fn fail(&mut self, address: usize) {
        self.stop_reason = Some(StopReason::MemoryFault(address));
    }

    fn ata_lba(&self) -> u32 {
        ((self.ata_drive_head as u32 & 0x0F) << 24)
            | ((self.ata_lba_high as u32) << 16)
            | ((self.ata_lba_mid as u32) << 8)
            | self.ata_lba_low as u32
    }

    fn ata_read_port(&self, port: u16) -> u8 {
        match port {
            0x1F1 => self.ata_error,
            0x1F2 => self.ata_sector_count,
            0x1F3 => self.ata_lba_low,
            0x1F4 => self.ata_lba_mid,
            0x1F5 => self.ata_lba_high,
            0x1F6 => self.ata_drive_head,
            0x1F7 | 0x3F6 => self.ata_status,
            _ => 0,
        }
    }

    fn ata_write_port(&mut self, port: u16, value: u8) {
        match port {
            0x1F2 => self.ata_sector_count = value,
            0x1F3 => self.ata_lba_low = value,
            0x1F4 => self.ata_lba_mid = value,
            0x1F5 => self.ata_lba_high = value,
            0x1F6 => self.ata_drive_head = value,
            0x1F7 => self.ata_command(value),
            _ => {}
        }
    }

    fn ata_command(&mut self, command: u8) {
        self.ata_error = 0;
        self.ata_cursor = 0;
        let lba = self.ata_lba();
        match command {
            0x20 if self.ata_sector_count == 1 => {
                if let Some(sector) = self.virtual_disk.read_sector(lba) {
                    self.ata_buffer = sector;
                    self.ata_transfer = AtaTransfer::Read;
                    self.ata_status = 0x48; // DRDY | DRQ
                } else {
                    self.ata_transfer = AtaTransfer::Idle;
                    self.ata_error = 0x04;
                    self.ata_status = 0x41; // DRDY | ERR
                }
            }
            0x30 if self.ata_sector_count == 1 => {
                if lba < self.virtual_disk.sector_count() {
                    self.ata_buffer.fill(0);
                    self.ata_transfer = AtaTransfer::Write;
                    self.ata_status = 0x48;
                } else {
                    self.ata_transfer = AtaTransfer::Idle;
                    self.ata_error = 0x04;
                    self.ata_status = 0x41;
                }
            }
            0xE7 => {
                self.ata_transfer = AtaTransfer::Idle;
                self.ata_status = 0x40; // FLUSH CACHE completes synchronously.
            }
            _ => {
                self.ata_transfer = AtaTransfer::Idle;
                self.ata_error = 0x04;
                self.ata_status = 0x41;
            }
        }
    }

    fn ata_read_word(&mut self) -> u16 {
        if self.ata_transfer != AtaTransfer::Read || self.ata_cursor + 2 > ATA_SECTOR_SIZE {
            return 0xFFFF;
        }
        let value = u16::from_le_bytes([
            self.ata_buffer[self.ata_cursor],
            self.ata_buffer[self.ata_cursor + 1],
        ]);
        self.ata_cursor += 2;
        if self.ata_cursor == ATA_SECTOR_SIZE {
            self.ata_transfer = AtaTransfer::Idle;
            self.ata_status = 0x40;
        }
        value
    }

    fn ata_write_word(&mut self, value: u16) {
        if self.ata_transfer != AtaTransfer::Write || self.ata_cursor + 2 > ATA_SECTOR_SIZE {
            self.ata_error = 0x04;
            self.ata_status = 0x41;
            return;
        }
        self.ata_buffer[self.ata_cursor..self.ata_cursor + 2]
            .copy_from_slice(&value.to_le_bytes());
        self.ata_cursor += 2;
        if self.ata_cursor == ATA_SECTOR_SIZE {
            let lba = self.ata_lba();
            if self.virtual_disk.write_sector(lba, &self.ata_buffer) {
                self.ata_transfer = AtaTransfer::Idle;
                self.ata_status = 0x40;
            } else {
                self.ata_transfer = AtaTransfer::Idle;
                self.ata_error = 0x04;
                self.ata_status = 0x41;
            }
        }
    }

    fn eflags_word(&self) -> u32 {
        0x2
            | (self.carry_flag as u32)
            | ((self.zero_flag as u32) << 6)
            | ((self.sign_flag as u32) << 7)
            | ((self.interrupt_enabled as u32) << 9)
            | ((self.overflow_flag as u32) << 11)
    }

    fn deliver_interrupt(&mut self, vector: u8) -> bool {
        let entry_offset = (vector as u32).wrapping_mul(8);
        if entry_offset + 7 > self.idtr_limit as u32 {
            return false;
        }
        let gate = self.idtr_base.wrapping_add(entry_offset);
        let Some(low) = self.read_u16(gate) else { self.fail(gate as usize); return false; };
        let Some(high) = self.read_u16(gate.wrapping_add(6)) else {
            self.fail(gate.wrapping_add(6) as usize);
            return false;
        };
        let target = (low as u32) | ((high as u32) << 16);
        if target == 0 { return false; }

        // x86 interrupt entry pushes EFLAGS, CS, then EIP (top of stack = EIP).
        if !self.push(self.eflags_word()) || !self.push(0x08) || !self.push(self.eip()) {
            self.fail(self.reg(4) as usize);
            return false;
        }
        self.interrupt_enabled = false;
        self.set_eip(target);
        true
    }

    fn execute(&mut self, limit: usize) {
        self.execute_with_services(limit, None);
    }

    /// Only the application driver can supply host services. Stage 1 and
    /// bare-metal images still run with no access to application I/O.
    pub(crate) fn run_application(
        payload: &[u8],
        limit: usize,
        services: &mut dyn FnMut(u32) -> Option<u32>,
    ) -> Option<StopReason> {
        if payload.is_empty() || payload.len() > STAGE1_MAX_OUTPUT_SIZE {
            return Some(StopReason::MemoryFault(PAYLOAD_BASE));
        }
        let mut emu = Self::default();
        emu.ram[PAYLOAD_BASE..PAYLOAD_BASE + payload.len()].copy_from_slice(payload);
        emu.program_size = payload.len();
        emu.set_reg(4, (RAM_SIZE - 16) as u32);
        emu.set_eip(PAYLOAD_BASE as u32);
        emu.execute_with_services(limit, Some(services));
        emu.stop_reason
    }

    fn execute_with_services(
        &mut self,
        limit: usize,
        mut services: Option<&mut dyn FnMut(u32) -> Option<u32>>,
    ) {
        while self.steps < limit {
            let Some(mut opcode) = self.fetch8() else { self.fail(self.eip() as usize); return; };

            // Generated-kernel prefixes: 66 selects 16-bit PIO words and F3
            // repeats string and ATA data-port transfers.
            let mut repeat = false;
            let mut operand16 = false;
            loop {
                match opcode {
                    0xF3 => { repeat = true; }
                    0x66 => { operand16 = true; }
                    _ => break,
                }
                let Some(next) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                opcode = next;
            }

            self.steps += 1;
            match opcode {
                0x90 => {} // NOP must not change EFLAGS or the direction flag.
                0xFC => self.direction_down = false,
                0xFD => self.direction_down = true,
                0xFA => self.interrupt_enabled = false,
                0xFB => self.interrupt_enabled = true,
                0xF4 => {
                    if self.interrupt_enabled
                        && self.next_scan_code < self.pending_scan_codes.len()
                    {
                        if self.deliver_interrupt(0x21) {
                            continue;
                        }
                        if self.stop_reason.is_some() { return; }
                    }
                    self.stop_reason = Some(StopReason::WaitingForInput);
                    return;
                }
                0xB0..=0xB7 => {
                    let Some(value) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    self.write_reg8(opcode - 0xB0, value);
                }
                0xB8..=0xBF => {
                    let Some(value) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                    self.set_reg(opcode - 0xB8, value);
                }
                0x40..=0x47 => {
                    let index = opcode - 0x40;
                    let old_carry = self.carry_flag;
                    let result = self.add32(self.reg(index), 1);
                    self.carry_flag = old_carry; // INC preserves CF.
                    self.set_reg(index, result);
                }
                0x48..=0x4F => {
                    let index = opcode - 0x48;
                    let old_carry = self.carry_flag;
                    let result = self.sub32(self.reg(index), 1);
                    self.carry_flag = old_carry; // DEC preserves CF.
                    self.set_reg(index, result);
                }
                0x50..=0x57 => {
                    if !self.push(self.reg(opcode - 0x50)) { self.fail(self.reg(4) as usize); return; }
                }
                0x58..=0x5F => {
                    let Some(value) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                    self.set_reg(opcode - 0x58, value);
                }
                0x60 => {
                    let old_sp = self.reg(4);
                    for value in [self.reg(0), self.reg(1), self.reg(2), self.reg(3), old_sp, self.reg(5), self.reg(6), self.reg(7)] {
                        if !self.push(value) { self.fail(self.reg(4) as usize); return; }
                    }
                }
                0x61 => {
                    for index in [7u8, 6, 5, 4, 3, 2, 1, 0] {
                        let Some(value) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                        if index != 4 { self.set_reg(index, value); }
                    }
                }
                0x68 | 0x6A => {
                    let value = if opcode == 0x68 {
                        let Some(value) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                        value
                    } else {
                        let Some(value) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                        (value as i8 as i32) as u32
                    };
                    if !self.push(value) { self.fail(self.reg(4) as usize); return; }
                }
                0x69 => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    let Some(source) = self.read_operand32(operand) else { self.fail(self.eip() as usize); return; };
                    let Some(immediate) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                    let destination = (modrm >> 3) & 7;
                    let result = (source as i32).wrapping_mul(immediate as i32) as u32;
                    self.set_reg(destination, result);
                    self.set_logic_flags(result);
                }
                0x89 | 0x8B | 0x31 | 0x33 | 0x01 | 0x03 | 0x29 | 0x2B | 0x39 | 0x3B | 0x85 | 0x09 | 0x0B => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    let reg_index = (modrm >> 3) & 7;
                    let rm_value = match self.read_operand32(operand) { Some(v) => v, None => { self.fail(self.eip() as usize); return; } };
                    let reg_value = self.reg(reg_index);
                    match opcode {
                        0x89 => { if !self.write_operand32(operand, reg_value) { self.fail(self.eip() as usize); return; } }
                        0x8B => self.set_reg(reg_index, rm_value),
                        0x31 | 0x33 => {
                            let result = rm_value ^ reg_value;
                            if opcode == 0x31 {
                                if !self.write_operand32(operand, result) { self.fail(self.eip() as usize); return; }
                            } else { self.set_reg(reg_index, result); }
                            self.set_logic_flags(result);
                        }
                        0x01 | 0x03 => {
                            let result = self.add32(if opcode == 0x01 { rm_value } else { reg_value }, if opcode == 0x01 { reg_value } else { rm_value });
                            if opcode == 0x01 {
                                if !self.write_operand32(operand, result) { self.fail(self.eip() as usize); return; }
                            } else { self.set_reg(reg_index, result); }
                        }
                        0x29 | 0x2B => {
                            let result = self.sub32(if opcode == 0x29 { rm_value } else { reg_value }, if opcode == 0x29 { reg_value } else { rm_value });
                            if opcode == 0x29 {
                                if !self.write_operand32(operand, result) { self.fail(self.eip() as usize); return; }
                            } else { self.set_reg(reg_index, result); }
                        }
                        0x39 | 0x3B => {
                            let (left, right) = if opcode == 0x39 { (rm_value, reg_value) } else { (reg_value, rm_value) };
                            let _ = self.sub32(left, right);
                        }
                        0x85 => self.set_logic_flags(rm_value & reg_value),
                        0x09 | 0x0B => {
                            let result = rm_value | reg_value;
                            if opcode == 0x09 {
                                if !self.write_operand32(operand, result) { self.fail(self.eip() as usize); return; }
                            } else { self.set_reg(reg_index, result); }
                            self.set_logic_flags(result);
                        }
                        _ => unreachable!(),
                    }
                }
                0x05 | 0x2D | 0x3D | 0xA9 => {
                    let Some(value) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                    match opcode {
                        0x05 => { let result = self.add32(self.reg(0), value); self.set_reg(0, result); }
                        0x2D => { let result = self.sub32(self.reg(0), value); self.set_reg(0, result); }
                        0x3D => { let _ = self.sub32(self.reg(0), value); }
                        0xA9 => self.set_logic_flags(self.reg(0) & value),
                        _ => unreachable!(),
                    }
                }
                0x80 | 0x81 | 0x83 => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    let extension = (modrm >> 3) & 7;
                    let immediate = match opcode {
                        0x80 => self.fetch8().map(u32::from),
                        0x81 => self.fetch32(),
                        _ => self.fetch8().map(|v| (v as i8 as i32) as u32),
                    };
                    let Some(immediate) = immediate else { self.fail(self.eip() as usize); return; };
                    let current = if opcode == 0x80 {
                        match self.read_operand8(operand) { Some(v) => v as u32, None => { self.fail(self.eip() as usize); return; } }
                    } else {
                        match self.read_operand32(operand) { Some(v) => v, None => { self.fail(self.eip() as usize); return; } }
                    };
                    let result = match extension {
                        0 => self.add32(current, immediate),
                        1 => { let r = current | immediate; self.set_logic_flags(r); r }
                        4 => { let r = current & immediate; self.set_logic_flags(r); r }
                        5 => self.sub32(current, immediate),
                        6 => { let r = current ^ immediate; self.set_logic_flags(r); r }
                        7 => { let _ = self.sub32(current, immediate); current }
                        _ => { self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode)); return; }
                    };
                    if extension != 7 {
                        let ok = if opcode == 0x80 { self.write_operand8(operand, result as u8) } else { self.write_operand32(operand, result) };
                        if !ok { self.fail(self.eip() as usize); return; }
                    }
                }
                0xC6 | 0xC7 => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    if (modrm >> 3) & 7 != 0 { self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode)); return; }
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    let ok = if opcode == 0xC6 {
                        match self.fetch8() { Some(v) => self.write_operand8(operand, v), None => false }
                    } else {
                        match self.fetch32() { Some(v) => self.write_operand32(operand, v), None => false }
                    };
                    if !ok { self.fail(self.eip() as usize); return; }
                }
                0xA0 | 0xA1 | 0xA2 | 0xA3 => {
                    let Some(address) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                    match opcode {
                        0xA0 => match self.read_u8(address) { Some(v) => self.write_reg8(0, v), None => { self.fail(address as usize); return; } },
                        0xA1 => match self.read_u32(address) { Some(v) => self.set_reg(0, v), None => { self.fail(address as usize); return; } },
                        0xA2 => if !self.write_u8(address, self.read_reg8(0)) { self.fail(address as usize); return; },
                        0xA3 => if !self.write_u32(address, self.reg(0)) { self.fail(address as usize); return; },
                        _ => unreachable!(),
                    }
                }
                0x3C => {
                    let Some(value) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let result = self.read_reg8(0).wrapping_sub(value);
                    self.zero_flag = result == 0;
                    self.sign_flag = result & 0x80 != 0;
                    self.carry_flag = self.read_reg8(0) < value;
                    self.overflow_flag = false;
                }
                0xA8 => {
                    let Some(value) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    self.set_logic_flags((self.read_reg8(0) & value) as u32);
                }
                0x88 | 0x8A => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    let reg_index = (modrm >> 3) & 7;
                    if opcode == 0x88 {
                        if !self.write_operand8(operand, self.read_reg8(reg_index)) { self.fail(self.eip() as usize); return; }
                    } else {
                        let Some(value) = self.read_operand8(operand) else { self.fail(self.eip() as usize); return; };
                        self.write_reg8(reg_index, value);
                    }
                }
                0xC1 | 0xD1 => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    let extension = (modrm >> 3) & 7;
                    let count = if opcode == 0xD1 { 1 } else {
                        match self.fetch8() { Some(v) => (v & 0x1F) as u32, None => { self.fail(self.eip() as usize); return; } }
                    };
                    let Some(value) = self.read_operand32(operand) else { self.fail(self.eip() as usize); return; };
                    let result = match extension {
                        4 => value.wrapping_shl(count),
                        5 => value.wrapping_shr(count),
                        7 => ((value as i32) >> count) as u32,
                        _ => { self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode)); return; }
                    };
                    self.set_logic_flags(result);
                    if !self.write_operand32(operand, result) { self.fail(self.eip() as usize); return; }
                }
                0xE2 => {
                    let Some(displacement) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let count = self.reg(1).wrapping_sub(1);
                    self.set_reg(1, count);
                    if count != 0 { self.branch8(displacement); }
                }
                0xEB => {
                    let Some(displacement) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    self.branch8(displacement);
                }
                0xE9 | 0xE8 => {
                    let Some(displacement) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                    if opcode == 0xE8 && !self.push(self.eip()) { self.fail(self.reg(4) as usize); return; }
                    self.branch32(displacement);
                }
                0x70..=0x7F => {
                    let Some(displacement) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    if self.condition(opcode & 0x0F) { self.branch8(displacement); }
                }
                0xC3 => {
                    let Some(address) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                    self.set_eip(address);
                }
                0xCF => {
                    let Some(address) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                    let Some(_cs) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                    let Some(flags) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                    self.set_eip(address);
                    self.carry_flag = flags & 1 != 0;
                    self.zero_flag = flags & (1 << 6) != 0;
                    self.sign_flag = flags & (1 << 7) != 0;
                    self.interrupt_enabled = flags & (1 << 9) != 0;
                    self.overflow_flag = flags & (1 << 11) != 0;
                }
                0xC2 => {
                    let Some(extra) = self.fetch16() else { self.fail(self.eip() as usize); return; };
                    let Some(address) = self.pop() else { self.fail(self.reg(4) as usize); return; };
                    self.set_eip(address);
                    self.set_reg(4, self.reg(4).wrapping_add(extra as u32));
                }
                0xCD => {
                    let Some(vector) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    if vector == 0x20 {
                        self.stop_reason = Some(StopReason::Halted);
                        return;
                    } else if vector == 0x30 {
                        // Burhan terminal ABI: MOV DL, byte; INT 30h.
                        self.console_output.push(self.read_reg8(2));
                    } else if vector == 0x31 {
                        let Some(call) = services.as_mut() else {
                            self.stop_reason = Some(StopReason::UnsupportedOpcode(vector));
                            return;
                        };
                        let Some(value) = call(self.reg(0)) else { return; };
                        self.set_reg(0, value);
                    } else if vector == 0x99 {
                        self.hell_active = true;
                        // يتغير أول opcode قابل للتحويل بعد INT 99h، داخل البرنامج الضيف فقط.
                        let target = self.eip() as usize;
                        self.mutate_instruction(target);
                    }
                    // المقاطعات الأخرى لا تنفذ أثراً خارج نموذج المحاكي.
                }
                0xE6 | 0xE7 => {
                    let Some(_port) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    // PIC/video control writes are inert in this direct execution model.
                }
                0xE4 | 0xEC => {
                    let port = if opcode == 0xE4 {
                        match self.fetch8() { Some(p) => p as u16, None => { self.fail(self.eip() as usize); return; } }
                    } else { self.reg(2) as u16 };
                    let value = if port == 0x60 && self.next_scan_code < self.pending_scan_codes.len() {
                        let value = self.pending_scan_codes[self.next_scan_code];
                        self.next_scan_code += 1;
                        value
                    } else {
                        self.ata_read_port(port)
                    };
                    self.write_reg8(0, value);
                }
                0xEE => {
                    let port = self.reg(2) as u16;
                    self.ata_write_port(port, self.read_reg8(0));
                }
                0xEF => {
                    let port = self.reg(2) as u16;
                    if port == 0x1F0 {
                        self.ata_write_word(self.reg(0) as u16);
                    }
                }
                0x6D | 0x6F => {
                    let port = self.reg(2) as u16;
                    if port != 0x1F0 {
                        self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode));
                        return;
                    }
                    let count = if repeat { self.reg(1) as usize } else { 1 };
                    let mut address = if opcode == 0x6D { self.reg(7) } else { self.reg(6) };
                    for _ in 0..count {
                        if opcode == 0x6D {
                            let word = self.ata_read_word();
                            if !self.write_u16(address, word) { self.fail(address as usize); return; }
                        } else {
                            let Some(word) = self.read_u16(address) else { self.fail(address as usize); return; };
                            self.ata_write_word(word);
                        }
                        address = if self.direction_down { address.wrapping_sub(2) } else { address.wrapping_add(2) };
                    }
                    if opcode == 0x6D { self.set_reg(7, address); }
                    else { self.set_reg(6, address); }
                    if repeat { self.set_reg(1, 0); }
                }
                0xAB | 0xAA => {
                    let count = if repeat { self.reg(1) as usize } else { 1 };
                    let width = if opcode == 0xAB { 4u32 } else { 1u32 };
                    let mut destination = self.reg(7);
                    for _ in 0..count {
                        let ok = if width == 4 { self.write_u32(destination, self.reg(0)) }
                                 else { self.write_u8(destination, self.read_reg8(0)) };
                        if !ok { self.fail(destination as usize); return; }
                        destination = if self.direction_down { destination.wrapping_sub(width) } else { destination.wrapping_add(width) };
                    }
                    self.set_reg(7, destination);
                    if repeat { self.set_reg(1, 0); }
                }
                0xFF => {
                    let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let extension = (modrm >> 3) & 7;
                    let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                    match extension {
                        0 | 1 => {
                            let Some(current) = self.read_operand32(operand) else { self.fail(self.eip() as usize); return; };
                            let old_carry = self.carry_flag;
                            let result = if extension == 0 {
                                current.wrapping_add(1)
                            } else {
                                current.wrapping_sub(1)
                            };
                            self.carry_flag = old_carry; // INC/DEC preserve CF.
                            self.zero_flag = result == 0;
                            self.sign_flag = result & 0x8000_0000 != 0;
                            if !self.write_operand32(operand, result) { self.fail(self.eip() as usize); return; }
                        }
                        2 => {
                            let Some(target) = self.read_operand32(operand) else { self.fail(self.eip() as usize); return; };
                            if !self.push(self.eip()) { self.fail(self.reg(4) as usize); return; }
                            self.set_eip(target);
                        }
                        4 => {
                            let Some(target) = self.read_operand32(operand) else { self.fail(self.eip() as usize); return; };
                            self.set_eip(target);
                        }
                        6 => {
                            let Some(value) = self.read_operand32(operand) else { self.fail(self.eip() as usize); return; };
                            if !self.push(value) { self.fail(self.reg(4) as usize); return; }
                        }
                        _ => { self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode)); return; }
                    }
                }
                0x0F => {
                    let Some(second) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    match second {
                        0x01 => {
                            let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                            let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                            // LIDT loads the descriptor table used by the synthetic IRQ1 path.
                            if ((modrm >> 3) & 7) == 3 {
                                if let Operand::Memory(address) = operand {
                                    let Some(limit) = self.read_u16(address) else { self.fail(address as usize); return; };
                                    let Some(base) = self.read_u32(address.wrapping_add(2)) else {
                                        self.fail(address.wrapping_add(2) as usize);
                                        return;
                                    };
                                    self.idtr_limit = limit;
                                    self.idtr_base = base;
                                }
                            }
                        }
                        0xB6 | 0xB7 => {
                            let Some(modrm) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                            let Some(operand) = self.decode_rm(modrm) else { self.fail(self.eip() as usize); return; };
                            let value = if second == 0xB6 {
                                match self.read_operand8(operand) { Some(v) => v as u32, None => { self.fail(self.eip() as usize); return; } }
                            } else {
                                self.stop_reason = Some(StopReason::UnsupportedOpcode(second)); return;
                            };
                            self.set_reg((modrm >> 3) & 7, value);
                        }
                        0x80..=0x8F => {
                            let Some(displacement) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                            if self.condition(second & 0x0F) { self.branch32(displacement); }
                        }
                        _ => { self.stop_reason = Some(StopReason::UnsupportedOpcode(second)); return; }
                    }
                }
                0x0C | 0x24 => {
                    let Some(value) = self.fetch8() else { self.fail(self.eip() as usize); return; };
                    let left = self.read_reg8(0);
                    let result = if opcode == 0x0C { left | value } else { left & value };
                    self.write_reg8(0, result);
                    self.zero_flag = result == 0;
                    self.sign_flag = result & 0x80 != 0;
                    self.carry_flag = false;
                    self.overflow_flag = false;
                }
                0x0D => {
                    let Some(value) = self.fetch32() else { self.fail(self.eip() as usize); return; };
                    let result = self.reg(0) | value;
                    self.set_reg(0, result);
                    self.set_logic_flags(result);
                }
                0xA7 => {
                    let mut source = self.reg(6);
                    let mut destination = self.reg(7);
                    let mut count = if repeat { self.reg(1) as usize } else { 1 };
                    while count > 0 {
                        let Some(left) = self.read_u32(source) else { self.fail(source as usize); return; };
                        let Some(right) = self.read_u32(destination) else { self.fail(destination as usize); return; };
                        let _ = self.sub32(left, right);
                        let delta = if self.direction_down { u32::MAX - 3 } else { 4 };
                        source = source.wrapping_add(delta);
                        destination = destination.wrapping_add(delta);
                        count -= 1;
                        if repeat && !self.zero_flag { break; }
                    }
                    self.set_reg(6, source);
                    self.set_reg(7, destination);
                    if repeat { self.set_reg(1, count as u32); }
                }
                0xA5 | 0xA4 => {
                    let count = if repeat { self.reg(1) as usize } else { 1 };
                    let width = if opcode == 0xA5 { 4u32 } else { 1u32 };
                    let mut source = self.reg(6);
                    let mut destination = self.reg(7);
                    for _ in 0..count {
                        let value = if width == 4 {
                            let Some(v) = self.read_u32(source) else { self.fail(source as usize); return; };
                            v
                        } else {
                            let Some(v) = self.read_u8(source) else { self.fail(source as usize); return; };
                            v as u32
                        };
                        let ok = if width == 4 { self.write_u32(destination, value) } else { self.write_u8(destination, value as u8) };
                        if !ok { self.fail(destination as usize); return; }
                        let delta = if self.direction_down { width.wrapping_neg() } else { width };
                        source = source.wrapping_add(delta);
                        destination = destination.wrapping_add(delta);
                    }
                    self.set_reg(6, source);
                    self.set_reg(7, destination);
                    if repeat { self.set_reg(1, 0); }
                }
                _ => {
                    self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode));
                    return;
                }
            }

            // An operand-size prefix is accepted only for the device transfer
            // opcodes above; avoid silently pretending to implement 16-bit ALU.
            if operand16 && !matches!(opcode, 0x6D | 0x6F) {
                self.stop_reason = Some(StopReason::UnsupportedOpcode(opcode));
                return;
            }
        }
        self.stop_reason = Some(StopReason::StepLimit);
    }

    /// Coarse Mode 13h preview. It is a pixel view, not OCR or a text decoder.
    pub fn render_ascii(&self) -> String {
        let mut output = String::new();
        for y in (0..200).step_by(2) {
            for x in (0..320).step_by(2) {
                let mut intensity = 0u8;
                for dy in 0..2 {
                    for dx in 0..2 {
                        intensity = intensity.max(self.vga[(y + dy) * 320 + x + dx]);
                    }
                }
                output.push(match intensity {
                    0 => ' ',
                    1..=7 => '.',
                    8..=31 => '*',
                    32..=127 => 'o',
                    _ => '#',
                });
            }
            output.push('\n');
        }
        output
    }
}


/// Small real-mode interpreter for the boot-time text-mode Hello World kernel.
///
/// This is deliberately limited to the exact 16-bit instructions used by the
/// bootstrap kernel. Unsupported instructions return an error without emitting
/// terminal-clear sequences or discarding caller-visible diagnostics.
pub fn emulate_real_mode_hello_world(payload: &[u8]) -> Result<(char, u8), String> {
    const VGA_TEXT_BASE: usize = 0xB8000;

    fn fetch_u8(code: &[u8], ip: &mut usize) -> Result<u8, String> {
        let value = *code
            .get(*ip)
            .ok_or_else(|| format!("انتهى كود النواة عند IP={:#06X}.", *ip))?;
        *ip += 1;
        Ok(value)
    }

    fn fetch_u16(code: &[u8], ip: &mut usize) -> Result<u16, String> {
        let low = fetch_u8(code, ip)?;
        let high = fetch_u8(code, ip)?;
        Ok(u16::from_le_bytes([low, high]))
    }

    let mut memory = vec![0u8; VGA_TEXT_BASE + 2];
    let mut ax = 0u16;
    let mut es = 0u16;
    let mut ip = 0usize;

    for _step in 0..32 {
        let instruction_ip = ip;
        let opcode = fetch_u8(payload, &mut ip)?;

        match opcode {
            0xB8 => {
                // MOV AX, imm16
                ax = fetch_u16(payload, &mut ip)?;
            }
            0x8E => {
                // MOV ES, AX (the ModRM byte must be C0).
                let modrm = fetch_u8(payload, &mut ip)?;
                if modrm != 0xC0 {
                    return Err(format!(
                        "تعليمة تحميل ES غير مدعومة عند IP={instruction_ip:#06X}: ModRM={modrm:#04X}."
                    ));
                }
                es = ax;
            }
            0x26 => {
                // ES override + MOV WORD PTR [disp16], imm16.
                let mov_opcode = fetch_u8(payload, &mut ip)?;
                let modrm = fetch_u8(payload, &mut ip)?;
                if mov_opcode != 0xC7 || modrm != 0x06 {
                    return Err(format!(
                        "تعليمة كتابة ذاكرة غير مدعومة عند IP={instruction_ip:#06X}."
                    ));
                }

                let offset = fetch_u16(payload, &mut ip)? as usize;
                let value = fetch_u16(payload, &mut ip)?;
                let physical = (es as usize)
                    .checked_mul(16)
                    .and_then(|base| base.checked_add(offset))
                    .ok_or_else(|| "عنوان الذاكرة تجاوز المجال.".to_owned())?;
                let target = memory
                    .get_mut(physical..physical.saturating_add(2))
                    .ok_or_else(|| format!("عنوان كتابة خارج الذاكرة: {physical:#X}."))?;
                target.copy_from_slice(&value.to_le_bytes());
            }
            0xF4 => {
                // HLT: inspect the text cell the kernel has just written.
                let character = memory[VGA_TEXT_BASE];
                let attribute = memory[VGA_TEXT_BASE + 1];
                if character == 0 {
                    return Err("توقفت النواة دون كتابة حرف إلى VGA Text Mode.".to_owned());
                }
                return Ok((char::from(character), attribute));
            }
            0xEB => {
                // JMP short rel8. Normally reached only if an interrupt resumes HLT.
                let displacement = fetch_u8(payload, &mut ip)? as i8;
                let next_ip = ip as isize + displacement as isize;
                if next_ip < 0 || next_ip as usize >= payload.len() {
                    return Err(format!("قفزة خارج حمولة النواة عند IP={instruction_ip:#06X}."));
                }
                ip = next_ip as usize;
            }
            unsupported => {
                return Err(format!(
                    "تعليمة Real Mode غير مدعومة: {unsupported:#04X} عند IP={instruction_ip:#06X}."
                ));
            }
        }
    }

    Err("تجاوز محاكي Real Mode حد التعليمات.".to_owned())
}

#[cfg(all(test, feature = "unit-tests"))]
mod real_mode_hello_world_tests {
    use super::emulate_real_mode_hello_world;

    const HELLO_KERNEL: [u8; 15] = [
        0xB8, 0x00, 0xB8, 0x8E, 0xC0, 0x26, 0xC7, 0x06,
        0x00, 0x00, 0x41, 0x0F, 0xF4, 0xEB, 0xFD,
    ];

    #[test]
    fn real_mode_kernel_writes_a_white_a_to_vga_text_mode() {
        assert_eq!(
            emulate_real_mode_hello_world(&HELLO_KERNEL).unwrap(),
            ('A', 0x0F)
        );
    }

    #[test]
    fn unsupported_real_mode_instruction_returns_a_visible_error() {
        let error = emulate_real_mode_hello_world(&[0x90]).unwrap_err();
        assert!(error.contains("0x90"));
        assert!(error.contains("IP=0x0000"));
    }
}

/// Recover the kernel's own 8x16 glyphs from Mode 13h pixels.
/// The renderer uses an exact binary foreground mask, so this is template
/// matching against Burhan's font atlas rather than generic OCR.
pub fn screen_text_preview(vga_memory: &[u8]) -> String {
    if vga_memory.len() < VGA_SIZE {
        return format!("ذاكرة VGA غير مكتملة: {} من {} بايت.", vga_memory.len(), VGA_SIZE);
    }

    let forms = [
        super::font::Form::Isolated,
        super::font::Form::Final,
        super::font::Form::Initial,
        super::font::Form::Medial,
    ];
    let mut candidates = Vec::<(char, [u8; 16])>::new();
    for character in super::font::ARABIC_LETTERS.into_iter().chain(['>', '?']) {
        for form in forms {
            let bitmap = super::font::bitmap_for(character, form);
            if !candidates.iter().any(|(_, existing)| *existing == bitmap) {
                candidates.push((character, bitmap));
            }
        }
    }

    let mut output = String::new();
    // Burhan's shell starts at scanline 8 and advances in 16-pixel rows.
    for y in (8..=184).step_by(16) {
        let mut cells = Vec::<char>::with_capacity(40);
        for x in (0..320).step_by(8) {
            let mut observed = [0u8; 16];
            let mut lit = false;
            for row in 0..16 {
                let mut bits = 0u8;
                for column in 0..8 {
                    let pixel = vga_memory[(y + row) * 320 + x + column];
                    if pixel != 0 {
                        bits |= 0x80 >> column;
                        lit = true;
                    }
                }
                observed[row] = bits;
            }

            if !lit {
                cells.push(' ');
            } else if let Some((character, _)) =
                candidates.iter().find(|(_, bitmap)| *bitmap == observed)
            {
                cells.push(*character);
            } else {
                cells.push('�');
            }
        }

        let first = cells.iter().position(|ch| *ch != ' ');
        let last = cells.iter().rposition(|ch| *ch != ' ');
        if let (Some(first), Some(last)) = (first, last) {
            let logical_line: String = cells[first..=last].iter().copied().rev().collect();
            let logical_line = logical_line.trim();
            if !logical_line.is_empty() {
                output.push_str(logical_line);
                output.push('\n');
            }
        }
    }
    output
}

/// Print a readable approximation of the Arabic text drawn by Burhan's VGA renderer.
pub fn print_screen_preview(vga_memory: &[u8]) {
    let preview = screen_text_preview(vga_memory);
    if preview.is_empty() {
        println!("(لا يوجد نص مرسوم في VGA حتى الآن)");
    } else {
        print!("{preview}");
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        BurhanEmulator, StopReason, STAGE1_MAX_OUTPUT_SIZE, STAGE1_MAX_SOURCE_SIZE,
        STAGE1_OUTPUT_BASE, STAGE1_OUTPUT_LIMIT, STAGE1_RESULT_BASE, STAGE1_RESULT_SIZE,
        STAGE1_SOURCE_BASE, VGA_BASE,
    };

    #[test]
    fn stage1_source_and_output_buffers_are_disjoint_and_bounded() {
        assert_eq!(STAGE1_SOURCE_BASE, 0x40000);
        assert_eq!(STAGE1_OUTPUT_BASE, 0x70000);
        assert_eq!(STAGE1_OUTPUT_LIMIT, VGA_BASE);
        assert_eq!(STAGE1_MAX_SOURCE_SIZE, 196_607);
        assert_eq!(STAGE1_MAX_OUTPUT_SIZE, 196_608);
        assert_eq!(
            STAGE1_SOURCE_BASE + STAGE1_MAX_SOURCE_SIZE + 1,
            STAGE1_OUTPUT_BASE
        );
        assert_eq!(
            STAGE1_OUTPUT_BASE + STAGE1_MAX_OUTPUT_SIZE,
            STAGE1_OUTPUT_LIMIT
        );
        assert!(STAGE1_OUTPUT_LIMIT < 0x190000);
        assert_eq!(STAGE1_RESULT_BASE, 0x1AF000);
        assert!(STAGE1_RESULT_BASE + STAGE1_RESULT_SIZE <= 0x1AFF00);
        assert!(STAGE1_RESULT_BASE >= 0x1A4580);
    }

    #[test]
    fn virtual_disk_is_ten_megabytes_and_round_trips_bfs_records() {
        use crate::compiler::bfs::BurhanFileSystem;
        let mut filesystem = BurhanFileSystem::new(super::VirtualDisk::new()).unwrap();
        assert_eq!(filesystem.device().len(), super::VIRTUAL_DISK_SIZE);
        assert_eq!(filesystem.save("احمد", "مرحبا").unwrap(), 4149);
        assert_eq!(filesystem.open("احمد").unwrap(), "مرحبا");
    }

    #[test]
    fn virtual_disk_can_be_seeded_from_the_minimal_bios_hello_image() {
        let code = crate::compiler::boot_sector::build_hello_world_kernel();
        let image = crate::compiler::boot_sector::build_bootable_image(code);
        let disk = super::VirtualDisk::from_image(&image).unwrap();
        assert_eq!(disk.len(), super::VIRTUAL_DISK_SIZE);
        assert_eq!(&disk.read_sector(0).unwrap()[510..512], &[0x55, 0xAA]);
        assert_eq!(
            disk.read_sector(1).unwrap().as_slice(),
            &image[super::ATA_SECTOR_SIZE..2 * super::ATA_SECTOR_SIZE]
        );
    }

    #[test]
    fn executes_mov_add_and_relative_jump_with_x86_register_encoding() {
        // MOV EAX, 7; ADD EAX, 5; JMP short +0; INT 20h.
        let code = [0xB8, 7, 0, 0, 0, 0x05, 5, 0, 0, 0, 0xEB, 0, 0xCD, 0x20];
        let emulator = BurhanEmulator::run_kernel_with_limit(&code, 32);
        assert_eq!(emulator.registers[0], 12);
        assert_eq!(emulator.stop_reason, Some(StopReason::Halted));
    }

    #[test]
    fn maps_x86_bf_encoding_to_edi_not_ebp() {
        // MOV EDI, 0xA0000; INT 20h.
        let code = [0xBF, 0x00, 0x00, 0x0A, 0x00, 0xCD, 0x20];
        let emulator = BurhanEmulator::run_kernel(&code);
        assert_eq!(emulator.registers[5], VGA_BASE as u32);
        assert_eq!(emulator.registers[7], 0);
    }

    #[test]
    fn stores_a_byte_into_the_vga_framebuffer() {
        // MOV EAX, 0x2A; MOV [0xA0000], AL; INT 20h.
        let code = [0xB8, 0x2A, 0, 0, 0, 0xA2, 0, 0, 0x0A, 0, 0xCD, 0x20];
        let emulator = BurhanEmulator::run_kernel(&code);
        assert_eq!(emulator.vga[0], 0x2A);
        assert_eq!(emulator.ram[VGA_BASE], 0x2A);
    }

    #[test]
    fn delivers_set1_scan_code_through_generated_irq1_handler() {
        let payload = crate::compiler::mujammi::compile_baremetal_program(
            crate::compiler::shell::default_kernel_program(),
        ).unwrap();
        let emulator = BurhanEmulator::run_kernel_with_scan_codes(&payload, &[0x21]); // Arabic ب
        assert_eq!(emulator.stop_reason, Some(StopReason::WaitingForInput));
        let line_start = crate::compiler::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS as usize;
        let typed = u32::from_le_bytes(
            emulator.ram[line_start..line_start + 4].try_into().unwrap(),
        );
        assert_eq!(typed, 'ب' as u32);
    }

    #[test]
    fn reconstructs_arabic_prompt_from_the_original_vga_glyph_atlas() {
        let payload = crate::compiler::mujammi::compile_baremetal_program(
            crate::compiler::shell::default_kernel_program(),
        ).unwrap();
        let emulator = BurhanEmulator::run_kernel(&payload);
        let preview = super::screen_text_preview(&emulator.vga);
        assert!(preview.contains("برهان"), "preview was: {preview:?}");
    }

    fn scans_for_arabic_input(line: &str) -> Vec<u8> {
        line.chars().map(|character| {
            crate::compiler::keyboard::KEY_MAP
                .iter()
                .find(|entry| entry.arabic == character)
                .map(|entry| entry.scan_code)
                .unwrap_or_else(|| panic!("no Set-1 mapping for {character:?}"))
        }).collect()
    }

    #[test]
    fn generated_kernel_saves_and_reopens_bfs_records_through_virtual_ata_pio() {
        let payload = crate::compiler::mujammi::compile_baremetal_program(
            crate::compiler::shell::default_kernel_program(),
        ).unwrap();
        let keys = scans_for_arabic_input("احفظ احمد مرحبا\nافتح احمد\n");
        let emulator = BurhanEmulator::run_kernel_with_scan_codes(&payload, &keys);

        assert_eq!(emulator.stop_reason, Some(StopReason::WaitingForInput));
        let sector = emulator.virtual_disk.read_sector(4096 + 53).unwrap();
        assert_eq!(&sector[..4], b"BFS1");
        assert_eq!(u32::from_le_bytes(sector[8..12].try_into().unwrap()), 53);
        let mut filesystem = crate::compiler::bfs::BurhanFileSystem::new(
            emulator.virtual_disk.clone(),
        ).unwrap();
        assert_eq!(filesystem.open("احمد").unwrap(), "مرحبا");
        let preview = super::screen_text_preview(&emulator.vga);
        assert!(preview.contains("مرحبا"), "screen preview was: {preview:?}");
    }

    #[test]
    fn generated_kernel_jump_command_transfers_control_to_a_named_label() {
        let source = "اطبع \"برهان> \"\nاقفز إلى تخطي\nهدف:\nارسم \"نجاح\" في 312، 72\nتخطي:";
        let payload = crate::compiler::mujammi::compile_baremetal_program(source).unwrap();
        let keys = scans_for_arabic_input("اقفز هدف\n");
        let emulator = BurhanEmulator::run_kernel_with_scan_codes(&payload, &keys);
        let line_length = crate::compiler::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS as usize;
        assert_eq!(
            u32::from_le_bytes(emulator.ram[line_length..line_length + 4].try_into().unwrap()),
            0,
            "a completed jump command must clear the shell input buffer",
        );
        let preview = super::screen_text_preview(&emulator.vga);
        assert!(preview.contains("نجاح"), "screen preview was: {preview:?}");
    }

    #[test]
    fn generated_default_kernel_draws_before_waiting_for_keyboard_input() {
        let payload = crate::compiler::mujammi::compile_baremetal_program(
            crate::compiler::shell::default_kernel_program(),
        ).unwrap();
        let emulator = BurhanEmulator::run_kernel(&payload);
        assert_eq!(emulator.stop_reason, Some(StopReason::WaitingForInput));
        assert!(emulator.vga.iter().any(|pixel| *pixel != 0));
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod sovereignty_tests {
    use super::{BurhanEmulator, StopReason, PAYLOAD_BASE};
    use crate::compiler::encoder::seal_payload;

    #[test]
    fn int_99_activates_hell_and_changes_add_into_sub() {
        // MOV EAX,7; MOV EBX,5; INT 99h; ADD EBX,EAX; INT 20h.
        let code = [
            0xB8, 7, 0, 0, 0,
            0xBB, 5, 0, 0, 0,
            0xCD, 0x99,
            0x01, 0xC3,
            0xCD, 0x20,
        ];
        let emulator = BurhanEmulator::run_kernel(&code);
        assert!(emulator.is_hell_active());
        assert_eq!(emulator.mutation_count(), 1);
        assert_eq!(emulator.ram[PAYLOAD_BASE + 12], 0x29);
        assert_eq!(emulator.registers[1], (-2i32) as u32);
        assert_eq!(emulator.stop_reason, Some(StopReason::Halted));
    }

    #[test]
    fn mutation_refuses_addresses_outside_the_loaded_guest_program() {
        let code = [0x01, 0xC3, 0xCD, 0x20];
        let mut emulator = BurhanEmulator::run_kernel(&code);
        assert!(!emulator.mutate_instruction(0));
        assert!(!emulator.mutate_instruction(PAYLOAD_BASE + code.len()));
        assert_eq!(emulator.ram[PAYLOAD_BASE], 0x01);
    }

    #[test]
    fn encrypted_payload_requires_a_key_then_decrypts_before_execution() {
        let plain = [0xB8, 9, 0, 0, 0, 0xCD, 0x20];
        let sealed = seal_payload(&plain, &['ح', 'ي', 'ي']).unwrap();

        let locked = BurhanEmulator::run_kernel(&sealed);
        assert_eq!(locked.stop_reason, Some(StopReason::PasswordRequired));
        assert_eq!(locked.steps, 0);

        let emulator = BurhanEmulator::run_kernel_with_key(&sealed, "حيي");
        assert_eq!(emulator.registers[0], 9);
        assert_eq!(emulator.stop_reason, Some(StopReason::Halted));
        assert_eq!(emulator.ram[PAYLOAD_BASE], 0xB8);
    }

    #[test]
    fn wrong_key_is_rejected_before_guest_execution() {
        let sealed = seal_payload(&[0xCD, 0x20], &['ح', 'ي', 'ي']).unwrap();
        let emulator = BurhanEmulator::run_kernel_with_key(&sealed, "كتب");
        assert_eq!(emulator.stop_reason, Some(StopReason::InvalidCiphertext));
        assert_eq!(emulator.steps, 0);
    }

    #[test]
    fn guest_stage1_compiler_reads_hello_from_memory_emits_x86_and_executes_it() {
        use super::{DEFAULT_STEP_LIMIT, STAGE1_OUTPUT_BASE};

        let mut compiler_payload = vec![0x90; 4096];
        compiler_payload.extend_from_slice(include_bytes!("../bin/bootstrap_compiler.bin"));
        let source_file = std::fs::read("examples/hello.burhan").unwrap();

        // The host only loads the file bytes into a fixed guest-RAM input buffer.
        let compiler = BurhanEmulator::run_kernel_with_memory_input(
            compiler_payload.as_slice(),
            &source_file,
            DEFAULT_STEP_LIMIT,
        );
        assert_eq!(
            compiler.stop_reason,
            Some(StopReason::Halted),
            "Stage 1 compiler did not terminate: {:?}",
            compiler.stop_reason,
        );
        assert!(compiler.steps > 0);

        // EDI is the end of the generated stream; INT 20h occupies the next two bytes.
        let output_end = compiler.registers[5] as usize;
        assert!(output_end >= STAGE1_OUTPUT_BASE + 2);
        let output_len = output_end - STAGE1_OUTPUT_BASE + 2;
        let generated = compiler.ram[STAGE1_OUTPUT_BASE..STAGE1_OUTPUT_BASE + output_len].to_vec();

        let execution = BurhanEmulator::run_kernel(&generated);
        assert_eq!(execution.stop_reason, Some(StopReason::Halted));
        assert_eq!(execution.console_output, "التحية".as_bytes());
    }

    #[test]
    fn hell_burn_wipes_only_virtual_ram_and_vga_state() {
        let sealed = seal_payload(&[0xCD, 0x20], &['ح', 'ي', 'ي']).unwrap();
        let mut emulator = BurhanEmulator::run_kernel_with_key(&sealed, "حيي");
        assert_eq!(emulator.authenticate_hell_password("كتب"), Some(false));
        assert!(emulator.ram.iter().all(|byte| *byte == 0));
        assert!(emulator.vga.iter().all(|pixel| *pixel == 0));
        assert_eq!(emulator.stop_reason, Some(StopReason::HellBurned));
    }
}
