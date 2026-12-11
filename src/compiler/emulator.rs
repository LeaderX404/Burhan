//! Minimal, dependency-free x86 payload interpreter for focused instruction tests.
//! It is not a BIOS/OS emulator; unsupported opcodes stop execution explicitly.

pub const RAM_SIZE: usize = 2 * 1024 * 1024;
pub const PAYLOAD_BASE: usize = 0x10_0000;
pub const VGA_BASE: usize = 0xA0000;
pub const VGA_SIZE: usize = 320 * 200;
pub const DEFAULT_STEP_LIMIT: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    Halted,
    StepLimit,
    UnsupportedOpcode(u8),
    MemoryFault(usize),
}

#[derive(Debug, Clone)]
pub struct BurhanEmulator {
    pub ram: Vec<u8>,
    /// Register order: EAX, EBX, ECX, EDX, ESI, EDI, ESP, EBP, EIP.
    pub registers: Vec<u32>,
    pub zero_flag: bool,
    pub vga: Vec<u8>,
    pub steps: usize,
    pub stop_reason: Option<StopReason>,
}

impl Default for BurhanEmulator {
    fn default() -> Self {
        let mut ram = vec![0; RAM_SIZE];
        // Initial stack near the top of the modeled RAM.
        Self {
            ram: std::mem::take(&mut ram),
            registers: vec![0; 9],
            zero_flag: false,
            vga: vec![0; VGA_SIZE],
            steps: 0,
            stop_reason: None,
        }
    }
}

impl BurhanEmulator {
    pub fn run_kernel(payload: &[u8]) -> Self {
        Self::run_kernel_with_limit(payload, DEFAULT_STEP_LIMIT)
    }

    pub fn run_kernel_with_limit(payload: &[u8], step_limit: usize) -> Self {
        let mut emu = Self::default();
        if PAYLOAD_BASE + payload.len() > emu.ram.len() {
            emu.stop_reason = Some(StopReason::MemoryFault(PAYLOAD_BASE + payload.len()));
            return emu;
        }
        emu.ram[PAYLOAD_BASE..PAYLOAD_BASE + payload.len()].copy_from_slice(payload);
        emu.registers[6] = (RAM_SIZE - 4) as u32; // ESP
        emu.registers[8] = PAYLOAD_BASE as u32; // EIP
        emu.execute(step_limit);
        emu
    }

    fn fetch8(&mut self) -> Option<u8> {
        let ip = self.registers[8] as usize;
        let value = *self.ram.get(ip)?;
        self.registers[8] = self.registers[8].wrapping_add(1);
        Some(value)
    }

    fn fetch32(&mut self) -> Option<u32> {
        let mut bytes = [0; 4];
        for b in &mut bytes { *b = self.fetch8()?; }
        Some(u32::from_le_bytes(bytes))
    }

    fn execute(&mut self, limit: usize) {
        while self.steps < limit {
            self.steps += 1;
            let Some(op) = self.fetch8() else {
                self.stop_reason = Some(StopReason::MemoryFault(self.registers[8] as usize));
                return;
            };
            match op {
                0xB8..=0xBF => {
                    let Some(v) = self.fetch32() else { self.fault(); return; };
                    self.registers[(op - 0xB8) as usize] = v;
                }
                0x05 => { // ADD EAX, imm32
                    let Some(v) = self.fetch32() else { self.fault(); return; };
                    let (r, _) = self.registers[0].overflowing_add(v);
                    self.registers[0] = r; self.zero_flag = r == 0;
                }
                0x2D => { // SUB EAX, imm32
                    let Some(v) = self.fetch32() else { self.fault(); return; };
                    let r = self.registers[0].wrapping_sub(v);
                    self.registers[0] = r; self.zero_flag = r == 0;
                }
                0x3D => { // CMP EAX, imm32
                    let Some(v) = self.fetch32() else { self.fault(); return; };
                    self.zero_flag = self.registers[0] == v;
                }
                0xEB => { let Some(d) = self.fetch8() else { self.fault(); return; }; self.rel8(d); }
                0xE9 => { let Some(d) = self.fetch32() else { self.fault(); return; }; self.registers[8] = self.registers[8].wrapping_add(d); }
                0x74 | 0x75 => {
                    let Some(d) = self.fetch8() else { self.fault(); return; };
                    if (op == 0x74 && self.zero_flag) || (op == 0x75 && !self.zero_flag) { self.rel8(d); }
                }
                0x50..=0x57 => { let v = self.registers[(op-0x50) as usize]; if !self.push(v) { self.fault(); return; } }
                0x58..=0x5F => { let Some(v) = self.pop() else { self.fault(); return; }; self.registers[(op-0x58) as usize] = v; }
                0xE8 => {
                    let Some(d) = self.fetch32() else { self.fault(); return; };
                    let ret = self.registers[8];
                    if !self.push(ret) { self.fault(); return; }
                    self.registers[8] = self.registers[8].wrapping_add(d);
                }
                0xC3 => { let Some(ip) = self.pop() else { self.fault(); return; }; self.registers[8] = ip; }
                0xA2 => { // MOV [imm32], AL — route physical VGA writes to framebuffer
                    let Some(addr) = self.fetch32() else { self.fault(); return; };
                    let value = self.registers[0] as u8;
                    if !self.write8(addr as usize, value) { self.fault_at(addr as usize); return; }
                }
                0xA3 => { // MOV [imm32], EAX
                    let Some(addr) = self.fetch32() else { self.fault(); return; };
                    let bytes = self.registers[0].to_le_bytes();
                    for (i,b) in bytes.into_iter().enumerate() {
                        if !self.write8(addr as usize + i, b) { self.fault_at(addr as usize + i); return; }
                    }
                }
                0xA1 => { // MOV EAX, [imm32]
                    let Some(addr) = self.fetch32() else { self.fault(); return; };
                    let Some(slice) = self.ram.get(addr as usize..addr as usize + 4) else { self.fault_at(addr as usize); return; };
                    self.registers[0] = u32::from_le_bytes(slice.try_into().unwrap());
                }
                0xCD => { // INT: basic software interrupt hook; INT 20h/21h/10h stop in this minimal core.
                    let Some(vector) = self.fetch8() else { self.fault(); return; };
                    if vector == 0x20 { self.stop_reason = Some(StopReason::Halted); return; }
                }
                _ => { self.stop_reason = Some(StopReason::UnsupportedOpcode(op)); return; }
            }
        }
        self.stop_reason = Some(StopReason::StepLimit);
    }

    fn rel8(&mut self, d: u8) {
        self.registers[8] = self.registers[8].wrapping_add((d as i8 as i32) as u32);
    }
    fn push(&mut self, v: u32) -> bool {
        let sp = self.registers[6].wrapping_sub(4) as usize;
        if sp + 4 > self.ram.len() { return false; }
        self.ram[sp..sp+4].copy_from_slice(&v.to_le_bytes());
        self.registers[6] = sp as u32; true
    }
    fn pop(&mut self) -> Option<u32> {
        let sp = self.registers[6] as usize;
        let b = self.ram.get(sp..sp+4)?;
        let v = u32::from_le_bytes(b.try_into().ok()?);
        self.registers[6] = self.registers[6].wrapping_add(4); Some(v)
    }
    fn write8(&mut self, addr: usize, v: u8) -> bool {
        let Some(cell) = self.ram.get_mut(addr) else { return false; };
        *cell = v;
        if (VGA_BASE..VGA_BASE + VGA_SIZE).contains(&addr) { self.vga[addr - VGA_BASE] = v; }
        true
    }
    fn fault(&mut self) { self.fault_at(self.registers[8] as usize); }
    fn fault_at(&mut self, addr: usize) { self.stop_reason = Some(StopReason::MemoryFault(addr)); }
    /// Render Mode 13h pixels as coarse ASCII luminance blocks for terminal inspection.
    pub fn render_ascii(&self) -> String {
        let mut out = String::new();
        for y in (0..200).step_by(4) {
            for x in (0..320).step_by(2) {
                let p = self.vga[y * 320 + x];
                out.push(if p == 0 { ' ' } else if p < 8 { '.' } else if p < 32 { '*' } else if p < 128 { 'o' } else { '#' });
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{BurhanEmulator, StopReason, VGA_BASE};

    #[test]
    fn executes_mov_add_and_relative_jump() {
        // MOV EAX, 7; ADD EAX, 5; JMP short +0; INT 20h
        let code = [0xB8,7,0,0,0, 0x05,5,0,0,0, 0xEB,0, 0xCD,0x20];
        let emu = BurhanEmulator::run_kernel_with_limit(&code, 32);
        assert_eq!(emu.registers[0], 12);
        assert_eq!(emu.stop_reason, Some(StopReason::Halted));
    }

    #[test]
    fn stores_a_byte_into_the_vga_framebuffer() {
        // MOV EAX, 0x2A; MOV [0xA0000], AL; INT 20h
        let code = [0xB8,0x2A,0,0,0, 0xA2,0,0,0x0A,0, 0xCD,0x20];
        let emu = BurhanEmulator::run_kernel(&code);
        assert_eq!(emu.vga[0], 0x2A);
        assert_eq!(emu.ram[VGA_BASE], 0x2A);
    }
}
