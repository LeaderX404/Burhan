//! المُجمّع العربي، محلّل العلامات، ومولّد مقاطع الكود والبيانات والذاكرة.
//!
//! يدعم النصوص الثابتة، المتغيرات ذات عناوين Abjad، القراءة من stdin،
//! مع مسار bare-metal مستقل؛ تبقى واجهة ELF القديمة للتوافق الخلفي فقط.

use std::collections::HashMap;

use super::encoder::{encode_to_bytes, Resolver};
use super::elf_builder::{
    bss_file_offset, data_file_offset, file_offset_to_vaddr, ELF_CODE_FILE_OFFSET,
};

pub const VARIABLE_VALUE_CAPACITY: usize = 64;
pub const VARIABLE_READ_CAPACITY: usize = 64;
pub const VARIABLE_LENGTH_SIZE: usize = 8;
/// Legacy layout constant retained for callers; new variables use per-value sizing.
pub const VARIABLE_SLOT_SIZE: usize = VARIABLE_VALUE_CAPACITY + VARIABLE_LENGTH_SIZE;
const MAX_VARIABLE_NAME_CHARS: usize = 64;

/// حجم صفحة وحدة إدارة الذاكرة الأبجدية.
pub const ABJAD_PAGE_SIZE: usize = 4096;

/// First physical page reserved for variables in the bare-metal kernel.
/// The stage-two hardware MMU identity-maps this range before entering the kernel.
pub const ABJAD_KERNEL_BSS_BASE: u32 = 0x0060_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbjadPageKind {
    Roots,
    Weights,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbjadPageEntry {
    pub kind: AbjadPageKind,
    pub logical_id: u64,
    pub physical_page: usize,
    pub page_count: usize,
    pub owner: String,
}

/// MMU برمجية للمترجم: تترجم هويات الجذور والأوزان إلى صفحات .bss.
/// ليست بديلاً عن جداول صفحات المعالج CR3؛ إنها طبقة ترجمة وقت الترجمة.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbjadMMU {
    pub page_size: usize,
    pub page_table: Vec<AbjadPageEntry>,
    root_page_count: usize,
    weight_page_count: usize,
}

impl AbjadMMU {
    pub fn new() -> Self {
        Self {
            page_size: ABJAD_PAGE_SIZE,
            page_table: Vec::new(),
            root_page_count: 0,
            weight_page_count: 0,
        }
    }

    fn pages_for(&self, bytes: usize) -> Result<usize, String> {
        let rounded = bytes.max(1).checked_add(self.page_size - 1)
            .ok_or_else(|| "حجم تخصيص الصفحة تجاوز المجال.".to_owned())?;
        Ok(rounded / self.page_size)
    }

    fn map_page_region(
        &mut self,
        kind: AbjadPageKind,
        logical_id: u64,
        owner: &str,
        bytes: usize,
    ) -> Result<usize, String> {
        if self.page_table.iter().any(|entry| entry.kind == kind && entry.logical_id == logical_id) {
            return Err(format!("هوية الصفحة «{owner}» مسجلة مسبقاً في جدول AbjadMMU."));
        }
        if kind == AbjadPageKind::Roots && self.weight_page_count != 0 {
            return Err("يجب إكمال ربط صفحات الجذور قبل بدء قسم صفحات الأوزان.".to_owned());
        }

        let page_count = self.pages_for(bytes)?;
        let physical_page = match kind {
            AbjadPageKind::Roots => self.root_page_count,
            AbjadPageKind::Weights => self.root_page_count.checked_add(self.weight_page_count)
                .ok_or_else(|| "عدد صفحات AbjadMMU تجاوز المجال.".to_owned())?,
        };
        let next = physical_page.checked_add(page_count)
            .ok_or_else(|| "عدد صفحات AbjadMMU تجاوز المجال.".to_owned())?;

        self.page_table.push(AbjadPageEntry {
            kind,
            logical_id,
            physical_page,
            page_count,
            owner: owner.to_owned(),
        });

        match kind {
            AbjadPageKind::Roots => self.root_page_count = next,
            AbjadPageKind::Weights => self.weight_page_count = self.weight_page_count
                .checked_add(page_count)
                .ok_or_else(|| "عدد صفحات الأوزان تجاوز المجال.".to_owned())?,
        }

        physical_page.checked_mul(self.page_size)
            .ok_or_else(|| "العنوان الفيزيائي داخل .bss تجاوز المجال.".to_owned())
    }

    pub fn map_root(&mut self, abjad_identity: u64, name: &str, bytes: usize) -> Result<usize, String> {
        if abjad_identity == 0 {
            return Err("لا يمكن ربط هوية جذر أبجدية صفرية.".to_owned());
        }
        self.map_page_region(AbjadPageKind::Roots, abjad_identity, name, bytes)
    }

    pub fn map_weight(&mut self, weight_identity: u64, weight_name: &str, bytes: usize) -> Result<usize, String> {
        if weight_identity == 0 {
            return Err("لا يمكن ربط هوية وزن صرفي صفرية.".to_owned());
        }
        self.map_page_region(AbjadPageKind::Weights, weight_identity, weight_name, bytes)
    }

    pub fn map_weight_pattern(&mut self, weight_name: &str, bytes: usize) -> Result<usize, String> {
        self.map_weight(stable_weight_identity(weight_name), weight_name, bytes)
    }

    pub fn translate(&self, kind: AbjadPageKind, logical_id: u64, page_offset: usize) -> Option<usize> {
        let entry = self.page_table.iter()
            .find(|entry| entry.kind == kind && entry.logical_id == logical_id)?;
        let capacity = entry.page_count.checked_mul(self.page_size)?;
        if page_offset >= capacity {
            return None;
        }
        entry.physical_page.checked_mul(self.page_size)?.checked_add(page_offset)
    }

    pub fn bss_size(&self) -> usize {
        (self.root_page_count + self.weight_page_count) * self.page_size
    }

    pub fn root_pages(&self) -> usize {
        self.root_page_count
    }

    pub fn weight_pages(&self) -> usize {
        self.weight_page_count
    }
}

impl Default for AbjadMMU {
    fn default() -> Self {
        Self::new()
    }
}

/// Physical page-table entry for the kernel's Abjad address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbjadPhysicalPageEntry {
    pub kind: AbjadPageKind,
    pub logical_id: u64,
    pub virtual_base: u32,
    pub physical_base: u32,
    pub page_count: u32,
    pub owner: String,
}

/// Kernel-side allocator assigning Abjad virtual pages to physical .bss frames.
/// Generated x86 PTEs perform the virtual-to-physical translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbjadPageTable {
    pub entries: Vec<AbjadPhysicalPageEntry>,
    pub page_size: u32,
    physical_base: u32,
    root_page_count: u32,
    weight_page_count: u32,
}

impl AbjadPageTable {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            page_size: ABJAD_PAGE_SIZE as u32,
            physical_base: ABJAD_KERNEL_BSS_BASE,
            root_page_count: 0,
            weight_page_count: 0,
        }
    }

    fn pages_for(&self, bytes: usize) -> Result<u32, String> {
        let rounded = bytes.max(1)
            .checked_add(self.page_size as usize - 1)
            .ok_or_else(|| "حجم صفحة Abjad تجاوز المجال.".to_owned())?;
        u32::try_from(rounded / self.page_size as usize)
            .map_err(|_| "عدد صفحات Abjad تجاوز 32-bit.".to_owned())
    }

    fn map_region(
        &mut self,
        kind: AbjadPageKind,
        logical_id: u64,
        owner: &str,
        bytes: usize,
    ) -> Result<u32, String> {
        if logical_id == 0 {
            return Err("لا تقبل خريطة Abjad هوية منطقية صفرية.".to_owned());
        }
        if self.entries.iter().any(|entry| entry.kind == kind && entry.logical_id == logical_id) {
            return Err(format!("هوية Abjad «{owner}» مسجلة مسبقاً."));
        }
        if kind == AbjadPageKind::Roots && self.weight_page_count != 0 {
            return Err("يجب إكمال صفحات الجذور قبل صفحات الأوزان.".to_owned());
        }

        let page_count = self.pages_for(bytes)?;
        let page_index = match kind {
            AbjadPageKind::Roots => self.root_page_count,
            AbjadPageKind::Weights => self.root_page_count
                .checked_add(self.weight_page_count)
                .ok_or_else(|| "عدد صفحات Abjad تجاوز المجال.".to_owned())?,
        };
        let byte_offset = page_index.checked_mul(self.page_size)
            .ok_or_else(|| "إزاحة صفحة Abjad تجاوزت المجال.".to_owned())?;
        if page_index.checked_add(page_count)
            .is_none_or(|end| end > super::mmu::STATIC_VIRTUAL_PAGE_COUNT)
        {
            return Err("تجاوزت التخصيصات الثابتة حدها؛ المساحة المتبقية محجوزة للترحيل عند الطلب.".to_owned());
        }
        let physical_base = self.physical_base.checked_add(byte_offset)
            .ok_or_else(|| "عنوان صفحة Abjad الفيزيائي تجاوز المجال.".to_owned())?;
        let virtual_base = super::boot_sector::ABJAD_KERNEL_VIRTUAL_BASE
            .checked_add(byte_offset)
            .ok_or_else(|| "عنوان صفحة Abjad الافتراضي تجاوز المجال.".to_owned())?;
        let next_page = page_index.checked_add(page_count)
            .ok_or_else(|| "عدد صفحات Abjad تجاوز المجال.".to_owned())?;
        let physical_end = self.physical_base.checked_add(
            next_page.checked_mul(self.page_size)
                .ok_or_else(|| "نهاية صفحات Abjad تجاوزت المجال.".to_owned())?
        ).ok_or_else(|| "نهاية صفحات Abjad تجاوزت المجال.".to_owned())?;
        if physical_end > super::boot_sector::IDENTITY_MAPPED_BYTES {
            return Err("تخصيص Abjad يتجاوز نطاق الذاكرة الذي ربطته جداول x86.".to_owned());
        }

        self.entries.push(AbjadPhysicalPageEntry {
            kind,
            logical_id,
            virtual_base,
            physical_base,
            page_count,
            owner: owner.to_owned(),
        });
        match kind {
            AbjadPageKind::Roots => self.root_page_count = next_page,
            AbjadPageKind::Weights => {
                self.weight_page_count = self.weight_page_count.checked_add(page_count)
                    .ok_or_else(|| "عدد صفحات الأوزان تجاوز المجال.".to_owned())?;
            }
        }
        Ok(virtual_base)
    }

    pub fn map_root(&mut self, logical_id: u64, name: &str, bytes: usize) -> Result<u32, String> {
        self.map_region(AbjadPageKind::Roots, logical_id, name, bytes)
    }

    pub fn map_weight(&mut self, logical_id: u64, pattern: &str, bytes: usize) -> Result<u32, String> {
        self.map_region(AbjadPageKind::Weights, logical_id, pattern, bytes)
    }

    pub fn map_weight_pattern(&mut self, pattern: &str, bytes: usize) -> Result<u32, String> {
        self.map_weight(stable_weight_identity(pattern), pattern, bytes)
    }

    pub fn translate(
        &self,
        kind: AbjadPageKind,
        logical_id: u64,
        page_offset: u32,
    ) -> Option<u32> {
        let entry = self.entries.iter()
            .find(|entry| entry.kind == kind && entry.logical_id == logical_id)?;
        let capacity = entry.page_count.checked_mul(self.page_size)?;
        if page_offset >= capacity {
            return None;
        }
        entry.virtual_base.checked_add(page_offset)
    }

    pub fn translate_physical(
        &self,
        kind: AbjadPageKind,
        logical_id: u64,
        page_offset: u32,
    ) -> Option<u32> {
        let entry = self.entries.iter()
            .find(|entry| entry.kind == kind && entry.logical_id == logical_id)?;
        let capacity = entry.page_count.checked_mul(self.page_size)?;
        if page_offset >= capacity {
            return None;
        }
        entry.physical_base.checked_add(page_offset)
    }

    /// Return one (virtual base, physical frame, PTE flags) tuple per mapped page.
    pub fn pte_mappings(&self) -> Vec<(u32, u32, u32)> {
        let mut mappings = Vec::new();
        for entry in &self.entries {
            let flags = match entry.kind {
                AbjadPageKind::Roots => 0x03, // present | writable
                AbjadPageKind::Weights => 0x01, // present | read-only
            };
            for page in 0..entry.page_count {
                let offset = page * self.page_size;
                mappings.push((
                    entry.virtual_base + offset,
                    entry.physical_base + offset,
                    flags,
                ));
            }
        }
        mappings
    }

    pub fn root_pages(&self) -> u32 { self.root_page_count }
    pub fn weight_pages(&self) -> u32 { self.weight_page_count }
    pub fn total_bytes(&self) -> u32 {
        self.root_page_count.saturating_add(self.weight_page_count).saturating_mul(self.page_size)
    }
}

impl Default for AbjadPageTable {
    fn default() -> Self { Self::new() }
}

fn stable_weight_identity(name: &str) -> u64 {
    name.chars().fold(0xCBF2_9CE4_8422_2325u64, |hash, character| {
        hash.wrapping_add(character as u64).wrapping_mul(0x0000_0100_0000_01B3)
    }).max(1)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableLayout {
    /// القيمة الأصلية لحساب الجُمّل؛ «أ» = 1 و«ب» = 2.
    pub abjad_value: u64,
    /// العنوان المنطقي الفريد بعد معالجة التصادمات.
    pub resolved_address: u64,
    /// خانة التخزين الخلفية المختارة من العنوان الأبجدي.
    pub allocation_slot: usize,
    /// الإزاحة الفعلية داخل .bss؛ لا تساوي بالضرورة العنوان المنطقي.
    pub bss_offset: usize,
    /// السعة المحجوزة لقيمة المتغير.
    pub capacity: usize,
    /// موضع طول القيمة المخزنة داخل .bss.
    pub length_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledProgram {
    pub code: Vec<u8>,
    pub data: Vec<u8>,
    pub bss_size: usize,
    pub resolver: Resolver,
    pub variables: HashMap<String, VariableLayout>,
    pub mmu: AbjadMMU,
}

#[derive(Debug, Clone)]
enum Statement {
    Label(String),
    FunctionLabel(String),
    PrintLiteral { symbol: String, bytes: Vec<u8> },
    DrawText { symbol: String, text: String, x: u32, y: u32 },
    AssignVariable { name: String, bytes: Vec<u8> },
    ReadVariable { name: String },
    PrintVariable { name: String },
    PointerLoad { name: String, register: String },
    Jump(String),
    ConditionalJump { mnemonic: String, label: String },
    Call(String),
    Return,
    Exit,
    Instruction(String),
}

#[derive(Debug, Clone)]
pub struct ArabicAssembler {
    mapping: HashMap<&'static str, &'static str>,
    registers: HashMap<&'static str, &'static str>,
}

impl ArabicAssembler {
    pub fn new() -> Self {
        let mapping = HashMap::from([
            ("احمل", "MOV"),
            ("خزّن", "MOV"),
            ("اجمع", "ADD"),
            ("اطرح", "SUB"),
            ("قناع", "AND"),
            ("ضم", "OR"),
            ("أزح", "SHL"),
            ("زد", "INC"),
            ("اقفز", "JMP"),
            ("قارن", "CMP"),
            ("صفّر", "XOR RAX, RAX"),
            ("ارجع", "RET"),
            ("مقاطعة", "INT"),
            ("الجحيم", "INT 0x99"),
        ]);

        let registers = HashMap::from([
            ("المسجل_الأول", "RAX"),
            ("المسجل_الثاني", "RBX"),
            ("المسجل_الثالث", "RCX"),
            ("المسجل_الرابع", "RDX"),
            ("المسجل_الخامس", "RSI"),
            ("المسجل_السادس", "RDI"),
        ]);

        Self { mapping, registers }
    }

    /// ترجمة الأوامر البسيطة التي لا تحتاج إلى حل رموز أو مقطع بيانات.
    pub fn translate(&self, arabic_code: &str) -> Result<String, String> {
        let mut output = Vec::new();

        for (line_index, raw_line) in arabic_code.lines().enumerate() {
            let line_number = line_index + 1;
            let line = raw_line.trim();

            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }

            let tokens: Vec<&str> = line.split_whitespace().collect();
            let command = tokens[0];
            let opcode = self.mapping.get(command).ok_or_else(|| {
                format!("السطر {line_number}: أمر عربي غير معروف «{command}».")
            })?;

            let instruction = match command {
                "احمل" | "اجمع" | "اطرح" | "قناع" | "ضم" | "أزح" => {
                    if tokens.len() != 4 {
                        return Err(format!(
                            "السطر {line_number}: صيغة الأمر «{command}» غير مكتملة."
                        ));
                    }

                    let (destination, source) = if command == "اطرح" && tokens[2] == "من" {
                        (self.register(tokens[3], line_number)?, self.operand(tokens[1], line_number)?)
                    } else if tokens[2] == "في" {
                        (self.register(tokens[3], line_number)?, self.operand(tokens[1], line_number)?)
                    } else {
                        return Err(format!(
                            "السطر {line_number}: استخدم «{command} قيمة في المسجل» أو «اطرح قيمة من المسجل»."
                        ));
                    };

                    format!("{opcode} {destination}, {source}")
                }
                "خزّن" => {
                    if tokens.len() != 4 || tokens[2] != "في" {
                        return Err(format!(
                            "السطر {line_number}: الصيغة هي «خزّن المسجل_المصدر في [المسجل_العنوان]»."
                        ));
                    }
                    let source = self.operand(tokens[1], line_number)?;
                    let destination_name = tokens[3]
                        .strip_prefix('[')
                        .and_then(|value| value.strip_suffix(']'))
                        .ok_or_else(|| format!(
                            "السطر {line_number}: وجهة التخزين يجب أن تكون بين قوسين مربعين."
                        ))?;
                    let destination = self.register(destination_name, line_number)?;
                    format!("MOV [{destination}], {source}")
                }
                "زد" => {
                    if tokens.len() != 2 {
                        return Err(format!("السطر {line_number}: الصيغة هي «زد المسجل»."));
                    }
                    format!("INC {}", self.register(tokens[1], line_number)?)
                }
                "اقفز" => {
                    let label = match tokens.as_slice() {
                        [_, label] => *label,
                        [_, preposition, label] if *preposition == "إلى" => *label,
                        _ => {
                            return Err(format!(
                                "السطر {line_number}: الصيغة الصحيحة هي «اقفز إلى اسم_العلامة»."
                            ));
                        }
                    };

                    if parse_arabic_number(label).is_some()
                        || Self::is_valid_identifier(label)
                    {
                        format!("{opcode} {label}")
                    } else {
                        return Err(format!(
                            "السطر {line_number}: اسم العلامة غير صالح «{label}»."
                        ));
                    }
                }
                "قارن" => {
                    if tokens.len() != 4 || (tokens[2] != "مع" && tokens[2] != "بـ") {
                        return Err(format!(
                            "السطر {line_number}: الصيغة الصحيحة هي «قارن المسجل بـ القيمة»."
                        ));
                    }

                    let left = self.register(tokens[1], line_number)?;
                    let right = self.operand(tokens[3], line_number)?;
                    format!("{opcode} {left}, {right}")
                }
                "مقاطعة" => {
                    if tokens.len() != 2 {
                        return Err(format!("السطر {line_number}: الصيغة هي «مقاطعة رقم_المقاطعة»."));
                    }
                    format!("{opcode} {}", tokens[1])
                }
                "صفّر" | "ارجع" | "الجحيم" => {
                    if tokens.len() != 1 {
                        return Err(format!(
                            "السطر {line_number}: الأمر «{command}» لا يقبل معاملات."
                        ));
                    }
                    (*opcode).to_owned()
                }
                _ => unreachable!("Every command must be represented in the mapping."),
            };

            output.push(instruction);
        }

        if output.is_empty() {
            return Err("لا توجد أوامر عربية قابلة للترجمة.".to_owned());
        }

        Ok(output.join("\n"))
    }

    pub fn translate_to_bytes(&self, arabic_code: &str) -> Result<Vec<u8>, String> {
        let assembly = self.translate(arabic_code)?;
        let mut bytes = Vec::new();

        for (line_index, instruction) in assembly.lines().enumerate() {
            let encoded = encode_to_bytes(instruction).map_err(|error| {
                format!(
                    "تعذر ترميز تعليمة Assembly رقم {} («{}»): {}",
                    line_index + 1,
                    instruction,
                    error
                )
            })?;
            bytes.extend_from_slice(&encoded);
        }

        Ok(bytes)
    }

    fn register_name(name: &str) -> Option<&'static str> {
        let registers = HashMap::from([
            ("المسجل_الأول", "RAX"),
            ("المسجل_الثاني", "RBX"),
            ("المسجل_الثالث", "RCX"),
            ("المسجل_الرابع", "RDX"),
            ("المسجل_الخامس", "RSI"),
            ("المسجل_السادس", "RDI"),
        ]);
        registers.get(name).copied()
    }

    fn register(&self, name: &str, line_number: usize) -> Result<&'static str, String> {
        self.registers.get(name).copied().ok_or_else(|| {
            format!("السطر {line_number}: مسجل غير معروف «{name}».")
        })
    }

    fn operand(&self, value: &str, line_number: usize) -> Result<String, String> {
        if let Some(register) = self.registers.get(value) {
            return Ok((*register).to_owned());
        }
        if let Some(register_name) = value
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
        {
            if let Some(register) = self.registers.get(register_name) {
                return Ok(format!("[{register}]"));
            }
        }
        if let Some(number) = parse_arabic_number(value) {
            return Ok(number.to_string());
        }
        if Self::is_integer(value) {
            return Ok(value.to_owned());
        }

        Err(format!(
            "السطر {line_number}: قيمة أو مسجل غير مدعوم «{value}»."
        ))
    }

    fn is_integer(value: &str) -> bool {
        if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
            return !hex.is_empty() && u64::from_str_radix(hex, 16).is_ok();
        }
        if let Some(hex) = value.strip_prefix("-0x").or_else(|| value.strip_prefix("-0X")) {
            return !hex.is_empty() && u64::from_str_radix(hex, 16).is_ok();
        }
        value.parse::<i64>().is_ok()
    }

    fn is_valid_identifier(name: &str) -> bool {
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return false;
        };

        (first.is_alphabetic() || first == '_')
            && chars.all(|ch| ch.is_alphanumeric() || ch == '_')
    }
}

impl Default for ArabicAssembler {
    fn default() -> Self {
        Self::new()
    }
}

/// حساب الجُمّل الكبير للحروف العربية.
/// تُوحّد أشكال الألف والهمزة، وتُهمل التشكيلات والتطويل.
pub fn calculate_abjad(word: &str) -> u64 {
    word.chars().fold(0u64, |total, character| {
        total.saturating_add(abjad_letter_value(character).unwrap_or(0))
    })
}

fn abjad_letter_value(character: char) -> Option<u64> {
    match character {
        'ا' | 'أ' | 'إ' | 'آ' | 'ٱ' | 'ء' => Some(1),
        'ب' => Some(2),
        'ج' => Some(3),
        'د' => Some(4),
        'ه' | 'ة' => Some(5),
        'و' | 'ؤ' => Some(6),
        'ز' => Some(7),
        'ح' => Some(8),
        'ط' => Some(9),
        'ي' | 'ى' | 'ئ' => Some(10),
        'ك' => Some(20),
        'ل' => Some(30),
        'م' => Some(40),
        'ن' => Some(50),
        'س' => Some(60),
        'ع' => Some(70),
        'ف' => Some(80),
        'ص' => Some(90),
        'ق' => Some(100),
        'ر' => Some(200),
        'ش' => Some(300),
        'ت' => Some(400),
        'ث' => Some(500),
        'خ' => Some(600),
        'ذ' => Some(700),
        'ض' => Some(800),
        'ظ' => Some(900),
        'غ' => Some(1000),
        '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => None,
        _ => None,
    }
}

/// تحليل عدد مكتوب بالأرقام العربية-الهندية أو اللاتينية إلى i32.
pub fn parse_arabic_number(value: &str) -> Option<i32> {
    if value.is_empty() {
        return None;
    }

    let mut normalized = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '٠'..='٩' => {
                let digit = (character as u32) - ('٠' as u32);
                normalized.push(char::from(b'0' + digit as u8));
            }
            '0'..='9' | '+' | '-' => normalized.push(character),
            '−' => normalized.push('-'),
            _ => return None,
        }
    }

    normalized.parse::<i32>().ok()
}

fn parse_quoted_text(source: &str, line_number: usize) -> Result<Vec<u8>, String> {
    let chars: Vec<char> = source.trim().chars().collect();
    if chars.len() < 2 || chars[0] != '"' || chars[chars.len() - 1] != '"' {
        return Err(format!(
            "السطر {line_number}: صيغة النص هي «\"النص\"»."
        ));
    }

    let mut text = String::new();
    let mut index = 1;

    while index + 1 < chars.len() {
        let ch = chars[index];
        if ch == '\\' {
            index += 1;
            if index >= chars.len() - 1 {
                return Err(format!("السطر {line_number}: محرف هروب غير مكتمل."));
            }
            let escaped = match chars[index] {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                other => {
                    return Err(format!(
                        "السطر {line_number}: محرف هروب غير مدعوم «\\{other}»."
                    ));
                }
            };
            text.push(escaped);
        } else {
            text.push(ch);
        }
        index += 1;
    }

    Ok(text.into_bytes())
}

/// بصمة حتمية لحروف الاسم بعد تطبيعها إلى قيم أبجدية.
/// تُعامل الكلمة المعطاة بوصفها الجذر المعجمي؛ لا ندّعي استخراج جذر صرفي آلي.
fn hash_abjad_root(name: &str) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for character in name.chars() {
        if let Some(value) = abjad_letter_value(character) {
            hash ^= value;
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
    hash
}

/// يحافظ على قيمة الجُمّل عندما تكون فريدة، ويستخدم بصمة الجذر
/// مع probing حتمي عند تساوي مجموع كلمتين.
pub fn resolve_abjad_collision(
    name: &str,
    base_address: u64,
    variables: &HashMap<String, VariableLayout>,
) -> Result<u64, String> {
    if variables.values().all(|layout| layout.resolved_address != base_address) {
        return Ok(base_address);
    }

    let odd_step = hash_abjad_root(name) | 1;
    // عدد المحاولات يتجاوز عدد العناوين المحجوزة، وخطوة فردية تمنع
    // تكرار المرشحين قبل استنفاد مجال u64.
    for probe in 1..=variables.len().saturating_add(2) {
        let candidate = base_address.wrapping_add(odd_step.wrapping_mul(probe as u64));
        if candidate != 0
            && variables.values().all(|layout| layout.resolved_address != candidate)
        {
            return Ok(candidate);
        }
    }

    Err(format!("تعذر حل تصادم العنوان الأبجدي للمتغير «{name}»."))
}

/// تخصيص هوية المتغير من حساب الجُمّل، لا من ترتيب ظهوره في المصدر.
fn allocate_variable(
    name: &str,
    capacity: usize,
    line_number: usize,
    variables: &mut HashMap<String, VariableLayout>,
) -> Result<(), String> {
    if !ArabicAssembler::is_valid_identifier(name)
        || name.chars().count() > MAX_VARIABLE_NAME_CHARS
    {
        return Err(format!("السطر {line_number}: اسم متغير غير صالح «{name}»."));
    }

    if let Some(layout) = variables.get_mut(name) {
        layout.capacity = layout.capacity.max(capacity.max(1));
        return Ok(());
    }

    let abjad_value = calculate_abjad(name);
    if abjad_value == 0 {
        return Err(format!(
            "السطر {line_number}: اسم المتغير «{name}» لا يحتوي على حروف عربية ذات قيمة أبجدية."
        ));
    }

    let resolved_address = resolve_abjad_collision(name, abjad_value, variables)?;
    variables.insert(
        name.to_owned(),
        VariableLayout {
            abjad_value,
            resolved_address,
            allocation_slot: 0,
            bss_offset: 0,
            capacity: capacity.max(1),
            length_offset: 0,
        },
    );
    Ok(())
}

/// يوزّع خانات .bss وفق العناوين الأبجدية المجزّأة.
/// تبقى الهوية المنطقية 1 للحرف «أ» و2 للحرف «ب»؛ أما الخانة الفعلية
/// فتُحسم modulo عدد الخانات مع probing لمنع تداخل المتغيرات.
fn layout_variables(
    variables: &mut HashMap<String, VariableLayout>,
    mmu: &mut AbjadMMU,
) -> Result<usize, String> {
    let mut names: Vec<(String, u64)> = variables.iter()
        .map(|(name, layout)| (name.clone(), layout.resolved_address))
        .collect();
    names.sort_by_key(|(name, address)| (*address, name.clone()));

    for (name, _) in names {
        let layout = variables.get_mut(&name)
            .ok_or_else(|| format!("تعذر الوصول إلى تخطيط المتغير «{name}». "))?;
        let aligned_capacity = layout.capacity.checked_add(7)
            .map(|size| size & !7)
            .ok_or_else(|| format!("حجم المتغير «{name}» تجاوز المجال."))?;
        let allocation_size = aligned_capacity.checked_add(VARIABLE_LENGTH_SIZE)
            .ok_or_else(|| format!("حجم المتغير «{name}» تجاوز المجال."))?;

        // قيمة الجُمّل تحدد مدخل الترجمة، والـ MMU تحدد الصفحة الفيزيائية في .bss.
        let physical_base = mmu.map_root(layout.resolved_address, &name, allocation_size)?;
        layout.allocation_slot = physical_base / ABJAD_PAGE_SIZE;
        layout.bss_offset = physical_base;
        layout.length_offset = physical_base.checked_add(aligned_capacity)
            .ok_or_else(|| format!("موضع طول المتغير «{name}» تجاوز المجال."))?;
    }

    Ok(mmu.bss_size())
}

fn parse_variable_value(value: &str, line_number: usize) -> Result<Vec<u8>, String> {
    if value.starts_with('"') {
        return parse_quoted_text(value, line_number);
    }

    if let Some(number) = parse_arabic_number(value) {
        return Ok(number.to_string().into_bytes());
    }

    Err(format!(
        "السطر {line_number}: قيمة «اجعل» يجب أن تكون عدداً أو نصاً بين علامتي تنصيص."
    ))
}

fn push_statement(
    main: &mut Vec<Statement>,
    active_function: &mut Option<(String, Vec<Statement>)>,
    statement: Statement,
) {
    if let Some((_, body)) = active_function.as_mut() {
        body.push(statement);
    } else {
        main.push(statement);
    }
}

fn parse_function_declaration(line: &str) -> Option<Result<String, String>> {
    if let Some(rest) = line.strip_prefix("دالة ") {
        let name = rest.strip_suffix(':')?.trim();
        return Some(if ArabicAssembler::is_valid_identifier(name) {
            Ok(name.to_owned())
        } else {
            Err(format!("اسم الدالة غير صالح «{name}»."))
        });
    }

    let label = line.strip_suffix(':')?;
    if label.starts_with("دالة_") {
        return Some(if ArabicAssembler::is_valid_identifier(label) {
            Ok(label.to_owned())
        } else {
            Err(format!("اسم الدالة غير صالح «{label}»."))
        });
    }

    None
}

fn parse_pointer_load(
    line: &str,
    line_number: usize,
    variables: &mut HashMap<String, VariableLayout>,
) -> Result<Option<Statement>, String> {
    let Some(rest) = line.strip_prefix("احمل ") else {
        return Ok(None);
    };

    let (raw_name, register) = if let Some((name, register_name)) = rest.split_once(" في ") {
        let Some(register) = ArabicAssembler::register_name(register_name.trim()) else {
            return Ok(None);
        };
        (name.trim(), register.to_owned())
    } else if rest.starts_with('[') && rest.ends_with(']') {
        (rest.trim_start_matches('[').trim_end_matches(']').trim(), "RAX".to_owned())
    } else {
        return Ok(None);
    };

    let name = raw_name
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(raw_name)
        .trim();

    // Numeric operands remain ordinary MOV immediates.
    if parse_arabic_number(name).is_some()
        || ArabicAssembler::is_integer(name)
        || ArabicAssembler::register_name(name).is_some()
    {
        return Ok(None);
    }

    if !ArabicAssembler::is_valid_identifier(name) {
        return Err(format!("السطر {line_number}: اسم متغير غير صالح «{name}»."));
    }

    allocate_variable(name, 1, line_number, variables)?;
    Ok(Some(Statement::PointerLoad {
        name: name.to_owned(),
        register,
    }))
}

fn parse_graphics_coordinates(source: &str, line_number: usize) -> Result<(u32, u32), String> {
    let coordinates = source.trim().trim_start_matches('[').trim_end_matches(']');
    let pair = coordinates
        .split_once('،')
        .or_else(|| coordinates.split_once(','))
        .ok_or_else(|| format!("السطر {line_number}: افصل الإحداثيين بفاصلة: x، y."))?;
    let x = parse_arabic_number(pair.0.trim())
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| format!("السطر {line_number}: إحداثي x يجب أن يكون عدداً غير سالب."))?;
    let y = parse_arabic_number(pair.1.trim())
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| format!("السطر {line_number}: إحداثي y يجب أن يكون عدداً غير سالب."))?;
    if x > 312 || y > 184 {
        return Err(format!(
            "السطر {line_number}: نطاق Mode 13h هو 320x200؛ موضع النص يجب أن يترك مساحة لحرف 8x16."
        ));
    }
    Ok((x, y))
}

/// Split a source literal into whitespace-delimited lexical words.
pub fn lex_arabic_words(input: &str) -> Vec<String> {
    input.split_whitespace().map(str::to_owned).collect()
}

type ParsedProgram = (
    Vec<Statement>,
    Vec<Vec<u8>>,
    HashMap<String, VariableLayout>,
);

fn parse_program(source: &str) -> Result<ParsedProgram, String> {
    parse_program_with_options(source, false)
}

/// Parse the compiler seed's label-based assembly subroutines without applying
/// the high-level function-block rewriting used by ordinary Burhan programs.
fn parse_program_with_options(
    source: &str,
    allow_label_subroutines: bool,
) -> Result<ParsedProgram, String> {
    let assembler = ArabicAssembler::new();
    let mut main_statements = Vec::new();
    let mut functions: Vec<(String, Vec<Statement>)> = Vec::new();
    let mut active_function: Option<(String, Vec<Statement>)> = None;
    let mut function_names = HashMap::<String, ()>::new();
    let mut data_items = Vec::new();
    let mut variables = HashMap::new();
    let mut print_index = 0usize;

    for (line_index, raw_line) in source.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }

        if !allow_label_subroutines {
            if let Some(parsed_name) = parse_function_declaration(line) {
                if let Some((current_name, _)) = active_function.as_ref() {
                    return Err(format!(
                        "السطر {line_number}: الدالة «{current_name}» لم تُغلق بأمر «ارجع»."
                    ));
                }
                let name = parsed_name?;
                if function_names.insert(name.clone(), ()).is_some() {
                    return Err(format!("الدالة «{name}» معرّفة أكثر من مرة."));
                }
                active_function = Some((name, Vec::new()));
                continue;
            }
        }

        if line == "ارجع" {
            if allow_label_subroutines {
                // The bootstrap seed is an assembly-like program: RET may appear
                // at several branch exits and labels remain in source order.
                main_statements.push(Statement::Return);
            } else {
                let Some((name, mut body)) = active_function.take() else {
                    return Err(format!(
                        "السطر {line_number}: «ارجع» يجب أن يظهر داخل دالة."
                    ));
                };
                body.push(Statement::Return);
                functions.push((name, body));
            }
            continue;
        }

        let conditional_prefixes = [
            ("إذا تساوى اقفز إلى ", "JE"),
            ("إذا اختلف اقفز إلى ", "JNE"),
            ("إذا كان أكبر اقفز إلى ", "JG"),
            ("إذا كان أصغر اقفز إلى ", "JL"),
        ];

        let mut matched_conditional = false;
        for (prefix, mnemonic) in conditional_prefixes {
            if let Some(label) = line.strip_prefix(prefix) {
                let label = label.trim();
                if !ArabicAssembler::is_valid_identifier(label) {
                    return Err(format!(
                        "السطر {line_number}: اسم علامة القفز الشرطي غير صالح «{label}»."
                    ));
                }
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::ConditionalJump {
                        mnemonic: mnemonic.to_owned(),
                        label: label.to_owned(),
                    },
                );
                matched_conditional = true;
                break;
            }
        }
        if matched_conditional {
            continue;
        }

        if let Some(label) = line.strip_suffix(':') {
            if !ArabicAssembler::is_valid_identifier(label) {
                return Err(format!("السطر {line_number}: اسم العلامة غير صالح «{label}»."));
            }
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Label(label.to_owned()),
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("اجعل ") {
            let (name, value) = rest.split_once('=').ok_or_else(|| {
                format!("السطر {line_number}: الصيغة الصحيحة هي «اجعل اسم = قيمة».")
            })?;
            let name = name.trim();
            if name.is_empty() || value.trim().is_empty() {
                return Err(format!(
                    "السطر {line_number}: اسم المتغير والقيمة مطلوبان في «اجعل»."
                ));
            }
            let bytes = parse_variable_value(value.trim(), line_number)?;
            allocate_variable(name, bytes.len().max(1), line_number, &mut variables)?;
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::AssignVariable {
                    name: name.to_owned(),
                    bytes,
                },
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("اقرأ") {
            if !rest.chars().next().is_some_and(char::is_whitespace) {
                return Err(format!("السطر {line_number}: ضع مسافة بعد الأمر «اقرأ»."));
            }
            let argument = rest.trim();
            let name = argument.strip_prefix("في ").ok_or_else(|| {
                format!("السطر {line_number}: الصيغة الصحيحة هي «اقرأ في اسم_المتغير».")
            })?.trim();
            if name.is_empty() || name.split_whitespace().count() != 1 {
                return Err(format!(
                    "السطر {line_number}: الصيغة الصحيحة هي «اقرأ في اسم_المتغير»."
                ));
            }
            allocate_variable(name, VARIABLE_READ_CAPACITY, line_number, &mut variables)?;
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::ReadVariable {
                    name: name.to_owned(),
                },
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("قسّم ") {
            let input = rest.strip_suffix(" إلى كلمات").ok_or_else(|| {
                format!("السطر {line_number}: الصيغة هي «قسّم \"جملة\" إلى كلمات».")
            })?;
            let input = String::from_utf8(parse_quoted_text(input, line_number)?)
                .map_err(|_| format!("السطر {line_number}: نص التحليل ليس UTF-8 صالحاً."))?;
            let words = lex_arabic_words(&input);
            if words.is_empty() {
                return Err(format!("السطر {line_number}: لا توجد كلمات لتحليلها."));
            }

            for (word_index, word) in words.into_iter().enumerate() {
                let bytes = format!("رمز {}: {}\n", word_index + 1, word).into_bytes();
                let symbol = format!("رمز_{print_index}");
                print_index += 1;
                data_items.push(bytes.clone());
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::PrintLiteral { symbol, bytes },
                );
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("ارسم ") {
            let (quoted_text, coordinates) = rest.split_once("\" في ").ok_or_else(|| {
                format!("السطر {line_number}: الصيغة هي «ارسم \"نص عربي\" في س، ص».")
            })?;
            let literal = format!("{quoted_text}\"");
            let bytes = parse_quoted_text(&literal, line_number)?;
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("السطر {line_number}: النص المرسوم ليس UTF-8 صالحاً."))?;
            let (x, y) = parse_graphics_coordinates(coordinates, line_number)?;
            let symbol = format!("رسم_{print_index}");
            print_index += 1;
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::DrawText { symbol, text, x, y },
            );
            continue;
        }

        if let Some(rest) = line.strip_prefix("اطبع") {
            if !rest.chars().next().is_some_and(char::is_whitespace) {
                return Err(format!("السطر {line_number}: ضع مسافة بعد الأمر «اطبع»."));
            }
            let argument = rest.trim();

            if argument.starts_with('"') {
                let bytes = parse_quoted_text(argument, line_number)?;
                let symbol = format!("رسالة_{print_index}");
                print_index += 1;
                data_items.push(bytes.clone());
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::PrintLiteral { symbol, bytes },
                );
            } else {
                if argument.split_whitespace().count() != 1
                    || !ArabicAssembler::is_valid_identifier(argument)
                {
                    return Err(format!(
                        "السطر {line_number}: استخدم «اطبع \"نص\"» أو «اطبع اسم_المتغير»."
                    ));
                }
                allocate_variable(argument, 1, line_number, &mut variables)?;
                push_statement(
                    &mut main_statements,
                    &mut active_function,
                    Statement::PrintVariable {
                        name: argument.to_owned(),
                    },
                );
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("نادِ ").or_else(|| line.strip_prefix("ناد ")) {
            let name = rest.trim();
            if !ArabicAssembler::is_valid_identifier(name) {
                return Err(format!("السطر {line_number}: اسم الدالة غير صالح «{name}»."));
            }
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Call(name.to_owned()),
            );
            continue;
        }

        if let Some(pointer) = parse_pointer_load(line, line_number, &mut variables)? {
            push_statement(&mut main_statements, &mut active_function, pointer);
            continue;
        }

        if let Some(label) = line.strip_prefix("اقفز إلى ") {
            let label = label.trim();
            if !ArabicAssembler::is_valid_identifier(label) {
                return Err(format!("السطر {line_number}: اسم علامة القفز غير صالح «{label}»."));
            }
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Jump(label.to_owned()),
            );
            continue;
        }

        let assembly = assembler.translate(line).map_err(|error| {
            format!("السطر {line_number}: {error}")
        })?;

        for instruction in assembly.lines() {
            push_statement(
                &mut main_statements,
                &mut active_function,
                Statement::Instruction(instruction.to_owned()),
            );
        }
    }

    if let Some((name, _)) = active_function {
        return Err(format!("الدالة «{name}» لم تُغلق بأمر «ارجع»."));
    }

    if main_statements.is_empty() && functions.is_empty() {
        return Err("البرنامج العربي فارغ.".to_owned());
    }

    let mut statements = main_statements;
    // Main execution exits before reaching the out-of-line function bodies.
    statements.push(Statement::Exit);

    for (name, body) in functions {
        statements.push(Statement::FunctionLabel(name));
        statements.extend(body);
    }

    let defined_call_targets: HashMap<String, ()> = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::FunctionLabel(name) => Some((name.clone(), ())),
            Statement::Label(name) if allow_label_subroutines => {
                Some((name.clone(), ()))
            }
            _ => None,
        })
        .collect();

    for statement in &statements {
        if let Statement::Call(name) = statement {
            if !defined_call_targets.contains_key(name) {
                return Err(format!("الدالة المستهدفة «{name}» غير معرّفة."));
            }
        }
    }

    Ok((statements, data_items, variables))
}

fn assignment_code_size(bytes: &[u8]) -> Result<usize, String> {
    let mut chunk_code = 0usize;
    for chunk in bytes.chunks(8) {
        let mut word_bytes = [0u8; 8];
        word_bytes[..chunk.len()].copy_from_slice(chunk);
        let word = u64::from_le_bytes(word_bytes);
        let mov_size = encode_to_bytes(&format!("MOV RBX, 0x{word:016X}"))?.len();
        chunk_code = chunk_code
            .checked_add(7 + mov_size + 3)
            .ok_or_else(|| "حجم تعليمة إسناد المتغير تجاوز المجال.".to_owned())?;
    }
    let length_code = 7 + encode_to_bytes(&format!("MOV RBX, {}", bytes.len()))?.len() + 3;
    chunk_code
        .checked_add(length_code)
        .ok_or_else(|| "حجم تعليمة إسناد المتغير تجاوز المجال.".to_owned())
}

fn statement_size(
    statement: &Statement,
    variables: &HashMap<String, VariableLayout>,
) -> Result<usize, String> {
    match statement {
        Statement::Label(_) | Statement::FunctionLabel(_) => Ok(0),
        Statement::PrintLiteral { .. } => Ok(30),
        Statement::DrawText { .. } => Err(
            "الأمر «ارسم» مخصص لهدف VGA Mode 13h ولا يدخل في ملف ELF المستضاف.".to_owned()
        ),
        Statement::AssignVariable { bytes, .. } => assignment_code_size(bytes),
        Statement::ReadVariable { name } => {
            variables.get(name)
                .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
            Ok(46)
        }
        Statement::PrintVariable { .. } => Ok(39),
        Statement::PointerLoad { .. } => Ok(7),
        Statement::Jump(_) | Statement::Call(_) => Ok(5),
        Statement::ConditionalJump { .. } => Ok(6),
        Statement::Return => Ok(1),
        Statement::Exit => Ok(16),
        Statement::Instruction(instruction) => Ok(encode_to_bytes(instruction)?.len()),
    }
}

fn emit_instruction(code: &mut Vec<u8>, instruction: &str) -> Result<(), String> {
    // Compatibility path for the older hosted ELF compiler only. The new
    // bare-metal backend rejects syscall instructions and never calls this.
    if instruction.trim().eq_ignore_ascii_case("SYSCALL") {
        code.extend_from_slice(&[0x0F, 0x05]);
        return Ok(());
    }
    code.extend_from_slice(&encode_to_bytes(instruction)?);
    Ok(())
}

/// Emit a RIP-relative LEA to a .bss file offset.
fn emit_lea_register(
    code: &mut Vec<u8>,
    target_file_offset: usize,
    register: &str,
) -> Result<(), String> {
    let next_instruction_file_offset = ELF_CODE_FILE_OFFSET
        .checked_add(code.len())
        .and_then(|offset| offset.checked_add(7))
        .ok_or_else(|| "إزاحة تعليمة LEA تجاوزت المجال.".to_owned())?;

    let target_address = file_offset_to_vaddr(target_file_offset);
    let next_instruction_address = file_offset_to_vaddr(next_instruction_file_offset);
    let displacement = i32::try_from(
        target_address as i128 - next_instruction_address as i128,
    )
    .map_err(|_| "إزاحة RIP-relative تتجاوز مجال rel32.".to_owned())?;

    emit_instruction(code, &format!("LEA {register}, [RIP + {displacement}]"))
}

fn emit_variable_assignment(
    code: &mut Vec<u8>,
    variable_file_offset: usize,
    length_file_offset: usize,
    bytes: &[u8],
) -> Result<(), String> {
    for (chunk_index, chunk) in bytes.chunks(8).enumerate() {
        let mut word_bytes = [0u8; 8];
        word_bytes[..chunk.len()].copy_from_slice(chunk);
        let word = u64::from_le_bytes(word_bytes);
        let target = variable_file_offset + chunk_index * 8;

        emit_lea_register(code, target, "RAX")?;
        emit_instruction(code, &format!("MOV RBX, 0x{word:016X}"))?;
        emit_instruction(code, "MOV [RAX], RBX")?;
    }

    emit_lea_register(code, length_file_offset, "RAX")?;
    emit_instruction(code, &format!("MOV RBX, {}", bytes.len()))?;
    emit_instruction(code, "MOV [RAX], RBX")?;
    Ok(())
}

fn emit_variable_read(
    code: &mut Vec<u8>,
    variable_file_offset: usize,
    length_file_offset: usize,
    capacity: usize,
) -> Result<(), String> {
    emit_lea_register(code, variable_file_offset, "RAX")?;
    emit_instruction(code, "MOV RSI, RAX")?;
    emit_instruction(code, "MOV RAX, 0")?;
    emit_instruction(code, "MOV RDI, 0")?;
    emit_instruction(code, &format!("MOV RDX, {capacity}"))?;
    emit_instruction(code, "SYSCALL")?;

    // Preserve the number of bytes returned by read(2).
    emit_instruction(code, "MOV RBX, RAX")?;
    emit_lea_register(code, length_file_offset, "RAX")?;
    emit_instruction(code, "MOV [RAX], RBX")?;
    Ok(())
}

fn emit_variable_print(
    code: &mut Vec<u8>,
    variable_file_offset: usize,
    length_file_offset: usize,
) -> Result<(), String> {
    emit_lea_register(code, variable_file_offset, "RAX")?;
    emit_instruction(code, "MOV RSI, RAX")?;
    emit_lea_register(code, length_file_offset, "RAX")?;
    emit_instruction(code, "MOV RBX, [RAX]")?;
    emit_instruction(code, "MOV RDX, RBX")?;
    emit_instruction(code, "MOV RAX, 1")?;
    emit_instruction(code, "MOV RDI, 1")?;
    emit_instruction(code, "SYSCALL")?;
    Ok(())
}

fn relative_displacement(
    target_file_offset: u64,
    next_instruction_file_offset: u64,
    label: &str,
) -> Result<i32, String> {
    let displacement = target_file_offset as i128 - next_instruction_file_offset as i128;
    i32::try_from(displacement)
        .map_err(|_| format!("إزاحة القفز أو الاستدعاء إلى «{label}» تتجاوز مجال rel32."))
}

/// Compile the program into executable code, read-only data, and a right-sized .bss.
pub fn compile_program(source: &str) -> Result<CompiledProgram, String> {
    let (statements, data_items, mut variables) = parse_program(source)?;
    let mut mmu = AbjadMMU::new();
    let _root_region_size = layout_variables(&mut variables, &mut mmu)?;

    // حجز صفحات مستقلة للأوزان الصرفية بعد اكتمال قسم الجذور.
    if !variables.is_empty() {
        for weight in ["AlTaf3ila", "AlAmiya", "AlRasmi"] {
            mmu.map_weight_pattern(weight, 128)?;
        }
    }
    let bss_size = mmu.bss_size();

    let mut statement_offsets = Vec::with_capacity(statements.len());
    let mut code_size = 0usize;
    for statement in &statements {
        statement_offsets.push(code_size);
        code_size = code_size
            .checked_add(statement_size(statement, &variables)?)
            .ok_or_else(|| "حجم مقطع الكود تجاوز المجال.".to_owned())?;
    }

    let total_code_size = code_size;
    let data_size: usize = data_items.iter().map(Vec::len).sum();
    let data_offset = data_file_offset(total_code_size);
    let bss_offset = bss_file_offset(total_code_size, data_size);

    let mut resolver = Resolver::new();
    let mut code_labels = HashMap::<String, u64>::new();
    let mut function_labels = HashMap::<String, u64>::new();

    for (statement, code_offset) in statements.iter().zip(statement_offsets.iter()) {
        match statement {
            Statement::Label(name) | Statement::FunctionLabel(name) => {
                let file_offset = (ELF_CODE_FILE_OFFSET + *code_offset) as u64;
                resolver.define_label(name, file_offset)?;
                code_labels.insert(name.clone(), file_offset);
                if matches!(statement, Statement::FunctionLabel(_)) {
                    function_labels.insert(name.clone(), file_offset);
                }
            }
            _ => {}
        }
    }

    let mut data_cursor = 0usize;
    let mut data = Vec::with_capacity(data_size);
    for statement in &statements {
        if let Statement::PrintLiteral { symbol, bytes } = statement {
            resolver.define_label(symbol, (data_offset + data_cursor) as u64)?;
            data.extend_from_slice(bytes);
            data_cursor += bytes.len();
        }
    }

    for (name, layout) in &variables {
        let file_offset = bss_offset
            .checked_add(layout.bss_offset)
            .ok_or_else(|| format!("إزاحة .bss للمتغير «{name}» تجاوزت المجال."))?;
        resolver.define_label(name, file_offset as u64)?;
    }

    for statement in &statements {
        let target = match statement {
            Statement::Jump(name) => Some(name),
            Statement::ConditionalJump { label, .. } => Some(label),
            _ => None,
        };
        if let Some(name) = target {
            if !code_labels.contains_key(name) {
                return Err(format!("العلامة الهدف «{name}» غير معرّفة."));
            }
        }

        if let Statement::Call(name) = statement {
            if !function_labels.contains_key(name) {
                return Err(format!("الدالة المستهدفة «{name}» غير معرّفة."));
            }
        }
    }

    let mut code = Vec::with_capacity(total_code_size);
    for statement in &statements {
        match statement {
            Statement::Label(_) | Statement::FunctionLabel(_) => {}
            Statement::Instruction(instruction) => emit_instruction(&mut code, instruction)?,
            Statement::Exit => {
                emit_instruction(&mut code, "MOV RAX, 60")?;
                emit_instruction(&mut code, "MOV RDI, 0")?;
                emit_instruction(&mut code, "SYSCALL")?;
            }
            Statement::Return => emit_instruction(&mut code, "RET")?,
            Statement::DrawText { .. } => {
                return Err("الأمر «ارسم» مخصص لهدف VGA Mode 13h.".to_owned());
            }
            Statement::PrintLiteral { symbol, bytes } => {
                let data_file_offset = resolver
                    .resolve_label(symbol)
                    .ok_or_else(|| format!("عنوان النص «{symbol}» غير موجود."))?
                    as usize;
                let data_virtual_address = file_offset_to_vaddr(data_file_offset);

                for instruction in [
                    "MOV RAX, 1".to_owned(),
                    "MOV RDI, 1".to_owned(),
                    format!("MOV RSI, {data_virtual_address}"),
                    format!("MOV RDX, {}", bytes.len()),
                    "SYSCALL".to_owned(),
                ] {
                    emit_instruction(&mut code, &instruction)?;
                }
            }
            Statement::AssignVariable { name, bytes } => {
                let layout = variables.get(name)
                    .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
                let file_offset = resolver.resolve_label(name).unwrap() as usize;
                emit_variable_assignment(
                    &mut code,
                    file_offset,
                    bss_offset + layout.length_offset,
                    bytes,
                )?;
            }
            Statement::ReadVariable { name } => {
                let layout = variables.get(name)
                    .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
                let file_offset = resolver.resolve_label(name).unwrap() as usize;
                emit_variable_read(
                    &mut code,
                    file_offset,
                    bss_offset + layout.length_offset,
                    layout.capacity,
                )?;
            }
            Statement::PrintVariable { name } => {
                let layout = variables.get(name)
                    .ok_or_else(|| format!("المتغير «{name}» غير مسجل."))?;
                let file_offset = resolver.resolve_label(name).unwrap() as usize;
                emit_variable_print(
                    &mut code,
                    file_offset,
                    bss_offset + layout.length_offset,
                )?;
            }
            Statement::PointerLoad { name, register } => {
                let file_offset = resolver
                    .resolve_label(name)
                    .ok_or_else(|| format!("عنوان المتغير «{name}» غير موجود."))?
                    as usize;
                emit_lea_register(&mut code, file_offset, register)?;
            }
            Statement::Jump(name) => {
                let target_file_offset = *code_labels
                    .get(name)
                    .ok_or_else(|| format!("العلامة الهدف «{name}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + code.len() + 5) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    name,
                )?;
                emit_instruction(&mut code, &format!("JMP {displacement}"))?;
            }
            Statement::Call(name) => {
                let target_file_offset = *function_labels
                    .get(name)
                    .ok_or_else(|| format!("الدالة «{name}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + code.len() + 5) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    name,
                )?;
                emit_instruction(&mut code, &format!("CALL {displacement}"))?;
            }
            Statement::ConditionalJump { mnemonic, label } => {
                let target_file_offset = *code_labels
                    .get(label)
                    .ok_or_else(|| format!("العلامة الهدف «{label}» غير معرّفة."))?;
                let next_instruction_file_offset =
                    (ELF_CODE_FILE_OFFSET + code.len() + 6) as u64;
                let displacement = relative_displacement(
                    target_file_offset,
                    next_instruction_file_offset,
                    label,
                )?;
                emit_instruction(&mut code, &format!("{mnemonic} {displacement}"))?;
            }
        }
    }

    debug_assert_eq!(code.len(), total_code_size);

    Ok(CompiledProgram {
        code,
        data,
        bss_size,
        resolver,
        variables,
        mmu,
    })
}

fn baremetal_draw_text_size(text: &str) -> Result<usize, String> {
    let glyph_count = super::font::shape_text(text).len();
    glyph_count
        .checked_mul(20) // MOV ESI, MOV EBX, MOV EDX, CALL rel32.
        .ok_or_else(|| "عدد الحروف المرسومة تجاوز المجال.".to_owned())
}

/// Encode the small integer/control instruction subset used by 32-bit Burhan kernels.
/// Register names retain their language-facing RAX/RBX spellings but are emitted
/// as 32-bit EAX/EBX opcodes: no REX prefixes are legal in protected-mode 32-bit code.
fn encode_baremetal_instruction(instruction: &str) -> Result<Vec<u8>, String> {
    let instruction = instruction.trim();
    let (mnemonic, operands) = instruction
        .split_once(' ')
        .map(|(mnemonic, operands)| (mnemonic.to_ascii_uppercase(), operands.trim()))
        .unwrap_or_else(|| (instruction.to_ascii_uppercase(), ""));

    let register_code = |name: &str| -> Option<u8> {
        match name.trim().to_ascii_uppercase().as_str() {
            "RAX" | "EAX" => Some(0),
            "RCX" | "ECX" => Some(1),
            "RDX" | "EDX" => Some(2),
            "RBX" | "EBX" => Some(3),
            "RSP" | "ESP" => Some(4),
            "RBP" | "EBP" => Some(5),
            "RSI" | "ESI" => Some(6),
            "RDI" | "EDI" => Some(7),
            _ => None,
        }
    };
    let memory_register = |operand: &str| -> Option<u8> {
        operand
            .trim()
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .and_then(register_code)
    };
    let immediate = |text: &str| -> Result<u32, String> {
        let value = text.trim();
        if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
            return u32::from_str_radix(hex, 16)
                .map_err(|_| format!("قيمة فورية 32-bit غير صالحة: «{value}»."));
        }
        if let Some(number) = parse_arabic_number(value) {
            return Ok(number as u32);
        }
        value.parse::<i32>()
            .map(|number| number as u32)
            .map_err(|_| format!("قيمة فورية 32-bit غير صالحة: «{value}»."))
    };

    if mnemonic == "RET" && operands.is_empty() {
        return Ok(vec![0xC3]);
    }
    if mnemonic == "INT" {
        let vector = immediate(operands)?;
        let vector = u8::try_from(vector)
            .map_err(|_| format!("متجه INT خارج المجال 0..255: «{operands}». "))?;
        return Ok(vec![0xCD, vector]);
    }
    if mnemonic == "INC" {
        let register = register_code(operands)
            .ok_or_else(|| format!("مسجل INC غير مدعوم: «{operands}». "))?;
        return Ok(vec![0x40 + register]);
    }

    let (destination, source) = operands
        .split_once(',')
        .ok_or_else(|| format!("التعليمة {mnemonic} تتطلب معاملين مفصولين بفاصلة."))?;
    let destination = destination.trim();
    let source = source.trim();

    if mnemonic == "MOV" {
        if let Some(dst_memory) = memory_register(destination) {
            let src = register_code(source)
                .ok_or_else(|| "خزّن يدعم حالياً تخزين مسجل 32-bit إلى [مسجل].".to_owned())?;
            // MOV r/m32, r32 with a no-displacement [base-register] operand.
            if dst_memory == 4 {
                return Err("عنونة [ESP] تتطلب SIB ولم تُفعّل بعد في هذه النسخة.".to_owned());
            }
            if dst_memory == 5 {
                return Err("عنونة [EBP] تتطلب displacement ولم تُفعّل بعد في هذه النسخة.".to_owned());
            }
            return Ok(vec![0x89, (src << 3) | dst_memory]);
        }

        let dst = register_code(destination)
            .ok_or_else(|| format!("مسجل 32-bit غير مدعوم: «{destination}». "))?;
        if let Some(src_memory) = memory_register(source) {
            if src_memory == 4 {
                return Err("عنونة [ESP] تتطلب SIB ولم تُفعّل بعد في هذه النسخة.".to_owned());
            }
            if src_memory == 5 {
                return Err("عنونة [EBP] تتطلب displacement ولم تُفعّل بعد في هذه النسخة.".to_owned());
            }
            // MOV r32, r/m32.
            return Ok(vec![0x8B, (dst << 3) | src_memory]);
        }
        if let Some(src) = register_code(source) {
            return Ok(vec![0x89, 0xC0 | (src << 3) | dst]);
        }
        let value = immediate(source)?;
        let mut bytes = vec![0xB8 + dst];
        bytes.extend_from_slice(&value.to_le_bytes());
        return Ok(bytes);
    }

    let dst = register_code(destination)
        .ok_or_else(|| format!("مسجل 32-bit غير مدعوم: «{destination}». "))?;

    if mnemonic == "XOR" {
        let src = register_code(source)
            .ok_or_else(|| format!("{mnemonic} في هدف 32-bit يتطلب مسجلين."))?;
        return Ok(vec![0x31, 0xC0 | (src << 3) | dst]);
    }

    if mnemonic == "SHL" {
        let count = u8::try_from(immediate(source)?)
            .map_err(|_| "قيمة إزاحة SHL يجب أن تقع في المجال 0..255.".to_owned())?;
        return Ok(vec![0xC1, 0xE0 | dst, count]); // C1 /4 ib
    }

    let group = match mnemonic.as_str() {
        "ADD" => 0,
        "OR" => 1,
        "AND" => 4,
        "SUB" => 5,
        "CMP" => 7,
        _ => return Err(format!("تعليمة 32-bit غير مدعومة في هذا المسار: «{mnemonic}». ")),
    };

    if let Some(src) = register_code(source) {
        let opcode = match mnemonic.as_str() {
            "ADD" => 0x01,
            "SUB" => 0x29,
            "CMP" => 0x39,
            "AND" => 0x21,
            "OR" => 0x09,
            _ => return Err(format!("المعامل المسجلي غير مدعوم في {mnemonic}.")),
        };
        return Ok(vec![opcode, 0xC0 | (src << 3) | dst]);
    }

    let value = immediate(source)?;
    let mut bytes = vec![0x81, (group << 3) | 0xC0 | dst];
    bytes.extend_from_slice(&value.to_le_bytes());
    Ok(bytes)
}

fn conditional_jump_opcode(mnemonic: &str) -> Result<[u8; 2], String> {
    match mnemonic {
        "JE" => Ok([0x0F, 0x84]),
        "JNE" => Ok([0x0F, 0x85]),
        "JG" => Ok([0x0F, 0x8F]),
        "JL" => Ok([0x0F, 0x8C]),
        _ => Err(format!("القفزة الشرطية «{mnemonic}» غير مدعومة.")),
    }
}

fn baremetal_statement_size(statement: &Statement) -> Result<usize, String> {
    match statement {
        Statement::Label(_) | Statement::FunctionLabel(_) => Ok(0),
        Statement::PrintLiteral { bytes, .. } => {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "نص الطباعة ليس UTF-8 صالحاً.".to_owned())?;
            baremetal_draw_text_size(text)
        }
        Statement::DrawText { text, .. } => baremetal_draw_text_size(text),
        Statement::Call(_) | Statement::Jump(_) => Ok(5),
        Statement::ConditionalJump { .. } => Ok(6),
        Statement::Return => Ok(1),
        Statement::Exit => Ok(5), // Near jump to the keyboard-buffer consumer.
        Statement::Instruction(instruction) => Ok(encode_baremetal_instruction(instruction)?.len()),
        Statement::AssignVariable { bytes, .. } => bytes.len()
            .checked_mul(7)
            .and_then(|size| size.checked_add(10))
            .ok_or_else(|| "تعليمات تهيئة المتغير تجاوزت المجال.".to_owned()),
        Statement::PointerLoad { .. } => Ok(5),
        Statement::ReadVariable { .. } | Statement::PrintVariable { .. } => Err(
            "اقرأ/اطبع المتغير يحتاجان إلى واجهة إدخال وإخراج bare-metal مخصصة؛ المتغيرات الثابتة والمؤشرات مدعومان.".to_owned(),
        ),
    }
}

/// Initialize the kernel-owned Abjad .bss pages before starting the shell.
fn emit_baremetal_variable_assignment(
    code: &mut Vec<u8>,
    value_address: u32,
    length_address: u32,
    bytes: &[u8],
) {
    for (offset, byte) in bytes.iter().copied().enumerate() {
        code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [absolute], immediate
        code.extend_from_slice(&(value_address + offset as u32).to_le_bytes());
        code.push(byte);
    }
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [length], byte length
    code.extend_from_slice(&length_address.to_le_bytes());
    code.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
}

/// Load a translated physical pointer into a 32-bit general-purpose register.
fn emit_baremetal_pointer_load(code: &mut Vec<u8>, address: u32, register: &str) -> Result<(), String> {
    let opcode = match register {
        "RAX" => 0xB8,
        "RCX" => 0xB9,
        "RDX" => 0xBA,
        "RBX" => 0xBB,
        "RSI" => 0xBE,
        "RDI" => 0xBF,
        _ => return Err(format!("مسجل المؤشر غير مدعوم bare-metal: {register}")),
    };
    code.push(opcode);
    code.extend_from_slice(&address.to_le_bytes());
    Ok(())
}

/// Build a protected-mode preamble for the 320x200x256 Mode 13h framebuffer.
fn build_baremetal_preamble(
    idtr_address: u32,
    bss_size: u32,
    page_mappings: &[(u32, u32, u32)],
    weight_pages: &[(u32, u64)],
) -> Vec<u8> {
    let mut code = Vec::new();
    let key_buffer_base = super::keyboard::BARE_METAL_KEY_BUFFER_ADDRESS;
    let write_pointer = super::keyboard::BARE_METAL_KEY_BUFFER_POINTER;
    let read_pointer = super::keyboard::BARE_METAL_KEY_BUFFER_READ_POINTER;
    let cursor_x = super::keyboard::BARE_METAL_CURSOR_X_ADDRESS;
    let cursor_y = super::keyboard::BARE_METAL_CURSOR_Y_ADDRESS;

    // Clear only the allocator-owned .bss window; paging structures live below 0x76000.
    code.extend_from_slice(&[0xBF]);
    code.extend_from_slice(&ABJAD_KERNEL_BSS_BASE.to_le_bytes()); // MOV EDI, .bss base
    code.extend_from_slice(&[0x31, 0xC0, 0xB9]);
    code.extend_from_slice(&(bss_size / 4).to_le_bytes()); // MOV ECX, .bss dword count
    code.extend_from_slice(&[0xFC, 0xF3, 0xAB]); // CLD; REP STOSD

    // Write morphological IDs through the identity map before making their frames read-only.
    for (page_base, logical_id) in weight_pages {
        code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [physical page], identity low
        code.extend_from_slice(&page_base.to_le_bytes());
        code.extend_from_slice(&(*logical_id as u32).to_le_bytes());
        code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [physical page + 4], identity high
        code.extend_from_slice(&page_base.checked_add(4).expect("weight page offset fits").to_le_bytes());
        code.extend_from_slice(&((*logical_id >> 32) as u32).to_le_bytes());
    }

    // Materialize Abjad virtual -> physical mappings in the dedicated hardware PTE page.
    for (virtual_base, physical_base, flags) in page_mappings {
        let virtual_page = (*virtual_base)
            .checked_sub(super::boot_sector::ABJAD_KERNEL_VIRTUAL_BASE)
            .expect("Abjad virtual page is inside its reserved window")
            / super::boot_sector::X86_PAGE_SIZE;
        let pte_address = super::boot_sector::ABJAD_VIRTUAL_PAGE_TABLE_PHYSICAL
            .checked_add(virtual_page * 4)
            .expect("Abjad virtual PTE address fits");
        code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [virtual PTE], physical frame | flags
        code.extend_from_slice(&pte_address.to_le_bytes());
        code.extend_from_slice(&(*physical_base | *flags).to_le_bytes());

        if *flags & 0x02 == 0 {
            // Also remove the writable identity alias to enforce frame immutability.
            let identity_pte = super::boot_sector::PAGE_TABLES_PHYSICAL
                .checked_add((*physical_base / super::boot_sector::X86_PAGE_SIZE) * 4)
                .expect("Abjad identity PTE address fits");
            code.extend_from_slice(&[0x81, 0x25]); // AND dword [identity PTE], ~RW
            code.extend_from_slice(&identity_pte.to_le_bytes());
            code.extend_from_slice(&0xFFFF_FFFDu32.to_le_bytes());
        }
    }

    if page_mappings.iter().any(|(_, _, flags)| *flags & 0x02 == 0) {
        // CR0.WP makes supervisor writes obey read-only PTEs; reload CR3 to flush the TLB.
        code.extend_from_slice(&[0x0F, 0x20, 0xC0]); // MOV EAX, CR0
        code.extend_from_slice(&[0x0D, 0x00, 0x00, 0x01, 0x00]); // OR EAX, CR0.WP
        code.extend_from_slice(&[0x0F, 0x22, 0xC0]); // MOV CR0, EAX
        code.extend_from_slice(&[0x0F, 0x20, 0xD8]); // MOV EBX, CR3
        code.extend_from_slice(&[0x0F, 0x22, 0xDB]); // MOV CR3, EBX (flush TLB)
    }

    // Seed the monotonic demand-frame allocator. Its pool is identity-mapped by stage two.
    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [FRAME_ALLOCATOR_CURSOR], pool start
    code.extend_from_slice(&super::mmu::FRAME_ALLOCATOR_CURSOR.to_le_bytes());
    code.extend_from_slice(&super::mmu::DEMAND_FRAME_POOL_BASE.to_le_bytes());

    code.extend_from_slice(&[
        0xBF, 0x00, 0x00, 0x0A, 0x00, // MOV EDI, 0xA0000
        0x31, 0xC0,                   // XOR EAX, EAX
        0xB9, 0x80, 0x3E, 0x00, 0x00, // MOV ECX, 16000 dwords
        0xFC,                         // CLD
        0xF3, 0xAB,                   // REP STOSD: clear 64,000 framebuffer bytes
        0xC7, 0x05,                   // MOV [write_pointer], key_buffer_base
    ]);
    code.extend_from_slice(&write_pointer.to_le_bytes());
    code.extend_from_slice(&key_buffer_base.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]); // MOV [read_pointer], key_buffer_base
    code.extend_from_slice(&read_pointer.to_le_bytes());
    code.extend_from_slice(&key_buffer_base.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]); // MOV [cursor_x], 312
    code.extend_from_slice(&cursor_x.to_le_bytes());
    code.extend_from_slice(
        &super::keyboard::BARE_METAL_CURSOR_START_X.to_le_bytes(),
    );
    code.extend_from_slice(&[0xC7, 0x05]); // MOV [cursor_y], BARE_METAL_CURSOR_START_Y
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.extend_from_slice(
        &super::keyboard::BARE_METAL_CURSOR_START_Y.to_le_bytes(),
    );
    code.extend_from_slice(&[0xC7, 0x05]); // Initialize shell line length.
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]); // Initialize shell prompt offset.
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_START_X_ADDRESS.to_le_bytes());
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_INPUT_START_X.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]); // MOV [blink_counter], 0
    code.extend_from_slice(&super::keyboard::BARE_METAL_BLINK_COUNTER_ADDRESS.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    code.extend_from_slice(&[0xC6, 0x05]); // MOV byte [blink_visible], 0
    code.extend_from_slice(&super::keyboard::BARE_METAL_BLINK_VISIBLE_ADDRESS.to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x0F, 0x01, 0x1D]); // LIDT [idtr_address]
    code.extend_from_slice(&idtr_address.to_le_bytes());

    // Remap the 8259 PIC: master IRQs -> 0x20, slave IRQs -> 0x28.
    // Unmask only PIT IRQ0 and keyboard IRQ1 on the master PIC.
    code.extend_from_slice(&[
        0xB0, 0x11, 0xE6, 0x20, 0xE6, 0xA0,
        0xB0, 0x20, 0xE6, 0x21,
        0xB0, 0x28, 0xE6, 0xA1,
        0xB0, 0x04, 0xE6, 0x21,
        0xB0, 0x02, 0xE6, 0xA1,
        0xB0, 0x01, 0xE6, 0x21, 0xE6, 0xA1,
        0xB0, 0xFC, 0xE6, 0x21,
        0xB0, 0xFF, 0xE6, 0xA1,
    ]);

    code
}

/// Generate a 32-bit IRQ1 stub: translate scan codes, enqueue UTF-32, acknowledge PIC.
fn build_keyboard_isr() -> Vec<u8> {
    let mut code = vec![
        0x60,                   // PUSHAD
        0xE4, 0x60,             // IN AL, 60h
        0xA8, 0x80,             // TEST AL, 80h (ignore key release)
        0x0F, 0x85, 0, 0, 0, 0, // JNZ eoi (patched below)
    ];
    let release_jnz_disp = 7usize;
    let mut store_jumps = Vec::new();

    for entry in super::keyboard::KEY_MAP {
        code.extend_from_slice(&[
            0x3C, entry.scan_code,
            0x75, 0x0A,
            0xB8,
        ]);
        code.extend_from_slice(&(entry.arabic as u32).to_le_bytes());
        code.push(0xE9);
        let displacement_index = code.len();
        code.extend_from_slice(&[0, 0, 0, 0]);
        store_jumps.push(displacement_index);
    }

    code.extend_from_slice(&[0x31, 0xC0, 0xE9]);
    let no_match_jmp_disp = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let store_label = code.len();
    let key_buffer_base = super::keyboard::BARE_METAL_KEY_BUFFER_ADDRESS;
    let key_buffer_pointer = super::keyboard::BARE_METAL_KEY_BUFFER_POINTER;
    let key_buffer_end = key_buffer_base
        + (super::keyboard::BARE_METAL_KEY_BUFFER_CAPACITY as u32 * 4);

    // Compute the next write slot first and drop the newest key when full.
    let read_pointer = super::keyboard::BARE_METAL_KEY_BUFFER_READ_POINTER;
    code.extend_from_slice(&[0x8B, 0x3D]);
    code.extend_from_slice(&key_buffer_pointer.to_le_bytes()); // MOV EDI, [write_pointer]
    code.extend_from_slice(&[
        0x89, 0xFA,             // MOV EDX, EDI
        0x83, 0xC2, 0x04,       // ADD EDX, 4
        0x81, 0xFA,             // CMP EDX, key_buffer_end
    ]);
    code.extend_from_slice(&key_buffer_end.to_le_bytes());
    code.extend_from_slice(&[0x72, 0x05, 0xBA]); // JB no_wrap; MOV EDX, base
    code.extend_from_slice(&key_buffer_base.to_le_bytes());
    code.extend_from_slice(&[0x3B, 0x15]); // CMP EDX, [read_pointer]
    code.extend_from_slice(&read_pointer.to_le_bytes());
    code.extend_from_slice(&[0x74, 0x00]); // JE eoi (ring full)
    let full_branch = code.len() - 1;
    code.extend_from_slice(&[0x89, 0x07, 0x89, 0x15]); // MOV [EDI], EAX; MOV [write_pointer], EDX
    code.extend_from_slice(&key_buffer_pointer.to_le_bytes());

    let eoi_label = code.len();
    let full_disp = i8::try_from(eoi_label as isize - (full_branch + 1) as isize)
        .expect("full-ring branch fits rel8");
    code[full_branch] = full_disp as u8;
    code.extend_from_slice(&[
        0xB0, 0x20,
        0xE6, 0x20,
        0x61,
        0xCF,
    ]);

    let release_disp = i32::try_from(
        eoi_label as i64 - (release_jnz_disp + 4) as i64,
    ).expect("IRQ release branch displacement fits i32");
    code[release_jnz_disp..release_jnz_disp + 4]
        .copy_from_slice(&release_disp.to_le_bytes());

    for displacement_index in store_jumps {
        let displacement = i32::try_from(
            store_label as i64 - (displacement_index + 4) as i64,
        ).expect("IRQ key-map branch displacement fits i32");
        code[displacement_index..displacement_index + 4]
            .copy_from_slice(&displacement.to_le_bytes());
    }

    let no_match_disp = i32::try_from(
        eoi_label as i64 - (no_match_jmp_disp + 4) as i64,
    ).expect("IRQ unknown-key branch displacement fits i32");
    code[no_match_jmp_disp..no_match_jmp_disp + 4]
        .copy_from_slice(&no_match_disp.to_le_bytes());

    code
}

fn patch_rel32(
    code: &mut [u8],
    displacement_index: usize,
    code_base: usize,
    target_offset: usize,
) -> Result<(), String> {
    let next = code_base
        .checked_add(displacement_index)
        .and_then(|offset| offset.checked_add(4))
        .ok_or_else(|| "عنوان القفزة النسبية تجاوز المجال.".to_owned())?;
    let displacement = i32::try_from(target_offset as i64 - next as i64)
        .map_err(|_| "إزاحة rel32 خارج النطاق.".to_owned())?;
    code[displacement_index..displacement_index + 4]
        .copy_from_slice(&displacement.to_le_bytes());
    Ok(())
}

/// PIT IRQ0 handler: toggle the framebuffer cursor underline every ~0.5 seconds.
fn build_cursor_timer_isr() -> Vec<u8> {
    let counter = super::keyboard::BARE_METAL_BLINK_COUNTER_ADDRESS;
    let visible = super::keyboard::BARE_METAL_BLINK_VISIBLE_ADDRESS;
    let cursor_x = super::keyboard::BARE_METAL_CURSOR_X_ADDRESS;
    let cursor_y = super::keyboard::BARE_METAL_CURSOR_Y_ADDRESS;
    let mut code = vec![0x60]; // PUSHAD

    code.extend_from_slice(&[0xFF, 0x05]); // INC dword [counter]
    code.extend_from_slice(&counter.to_le_bytes());
    code.extend_from_slice(&[0x83, 0x3D]); // CMP dword [counter], 9 PIT ticks
    code.extend_from_slice(&counter.to_le_bytes());
    code.push(9);
    code.extend_from_slice(&[0x0F, 0x82, 0, 0, 0, 0]); // JB timer_done
    let done_branch = code.len() - 4;

    code.extend_from_slice(&[0xC7, 0x05]); // MOV dword [counter], 0
    code.extend_from_slice(&counter.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    code.extend_from_slice(&[0x80, 0x35]); // XOR byte [visible], 1
    code.extend_from_slice(&visible.to_le_bytes());
    code.push(1);

    code.extend_from_slice(&[0x8B, 0x05]); // MOV EAX, [cursor_y]
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.extend_from_slice(&[0x69, 0xC0, 0x40, 0x01, 0x00, 0x00]); // IMUL EAX, EAX, 320
    code.extend_from_slice(&[0x03, 0x05]); // ADD EAX, [cursor_x]
    code.extend_from_slice(&cursor_x.to_le_bytes());
    code.extend_from_slice(&[0x05, 0xC0, 0x12, 0x0A, 0x00]); // ADD EAX, A12C0h (framebuffer + 15 rows)
    code.extend_from_slice(&[0x89, 0xC7]); // MOV EDI, EAX
    code.extend_from_slice(&[0x80, 0x3D]); // CMP byte [visible], 0
    code.extend_from_slice(&visible.to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x74, 0x04, 0xB0, 0x0F, 0xEB, 0x02, 0xB0, 0x00]);
    code.extend_from_slice(&[0xB9, 0x08, 0x00, 0x00, 0x00, 0xF3, 0xAA]); // Paint 8 underline pixels.

    let done_label = code.len();
    code.extend_from_slice(&[0xB0, 0x20, 0xE6, 0x20, 0x61, 0xCF]); // PIC EOI; POPAD; IRETD
    let displacement = i32::try_from(done_label as i64 - (done_branch + 4) as i64)
        .expect("PIT timer branch fits rel32");
    code[done_branch..done_branch + 4].copy_from_slice(&displacement.to_le_bytes());
    code
}

/// Hide and erase the old underline while preserving EAX (the dequeued character).
fn build_cursor_erase_code() -> Vec<u8> {
    let counter = super::keyboard::BARE_METAL_BLINK_COUNTER_ADDRESS;
    let visible = super::keyboard::BARE_METAL_BLINK_VISIBLE_ADDRESS;
    let cursor_x = super::keyboard::BARE_METAL_CURSOR_X_ADDRESS;
    let cursor_y = super::keyboard::BARE_METAL_CURSOR_Y_ADDRESS;
    let mut code = vec![0x50]; // PUSH EAX
    code.extend_from_slice(&[0xC7, 0x05]); // Reset blink counter
    code.extend_from_slice(&counter.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    code.extend_from_slice(&[0xC6, 0x05]); // Hide cursor
    code.extend_from_slice(&visible.to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x8B, 0x05]); // MOV EAX, [cursor_y]
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.extend_from_slice(&[0x69, 0xC0, 0x40, 0x01, 0x00, 0x00]); // IMUL EAX, EAX, 320
    code.extend_from_slice(&[0x03, 0x05]); // ADD EAX, [cursor_x]
    code.extend_from_slice(&cursor_x.to_le_bytes());
    code.extend_from_slice(&[0x05, 0xC0, 0x12, 0x0A, 0x00]); // Cursor underline address.
    code.extend_from_slice(&[0x89, 0xC7, 0x31, 0xC0]); // EDI = address; AL = black.
    code.extend_from_slice(&[0xB9, 0x08, 0x00, 0x00, 0x00, 0xF3, 0xAA]); // Erase 8 pixels.
    code.push(0x58); // POP EAX
    code
}

/// Renderer ABI: ESI = 16 bitmap rows, EBX = x, EDX = y.
/// Each set bit writes palette index 0x0F to A0000 + y*320 + x.
fn build_glyph_draw_routine() -> Vec<u8> {
    let mut code = vec![
        0x60,                         // PUSHAD
        0x89, 0xD0,                   // MOV EAX, EDX
        0x69, 0xC0, 0x40, 0x01, 0, 0, // IMUL EAX, EAX, 320
        0x01, 0xD8,                   // ADD EAX, EBX
        0x05, 0x00, 0x00, 0x0A, 0x00, // ADD EAX, 0xA0000
        0x89, 0xC7,                   // MOV EDI, EAX
        0xB9, 0x10, 0x00, 0x00, 0x00, // MOV ECX, 16 rows
    ];

    let row_loop = code.len();
    code.extend_from_slice(&[
        0x0F, 0xB6, 0x16,             // MOVZX EDX, byte [ESI]
        0xBB, 0x80, 0x00, 0x00, 0x00, // MOV EBX, 80h
    ]);
    let bit_loop = code.len();
    code.extend_from_slice(&[
        0x85, 0xDA,                   // TEST EDX, EBX
        0x74, 0x05,                   // JZ background_pixel
        0xC6, 0x07, 0x0F,             // MOV byte [EDI], 0Fh
        0xEB, 0x03,                   // JMP next_pixel (skip the 3-byte background store)
        0xC6, 0x07, 0x00,             // MOV byte [EDI], 0 (background)
        0x47,                         // INC EDI
        0xD1, 0xEB,       // SHR EBX, 1
        0x75, 0x00,       // JNZ bit_loop
    ]);
    let bit_jnz_disp = code.len() - 1;
    code.extend_from_slice(&[
        0x81, 0xC7, 0x38, 0x01, 0x00, 0x00, // ADD EDI, 312 (next scan line)
        0x46,                               // INC ESI
        0xE2, 0x00,                         // LOOP row_loop
    ]);
    let row_loop_disp = code.len() - 1;
    code.extend_from_slice(&[0x61, 0xC3]); // POPAD; RET

    let bit_disp = i8::try_from(bit_loop as isize - (bit_jnz_disp + 1) as isize)
        .expect("glyph bit loop fits rel8");
    code[bit_jnz_disp] = bit_disp as u8;
    let row_disp = i8::try_from(row_loop as isize - (row_loop_disp + 1) as isize)
        .expect("glyph row loop fits rel8");
    code[row_loop_disp] = row_disp as u8;
    code
}

fn build_live_flags_lookup(characters: &[char]) -> Vec<u8> {
    let mut code = Vec::new();
    for character in characters {
        code.push(0x3D); // CMP EAX, codepoint
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.extend_from_slice(&[0x75, 0x06]); // JNE next_entry
        code.push(0xB8); // MOV EAX, joining flags
        code.extend_from_slice(&(super::font::joining_flags(*character) as u32).to_le_bytes());
        code.push(0xC3); // RET
    }
    code.extend_from_slice(&[0x31, 0xC0, 0xC3]); // Unknown -> no joining flags.
    code
}

/// EAX=codepoint, EDX=form (0 isolated, 1 final, 2 initial, 3 medial), ESI=bitmap.
fn build_live_bitmap_lookup(
    glyph_addresses: &[(char, [u32; 4])],
    fallback_addresses: [u32; 4],
) -> Vec<u8> {
    let mut code = Vec::new();
    for (character, addresses) in glyph_addresses {
        code.push(0x3D); // CMP EAX, codepoint
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.push(0x75);
        code.push(0x0B); // JNE next_entry (skip MOV/SHL/ADD/RET)
        code.push(0xBE); // MOV ESI, selected glyph's isolated bitmap
        code.extend_from_slice(&addresses[0].to_le_bytes());
        code.extend_from_slice(&[0xC1, 0xE2, 0x04]); // SHL EDX, 4 (16 bytes per form)
        code.extend_from_slice(&[0x01, 0xD6, 0xC3]); // ADD ESI, EDX; RET
    }
    code.push(0xBE); // Fallback glyph forms.
    code.extend_from_slice(&fallback_addresses[0].to_le_bytes());
    code.extend_from_slice(&[0xC1, 0xE2, 0x04, 0x01, 0xD6, 0xC3]);
    code
}

fn emit_call_rel32(
    code: &mut Vec<u8>,
    code_base: usize,
    target_offset: usize,
) -> Result<(), String> {
    code.push(0xE8);
    let displacement_index = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    patch_rel32(code, displacement_index, code_base, target_offset)
}

fn build_live_line_renderer(
    renderer_offset: usize,
    flags_lookup_offset: usize,
    bitmap_lookup_offset: usize,
    draw_routine_offset: usize,
) -> Result<Vec<u8>, String> {
    let line_buffer = super::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS;
    let line_length = super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS;
    let flags_temp = super::keyboard::BARE_METAL_SHELL_FLAGS_TEMP_ADDRESS;
    let character_temp = super::keyboard::BARE_METAL_SHELL_CHAR_TEMP_ADDRESS;
    let start_x = super::keyboard::BARE_METAL_SHELL_START_X_ADDRESS;
    let cursor_x = super::keyboard::BARE_METAL_CURSOR_X_ADDRESS;
    let cursor_y = super::keyboard::BARE_METAL_CURSOR_Y_ADDRESS;

    let mut code = vec![0x60]; // PUSHAD: preserve the keyboard consumer's state.

    // Clear the input area row-by-row without overwriting the prompt or later rows.
    code.extend_from_slice(&[0x8B, 0x05]); // MOV EAX, [cursor_y]
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.extend_from_slice(&[0x69, 0xC0, 0x40, 0x01, 0x00, 0x00]); // IMUL EAX, EAX, 320
    code.extend_from_slice(&[0x05, 0x00, 0x00, 0x0A, 0x00]); // ADD EAX, A0000h
    code.extend_from_slice(&[0x89, 0xC7]); // MOV EDI, EAX
    code.extend_from_slice(&[0xB9, 0x10, 0x00, 0x00, 0x00]); // MOV ECX, 16 scanlines
    let clear_row_loop = renderer_offset + code.len();
    code.extend_from_slice(&[0x51]); // PUSH ECX
    code.extend_from_slice(&[0xB9]); // MOV ECX, input_start_x
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_INPUT_CLEAR_WIDTH.to_le_bytes());
    code.extend_from_slice(&[0x31, 0xC0, 0xFC, 0xF3, 0xAA]); // Clear this scanline.
    code.extend_from_slice(&[0x83, 0xC7]); // ADD EDI, 320 - input_start_x
    code.push((320u32 - super::keyboard::BARE_METAL_SHELL_INPUT_CLEAR_WIDTH) as u8);
    code.extend_from_slice(&[0x59, 0xE2, 0x00]); // POP ECX; LOOP clear_row_loop
    let clear_loop_disp = code.len() - 1;
    let clear_disp = i8::try_from(
        clear_row_loop as isize - (renderer_offset + clear_loop_disp + 1) as isize,
    ).expect("16-row framebuffer clear loop fits rel8");
    code[clear_loop_disp] = clear_disp as u8;

    code.extend_from_slice(&[0x31, 0xC9]); // XOR ECX, ECX (glyph index)
    let loop_label = renderer_offset + code.len();
    code.extend_from_slice(&[0x3B, 0x0D]); // CMP ECX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x83, 0, 0, 0, 0]); // JAE render_done
    let done_branch = code.len() - 4;

    // Capture the current code point and its joining capabilities.
    code.extend_from_slice(&[0x8B, 0x04, 0x8D]); // MOV EAX, [line_buffer + ECX*4]
    code.extend_from_slice(&line_buffer.to_le_bytes());
    code.push(0xA3); // MOV [character_temp], EAX
    code.extend_from_slice(&character_temp.to_le_bytes());
    emit_call_rel32(&mut code, renderer_offset, flags_lookup_offset)?;
    code.push(0xA3); // MOV [flags_temp], EAX
    code.extend_from_slice(&flags_temp.to_le_bytes());
    code.extend_from_slice(&[0x31, 0xD2]); // XOR EDX, EDX (form = isolated)

    // Join to the previous logical character when both joining directions permit it.
    code.extend_from_slice(&[0x85, 0xC9]); // TEST ECX, ECX
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE skip_previous
    let no_previous_branch = code.len() - 4;
    code.extend_from_slice(&[0x8B, 0x04, 0x8D]); // MOV EAX, [line_buffer + ECX*4 - 4]
    code.extend_from_slice(&line_buffer.wrapping_sub(4).to_le_bytes());
    emit_call_rel32(&mut code, renderer_offset, flags_lookup_offset)?;
    code.extend_from_slice(&[0xA9, 0x02, 0x00, 0x00, 0x00]); // TEST EAX, can_join_next
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE skip_previous
    let previous_right_branch = code.len() - 4;
    code.push(0xA1); // MOV EAX, [current_flags]
    code.extend_from_slice(&flags_temp.to_le_bytes());
    code.extend_from_slice(&[0xA9, 0x01, 0x00, 0x00, 0x00]); // TEST EAX, can_join_previous
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE skip_previous
    let current_left_branch = code.len() - 4;
    code.extend_from_slice(&[0x83, 0xCA, 0x01]); // OR EDX, final-form bit
    let skip_previous = renderer_offset + code.len();

    // Join to the next logical character when both joining directions permit it.
    code.extend_from_slice(&[0x8B, 0xC1, 0x40]); // MOV EAX, ECX; INC EAX
    code.extend_from_slice(&[0x3B, 0x05]); // CMP EAX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x83, 0, 0, 0, 0]); // JAE skip_next
    let no_next_branch = code.len() - 4;
    code.extend_from_slice(&[0x8B, 0x04, 0x8D]); // MOV EAX, [line_buffer + ECX*4 + 4]
    code.extend_from_slice(&line_buffer.wrapping_add(4).to_le_bytes());
    emit_call_rel32(&mut code, renderer_offset, flags_lookup_offset)?;
    code.extend_from_slice(&[0xA9, 0x01, 0x00, 0x00, 0x00]); // TEST EAX, can_join_previous
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE skip_next
    let next_left_branch = code.len() - 4;
    code.push(0xA1); // MOV EAX, [current_flags]
    code.extend_from_slice(&flags_temp.to_le_bytes());
    code.extend_from_slice(&[0xA9, 0x02, 0x00, 0x00, 0x00]); // TEST EAX, can_join_next
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE skip_next
    let current_right_branch = code.len() - 4;
    code.extend_from_slice(&[0x83, 0xCA, 0x02]); // OR EDX, initial-form bit
    const _FORM_MEDIAL_NOTE: u8 = 3;
    let skip_next = renderer_offset + code.len();

    // Resolve the form bitmap and draw at start_x - index*8 (right-to-left).
    code.push(0xA1); // MOV EAX, [character_temp]
    code.extend_from_slice(&character_temp.to_le_bytes());
    emit_call_rel32(&mut code, renderer_offset, bitmap_lookup_offset)?;
    code.extend_from_slice(&[0x8B, 0xD9, 0xC1, 0xE3, 0x03]); // EBX = ECX * 8
    code.push(0xA1); // MOV EAX, [render_start_x]
    code.extend_from_slice(&start_x.to_le_bytes());
    code.extend_from_slice(&[0x29, 0xD8, 0x89, 0xC3]); // EBX = start_x - ECX*8
    code.extend_from_slice(&[0x8B, 0x15]); // MOV EDX, [cursor_y]
    code.extend_from_slice(&cursor_y.to_le_bytes());
    emit_call_rel32(&mut code, renderer_offset, draw_routine_offset)?;

    code.push(0x41); // INC ECX
    code.push(0xE9); // JMP render_loop
    let loop_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let done_label = renderer_offset + code.len();
    code.push(0xA1); // MOV EAX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0xC1, 0xE0, 0x03]); // EAX = line_length * 8
    code.push(0x8B);
    code.push(0x1D); // MOV EBX, [render_start_x]
    code.extend_from_slice(&start_x.to_le_bytes());
    code.extend_from_slice(&[0x29, 0xC3, 0x89, 0x1D]); // EBX = start_x - EAX; MOV [cursor_x], EBX
    code.extend_from_slice(&cursor_x.to_le_bytes());
    code.extend_from_slice(&[0x61, 0xC3]); // POPAD; RET

    patch_rel32(&mut code, done_branch, renderer_offset, done_label)?;
    patch_rel32(&mut code, no_previous_branch, renderer_offset, skip_previous)?;
    patch_rel32(&mut code, previous_right_branch, renderer_offset, skip_previous)?;
    patch_rel32(&mut code, current_left_branch, renderer_offset, skip_previous)?;
    patch_rel32(&mut code, no_next_branch, renderer_offset, skip_next)?;
    patch_rel32(&mut code, next_left_branch, renderer_offset, skip_next)?;
    patch_rel32(&mut code, current_right_branch, renderer_offset, skip_next)?;
    patch_rel32(&mut code, loop_jump, renderer_offset, loop_label)?;
    Ok(code)
}

fn build_prompt_draw_routine(
    glyph_addresses: &[u32],
    prompt_offset: usize,
    draw_routine_offset: usize,
) -> Result<Vec<u8>, String> {
    let cursor_y = super::keyboard::BARE_METAL_CURSOR_Y_ADDRESS;
    let mut code = Vec::new();
    for (index, bitmap_address) in glyph_addresses.iter().enumerate() {
        code.push(0xBE); // MOV ESI, bitmap
        code.extend_from_slice(&bitmap_address.to_le_bytes());
        code.push(0xBB); // MOV EBX, x (RTL)
        code.extend_from_slice(&(312u32 - index as u32 * 8).to_le_bytes());
        code.extend_from_slice(&[0x8B, 0x15]); // MOV EDX, [cursor_y]
        code.extend_from_slice(&cursor_y.to_le_bytes());
        emit_call_rel32(&mut code, prompt_offset, draw_routine_offset)?;
    }
    code.push(0xC3); // RET
    Ok(code)
}

fn patch_rel8(
    code: &mut [u8],
    displacement_index: usize,
    code_base: usize,
    target_offset: usize,
) -> Result<(), String> {
    let next = code_base
        .checked_add(displacement_index)
        .and_then(|offset| offset.checked_add(1))
        .ok_or_else(|| "عنوان القفزة القصيرة تجاوز المجال.".to_owned())?;
    let displacement = i8::try_from(target_offset as i64 - next as i64)
        .map_err(|_| "إزاحة rel8 خارج النطاق.".to_owned())?;
    code[displacement_index] = displacement as u8;
    Ok(())
}

/// EAX=Unicode code point -> EAX=Abjad value, or zero for unsupported characters.
fn build_abjad_lookup() -> Vec<u8> {
    let mut characters = vec![
        'ا', 'أ', 'إ', 'آ', 'ٱ', 'ء', 'ب', 'ج', 'د', 'ه', 'ة', 'و', 'ؤ',
        'ز', 'ح', 'ط', 'ي', 'ى', 'ئ', 'ك', 'ل', 'م', 'ن', 'س', 'ع', 'ف',
        'ص', 'ق', 'ر', 'ش', 'ت', 'ث', 'خ', 'ذ', 'ض', 'ظ', 'غ',
    ];
    for character in super::font::ARABIC_LETTERS {
        if !characters.contains(&character) {
            characters.push(character);
        }
    }

    let mut code = Vec::new();
    for character in characters {
        let value = calculate_abjad(&character.to_string()) as u32;
        if value == 0 {
            continue;
        }
        code.push(0x3D); // CMP EAX, Unicode code point
        code.extend_from_slice(&(character as u32).to_le_bytes());
        code.extend_from_slice(&[0x75, 0x06]); // JNE next entry
        code.push(0xB8); // MOV EAX, Abjad value
        code.extend_from_slice(&value.to_le_bytes());
        code.push(0xC3); // RET
    }
    code.extend_from_slice(&[0x31, 0xC0, 0xC3]); // Unknown -> zero
    code
}

/// ESI=filename UTF-32 pointer, ECX=character count; returns EAX=Abjad sum
/// or 0xFFFFFFFF when any character has no Abjad value.
fn build_abjad_sum_routine(
    routine_offset: usize,
    lookup_offset: usize,
) -> Result<Vec<u8>, String> {
    let mut code = vec![0x55, 0x31, 0xED]; // PUSH EBP; XOR EBP, EBP
    let loop_label = routine_offset + code.len();
    code.extend_from_slice(&[0x85, 0xC9]); // TEST ECX, ECX
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE sum_done
    let done_branch = code.len() - 4;
    code.extend_from_slice(&[0x8B, 0x06]); // MOV EAX, [ESI]
    emit_call_rel32(&mut code, routine_offset, lookup_offset)?;
    code.extend_from_slice(&[0x85, 0xC0]); // TEST EAX, EAX
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE invalid
    let invalid_branch = code.len() - 4;
    code.extend_from_slice(&[0x01, 0xC5]); // ADD EBP, EAX
    code.extend_from_slice(&[0x83, 0xC6, 0x04]); // ADD ESI, 4
    code.push(0x49); // DEC ECX
    code.push(0xE9); // JMP loop
    let loop_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let done_label = routine_offset + code.len();
    code.extend_from_slice(&[0x89, 0xE8, 0x5D, 0xC3]); // MOV EAX, EBP; POP EBP; RET
    let invalid_label = routine_offset + code.len();
    code.extend_from_slice(&[0x5D, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0xC3]);

    patch_rel32(&mut code, done_branch, routine_offset, done_label)?;
    patch_rel32(&mut code, invalid_branch, routine_offset, invalid_label)?;
    patch_rel32(&mut code, loop_jump, routine_offset, loop_label)?;
    Ok(code)
}

/// Generate a bounded ATA PIO transfer function.
/// ABI: EAX = LBA28 sector; ESI = source for write; EDI = destination for read.
/// Returns EAX=0 on success or EAX=1 on timeout/device error.
fn build_ata_pio_routine(routine_offset: usize, write: bool) -> Result<Vec<u8>, String> {
    const POLL_LIMIT: [u8; 4] = [0x00, 0x00, 0x10, 0x00]; // 1,048,576 polls
    let mut code = vec![0x60, 0x89, 0xC5]; // PUSHAD; MOV EBP, EAX

    // Select primary master in LBA28 mode and wait the required 400 ns.
    code.extend_from_slice(&[0x89, 0xE8, 0xC1, 0xE8, 0x18, 0x24, 0x0F, 0x0C, 0xE0]);
    code.extend_from_slice(&[0xBA, 0xF6, 0x01, 0x00, 0x00, 0xEE]); // MOV EDX, 1F6h; OUT DX, AL
    code.extend_from_slice(&[0xBA, 0xF6, 0x03, 0x00, 0x00, 0xEC, 0xEC, 0xEC, 0xEC]); // Alternate status delay

    // Wait for BSY to clear before programming the task-file registers.
    code.extend_from_slice(&[0xBA, 0xF7, 0x01, 0x00, 0x00, 0xB9]);
    code.extend_from_slice(&POLL_LIMIT);
    let pre_poll = routine_offset + code.len();
    code.extend_from_slice(&[0xEC, 0xA8, 0x80]);
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JZ pre_ready
    let pre_ready_branch = code.len() - 4;
    code.extend_from_slice(&[0xE2, 0x00]); // LOOP pre_poll
    let pre_loop_branch = code.len() - 1;
    code.push(0xE9); // Timeout -> failure
    let pre_timeout_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let pre_ready = routine_offset + code.len();
    code.extend_from_slice(&[0xA8, 0x21]); // TEST AL, ERR | DF
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    let pre_error_branch = code.len() - 4;

    // Sector count = 1 and the three low LBA bytes.
    code.extend_from_slice(&[0xBA, 0xF2, 0x01, 0x00, 0x00, 0xB0, 0x01, 0xEE]);
    code.extend_from_slice(&[0x89, 0xE8, 0xBA, 0xF3, 0x01, 0x00, 0x00, 0xEE]);
    code.extend_from_slice(&[0xC1, 0xE8, 0x08, 0x42, 0xEE]);
    code.extend_from_slice(&[0xC1, 0xE8, 0x08, 0x42, 0xEE]);

    // Issue READ SECTORS or WRITE SECTORS.
    code.extend_from_slice(&[0xBA, 0xF7, 0x01, 0x00, 0x00, 0xB0, if write { 0x30 } else { 0x20 }, 0xEE]);
    code.extend_from_slice(&[0xBA, 0xF7, 0x01, 0x00, 0x00, 0xB9]);
    code.extend_from_slice(&POLL_LIMIT);
    let data_poll = routine_offset + code.len();
    code.extend_from_slice(&[0xEC, 0xA8, 0x80]);
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JZ status_ready
    let data_status_branch = code.len() - 4;
    code.extend_from_slice(&[0xE2, 0x00]); // LOOP data_poll (still BSY)
    let data_busy_loop = code.len() - 1;
    code.push(0xE9);
    let data_timeout_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let status_ready = routine_offset + code.len();
    code.extend_from_slice(&[0xA8, 0x21]); // TEST AL, ERR | DF
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    let data_error_branch = code.len() - 4;
    code.extend_from_slice(&[0xA8, 0x08]); // TEST AL, DRQ
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNZ data_ready
    let drq_branch = code.len() - 4;
    code.extend_from_slice(&[0xE2, 0x00]); // LOOP data_poll (DRQ not yet asserted)
    let no_drq_loop = code.len() - 1;
    code.push(0xE9);
    let no_drq_timeout_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let data_ready_label = routine_offset + code.len();
    code.extend_from_slice(&[0xBA, 0xF0, 0x01, 0x00, 0x00, 0xB9, 0x00, 0x01, 0x00, 0x00]);
    code.push(0xFC); // CLD
    code.extend_from_slice(if write { &[0x66, 0xF3, 0x6F] } else { &[0x66, 0xF3, 0x6D] }); // REP OUTSW / INSW (16-bit words)

    // Wait until the transfer command has completed.
    code.extend_from_slice(&[0xBA, 0xF7, 0x01, 0x00, 0x00, 0xB9]);
    code.extend_from_slice(&POLL_LIMIT);
    let finish_poll = routine_offset + code.len();
    code.extend_from_slice(&[0xEC, 0xA8, 0x80]);
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JZ finish_ready
    let finish_status_branch = code.len() - 4;
    code.extend_from_slice(&[0xE2, 0x00]); // LOOP finish_poll
    let finish_loop = code.len() - 1;
    code.push(0xE9);
    let finish_timeout_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let finish_ready = routine_offset + code.len();
    code.extend_from_slice(&[0xA8, 0x21]); // TEST AL, ERR | DF
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    let finish_error_branch = code.len() - 4;

    if write {
        // Flush the drive's write cache so a successful save survives power-off.
        code.extend_from_slice(&[0xBA, 0xF7, 0x01, 0x00, 0x00, 0xB0, 0xE7, 0xEE]);
        code.extend_from_slice(&[0xB9]);
        code.extend_from_slice(&POLL_LIMIT);
        let flush_poll = routine_offset + code.len();
        code.extend_from_slice(&[0xEC, 0xA8, 0x80]);
        code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JZ flush_ready
        let flush_status_branch = code.len() - 4;
        code.extend_from_slice(&[0xE2, 0x00]); // LOOP flush_poll
        let flush_loop = code.len() - 1;
        code.push(0xE9);
        let flush_timeout_jump = code.len();
        code.extend_from_slice(&[0, 0, 0, 0]);
        let flush_ready = routine_offset + code.len();
        code.extend_from_slice(&[0xA8, 0x21]); // TEST AL, ERR | DF
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
        let flush_error_branch = code.len() - 4;

        let success = routine_offset + code.len();
        code.extend_from_slice(&[0x61, 0x31, 0xC0, 0xC3]); // POPAD; XOR EAX,EAX; RET
        let failure = routine_offset + code.len();
        code.extend_from_slice(&[0x61, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3]); // POPAD; MOV EAX,1; RET

        patch_rel32(&mut code, pre_ready_branch, routine_offset, pre_ready)?;
        patch_rel8(&mut code, pre_loop_branch, routine_offset, pre_poll)?;
        patch_rel32(&mut code, pre_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, pre_error_branch, routine_offset, failure)?;
        patch_rel32(&mut code, data_status_branch, routine_offset, status_ready)?;
        patch_rel8(&mut code, data_busy_loop, routine_offset, data_poll)?;
        patch_rel32(&mut code, data_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, data_error_branch, routine_offset, failure)?;
        patch_rel32(&mut code, drq_branch, routine_offset, data_ready_label)?;
        patch_rel8(&mut code, no_drq_loop, routine_offset, data_poll)?;
        patch_rel32(&mut code, no_drq_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, finish_status_branch, routine_offset, finish_ready)?;
        patch_rel8(&mut code, finish_loop, routine_offset, finish_poll)?;
        patch_rel32(&mut code, finish_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, finish_error_branch, routine_offset, failure)?;
        patch_rel32(&mut code, flush_status_branch, routine_offset, flush_ready)?;
        patch_rel8(&mut code, flush_loop, routine_offset, flush_poll)?;
        patch_rel32(&mut code, flush_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, flush_error_branch, routine_offset, failure)?;
        debug_assert!(success < failure);
    } else {
        let success = routine_offset + code.len();
        code.extend_from_slice(&[0x61, 0x31, 0xC0, 0xC3]);
        let failure = routine_offset + code.len();
        code.extend_from_slice(&[0x61, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3]);

        patch_rel32(&mut code, pre_ready_branch, routine_offset, pre_ready)?;
        patch_rel8(&mut code, pre_loop_branch, routine_offset, pre_poll)?;
        patch_rel32(&mut code, pre_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, pre_error_branch, routine_offset, failure)?;
        patch_rel32(&mut code, data_status_branch, routine_offset, status_ready)?;
        patch_rel8(&mut code, data_busy_loop, routine_offset, data_poll)?;
        patch_rel32(&mut code, data_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, data_error_branch, routine_offset, failure)?;
        patch_rel32(&mut code, drq_branch, routine_offset, data_ready_label)?;
        patch_rel8(&mut code, no_drq_loop, routine_offset, data_poll)?;
        patch_rel32(&mut code, no_drq_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, finish_status_branch, routine_offset, finish_ready)?;
        patch_rel8(&mut code, finish_loop, routine_offset, finish_poll)?;
        patch_rel32(&mut code, finish_timeout_jump, routine_offset, failure)?;
        patch_rel32(&mut code, finish_error_branch, routine_offset, failure)?;
        debug_assert!(success < failure);
    }

    Ok(code)
}

fn build_bfs_save_routine(
    routine_offset: usize,
    abjad_sum_offset: usize,
    ata_read_offset: usize,
    ata_write_offset: usize,
) -> Result<Vec<u8>, String> {
    let line_buffer = super::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS;
    let line_length = super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS;
    let sector_buffer = super::bfs::BFS_SECTOR_BUFFER_ADDRESS;
    let name_length = super::bfs::BFS_NAME_LENGTH_TEMP_ADDRESS;
    let text_length = super::bfs::BFS_TEXT_LENGTH_TEMP_ADDRESS;
    let abjad_temp = super::bfs::BFS_ABJAD_TEMP_ADDRESS;

    let mut code = vec![0x60]; // PUSHAD
    let mut failure_branches = Vec::new();

    code.extend_from_slice(&[0x83, 0x3D]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(8); // Prefix + one name + delimiter + one text character.
    code.extend_from_slice(&[0x0F, 0x82, 0, 0, 0, 0]); // JB failure
    failure_branches.push(code.len() - 4);

    code.push(0xBE); // MOV ESI, line_buffer + five UTF-32 command characters.
    code.extend_from_slice(&(line_buffer + 20).to_le_bytes());
    code.extend_from_slice(&[0x31, 0xC9]); // XOR ECX, ECX
    let name_scan = routine_offset + code.len();
    code.extend_from_slice(&[0x3B, 0x0D]); // CMP ECX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x83, 0, 0, 0, 0]); // JAE failure
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x8B, 0x06, 0x3D, 0x20, 0x00, 0x00, 0x00]); // MOV EAX,[ESI]; CMP space
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE name_found
    let name_found_branch = code.len() - 4;
    code.extend_from_slice(&[0x83, 0xC6, 0x04, 0x41]); // ADD ESI,4; INC ECX
    code.push(0xE9); // JMP name_scan
    let name_scan_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let name_found = routine_offset + code.len();
    code.extend_from_slice(&[0x85, 0xC9]); // TEST ECX, ECX
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE failure
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x83, 0xF9, 0x20]); // CMP ECX, 32
    code.extend_from_slice(&[0x0F, 0x87, 0, 0, 0, 0]); // JA failure
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x89, 0x0D]); // MOV [name_length], ECX
    code.extend_from_slice(&name_length.to_le_bytes());

    code.push(0xA1); // MOV EAX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x83, 0xE8, 0x06, 0x29, 0xC8, 0x85, 0xC0]); // len - prefix - name - delimiter
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE failure (empty text)
    failure_branches.push(code.len() - 4);
    code.push(0xA3); // MOV [text_length], EAX
    code.extend_from_slice(&text_length.to_le_bytes());

    code.push(0xBE);
    code.extend_from_slice(&(line_buffer + 20).to_le_bytes());
    code.extend_from_slice(&[0x8B, 0x0D]); // MOV ECX, [name_length]
    code.extend_from_slice(&name_length.to_le_bytes());
    emit_call_rel32(&mut code, routine_offset, abjad_sum_offset)?;
    code.extend_from_slice(&[0x83, 0xF8, 0xFF]); // CMP EAX, -1
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x85, 0xC0]); // TEST EAX, EAX
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x3D, 0xFF, 0x3F, 0x00, 0x00]); // LBA28 data window: Abjad <= 16383
    code.extend_from_slice(&[0x0F, 0x87, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xA3); // MOV [abjad_temp], EAX
    code.extend_from_slice(&abjad_temp.to_le_bytes());

    // Read the destination first so another filename with the same Abjad value
    // is never silently overwritten.
    code.push(0xA1);
    code.extend_from_slice(&abjad_temp.to_le_bytes());
    code.extend_from_slice(&[0x05, 0x00, 0x10, 0x00, 0x00]); // ADD EAX, 4096
    code.push(0xBF);
    code.extend_from_slice(&sector_buffer.to_le_bytes()); // MOV EDI, sector_buffer
    emit_call_rel32(&mut code, routine_offset, ata_read_offset)?;
    code.extend_from_slice(&[0x85, 0xC0]); // TEST EAX, ATA read status
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);

    code.push(0xBE);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    code.extend_from_slice(&[0xB9, 0x80, 0x00, 0x00, 0x00]); // 128 dwords
    code.extend_from_slice(&[0x31, 0xC0]); // XOR EAX, EAX
    let sector_scan = routine_offset + code.len();
    code.extend_from_slice(&[0x8B, 0x06, 0x85, 0xC0]); // MOV EAX,[ESI]; TEST EAX,EAX
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNZ occupied
    let occupied_branch = code.len() - 4;
    code.extend_from_slice(&[0x83, 0xC6, 0x04, 0xE2, 0x00]); // ADD ESI,4; LOOP scan
    let sector_loop_branch = code.len() - 1;
    code.push(0xE9); // JMP sector_empty
    let empty_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let occupied = routine_offset + code.len();
    code.extend_from_slice(&[0x81, 0x3D]);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    code.extend_from_slice(&u32::from_le_bytes(super::bfs::BFS_MAGIC).to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE failure (non-BFS data)
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x81, 0x3D]);
    code.extend_from_slice(&(sector_buffer + 4).to_le_bytes());
    code.extend_from_slice(&super::bfs::BFS_VERSION.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xA1); // MOV EAX, [stored Abjad]
    code.extend_from_slice(&(sector_buffer + 8).to_le_bytes());
    code.extend_from_slice(&[0x3B, 0x05]); // CMP EAX, [abjad_temp]
    code.extend_from_slice(&abjad_temp.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xA1);
    code.extend_from_slice(&(sector_buffer + 12).to_le_bytes());
    code.extend_from_slice(&[0x3B, 0x05]);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xBE);
    code.extend_from_slice(&(line_buffer + 20).to_le_bytes());
    code.push(0xBF);
    code.extend_from_slice(&(sector_buffer + super::bfs::BFS_HEADER_SIZE as u32).to_le_bytes());
    code.extend_from_slice(&[0x8B, 0x0D]);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xA7]); // REPE CMPSD
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE failure
    failure_branches.push(code.len() - 4);

    let sector_empty = routine_offset + code.len();
    // Construct a zero-filled BFS1 sector.
    code.push(0xBF);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    code.extend_from_slice(&[0x31, 0xC0, 0xB9, 0x80, 0x00, 0x00, 0x00, 0xFC, 0xF3, 0xAB]);
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    code.extend_from_slice(&u32::from_le_bytes(super::bfs::BFS_MAGIC).to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&(sector_buffer + 4).to_le_bytes());
    code.extend_from_slice(&super::bfs::BFS_VERSION.to_le_bytes());
    code.push(0xA1);
    code.extend_from_slice(&abjad_temp.to_le_bytes());
    code.extend_from_slice(&[0xA3]);
    code.extend_from_slice(&(sector_buffer + 8).to_le_bytes());
    code.push(0xA1);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.push(0xA3);
    code.extend_from_slice(&(sector_buffer + 12).to_le_bytes());
    code.push(0xA1);
    code.extend_from_slice(&text_length.to_le_bytes());
    code.push(0xA3);
    code.extend_from_slice(&(sector_buffer + 16).to_le_bytes());

    // Copy the filename and payload from the live UTF-32 input buffer.
    code.push(0xBE);
    code.extend_from_slice(&(line_buffer + 20).to_le_bytes());
    code.push(0xBF);
    code.extend_from_slice(&(sector_buffer + super::bfs::BFS_HEADER_SIZE as u32).to_le_bytes());
    code.extend_from_slice(&[0x8B, 0x0D]);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xA5]); // REP MOVSD (filename)
    code.extend_from_slice(&[0x83, 0xC6, 0x04]); // Skip separator after filename
    code.extend_from_slice(&[0x8B, 0x0D]);
    code.extend_from_slice(&text_length.to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xA5]); // REP MOVSD (file text)

    code.push(0xA1);
    code.extend_from_slice(&abjad_temp.to_le_bytes());
    code.extend_from_slice(&[0x05, 0x00, 0x10, 0x00, 0x00]); // Physical LBA = 4096 + Abjad
    code.push(0xBE);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    emit_call_rel32(&mut code, routine_offset, ata_write_offset)?;
    code.extend_from_slice(&[0x85, 0xC0]);
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);

    let success = routine_offset + code.len();
    code.extend_from_slice(&[0x61, 0x31, 0xC0, 0xC3]); // POPAD; return success
    let failure = routine_offset + code.len();
    code.extend_from_slice(&[0x61, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3]);

    patch_rel32(&mut code, name_found_branch, routine_offset, name_found)?;
    patch_rel32(&mut code, name_scan_jump, routine_offset, name_scan)?;
    patch_rel32(&mut code, occupied_branch, routine_offset, occupied)?;
    patch_rel32(&mut code, empty_jump, routine_offset, sector_empty)?;
    patch_rel8(&mut code, sector_loop_branch, routine_offset, sector_scan)?;
    for displacement in failure_branches {
        patch_rel32(&mut code, displacement, routine_offset, failure)?;
    }
    debug_assert!(success < failure);
    Ok(code)
}

fn build_bfs_open_routine(
    routine_offset: usize,
    abjad_sum_offset: usize,
    ata_read_offset: usize,
) -> Result<Vec<u8>, String> {
    let line_buffer = super::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS;
    let line_length = super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS;
    let sector_buffer = super::bfs::BFS_SECTOR_BUFFER_ADDRESS;
    let name_length = super::bfs::BFS_NAME_LENGTH_TEMP_ADDRESS;
    let text_length = super::bfs::BFS_TEXT_LENGTH_TEMP_ADDRESS;
    let abjad_temp = super::bfs::BFS_ABJAD_TEMP_ADDRESS;
    let mut code = vec![0x60]; // PUSHAD
    let mut failure_branches = Vec::new();

    code.extend_from_slice(&[0x83, 0x3D]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(6); // Five-character prefix and at least one name character.
    code.extend_from_slice(&[0x0F, 0x82, 0, 0, 0, 0]); // JB failure
    failure_branches.push(code.len() - 4);
    code.push(0xA1);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x83, 0xE8, 0x05, 0x85, 0xC0]); // name_length = len - 5
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE failure
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x83, 0xF8, 0x20]); // CMP name_length, 32
    code.extend_from_slice(&[0x0F, 0x87, 0, 0, 0, 0]); // JA failure
    failure_branches.push(code.len() - 4);
    code.push(0xA3);
    code.extend_from_slice(&name_length.to_le_bytes());

    code.push(0xBE);
    code.extend_from_slice(&(line_buffer + 20).to_le_bytes());
    code.extend_from_slice(&[0x8B, 0x0D]);
    code.extend_from_slice(&name_length.to_le_bytes());
    emit_call_rel32(&mut code, routine_offset, abjad_sum_offset)?;
    code.extend_from_slice(&[0x83, 0xF8, 0xFF]); // CMP EAX, -1
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x85, 0xC0]); // TEST EAX, EAX
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x3D, 0xFF, 0x3F, 0x00, 0x00]); // Abjad <= 16383
    code.extend_from_slice(&[0x0F, 0x87, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xA3);
    code.extend_from_slice(&abjad_temp.to_le_bytes());

    code.push(0xA1);
    code.extend_from_slice(&abjad_temp.to_le_bytes());
    code.extend_from_slice(&[0x05, 0x00, 0x10, 0x00, 0x00]);
    code.push(0xBF);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    emit_call_rel32(&mut code, routine_offset, ata_read_offset)?;
    code.extend_from_slice(&[0x85, 0xC0]);
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);

    code.extend_from_slice(&[0x81, 0x3D]);
    code.extend_from_slice(&sector_buffer.to_le_bytes());
    code.extend_from_slice(&u32::from_le_bytes(super::bfs::BFS_MAGIC).to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.extend_from_slice(&[0x81, 0x3D]);
    code.extend_from_slice(&(sector_buffer + 4).to_le_bytes());
    code.extend_from_slice(&super::bfs::BFS_VERSION.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);

    code.push(0xA1);
    code.extend_from_slice(&(sector_buffer + 8).to_le_bytes());
    code.extend_from_slice(&[0x3B, 0x05]);
    code.extend_from_slice(&abjad_temp.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xA1);
    code.extend_from_slice(&(sector_buffer + 12).to_le_bytes());
    code.extend_from_slice(&[0x3B, 0x05]);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xBE);
    code.extend_from_slice(&(sector_buffer + super::bfs::BFS_HEADER_SIZE as u32).to_le_bytes());
    code.push(0xBF);
    code.extend_from_slice(&(line_buffer + 20).to_le_bytes());
    code.extend_from_slice(&[0x8B, 0x0D]);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xA7]); // REPE CMPSD
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);

    code.push(0xA1);
    code.extend_from_slice(&(sector_buffer + 16).to_le_bytes()); // text length
    code.extend_from_slice(&[0x83, 0xF8, 0x27]); // at most 39 glyph cells on one line
    code.extend_from_slice(&[0x0F, 0x87, 0, 0, 0, 0]);
    failure_branches.push(code.len() - 4);
    code.push(0xA3);
    code.extend_from_slice(&text_length.to_le_bytes());

    code.push(0xBE);
    code.extend_from_slice(&(sector_buffer + super::bfs::BFS_HEADER_SIZE as u32).to_le_bytes());
    code.push(0xA1);
    code.extend_from_slice(&name_length.to_le_bytes());
    code.extend_from_slice(&[0xC1, 0xE0, 0x02, 0x01, 0xC6]); // ESI += name_length * 4
    code.push(0xBF);
    code.extend_from_slice(&line_buffer.to_le_bytes());
    code.push(0xA1);
    code.extend_from_slice(&text_length.to_le_bytes());
    code.push(0xA3);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x89, 0xC1, 0xFC, 0xF3, 0xA5]); // Copy text to the shell line buffer.

    code.extend_from_slice(&[0x61, 0x31, 0xC0, 0xC3]); // POPAD; success
    let failure = routine_offset + code.len();
    code.extend_from_slice(&[0x61, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3]);
    for displacement in failure_branches {
        patch_rel32(&mut code, displacement, routine_offset, failure)?;
    }
    Ok(code)
}

/// Disable paging before clearing the active directory and four page tables.
fn build_abjad_burn_routine(routine_offset: usize, bss_size: u32) -> Vec<u8> {
    let mut code = vec![0xFA]; // CLI: no interrupt may use the tables being retired.

    code.extend_from_slice(&[0x0F, 0x20, 0xC0]); // MOV EAX, CR0
    code.extend_from_slice(&[0x25, 0xFF, 0xFF, 0xFF, 0x7F]); // AND EAX, ~CR0.PG
    code.extend_from_slice(&[0x0F, 0x22, 0xC0]); // MOV CR0, EAX (paging is now disabled)

    // Scrub only the kernel-owned Abjad root and morphology pages.
    code.push(0xBF); // MOV EDI, .bss base
    code.extend_from_slice(&ABJAD_KERNEL_BSS_BASE.to_le_bytes());
    code.extend_from_slice(&[0x31, 0xC0, 0xB9]); // XOR EAX, EAX; MOV ECX, dword count
    code.extend_from_slice(&(bss_size / 4).to_le_bytes());
    code.extend_from_slice(&[0xFC, 0xF3, 0xAB]); // CLD; REP STOSD

    // The directory, four identity tables, and Abjad virtual table occupy 6 * 4 KiB.
    code.push(0xBF);
    code.extend_from_slice(&super::boot_sector::PAGE_DIRECTORY_PHYSICAL.to_le_bytes());
    code.extend_from_slice(&[0x31, 0xC0, 0xB9, 0x00, 0x18, 0x00, 0x00]);
    code.extend_from_slice(&[0xFC, 0xF3, 0xAB]);

    // Clear the Mode 13h framebuffer without touching disk or firmware memory.
    code.push(0xBF);
    code.extend_from_slice(&super::boot_sector::FRAMEBUFFER_ADDRESS.to_le_bytes());
    code.extend_from_slice(&[0x31, 0xC0, 0xB9, 0x80, 0x3E, 0x00, 0x00]);
    code.extend_from_slice(&[0xFC, 0xF3, 0xAB]);

    // Terminal state. A reboot reconstructs the boot page tables.
    code.extend_from_slice(&[0x31, 0xC0, 0x31, 0xDB, 0x31, 0xC9, 0x31, 0xD2, 0x31, 0xF6, 0x31, 0xFF, 0x31, 0xED]);
    let halt = routine_offset + code.len();
    code.extend_from_slice(&[0xF4, 0xEB, 0xFD]); // HLT; JMP back to HLT
    debug_assert_eq!(halt + 2, routine_offset + code.len() - 1);
    code
}

fn build_shell_dispatcher(
    dispatcher_offset: usize,
    renderer_offset: usize,
    prompt_draw_offset: usize,
    save_routine_offset: usize,
    open_routine_offset: usize,
    burn_routine_offset: usize,
    jump_labels: &[(String, usize)],
) -> Result<Vec<u8>, String> {
    let line_buffer = super::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS;
    let line_length = super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS;
    let start_x = super::keyboard::BARE_METAL_SHELL_START_X_ADDRESS;
    let cursor_y = super::keyboard::BARE_METAL_CURSOR_Y_ADDRESS;
    let mut code = Vec::new();
    let mut clear_mismatch = Vec::new();
    let mut print_to_save = Vec::new();
    let mut save_to_open = Vec::new();
    let mut open_to_jump = Vec::new();
    let mut open_to_prompt = Vec::new();
    let mut prompt_jumps = Vec::new();
    let mut output_jumps = Vec::new();

    // امسح الشاشة
    let clear_command = "امسح الشاشة";
    let clear_chars: Vec<char> = clear_command.chars().collect();
    code.extend_from_slice(&[0x83, 0x3D]); // CMP dword [line_length], clear length
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(clear_chars.len() as u8);
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_print
    clear_mismatch.push(code.len() - 4);
    for (index, character) in clear_chars.iter().enumerate() {
        code.push(0xA1); // MOV EAX, [line_buffer + index*4]
        code.extend_from_slice(&(line_buffer + index as u32 * 4).to_le_bytes());
        code.push(0x3D); // CMP EAX, code point
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_print
        clear_mismatch.push(code.len() - 4);
    }

    // Clear the framebuffer, reset the line and redraw the prompt.
    code.extend_from_slice(&[0xBF, 0x00, 0x00, 0x0A, 0x00]); // MOV EDI, A0000h
    code.extend_from_slice(&[0x31, 0xC0, 0xB9, 0x80, 0x3E, 0x00, 0x00]);
    code.extend_from_slice(&[0xFC, 0xF3, 0xAB]); // CLD; REP STOSD
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.extend_from_slice(&super::keyboard::BARE_METAL_CURSOR_START_Y.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&start_x.to_le_bytes());
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_INPUT_START_X.to_le_bytes());
    emit_call_rel32(&mut code, dispatcher_offset, prompt_draw_offset)?;
    emit_call_rel32(&mut code, dispatcher_offset, renderer_offset)?;
    code.push(0xE9); // JMP done
    let clear_done = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    prompt_jumps.push(clear_done);

    let try_burn = dispatcher_offset + code.len();
    for displacement in clear_mismatch {
        patch_rel32(&mut code, displacement, dispatcher_offset, try_burn)?;
    }

    // احرق: retire Abjad pages, disable paging, scrub kernel memory and framebuffer.
    let burn_command = "احرق";
    let burn_chars: Vec<char> = burn_command.chars().collect();
    code.extend_from_slice(&[0x83, 0x3D]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(burn_chars.len() as u8);
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_print
    let mut burn_mismatch = vec![code.len() - 4];
    for (index, character) in burn_chars.iter().enumerate() {
        code.push(0xA1);
        code.extend_from_slice(&(line_buffer + index as u32 * 4).to_le_bytes());
        code.push(0x3D);
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_print
        burn_mismatch.push(code.len() - 4);
    }
    emit_call_rel32(&mut code, dispatcher_offset, burn_routine_offset)?;

    let try_print = dispatcher_offset + code.len();
    for displacement in burn_mismatch {
        patch_rel32(&mut code, displacement, dispatcher_offset, try_print)?;
    }

    // اطبع <text>
    let print_prefix = "اطبع ";
    let print_chars: Vec<char> = print_prefix.chars().collect();
    code.extend_from_slice(&[0x83, 0x3D]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(print_chars.len() as u8);
    code.extend_from_slice(&[0x0F, 0x82, 0, 0, 0, 0]); // JB try_save
    print_to_save.push(code.len() - 4);
    for (index, character) in print_chars.iter().enumerate() {
        code.push(0xA1);
        code.extend_from_slice(&(line_buffer + index as u32 * 4).to_le_bytes());
        code.push(0x3D);
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_save
        print_to_save.push(code.len() - 4);
    }

    code.push(0xBE); // MOV ESI, line_buffer + prefix length
    code.extend_from_slice(&(line_buffer + print_chars.len() as u32 * 4).to_le_bytes());
    code.push(0xBF); // MOV EDI, line_buffer
    code.extend_from_slice(&line_buffer.to_le_bytes());
    code.push(0xA1); // MOV EAX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x83, 0xE8, print_chars.len() as u8]); // SUB EAX, prefix length
    code.push(0xA3); // MOV [line_length], EAX before REP MOVSD.
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x89, 0xC1, 0xFC, 0xF3, 0xA5]); // ECX=payload length; REP MOVSD
    code.push(0xE9); // JMP output_line
    let print_output_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    output_jumps.push(print_output_jump);

    let try_save = dispatcher_offset + code.len();
    for displacement in print_to_save {
        patch_rel32(&mut code, displacement, dispatcher_offset, try_save)?;
    }

    // احفظ <name> <text>
    let save_prefix = "احفظ ";
    let save_chars: Vec<char> = save_prefix.chars().collect();
    code.extend_from_slice(&[0x83, 0x3D]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(8); // The command requires a name, delimiter and at least one text char.
    code.extend_from_slice(&[0x0F, 0x82, 0, 0, 0, 0]); // JB try_open
    save_to_open.push(code.len() - 4);
    for (index, character) in save_chars.iter().enumerate() {
        code.push(0xA1);
        code.extend_from_slice(&(line_buffer + index as u32 * 4).to_le_bytes());
        code.push(0x3D);
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_open
        save_to_open.push(code.len() - 4);
    }
    emit_call_rel32(&mut code, dispatcher_offset, save_routine_offset)?;
    code.extend_from_slice(&[0x85, 0xC0]); // TEST EAX, save status
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNZ next_prompt
    let save_error = code.len() - 4;
    code.push(0xE9); // Save succeeded: prompt on the next line.
    let save_success_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    open_to_prompt.push(save_success_jump);

    let try_open = dispatcher_offset + code.len();
    for displacement in save_to_open {
        patch_rel32(&mut code, displacement, dispatcher_offset, try_open)?;
    }

    // افتح <name>
    let open_prefix = "افتح ";
    let open_chars: Vec<char> = open_prefix.chars().collect();
    code.extend_from_slice(&[0x83, 0x3D]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(open_chars.len() as u8);
    code.extend_from_slice(&[0x0F, 0x86, 0, 0, 0, 0]); // JBE try_jump
    open_to_jump.push(code.len() - 4);
    for (index, character) in open_chars.iter().enumerate() {
        code.push(0xA1);
        code.extend_from_slice(&(line_buffer + index as u32 * 4).to_le_bytes());
        code.push(0x3D);
        code.extend_from_slice(&(*character as u32).to_le_bytes());
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE try_jump
        open_to_jump.push(code.len() - 4);
    }
    emit_call_rel32(&mut code, dispatcher_offset, open_routine_offset)?;
    code.extend_from_slice(&[0x85, 0xC0]); // TEST EAX, open status
    code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNZ next_prompt
    open_to_prompt.push(code.len() - 4);
    code.push(0xE9); // JMP output_line (open routine placed text in line buffer)
    let open_output_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    output_jumps.push(open_output_jump);

    // Open/save mismatches proceed to the runtime label dispatcher first.
    let try_jump = dispatcher_offset + code.len();
    for displacement in open_to_prompt.into_iter().chain(open_to_jump) {
        patch_rel32(&mut code, displacement, dispatcher_offset, try_jump)?;
    }
    patch_rel32(&mut code, save_error, dispatcher_offset, try_jump)?;

    // اقفز <label>: match a runtime label and jump directly into its code.

    let jump_prefix = "اقفز ";
    let jump_prefix_chars: Vec<char> = jump_prefix.chars().collect();
    for (label, target_offset) in jump_labels {
        let label_chars: Vec<char> = label.chars().collect();
        if label_chars.is_empty()
            || label_chars.len() + jump_prefix_chars.len()
                > super::keyboard::BARE_METAL_SHELL_BUFFER_CAPACITY as usize
        {
            continue;
        }

        code.extend_from_slice(&[0x83, 0x3D]); // CMP [line_length], exact command length
        code.extend_from_slice(&line_length.to_le_bytes());
        code.push((jump_prefix_chars.len() + label_chars.len()) as u8);
        code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]); // JNE next candidate
        let mut mismatch_branches = vec![code.len() - 4];

        for (index, character) in jump_prefix_chars.iter().chain(label_chars.iter()).enumerate() {
            code.push(0xA1); // MOV EAX, [line_buffer + index*4]
            code.extend_from_slice(&(line_buffer + index as u32 * 4).to_le_bytes());
            code.push(0x3D); // CMP EAX, command code point
            code.extend_from_slice(&(*character as u32).to_le_bytes());
            code.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
            mismatch_branches.push(code.len() - 4);
        }

        // Preserve the user program's registers around prompt restoration.
        code.push(0x60); // PUSHAD

        // Clear the submitted command and restore an empty prompt before transfer.
        code.extend_from_slice(&[0xC7, 0x05]);
        code.extend_from_slice(&line_length.to_le_bytes());
        code.extend_from_slice(&0u32.to_le_bytes());
        code.extend_from_slice(&[0xC7, 0x05]);
        code.extend_from_slice(&start_x.to_le_bytes());
        code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_INPUT_START_X.to_le_bytes());
        emit_call_rel32(&mut code, dispatcher_offset, prompt_draw_offset)?;
        emit_call_rel32(&mut code, dispatcher_offset, renderer_offset)?;
        code.push(0x61); // POPAD

        // The dispatcher was entered by CALL; discard its return address before
        // transferring control so repeated runtime jumps do not leak stack space.
        code.extend_from_slice(&[0x83, 0xC4, 0x04]); // ADD ESP, 4
        code.push(0xE9); // Matched label: transfer control into its payload address.
        let jump_displacement = code.len();
        code.extend_from_slice(&[0, 0, 0, 0]);
        patch_rel32(&mut code, jump_displacement, dispatcher_offset, *target_offset)?;

        let next_candidate = dispatcher_offset + code.len();
        for displacement in mismatch_branches {
            patch_rel32(&mut code, displacement, dispatcher_offset, next_candidate)?;
        }
    }

    // No matching label falls through to the normal prompt reset.

    // Unknown or failed command: keep the shell alive and draw a fresh prompt.
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    code.extend_from_slice(&[0x83, 0x05]);
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.push(0x10);
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&start_x.to_le_bytes());
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_INPUT_START_X.to_le_bytes());
    emit_call_rel32(&mut code, dispatcher_offset, prompt_draw_offset)?;
    emit_call_rel32(&mut code, dispatcher_offset, renderer_offset)?;
    code.push(0xE9); // JMP done
    let unknown_done = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    prompt_jumps.push(unknown_done);

    // Render output (print/open) on a fresh line, then install the next prompt.
    let output_line = dispatcher_offset + code.len();
    for displacement in output_jumps {
        patch_rel32(&mut code, displacement, dispatcher_offset, output_line)?;
    }
    code.extend_from_slice(&[0x83, 0x05]); // cursor_y += 16
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.push(0x10);
    code.extend_from_slice(&[0xC7, 0x05]); // start_x = 312
    code.extend_from_slice(&start_x.to_le_bytes());
    code.extend_from_slice(&312u32.to_le_bytes());
    emit_call_rel32(&mut code, dispatcher_offset, renderer_offset)?;
    code.extend_from_slice(&[0x83, 0x05]); // cursor_y += 16 for prompt
    code.extend_from_slice(&cursor_y.to_le_bytes());
    code.push(0x10);
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&start_x.to_le_bytes());
    code.extend_from_slice(&super::keyboard::BARE_METAL_SHELL_INPUT_START_X.to_le_bytes());
    code.extend_from_slice(&[0xC7, 0x05]);
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&0u32.to_le_bytes());
    emit_call_rel32(&mut code, dispatcher_offset, prompt_draw_offset)?;
    emit_call_rel32(&mut code, dispatcher_offset, renderer_offset)?;

    let done = dispatcher_offset + code.len();
    for displacement in prompt_jumps {
        patch_rel32(&mut code, displacement, dispatcher_offset, done)?;
    }
    code.push(0xC3); // RET
    Ok(code)
}

fn build_keyboard_consumer(
    consumer_offset: usize,
    renderer_offset: usize,
    dispatcher_offset: usize,
) -> Result<Vec<u8>, String> {
    let read_pointer = super::keyboard::BARE_METAL_KEY_BUFFER_READ_POINTER;
    let write_pointer = super::keyboard::BARE_METAL_KEY_BUFFER_POINTER;
    let buffer_base = super::keyboard::BARE_METAL_KEY_BUFFER_ADDRESS;
    let buffer_end = buffer_base
        + (super::keyboard::BARE_METAL_KEY_BUFFER_CAPACITY as u32 * 4);
    let line_buffer = super::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS;
    let line_length = super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS;
    let _cursor_x = super::keyboard::BARE_METAL_CURSOR_X_ADDRESS;
    let mut code = vec![0xFA]; // CLI: dequeue atomically against IRQ1.
    let loop_label = consumer_offset + code.len();

    code.extend_from_slice(&[0x8B, 0x35]);
    code.extend_from_slice(&read_pointer.to_le_bytes()); // MOV ESI, [read_pointer]
    code.extend_from_slice(&[0x8B, 0x3D]);
    code.extend_from_slice(&write_pointer.to_le_bytes()); // MOV EDI, [write_pointer]
    code.extend_from_slice(&[0x39, 0xF7]); // CMP ESI, EDI
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE idle
    let empty_branch = code.len() - 4;

    code.extend_from_slice(&[0x8B, 0x06]); // MOV EAX, [ESI]
    code.extend_from_slice(&[0x83, 0xC6, 0x04]); // ADD ESI, 4
    code.extend_from_slice(&[0x81, 0xFE]);
    code.extend_from_slice(&buffer_end.to_le_bytes()); // CMP ESI, buffer_end
    code.extend_from_slice(&[0x0F, 0x82, 0, 0, 0, 0]); // JB read_pointer_ready
    let no_wrap_branch = code.len() - 4;
    code.push(0xBE);
    code.extend_from_slice(&buffer_base.to_le_bytes()); // MOV ESI, buffer_base
    let read_pointer_ready = consumer_offset + code.len();
    code.extend_from_slice(&[0x89, 0x35]);
    code.extend_from_slice(&read_pointer.to_le_bytes()); // MOV [read_pointer], ESI
    code.push(0xFB); // STI: slot is released before rendering.
    patch_rel32(&mut code, no_wrap_branch, consumer_offset, read_pointer_ready)?;
    code.extend_from_slice(&build_cursor_erase_code());

    code.extend_from_slice(&[0x3D, 0x08, 0x00, 0x00, 0x00]); // Backspace
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
    let backspace_branch = code.len() - 4;
    code.extend_from_slice(&[0x3D, 0x0A, 0x00, 0x00, 0x00]); // Enter
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
    let enter_branch = code.len() - 4;

    // Normal key: append UTF-32 to the command buffer and reshape the line.
    code.extend_from_slice(&[0x8B, 0x0D]); // MOV ECX, [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    code.extend_from_slice(&[0x83, 0xF9, super::keyboard::BARE_METAL_SHELL_BUFFER_CAPACITY as u8]);
    code.extend_from_slice(&[0x0F, 0x83, 0, 0, 0, 0]); // JAE poll
    let full_line_branch = code.len() - 4;
    code.extend_from_slice(&[0x89, 0x04, 0x8D]); // MOV [line_buffer + ECX*4], EAX
    code.extend_from_slice(&line_buffer.to_le_bytes());
    code.extend_from_slice(&[0xFF, 0x05]); // INC dword [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    emit_call_rel32(&mut code, consumer_offset, renderer_offset)?;
    code.push(0xE9);
    let normal_loop_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let backspace_label = consumer_offset + code.len();
    code.extend_from_slice(&[0x83, 0x3D]); // CMP dword [line_length], 0
    code.extend_from_slice(&line_length.to_le_bytes());
    code.push(0);
    code.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // JE poll
    let empty_backspace_branch = code.len() - 4;
    code.extend_from_slice(&[0xFF, 0x0D]); // DEC dword [line_length]
    code.extend_from_slice(&line_length.to_le_bytes());
    emit_call_rel32(&mut code, consumer_offset, renderer_offset)?;
    code.push(0xE9);
    let backspace_loop_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let enter_label = consumer_offset + code.len();
    emit_call_rel32(&mut code, consumer_offset, dispatcher_offset)?;
    code.push(0xE9);
    let enter_loop_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    let idle_label = consumer_offset + code.len();
    code.extend_from_slice(&[0xFB, 0xF4]); // STI; HLT
    code.push(0xE9);
    let idle_loop_jump = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);

    patch_rel32(&mut code, empty_branch, consumer_offset, idle_label)?;
    patch_rel32(&mut code, backspace_branch, consumer_offset, backspace_label)?;
    patch_rel32(&mut code, enter_branch, consumer_offset, enter_label)?;
    patch_rel32(&mut code, full_line_branch, consumer_offset, loop_label)?;
    patch_rel32(&mut code, empty_backspace_branch, consumer_offset, loop_label)?;
    patch_rel32(&mut code, normal_loop_jump, consumer_offset, loop_label)?;
    patch_rel32(&mut code, backspace_loop_jump, consumer_offset, loop_label)?;
    patch_rel32(&mut code, enter_loop_jump, consumer_offset, loop_label)?;
    patch_rel32(&mut code, idle_loop_jump, consumer_offset, loop_label)?;
    Ok(code)
}

fn emit_draw_glyph(
    code: &mut Vec<u8>,
    bitmap_address: u32,
    x: u32,
    y: u32,
    draw_routine_offset: usize,
) -> Result<(), String> {
    code.push(0xBE); // MOV ESI, bitmap
    code.extend_from_slice(&bitmap_address.to_le_bytes());
    code.push(0xBB); // MOV EBX, x
    code.extend_from_slice(&x.to_le_bytes());
    code.push(0xBA); // MOV EDX, y
    code.extend_from_slice(&y.to_le_bytes());
    code.push(0xE8); // CALL draw_glyph
    let displacement_index = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    let payload_offset = code.len();
    patch_rel32(code, displacement_index, 0, draw_routine_offset)?;
    debug_assert_eq!(payload_offset, displacement_index + 4);
    Ok(())
}

/// Assign one screen row to each static print in straight-line execution order.
/// Calls to ordinary functions are expanded for layout, so a CALL between two
/// prints gets its own row instead of overwriting the preceding text.
fn build_static_print_positions(statements: &[Statement]) -> Result<HashMap<String, u32>, String> {
    fn reserve_row(
        symbol: &str,
        next_y: &mut u32,
        positions: &mut HashMap<String, u32>,
    ) -> Result<(), String> {
        if positions.contains_key(symbol) {
            return Ok(());
        }
        if *next_y as usize + 16 > super::boot_sector::SCREEN_HEIGHT {
            return Err("تجاوز عدد أسطر الطباعة ارتفاع شاشة VGA Mode 13h.".to_owned());
        }
        positions.insert(symbol.to_owned(), *next_y);
        *next_y += 16;
        Ok(())
    }

    let mut function_prints = HashMap::<String, Vec<String>>::new();
    let mut active_function: Option<String> = None;
    for statement in statements {
        match statement {
            Statement::FunctionLabel(name) => active_function = Some(name.clone()),
            Statement::PrintLiteral { symbol, .. } => {
                if let Some(function) = active_function.as_ref() {
                    function_prints.entry(function.clone()).or_default().push(symbol.clone());
                }
            }
            Statement::Return => active_function = None,
            _ => {}
        }
    }

    let mut positions = HashMap::new();
    let mut next_y = 8u32;

    // The main stream is stored before out-of-line function bodies.
    for statement in statements {
        if matches!(statement, Statement::Exit) {
            break;
        }
        match statement {
            Statement::PrintLiteral { symbol, .. } => {
                reserve_row(symbol, &mut next_y, &mut positions)?;
            }
            Statement::Call(function) => {
                if let Some(symbols) = function_prints.get(function) {
                    for symbol in symbols {
                        reserve_row(symbol, &mut next_y, &mut positions)?;
                    }
                }
            }
            _ => {}
        }
    }

    // Keep uncalled functions visible in declaration order, independent of HashMap iteration.
    let mut after_main = false;
    for statement in statements {
        if after_main {
            if let Statement::PrintLiteral { symbol, .. } = statement {
                reserve_row(symbol, &mut next_y, &mut positions)?;
            }
        }
        if matches!(statement, Statement::Exit) {
            after_main = true;
        }
    }

    Ok(positions)
}

/// Compile a 32-bit Mode 13h kernel with Arabic glyph rasterization and IRQ1 input.
///
/// Static Arabic text is context-shaped by the compiler. The IRQ1 handler queues
/// Unicode code points; the kernel consumer selects isolated glyphs and draws
/// them through the 0xA0000 framebuffer. No OS syscalls or ELF structures are emitted.
/// Compile a Burhan bootstrap source using the Rust stage-0 compiler into bare-metal x86 code.
/// The resulting payload uses the Mode 13h VGA framebuffer and Burhan's Arabic bitmap font;
/// it contains no Linux ELF header or syscall ABI.
pub fn compile_bootstrap_baremetal(source: &str) -> Result<Vec<u8>, String> {
    let code = compile_baremetal_program_with_options(source, true)?;
    if code.is_empty() {
        return Err("مترجم التمهيد أنتج حمولة فارغة.".to_owned());
    }
    if code.len() > super::boot_sector::MAX_PAYLOAD_SIZE {
        return Err(format!(
            "حمولة مترجم التمهيد {} بايت تتجاوز سعة صورة الإقلاع {} بايت.",
            code.len(),
            super::boot_sector::MAX_PAYLOAD_SIZE
        ));
    }
    Ok(code)
}

pub fn compile_baremetal_program(source: &str) -> Result<Vec<u8>, String> {
    compile_baremetal_program_with_options(source, false)
}

fn compile_baremetal_program_with_options(
    source: &str,
    allow_label_subroutines: bool,
) -> Result<Vec<u8>, String> {
    const PAYLOAD_BASE: u32 = super::boot_sector::PAYLOAD_LOAD_ADDRESS;
    const IDT_SIZE: usize = 256 * 8;
    const IDT_LIMIT: u16 = (IDT_SIZE - 1) as u16;

    let (statements, _, variables) =
        parse_program_with_options(source, allow_label_subroutines)?;
    let mut abjad_pages = AbjadPageTable::new();
    let mut variable_addresses = HashMap::<String, (u32, u32, u64, u32)>::new();
    let mut weight_page_records = Vec::<(u32, u64)>::new();

    let mut variable_order: Vec<(String, u64, usize)> = variables.iter()
        .map(|(name, layout)| (name.clone(), layout.resolved_address, layout.capacity))
        .collect();
    variable_order.sort_by_key(|(name, identity, _)| (*identity, name.clone()));

    for (name, identity, capacity) in variable_order {
        let aligned_capacity = capacity.checked_add(3)
            .map(|size| size & !3)
            .ok_or_else(|| format!("سعة المتغير «{name}» تجاوزت المجال."))?;
        let allocation_size = aligned_capacity.checked_add(4)
            .ok_or_else(|| format!("حجز المتغير «{name}» تجاوز المجال."))?;
        let virtual_base = abjad_pages.map_root(identity, &name, allocation_size)?;
        let physical_base = abjad_pages.translate_physical(AbjadPageKind::Roots, identity, 0)
            .ok_or_else(|| format!("تعذر حجز الإطار الفيزيائي للمتغير «{name}»."))?;
        let length_address = virtual_base.checked_add(aligned_capacity as u32)
            .ok_or_else(|| format!("عنوان طول المتغير «{name}» تجاوز المجال."))?;
        variable_addresses.insert(name, (virtual_base, length_address, identity, physical_base));
    }

    if !variables.is_empty() {
        for pattern in ["AlTaf3ila", "AlAmiya", "AlRasmi"] {
            let identity = stable_weight_identity(pattern);
            let physical_base = abjad_pages.map_weight(identity, pattern, 128)?;
            weight_page_records.push((physical_base, identity));
        }
    }
    let kernel_bss_size = abjad_pages.total_bytes();
    let page_mapping_records = abjad_pages.pte_mappings();

    let keyboard_isr = build_keyboard_isr();
    let timer_isr = build_cursor_timer_isr();
    let draw_routine = build_glyph_draw_routine();

    // Shape static text with the built-in Arabic font atlas. Each print gets
    // a separate row, including prints reached through a CALL.
    let print_positions = build_static_print_positions(&statements)?;
    let mut draw_specs = Vec::<(String, Vec<[u8; 16]>, u32, u32)>::new();
    for statement in &statements {
        match statement {
            Statement::PrintLiteral { symbol, bytes } => {
                let text = std::str::from_utf8(bytes)
                    .map_err(|_| "نص الطباعة ليس UTF-8 صالحاً.".to_owned())?;
                let glyphs = super::font::shape_text(text)
                    .into_iter()
                    .map(|glyph| glyph.bitmap)
                    .collect::<Vec<_>>();
                let y = print_positions.get(symbol).copied().unwrap_or(8);
                draw_specs.push((symbol.clone(), glyphs, 312, y));
            }
            Statement::DrawText { symbol, text, x, y } => {
                let glyphs = super::font::shape_text(text)
                    .into_iter()
                    .map(|glyph| glyph.bitmap)
                    .collect::<Vec<_>>();
                if *x < glyphs.len().saturating_sub(1) as u32 * 8 {
                    return Err(format!(
                        "النص «{text}» لا يتسع عند x={x}؛ ابدأ من موضع أبعد إلى اليمين."
                    ));
                }
                draw_specs.push((symbol.clone(), glyphs, *x, *y));
            }
            _ => {}
        }
    }

    let mut statement_offsets = Vec::with_capacity(statements.len());
    let mut statement_code_size = build_baremetal_preamble(0, kernel_bss_size, &page_mapping_records, &weight_page_records).len();
    for statement in &statements {
        statement_offsets.push(statement_code_size);
        statement_code_size = statement_code_size
            .checked_add(baremetal_statement_size(statement)?)
            .ok_or_else(|| "حجم كود bare-metal تجاوز المجال.".to_owned())?;
    }

    // Runtime shell jumps may target top-level program labels only.
    // Labels inside functions retain their ordinary CALL/RET stack discipline.
    let jump_labels: Vec<(String, usize)> = statements
        .iter()
        .zip(statement_offsets.iter())
        .take_while(|(statement, _)| !matches!(statement, Statement::Exit))
        .filter_map(|(statement, offset)| match statement {
            Statement::Label(name) => Some((name.clone(), *offset)),
            _ => None,
        })
        .collect();

    let keyboard_isr_offset = statement_code_size;
    let timer_isr_offset = keyboard_isr_offset
        .checked_add(keyboard_isr.len())
        .ok_or_else(|| "موضع معالج المؤقّت تجاوز المجال.".to_owned())?;
    let draw_routine_offset = timer_isr_offset
        .checked_add(timer_isr.len())
        .ok_or_else(|| "موضع روتين الرسم تجاوز المجال.".to_owned())?;
    let line_renderer_offset = draw_routine_offset
        .checked_add(draw_routine.len())
        .ok_or_else(|| "موضع مشكّل سطر الإدخال تجاوز المجال.".to_owned())?;

    // The interactive atlas contains four contextual forms for every supported key.
    let mut key_characters = Vec::<char>::new();
    for entry in super::keyboard::KEY_MAP {
        if !entry.arabic.is_control() && !key_characters.contains(&entry.arabic) {
            key_characters.push(entry.arabic);
        }
    }
    for character in super::shell::PROMPT.chars() {
        if !key_characters.contains(&character) {
            key_characters.push(character);
        }
    }

    let flags_lookup_template = build_live_flags_lookup(&key_characters);
    let dummy_glyphs = key_characters
        .iter()
        .copied()
        .map(|character| (character, [0u32; 4]))
        .collect::<Vec<_>>();
    let bitmap_lookup_template = build_live_bitmap_lookup(&dummy_glyphs, [0u32; 4]);

    let renderer_template = build_live_line_renderer(
        line_renderer_offset,
        0,
        0,
        draw_routine_offset,
    )?;
    let flags_lookup_offset = line_renderer_offset
        .checked_add(renderer_template.len())
        .ok_or_else(|| "موضع جدول خصائص الاتصال تجاوز المجال.".to_owned())?;
    let bitmap_lookup_offset = flags_lookup_offset
        .checked_add(flags_lookup_template.len())
        .ok_or_else(|| "موضع أطلس الأشكال تجاوز المجال.".to_owned())?;

    let prompt_glyphs = super::font::shape_text(super::shell::PROMPT);
    let prompt_draw_offset = bitmap_lookup_offset
        .checked_add(bitmap_lookup_template.len())
        .ok_or_else(|| "موضع طابعة الموجّه تجاوز المجال.".to_owned())?;
    let prompt_template = build_prompt_draw_routine(
        &vec![0u32; prompt_glyphs.len()],
        prompt_draw_offset,
        draw_routine_offset,
    )?;

    let consumer_offset = prompt_draw_offset
        .checked_add(prompt_template.len())
        .ok_or_else(|| "موضع مستهلك لوحة المفاتيح تجاوز المجال.".to_owned())?;
    let consumer_template =
        build_keyboard_consumer(consumer_offset, line_renderer_offset, 0)?;
    let dispatcher_offset = consumer_offset
        .checked_add(consumer_template.len())
        .ok_or_else(|| "موضع منفّذ أوامر الصدفة تجاوز المجال.".to_owned())?;
    let dispatcher_template = build_shell_dispatcher(
        dispatcher_offset,
        line_renderer_offset,
        prompt_draw_offset,
        0,
        0,
        0,
        &jump_labels,
    )?;
    let save_routine_offset = dispatcher_offset
        .checked_add(dispatcher_template.len())
        .ok_or_else(|| "موضع BFS save routine تجاوز المجال.".to_owned())?;
    let save_template = build_bfs_save_routine(save_routine_offset, 0, 0, 0)?;
    let open_routine_offset = save_routine_offset
        .checked_add(save_template.len())
        .ok_or_else(|| "موضع BFS open routine تجاوز المجال.".to_owned())?;
    let open_template = build_bfs_open_routine(open_routine_offset, 0, 0)?;
    let abjad_sum_offset = open_routine_offset
        .checked_add(open_template.len())
        .ok_or_else(|| "موضع دالة جمع الجُمّل تجاوز المجال.".to_owned())?;
    let abjad_sum_template = build_abjad_sum_routine(abjad_sum_offset, 0)?;
    let abjad_lookup_offset = abjad_sum_offset
        .checked_add(abjad_sum_template.len())
        .ok_or_else(|| "موضع جدول الجُمّل تجاوز المجال.".to_owned())?;
    let abjad_lookup = build_abjad_lookup();
    let ata_read_offset = abjad_lookup_offset
        .checked_add(abjad_lookup.len())
        .ok_or_else(|| "موضع ATA read routine تجاوز المجال.".to_owned())?;
    let ata_read_template = build_ata_pio_routine(ata_read_offset, false)?;
    let ata_write_offset = ata_read_offset
        .checked_add(ata_read_template.len())
        .ok_or_else(|| "موضع ATA write routine تجاوز المجال.".to_owned())?;
    let ata_write_template = build_ata_pio_routine(ata_write_offset, true)?;
    let burn_routine_offset = ata_write_offset
        .checked_add(ata_write_template.len())
        .ok_or_else(|| "موضع روتين «احرق» تجاوز المجال.".to_owned())?;
    let burn_template = build_abjad_burn_routine(burn_routine_offset, kernel_bss_size);
    let page_fault_entry_offset = burn_routine_offset
        .checked_add(burn_template.len())
        .ok_or_else(|| "موضع مدخل خطأ الصفحة تجاوز المجال.".to_owned())?;
    let page_fault_entry_skeleton =
        super::mmu::build_page_fault_entry(page_fault_entry_offset, page_fault_entry_offset)?;
    let page_fault_resolver_offset = page_fault_entry_offset
        .checked_add(page_fault_entry_skeleton.len())
        .ok_or_else(|| "موضع محلّل خطأ الصفحة تجاوز المجال.".to_owned())?;
    let page_fault_entry =
        super::mmu::build_page_fault_entry(page_fault_entry_offset, page_fault_resolver_offset)?;
    let page_fault_resolver = super::mmu::build_page_fault_resolver()?;
    let payload_code_size = page_fault_resolver_offset
        .checked_add(page_fault_resolver.len())
        .ok_or_else(|| "حجم شيفرة النواة مع معالج الصفحات تجاوز المجال.".to_owned())?;

    // Put all code-addressed data after executable code so absolute references stay stable.
    let mut inline_data = Vec::<u8>::new();
    let mut draw_addresses = HashMap::<String, Vec<u32>>::new();
    for (symbol, glyphs, _, _) in &draw_specs {
        let mut addresses = Vec::with_capacity(glyphs.len());
        for bitmap in glyphs {
            let offset = payload_code_size
                .checked_add(inline_data.len())
                .ok_or_else(|| "إزاحة بيانات الخط تجاوزت المجال.".to_owned())?;
            let address = PAYLOAD_BASE
                .checked_add(u32::try_from(offset).map_err(|_| "عنوان الخط تجاوز 32-bit.".to_owned())?)
                .ok_or_else(|| "عنوان الخط تجاوز 32-bit.".to_owned())?;
            addresses.push(address);
            inline_data.extend_from_slice(bitmap);
        }
        draw_addresses.insert(symbol.clone(), addresses);
    }

    let mut key_glyph_addresses = Vec::<(char, [u32; 4])>::with_capacity(key_characters.len());
    for character in &key_characters {
        let mut addresses = [0u32; 4];
        for (form_index, form) in [
            super::font::Form::Isolated,
            super::font::Form::Final,
            super::font::Form::Initial,
            super::font::Form::Medial,
        ].into_iter().enumerate() {
            let offset = payload_code_size
                .checked_add(inline_data.len())
                .ok_or_else(|| "إزاحة أطلس الحروف تجاوزت المجال.".to_owned())?;
            let address = PAYLOAD_BASE
                .checked_add(u32::try_from(offset).map_err(|_| "عنوان أطلس الحروف تجاوز المجال.".to_owned())?)
                .ok_or_else(|| "عنوان أطلس الحروف تجاوز المجال.".to_owned())?;
            addresses[form_index] = address;
            inline_data.extend_from_slice(&super::font::bitmap_for(*character, form));
        }
        key_glyph_addresses.push((*character, addresses));
    }

    let mut fallback_addresses = [0u32; 4];
    for (form_index, form) in [
        super::font::Form::Isolated,
        super::font::Form::Final,
        super::font::Form::Initial,
        super::font::Form::Medial,
    ].into_iter().enumerate() {
        let offset = payload_code_size
            .checked_add(inline_data.len())
            .ok_or_else(|| "إزاحة حروف الاحتياط تجاوزت المجال.".to_owned())?;
        let address = PAYLOAD_BASE
            .checked_add(u32::try_from(offset).map_err(|_| "عنوان حروف الاحتياط تجاوز المجال.".to_owned())?)
            .ok_or_else(|| "عنوان حروف الاحتياط تجاوز المجال.".to_owned())?;
        fallback_addresses[form_index] = address;
        inline_data.extend_from_slice(&super::font::bitmap_for('?', form));
    }

    let mut prompt_addresses = Vec::<u32>::with_capacity(prompt_glyphs.len());
    for glyph in &prompt_glyphs {
        let offset = payload_code_size
            .checked_add(inline_data.len())
            .ok_or_else(|| "إزاحة صور الموجّه تجاوزت المجال.".to_owned())?;
        let address = PAYLOAD_BASE
            .checked_add(u32::try_from(offset).map_err(|_| "عنوان صور الموجّه تجاوز المجال.".to_owned())?)
            .ok_or_else(|| "عنوان صور الموجّه تجاوز المجال.".to_owned())?;
        prompt_addresses.push(address);
        inline_data.extend_from_slice(&glyph.bitmap);
    }

    let flags_lookup = build_live_flags_lookup(&key_characters);
    debug_assert_eq!(flags_lookup.len(), flags_lookup_template.len());
    let bitmap_lookup = build_live_bitmap_lookup(&key_glyph_addresses, fallback_addresses);
    debug_assert_eq!(bitmap_lookup.len(), bitmap_lookup_template.len());
    let line_renderer = build_live_line_renderer(
        line_renderer_offset,
        flags_lookup_offset,
        bitmap_lookup_offset,
        draw_routine_offset,
    )?;
    debug_assert_eq!(line_renderer.len(), renderer_template.len());
    let prompt_draw = build_prompt_draw_routine(
        &prompt_addresses,
        prompt_draw_offset,
        draw_routine_offset,
    )?;
    debug_assert_eq!(prompt_draw.len(), prompt_template.len());
    let keyboard_consumer =
        build_keyboard_consumer(consumer_offset, line_renderer_offset, dispatcher_offset)?;
    debug_assert_eq!(keyboard_consumer.len(), consumer_template.len());
    let shell_dispatcher = build_shell_dispatcher(
        dispatcher_offset,
        line_renderer_offset,
        prompt_draw_offset,
        save_routine_offset,
        open_routine_offset,
        burn_routine_offset,
        &jump_labels,
    )?;
    debug_assert_eq!(shell_dispatcher.len(), dispatcher_template.len());
    let bfs_save_routine = build_bfs_save_routine(
        save_routine_offset,
        abjad_sum_offset,
        ata_read_offset,
        ata_write_offset,
    )?;
    debug_assert_eq!(bfs_save_routine.len(), save_template.len());
    let bfs_open_routine = build_bfs_open_routine(
        open_routine_offset,
        abjad_sum_offset,
        ata_read_offset,
    )?;
    debug_assert_eq!(bfs_open_routine.len(), open_template.len());
    let abjad_sum_routine = build_abjad_sum_routine(abjad_sum_offset, abjad_lookup_offset)?;
    debug_assert_eq!(abjad_sum_routine.len(), abjad_sum_template.len());
    let ata_read_routine = build_ata_pio_routine(ata_read_offset, false)?;
    debug_assert_eq!(ata_read_routine.len(), ata_read_template.len());
    let ata_write_routine = build_ata_pio_routine(ata_write_offset, true)?;
    debug_assert_eq!(ata_write_routine.len(), ata_write_template.len());
    let burn_routine = build_abjad_burn_routine(burn_routine_offset, kernel_bss_size);
    debug_assert_eq!(burn_routine.len(), burn_template.len());

    let idt_offset = payload_code_size
        .checked_add(inline_data.len())
        .ok_or_else(|| "إزاحة IDT تجاوزت المجال.".to_owned())?;
    let idtr_offset = idt_offset
        .checked_add(IDT_SIZE)
        .ok_or_else(|| "إزاحة IDTR تجاوزت المجال.".to_owned())?;
    let idt_address = PAYLOAD_BASE
        .checked_add(u32::try_from(idt_offset).map_err(|_| "عنوان IDT تجاوز المجال.".to_owned())?)
        .ok_or_else(|| "عنوان IDT تجاوز المجال.".to_owned())?;
    let idtr_address = PAYLOAD_BASE
        .checked_add(u32::try_from(idtr_offset).map_err(|_| "عنوان IDTR تجاوز المجال.".to_owned())?)
        .ok_or_else(|| "عنوان IDTR تجاوز المجال.".to_owned())?;

    let preamble = build_baremetal_preamble(idtr_address, kernel_bss_size, &page_mapping_records, &weight_page_records);
    debug_assert_eq!(preamble.len(), build_baremetal_preamble(0, kernel_bss_size, &page_mapping_records, &weight_page_records).len());

    let mut code_labels = HashMap::<String, usize>::new();
    let mut function_labels = HashMap::<String, usize>::new();
    for (statement, offset) in statements.iter().zip(statement_offsets.iter()) {
        match statement {
            Statement::Label(name) => {
                if code_labels.insert(name.clone(), *offset).is_some() {
                    return Err(format!("العلامة «{name}» مكررة."));
                }
                // In the bootstrap seed, procedures are plain labels with CALL/RET.
                if allow_label_subroutines {
                    function_labels.insert(name.clone(), *offset);
                }
            }
            Statement::FunctionLabel(name) => {
                if code_labels.insert(name.clone(), *offset).is_some() {
                    return Err(format!("العلامة «{name}» مكررة."));
                }
                function_labels.insert(name.clone(), *offset);
            }
            _ => {}
        }
    }

    for statement in &statements {
        match statement {
            Statement::Call(name) if !function_labels.contains_key(name) => {
                return Err(format!("الدالة المستهدفة «{name}» غير معرّفة."));
            }
            Statement::Jump(name) | Statement::ConditionalJump { label: name, .. }
                if !code_labels.contains_key(name) =>
            {
                return Err(format!("العلامة الهدف «{name}» غير معرّفة."));
            }
            _ => {}
        }
    }

    let mut code = Vec::with_capacity(payload_code_size + inline_data.len() + IDT_SIZE + 6);
    code.extend_from_slice(&preamble);

    for statement in &statements {
        match statement {
            Statement::Label(_) | Statement::FunctionLabel(_) => {}
            Statement::PrintLiteral { symbol, .. } | Statement::DrawText { symbol, .. } => {
                let addresses = draw_addresses
                    .get(symbol)
                    .ok_or_else(|| format!("صور حروف النص «{symbol}» غير موجودة."))?;
                let (x, y) = draw_specs
                    .iter()
                    .find(|(candidate, _, _, _)| candidate == symbol)
                    .map(|(_, _, x, y)| (*x, *y))
                    .ok_or_else(|| format!("إحداثيات النص «{symbol}» غير موجودة."))?;
                for (index, bitmap_address) in addresses.iter().enumerate() {
                    let x_position = x
                        .checked_sub(index as u32 * 8)
                        .ok_or_else(|| "موضع حرف خرج من حدود الشاشة.".to_owned())?;
                    emit_draw_glyph(
                        &mut code,
                        *bitmap_address,
                        x_position,
                        y,
                        draw_routine_offset,
                    )?;
                }
            }
            Statement::Call(name) => {
                let target = *function_labels
                    .get(name)
                    .ok_or_else(|| format!("الدالة «{name}» غير معرّفة."))?;
                let next = code.len() + 5;
                let displacement = i32::try_from(target as i64 - next as i64)
                    .map_err(|_| format!("مسافة CALL إلى «{name}» تجاوزت rel32."))?;
                code.push(0xE8);
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            Statement::Return => code.push(0xC3),
            Statement::Exit => {
                code.push(0xE9); // JMP to the live keyboard-buffer consumer.
                let displacement = i32::try_from(
                    consumer_offset as i64 - (code.len() as i64 + 4),
                ).map_err(|_| "قفزة بدء مستهلك لوحة المفاتيح تجاوزت rel32.".to_owned())?;
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            Statement::Jump(name) => {
                let target = *code_labels
                    .get(name)
                    .ok_or_else(|| format!("العلامة «{name}» غير معرّفة."))?;
                let next = code.len() + 5;
                let displacement = i32::try_from(target as i64 - next as i64)
                    .map_err(|_| format!("مسافة JMP إلى «{name}» تجاوزت rel32."))?;
                code.push(0xE9);
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            Statement::AssignVariable { name, bytes } => {
                let (value_address, length_address, logical_id, _physical_base) = variable_addresses
                    .get(name)
                    .copied()
                    .ok_or_else(|| format!("المتغير «{name}» غير موجود في جدول AbjadPageTable."))?;
                let translated = abjad_pages.translate(AbjadPageKind::Roots, logical_id, 0)
                    .ok_or_else(|| format!("تعذر ترجمة الهوية الأبجدية للمتغير «{name}»."))?;
                if translated != value_address {
                    return Err(format!("عدم تطابق عنوان الترجمة الأبجدية للمتغير «{name}»."));
                }
                emit_baremetal_variable_assignment(&mut code, value_address, length_address, bytes);
            }
            Statement::PointerLoad { name, register } => {
                let (value_address, _, logical_id, _physical_base) = variable_addresses
                    .get(name)
                    .copied()
                    .ok_or_else(|| format!("المتغير «{name}» غير موجود في جدول AbjadPageTable."))?;
                let translated = abjad_pages.translate(AbjadPageKind::Roots, logical_id, 0)
                    .ok_or_else(|| format!("تعذر ترجمة المؤشر الأبجدي للمتغير «{name}»."))?;
                emit_baremetal_pointer_load(&mut code, translated, register)?;
                debug_assert_eq!(translated, value_address);
            }
            Statement::ConditionalJump { mnemonic, label } => {
                let target = *code_labels
                    .get(label)
                    .ok_or_else(|| format!("العلامة «{label}» غير معرّفة."))?;
                let next = code.len() + 6;
                let displacement = i32::try_from(target as i64 - next as i64)
                    .map_err(|_| format!("مسافة القفز إلى «{label}» تجاوزت rel32."))?;
                code.extend_from_slice(&conditional_jump_opcode(mnemonic)?);
                code.extend_from_slice(&displacement.to_le_bytes());
            }
            Statement::Instruction(instruction) => {
                code.extend_from_slice(&encode_baremetal_instruction(instruction)?);
            }
            _ => {
                return Err(
                    "يتضمن البرنامج أمراً غير مدعوم في هدف bare-metal الحالي.".to_owned(),
                );
            }
        }
    }

    debug_assert_eq!(code.len(), statement_code_size);
    let keyboard_isr_address = PAYLOAD_BASE
        .checked_add(u32::try_from(keyboard_isr_offset)
            .map_err(|_| "عنوان معالج IRQ1 تجاوز المجال.".to_owned())?)
        .ok_or_else(|| "عنوان معالج IRQ1 تجاوز المجال.".to_owned())?;
    let timer_isr_address = PAYLOAD_BASE
        .checked_add(u32::try_from(timer_isr_offset)
            .map_err(|_| "عنوان معالج المؤقّت تجاوز المجال.".to_owned())?)
        .ok_or_else(|| "عنوان معالج المؤقّت تجاوز المجال.".to_owned())?;
    let page_fault_entry_address = PAYLOAD_BASE
        .checked_add(u32::try_from(page_fault_entry_offset)
            .map_err(|_| "عنوان مدخل خطأ الصفحة تجاوز المجال.".to_owned())?)
        .ok_or_else(|| "عنوان مدخل خطأ الصفحة تجاوز المجال.".to_owned())?;
    code.extend_from_slice(&keyboard_isr);
    debug_assert_eq!(code.len(), timer_isr_offset);
    code.extend_from_slice(&timer_isr);
    debug_assert_eq!(code.len(), draw_routine_offset);
    code.extend_from_slice(&draw_routine);
    debug_assert_eq!(code.len(), line_renderer_offset);
    code.extend_from_slice(&line_renderer);
    debug_assert_eq!(code.len(), flags_lookup_offset);
    code.extend_from_slice(&flags_lookup);
    debug_assert_eq!(code.len(), bitmap_lookup_offset);
    code.extend_from_slice(&bitmap_lookup);
    debug_assert_eq!(code.len(), prompt_draw_offset);
    code.extend_from_slice(&prompt_draw);
    debug_assert_eq!(code.len(), consumer_offset);
    code.extend_from_slice(&keyboard_consumer);
    debug_assert_eq!(code.len(), dispatcher_offset);
    code.extend_from_slice(&shell_dispatcher);
    debug_assert_eq!(code.len(), save_routine_offset);
    code.extend_from_slice(&bfs_save_routine);
    debug_assert_eq!(code.len(), open_routine_offset);
    code.extend_from_slice(&bfs_open_routine);
    debug_assert_eq!(code.len(), abjad_sum_offset);
    code.extend_from_slice(&abjad_sum_routine);
    debug_assert_eq!(code.len(), abjad_lookup_offset);
    code.extend_from_slice(&abjad_lookup);
    debug_assert_eq!(code.len(), ata_read_offset);
    code.extend_from_slice(&ata_read_routine);
    debug_assert_eq!(code.len(), ata_write_offset);
    code.extend_from_slice(&ata_write_routine);
    debug_assert_eq!(code.len(), burn_routine_offset);
    code.extend_from_slice(&burn_routine);
    debug_assert_eq!(code.len(), page_fault_entry_offset);
    code.extend_from_slice(&page_fault_entry);
    debug_assert_eq!(code.len(), page_fault_resolver_offset);
    code.extend_from_slice(&page_fault_resolver);
    debug_assert_eq!(code.len(), payload_code_size);

    code.extend_from_slice(&inline_data);

    // Present gates: #PF vector 0x0E, PIT IRQ0 vector 0x20, keyboard IRQ1 vector 0x21.
    let mut idt = vec![0u8; IDT_SIZE];
    for (vector, handler) in [
        (0x0Eusize, page_fault_entry_address),
        (0x20usize, timer_isr_address),
        (0x21usize, keyboard_isr_address),
    ] {
        let gate_offset = vector * 8;
        idt[gate_offset..gate_offset + 2]
            .copy_from_slice(&(handler as u16).to_le_bytes());
        idt[gate_offset + 2..gate_offset + 4].copy_from_slice(&0x0008u16.to_le_bytes());
        idt[gate_offset + 4] = 0;
        idt[gate_offset + 5] = 0x8E;
        idt[gate_offset + 6..gate_offset + 8]
            .copy_from_slice(&((handler >> 16) as u16).to_le_bytes());
    }
    code.extend_from_slice(&idt);

    code.extend_from_slice(&IDT_LIMIT.to_le_bytes());
    code.extend_from_slice(&idt_address.to_le_bytes());
    debug_assert_eq!(code.len(), idtr_offset + 6);
    Ok(code)
}

/// Compile the Burhan Stage-1 seed with the Rust Stage-0 compiler.
/// The source contains a two-pass guest compiler that reads a UTF-8 source
/// buffer and emits x86-32 code into a separate output region. The Stage-1
/// self-hosting path separately verifies Seed-1, Seed-2, and Seed-3 behavior.
pub fn compile_bootstrap_compiler(source: &str) -> Result<Vec<u8>, String> {
    let required_fragments = [
        "احمل 0x00040000 في المسجل_الخامس",
        "احمل 0x00070000 في المسجل_السادس",
        "بحث_عن_أمر:",
        "قارن المسجل_الأول بـ 0xB7D8A7D8",
        "قارن المسجل_الأول بـ 0xB9D8A8D8",
        "أزح 8 في المسجل_الثالث",
        "احمل 0x30CD00B2 في المسجل_الأول",
        "مقاطعة 0x20",
    ];
    for fragment in required_fragments {
        if !source.contains(fragment) {
            return Err(format!(
                "ملف Stage 1 يفتقد جزء قارئ المصدر ومولّد x86 وقت التشغيل: «{fragment}»."
            ));
        }
    }

    // The boot driver owns the IDT and the emulator owns the guest RAM.
    // A shell preamble here would replace the INT 20h/30h handlers, write to
    // the output window and make the seed depend on its load address.
    let (statements, _, _) = parse_program_with_options(source, true)?;
    let mut labels = HashMap::new();
    let mut fixups = Vec::new();
    let mut code = Vec::new();
    for statement in &statements {
        let target = match statement {
            Statement::Label(name) => {
                if labels.insert(name, code.len()).is_some() {
                    return Err(format!("العلامة «{name}» مكررة."));
                }
                continue;
            }
            Statement::Instruction(instruction) => {
                code.extend(encode_baremetal_instruction(instruction)?);
                continue;
            }
            Statement::Return => {
                code.push(0xC3);
                continue;
            }
            Statement::Exit => {
                // Same terminating INT as the guest compiler.
                code.extend_from_slice(&[0xCD, 0x20]);
                continue;
            }
            Statement::Call(name) | Statement::Jump(name) => {
                code.push(if matches!(statement, Statement::Call(_)) { 0xE8 } else { 0xE9 });
                name
            }
            Statement::ConditionalJump { mnemonic, label } => {
                code.extend_from_slice(&conditional_jump_opcode(mnemonic)?);
                label
            }
            _ => return Err(format!("تعليمة غير مدعومة في بذرة المترجم: {statement:?}")),
        };
        fixups.push((code.len(), target));
        code.extend_from_slice(&[0; 4]);
    }
    for (at, target) in fixups {
        let offset = labels.get(target)
            .ok_or_else(|| format!("العلامة «{target}» غير معرّفة."))?;
        patch_rel32(&mut code, at, 0, *offset)?;
    }
    Ok(code)
}

/// ترجمة البرنامج إلى عرض Assembly رمزي، مع إظهار المتغيرات والبيانات.
pub fn translate_to_asm(arabic_code: &str) -> String {
    if super::fission::is_fission_source(arabic_code) {
        return match super::fission::translate_fission_to_assembly(arabic_code) {
            Ok(assembly) => assembly,
            Err(error) => format!("; خطأ في مُجمّع الانشطار: {error}"),
        };
    }
    match render_assembly(arabic_code) {
        Ok(assembly) => assembly,
        Err(error) => format!("; خطأ في المُجمّع العربي: {error}"),
    }
}

/// Compile the fission-specific Burhan source into its typed scheduler IR.
pub fn compile_fission_program(
    source: &str,
) -> Result<super::fission::FissionProgram, String> {
    super::fission::compile_fission_source(source)
}

fn render_assembly(source: &str) -> Result<String, String> {
    let (statements, _, _) = parse_program(source)?;
    let mut lines = vec![
        "BITS 32".to_owned(),
        "MOV EDI, 0xA0000".to_owned(),
        "; 0xA0000 framebuffer in 256-color Mode 13h".to_owned(),
    ];
    let mut print_index = 0usize;

    for statement in statements {
        match statement {
            Statement::Label(name) => lines.push(format!("{name}:")),
            Statement::FunctionLabel(name) => lines.push(format!("{name}: ; function")),
            Statement::Jump(name) => lines.push(format!("JMP {name}")),
            Statement::Call(name) => lines.push(format!("CALL {name}")),
            Statement::ConditionalJump { mnemonic, label } => {
                lines.push(format!("{mnemonic} {label}"));
            }
            Statement::Return => lines.push("RET".to_owned()),
            Statement::Exit => {
                lines.push("JMP burhan_keyboard_consumer".to_owned());
            }
            Statement::Instruction(instruction) => lines.push(instruction),
            Statement::PrintLiteral { .. } => {
                print_index += 1;
                lines.push("; shape UTF-8 text into Arabic glyph forms".to_owned());
                lines.push("MOV ESI, <bitmap rows>".to_owned());
                lines.push("CALL burhan_draw_glyph".to_owned());
                lines.push("MOV [0xA0000], AL ; pixel write in 256-color Mode 13h".to_owned());
                lines.push("; each set bit writes one byte into the framebuffer".to_owned());
            }
            Statement::DrawText { text, x, y, .. } => {
                lines.push(format!("; Arabic draw: {text:?} at ({x}, {y}), RTL"));
                lines.push("MOV ESI, <shaped 8x16 glyph bitmap>".to_owned());
                lines.push(format!("MOV EBX, {x}"));
                lines.push(format!("MOV EDX, {y}"));
                lines.push("CALL burhan_draw_glyph".to_owned());
            }
            Statement::AssignVariable { name, bytes } => {
                lines.push(format!("; variable {name}, {} byte(s): bare-metal heap integration pending", bytes.len()));
            }
            Statement::ReadVariable { name } => {
                lines.push(format!("; keyboard input buffer for {name}: protected-mode IRQ1/IDT integration pending"));
            }
            Statement::PrintVariable { name } => {
                lines.push(format!("; print variable {name}: Unicode-aware VGA renderer pending"));
            }
            Statement::PointerLoad { name, register } => {
                lines.push(format!("; pointer to {name} in {register}: bare-metal memory layout pending"));
            }
        }
    }

    Ok(lines.join("\n"))
}

/// ترجمة الأوامر البسيطة فقط إلى بايتات؛ البرامج ذات الرموز والذاكرة تستخدم compile_program.
pub fn translate_to_bytes(arabic_code: &str) -> Result<Vec<u8>, String> {
    ArabicAssembler::new().translate_to_bytes(arabic_code)
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        calculate_abjad, compile_program, parse_arabic_number, translate_to_asm,
        translate_to_bytes, ArabicAssembler, ABJAD_PAGE_SIZE, VARIABLE_READ_CAPACITY, VARIABLE_VALUE_CAPACITY,
    };
    use super::super::encoder::Resolver;
    use super::super::elf_builder::{bss_file_offset, data_file_offset, file_offset_to_vaddr};

    #[test]
    fn يبني_عارض_خطوط_رسوميا_على_a0000_دون_syscall() {
        let code = super::compile_baremetal_program("ارسم \"برهان\" في 312، 64").unwrap();
        assert_eq!(code[0], 0xBF);
        assert_eq!(
            u32::from_le_bytes(code[1..5].try_into().unwrap()),
            super::ABJAD_KERNEL_BSS_BASE
        );
        assert!(code.windows(5).any(|bytes| bytes == [0x05, 0x00, 0x00, 0x0A, 0x00]));
        assert!(code.windows(3).any(|bytes| bytes == [0xC6, 0x07, 0x0F]));
        assert!(!code.windows(5).any(|bytes| bytes == [0xBF, 0x00, 0x80, 0x0B, 0x00]));
        assert!(!code.windows(2).any(|bytes| bytes == [0x0F, 0x05]));
    }

    #[test]
    fn installs_a_protected_mode_keyboard_gate_at_vector_21() {
        let code = super::compile_baremetal_program("اطبع \"A\"").unwrap();
        let idtr_offset = code.len() - 6;
        let limit = u16::from_le_bytes(code[idtr_offset..idtr_offset + 2].try_into().unwrap());
        let idt_address = u32::from_le_bytes(code[idtr_offset + 2..idtr_offset + 6].try_into().unwrap());
        let idt_offset = (idt_address - super::super::boot_sector::PAYLOAD_LOAD_ADDRESS) as usize;

        assert_eq!(limit, 2047);
        assert_eq!(idt_offset + 2048, idtr_offset);

        let gate_offset = idt_offset + 0x21 * 8;
        let gate = &code[gate_offset..gate_offset + 8];
        assert_eq!(&gate[2..4], &0x0008u16.to_le_bytes());
        assert_eq!(gate[5], 0x8E);

        let timer_gate = &code[idt_offset + 0x20 * 8..idt_offset + 0x20 * 8 + 8];
        assert_eq!(&timer_gate[2..4], &0x0008u16.to_le_bytes());
        assert_eq!(timer_gate[5], 0x8E);
        assert_ne!(&timer_gate[..2], &[0, 0]);
        assert!(code.windows(3).any(|bytes| bytes == [0xC6, 0x07, 0x00]));
        assert!(code.windows(2).any(|bytes| bytes == [0xF3, 0xAA]));

        let handler = u32::from_le_bytes([
            gate[0], gate[1], gate[6], gate[7],
        ]);
        assert!(handler >= super::super::boot_sector::PAYLOAD_LOAD_ADDRESS);
        assert!(handler < idt_address);

        // The generated ISR reads PS/2 port 0x60, sends PIC EOI, and returns with IRETD.
        assert!(code.windows(2).any(|bytes| bytes == [0xE4, 0x60]));
        assert!(code.windows(2).any(|bytes| bytes == [0xE6, 0x20]));
        assert!(code.contains(&0xCF));
        assert!(code.windows(5).any(|bytes| bytes == [0x3D, 0x08, 0x00, 0x00, 0x00]));
        assert!(code.windows(5).any(|bytes| bytes == [0x3D, 0x0A, 0x00, 0x00, 0x00]));
    }

    #[test]
    fn يجمع_استدعاء_الدالة_والعودة_في_هدف_32_بت() {
        let source = "دالة_تحية:\nاطبع \"FUNCTION\"\nارجع\nاطبع \"START\"\nنادِ دالة_تحية\nاطبع \"END\"";
        let code = super::compile_baremetal_program(source).unwrap();
        let call = code.iter().position(|byte| *byte == 0xE8).unwrap();
        let displacement = i32::from_le_bytes(code[call + 1..call + 5].try_into().unwrap());
        let target = (call + 5) as i64 + displacement as i64;
        assert!(target > call as i64);
        assert!(code.contains(&0xC3));
        assert!(!code.windows(2).any(|bytes| bytes == [0x0F, 0x05]));
    }

    #[test]
    fn يقبل_النص_العربي_ويولد_صور_حروف_بعد_تشكيلها() {
        let code = super::compile_baremetal_program("ارسم \"مرحباً بك في برهان\" في 312، 72").unwrap();
        assert!(code.len() < super::super::boot_sector::MAX_PAYLOAD_SIZE);
        assert!(code.windows(5).any(|bytes| bytes == [0x05, 0x00, 0x00, 0x0A, 0x00]));
    }

    #[test]
    fn يستهلك_معالج_المفاتيح_مخزن_utf32_ويربط_الحروف_بمحرك_الرسم() {
        let code = super::compile_baremetal_program("ارسم \"برهان\" في 312، 72").unwrap();
        let read_pointer = super::super::keyboard::BARE_METAL_KEY_BUFFER_READ_POINTER;
        assert!(code.windows(4).any(|bytes| bytes == read_pointer.to_le_bytes()));
        assert!(code.windows(2).any(|bytes| bytes == [0x8B, 0x35]));
        assert!(code.windows(2).any(|bytes| bytes == [0x8B, 0x06]));
        assert!(code.windows(3).any(|bytes| bytes == [0xC6, 0x07, 0x0F]));
    }

    #[test]
    fn يرفض_إحداثيات_النص_خارج_حدود_mode13h() {
        assert!(super::compile_baremetal_program("ارسم \"برهان\" في 400، 72").is_err());
        assert!(super::compile_baremetal_program("ارسم \"برهان\" في 312، 190").is_err());
    }

    #[test]
    fn يحسب_قيم_حساب_الجمل_للحروف_والاسم() {
        assert_eq!(calculate_abjad("أ"), 1);
        assert_eq!(calculate_abjad("ب"), 2);
        assert_eq!(calculate_abjad("أحمد"), 53);
        assert_eq!(calculate_abjad("أَ"), 1);
    }

    #[test]
    fn يعرض_تعليمة_احمل_في_التمثيل_الوسيط() {
        assert!(translate_to_asm("احمل 5 في المسجل_الأول").contains("MOV RAX, 5"));
    }

    #[test]
    fn يعرض_تعليمة_اجمع_في_التمثيل_الوسيط() {
        assert!(translate_to_asm("اجمع 3 في المسجل_الثاني").contains("ADD RBX, 3"));
    }

    #[test]
    fn يرفض_الأمر_غير_الموجود_في_القاموس() {
        assert!(ArabicAssembler::new().translate("اطبخ").is_err());
        assert!(translate_to_asm("اطبخ").starts_with("; خطأ في المُجمّع العربي:"));
    }

    #[test]
    fn يترجم_الأرقام_العربية_الهندية() {
        assert_eq!(parse_arabic_number("٥"), Some(5));
        assert_eq!(parse_arabic_number("١٢٣"), Some(123));
        assert_eq!(parse_arabic_number("-٤٢"), Some(-42));
        assert_eq!(parse_arabic_number("٥x"), None);
    }

    #[test]
    fn يحافظ_على_ترميز_mov_السابق() {
        assert_eq!(
            translate_to_bytes("احمل 5 في المسجل_الأول").unwrap(),
            vec![0x48, 0xC7, 0xC0, 0x05, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn يعرض_توجيه_الرسم_إلى_ذاكرة_الإطار() {
        let assembly = translate_to_asm("ارسم \"برهان\" في 312، 72");
        assert!(assembly.contains("MOV EDI, 0xA0000"));
        assert!(assembly.contains("CALL burhan_draw_glyph"));
        assert!(assembly.contains("0xA0000 framebuffer"));
        assert!(!assembly.contains("B8000"));
        assert!(!assembly.contains("SYSCALL"));
    }

    #[test]
    fn يحل_عنوان_نص_اطبع_ويضعه_في_مقطع_البيانات() {
        let program = compile_program("اطبع \"مرحباً بالعالم\"").unwrap();
        let symbol = program.resolver.resolve_label("رسالة_0").unwrap();
        let expected_data_offset = data_file_offset(program.code.len());

        assert_eq!(symbol as usize, expected_data_offset);
        assert_eq!(file_offset_to_vaddr(symbol as usize), 0x0040_2000);
        assert_eq!(program.data, "مرحباً بالعالم".as_bytes());
    }

    #[test]
    fn يخصص_المتغيرات_بعناوين_أبجدية_ويحتفظ_ببصمة_حساب_الجمل() {
        let program = compile_program("اجعل أحمد = 53\nاطبع أحمد").unwrap();
        let layout = program.variables.get("أحمد").unwrap();
        assert_eq!(layout.abjad_value, 53);
        assert_eq!(layout.resolved_address, 53);
        assert_eq!(layout.allocation_slot, 0);
        assert_eq!(layout.bss_offset, 0);
        assert_eq!(layout.capacity, 2);
        assert_eq!(layout.length_offset, 8);
        assert_eq!(program.bss_size, ABJAD_PAGE_SIZE * 4);

        let base_file_offset = program.resolver.resolve_label("أحمد").unwrap() as usize;
        let expected_bss = bss_file_offset(program.code.len(), program.data.len());
        assert_eq!(base_file_offset, expected_bss + layout.bss_offset);

        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x89, 0x18]));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8B, 0x18]));
    }

    #[test]
    fn يخصص_ذاكرة_بحسب_حجم_القيمة_ويكبرها_للقراءة() {
        let small = compile_program("اجعل اسم = \"علي\"").unwrap();
        assert_eq!(small.variables["اسم"].capacity, "علي".as_bytes().len());
        assert_eq!(small.bss_size, ABJAD_PAGE_SIZE * 4);

        let long_value = "س".repeat(80);
        let large = compile_program(&format!("اجعل نص = \"{long_value}\"")).unwrap();
        assert_eq!(large.variables["نص"].capacity, 160);
        assert_eq!(large.bss_size, ABJAD_PAGE_SIZE * 4);

        let read = compile_program("اقرأ في الاسم\nاطبع الاسم").unwrap();
        assert_eq!(read.variables["الاسم"].capacity, VARIABLE_READ_CAPACITY);
        assert_eq!(read.bss_size, ABJAD_PAGE_SIZE * 4);
        assert_eq!(VARIABLE_VALUE_CAPACITY, 64);
    }

    #[test]
    fn يولد_قراءة_وطباعة_للمتغير_من_الذاكرة() {
        let program = compile_program("اقرأ في الاسم\nاطبع الاسم").unwrap();
        let layout = program.variables.get("الاسم").unwrap();

        assert_eq!(layout.abjad_value, calculate_abjad("الاسم"));
        assert!(program.bss_size >= layout.length_offset + 8);

        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8D, 0x05]));
        assert!(program.code.windows(4).any(|bytes| bytes == [0x48, 0xC7, 0xC0, 0x00]));
        assert!(program.code.windows(4).any(|bytes| bytes == [0x48, 0xC7, 0xC0, 0x01]));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x89, 0xC6]));
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x89, 0x18]));
    }

    #[test]
    fn يحل_تصادم_قيم_حساب_الجمل_بين_المتغيرات() {
        let program = compile_program("اجعل أب = 1\nاجعل ج = 2").unwrap();
        let first = &program.variables["أب"];
        let second = &program.variables["ج"];

        assert_eq!(first.abjad_value, second.abjad_value);
        assert_ne!(first.resolved_address, second.resolved_address);
        assert_ne!(first.bss_offset, second.bss_offset);
    }

    #[test]
    fn يحسب_إزاحة_القفز_إلى_علامة_لاحقة() {
        let program = compile_program(
            "علامة_البداية:\nاطبع \"أهلاً\"\nاقفز إلى علامة_النهاية\nعلامة_النهاية:"
        ).unwrap();

        let target = program.resolver.resolve_label("علامة_النهاية").unwrap();
        assert!(target > 0x1000);
        assert!(program.code.windows(5).any(|bytes| bytes == [0xE9, 0, 0, 0, 0]));
    }

    #[test]
    fn يترجم_صياغة_المقارنة_والطرح_العربية() {
        let assembler = ArabicAssembler::new();
        assert_eq!(
            assembler.translate("اطرح ١ من المسجل_الثاني").unwrap(),
            "SUB RBX, 1"
        );
        assert_eq!(
            assembler.translate("قارن المسجل_الثاني بـ ٠").unwrap(),
            "CMP RBX, 0"
        );
    }

    #[test]
    fn يترجم_القفزات_الشرطية_الأربع_إلى_علامات() {
        let source = "إذا تساوى اقفز إلى متساوي\nإذا اختلف اقفز إلى مختلف\nإذا كان أكبر اقفز إلى اكبر\nإذا كان أصغر اقفز إلى اصغر";
        let assembly = translate_to_asm(source);

        assert!(assembly.contains("JE متساوي"));
        assert!(assembly.contains("JNE مختلف"));
        assert!(assembly.contains("JG اكبر"));
        assert!(assembly.contains("JL اصغر"));
    }

    #[test]
    fn يحسب_الإزاحة_السالبة_للقفز_الخلفي_بدقة() {
        let source = "احمل ٣ في المسجل_الثاني\nعلامة_الحلقة:\nاطبع \"مرحباً\"\nاطرح ١ من المسجل_الثاني\nقارن المسجل_الثاني بـ ٠\nإذا كان أكبر اقفز إلى علامة_الحلقة";
        let program = compile_program(source).unwrap();

        assert!(program.code.windows(6).any(|bytes| {
            bytes == [0x0F, 0x8F, 0xCE, 0xFF, 0xFF, 0xFF]
        }));
    }

    #[test]
    fn يحسب_طول_القفز_الشرطي_في_المرحلة_الأولى() {
        let source = "بداية:\nإذا اختلف اقفز إلى نهاية\nنهاية:";
        let program = compile_program(source).unwrap();
        let target = program.resolver.resolve_label("نهاية").unwrap();
        let after_branch_file_offset = 0x1000 + 6;

        assert_eq!(target as i64 - after_branch_file_offset as i64, 0);
        assert!(program.code.windows(6).any(|bytes| {
            bytes == [0x0F, 0x85, 0, 0, 0, 0]
        }));
    }

    #[test]
    fn يجمع_موقع_الدالة_ويولد_CALL_نسبي_مع_عودة_صحيحة() {
        let source = "دالة_تحية:\nاطبع \"مرحباً من داخل الدالة!\"\nارجع\nعلامة_البداية:\nاطبع \"بداية البرنامج.\"\nنادِ دالة_تحية\nاطبع \"انتهى البرنامج.\"";
        let program = compile_program(source).unwrap();

        let function_file_offset = program.resolver.resolve_label("دالة_تحية").unwrap();
        let call_pos = program.code.iter().position(|byte| *byte == 0xE8).unwrap();
        let displacement = i32::from_le_bytes(
            program.code[call_pos + 1..call_pos + 5].try_into().unwrap()
        );
        let call_next = 0x1000i64 + call_pos as i64 + 5;
        assert_eq!(call_next + displacement as i64, function_file_offset as i64);

        assert_eq!(program.code[call_pos], 0xE8);
        assert!(program.code.contains(&0xC3));
        // The exit syscall is placed before function bodies, preventing fall-through.
        let exit_pos = program.code.windows(7).position(|window| {
            window == [0x48, 0xC7, 0xC0, 0x3C, 0, 0, 0]
        }).unwrap();
        assert!(exit_pos < function_file_offset as usize - 0x1000);
        assert!(program.code[..call_pos].starts_with(&[0x48, 0xC7, 0xC0, 0x01]));
    }

    #[test]
    fn يحمل_عنوان_المتغير_في_المسجل_المطلوب() {
        let program = compile_program("اجعل نص = \"بيانات\"\nاحمل نص في المسجل_الثاني").unwrap();
        let variable_file_offset = program.resolver.resolve_label("نص").unwrap() as usize;
        let lea_pos = program.code.windows(3).position(|window| {
            window == [0x48, 0x8D, 0x1D]
        }).unwrap();
        let displacement = i32::from_le_bytes(
            program.code[lea_pos + 3..lea_pos + 7].try_into().unwrap()
        );
        let next_address = 0x401000i64 + lea_pos as i64 + 7;
        assert_eq!(next_address + displacement as i64, 0x400000i64 + variable_file_offset as i64);
    }

    #[test]
    fn يقبل_صيغة_تعريف_الدالة_المسماة_صراحة() {
        let program = compile_program("دالة تحية:\nارجع\nنادِ تحية").unwrap();
        assert!(program.resolver.resolve_label("تحية").is_some());
        assert!(program.code.iter().any(|byte| *byte == 0xE8));
    }

    #[test]
    fn يقبل_تحميل_عنوان_المتغير_إلى_RAX_بالصيغة_المختصرة() {
        let program = compile_program("اجعل قيمة = \"س\"\nاحمل [قيمة]").unwrap();
        assert!(program.code.windows(3).any(|bytes| bytes == [0x48, 0x8D, 0x05]));
    }

    #[test]
    fn يرفض_استدعاء_دالة_غير_معرفة_ودالة_بلا_ارجع() {
        assert!(compile_program("نادِ غير_موجودة").is_err());
        assert!(compile_program("دالة_ناقصة:\nاطبع \"x\"").is_err());
        assert!(compile_program("ارجع").is_err());
    }

    #[test]
    fn يرفض_علامة_غير_معرّفة_وعلامات_مكررة() {
        assert!(compile_program("اقفز إلى مجهولة").is_err());
        assert!(compile_program("نهاية:\nنهاية:").is_err());
    }

    #[test]
    fn يحل_المجدول_إزاحات_العلامات() {
        let mut resolver = Resolver::new();
        resolver.define_label("بداية", 0x1000).unwrap();
        resolver.define_label("رسالة", 0x2000).unwrap();
        assert_eq!(resolver.resolve_label("بداية"), Some(0x1000));
        assert_eq!(resolver.resolve_label("رسالة"), Some(0x2000));
        assert_eq!(resolver.resolve_label("مجهولة"), None);
    }
    #[test]
    fn generated_kernel_renders_the_input_from_a_utf32_line_buffer() {
        let code = super::compile_baremetal_program("اطبع \"برهان> \"").unwrap();
        let line_buffer = super::super::keyboard::BARE_METAL_SHELL_BUFFER_ADDRESS.to_le_bytes();
        let line_length = super::super::keyboard::BARE_METAL_SHELL_LENGTH_ADDRESS.to_le_bytes();

        assert!(code.windows(4).any(|bytes| bytes == line_buffer));
        assert!(code.windows(4).any(|bytes| bytes == line_length));
        assert!(code.windows(2).any(|bytes| bytes == [0xF3, 0xAA])); // REP STOSB.
        assert!(code.windows(2).any(|bytes| bytes == [0xF3, 0xA5])); // REP MOVSD.
    }

    #[test]
    fn generated_kernel_contains_bfs_abjad_and_ata_pio_save_open_handlers() {
        let code = super::compile_baremetal_program("اطبع \"برهان> \"").unwrap();
        let bfs_magic = u32::from_le_bytes(super::super::bfs::BFS_MAGIC).to_le_bytes();

        assert!(code.windows(4).any(|bytes| bytes == bfs_magic));
        assert!(code.windows(3).any(|bytes| bytes == [0x66, 0xF3, 0x6D])); // REP INSW
        assert!(code.windows(3).any(|bytes| bytes == [0x66, 0xF3, 0x6F])); // REP OUTSW
        assert!(code.windows(8).any(|bytes| bytes == [0xBA, 0xF7, 0x01, 0x00, 0x00, 0xB0, 0xE7, 0xEE])); // FLUSH CACHE
        assert!(code.windows(5).any(|bytes| bytes == [0x05, 0x00, 0x10, 0x00, 0x00])); // BFS base LBA
    }

    #[test]
    fn generated_live_font_lookup_contains_contextual_forms_and_command_dispatch() {
        let flags = super::build_live_flags_lookup(&['م', 'ر']);
        assert!(flags.windows(6).any(|bytes| bytes == [0xB8, 0x03, 0x00, 0x00, 0x00, 0xC3]));
        assert!(flags.windows(6).any(|bytes| bytes == [0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3]));

        let code = super::compile_baremetal_program("اطبع \"برهان> \"").unwrap();
        assert!(code.windows(5).any(|bytes| bytes == [0x3D, 0x08, 0x00, 0x00, 0x00]));
        assert!(code.windows(5).any(|bytes| bytes == [0x3D, 0x0A, 0x00, 0x00, 0x00]));
    }


}


#[cfg(all(test, feature = "unit-tests"))]
mod abjad_allocator_tests {
    use super::{calculate_abjad, compile_program};

    #[test]
    fn assigns_the_first_two_abjad_letters_their_literal_logical_addresses() {
        assert_eq!(calculate_abjad("أ"), 1);
        assert_eq!(calculate_abjad("ب"), 2);

        let program = compile_program("اجعل أ = 1\nاجعل ب = 2").unwrap();
        let alef = &program.variables["أ"];
        let baa = &program.variables["ب"];

        assert_eq!(alef.resolved_address, 1);
        assert_eq!(baa.resolved_address, 2);
        assert_ne!(alef.bss_offset, baa.bss_offset);
        assert!(program.bss_size >= alef.length_offset + 8);
        assert!(program.bss_size >= baa.length_offset + 8);
    }

    #[test]
    fn resolves_equal_abjad_sums_with_a_deterministic_root_hash() {
        let program = compile_program("اجعل اب = 1\nاجعل ج = 2").unwrap();
        let first = &program.variables["اب"];
        let second = &program.variables["ج"];

        assert_eq!(first.abjad_value, 3);
        assert_eq!(second.abjad_value, 3);
        assert_ne!(first.resolved_address, second.resolved_address);
        assert_ne!(first.bss_offset, second.bss_offset);
    }

    #[test]
    fn backing_slots_do_not_overlap_when_capacities_differ() {
        let program = compile_program(
            "اجعل أ = 1\nاجعل ب = \"قيمة أطول\"\nاجعل ج = 3",
        ).unwrap();
        let mut ranges: Vec<(usize, usize)> = program.variables.values()
            .map(|layout| (layout.bss_offset, layout.length_offset + 8))
            .collect();
        ranges.sort_unstable();

        for pair in ranges.windows(2) {
            assert!(pair[0].1 <= pair[1].0);
        }
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod hell_instruction_tests {
    use super::compile_program;

    #[test]
    fn arabic_hell_mnemonic_compiles_to_int_99() {
        let program = compile_program("الجحيم").unwrap();
        assert!(program.code.starts_with(&[0xCD, 0x99]));
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod abjad_mmu_tests {
    use super::{AbjadMMU, AbjadPageKind, ABJAD_PAGE_SIZE};

    #[test]
    fn maps_abjad_roots_to_physical_bss_pages() {
        let mut mmu = AbjadMMU::new();
        let alef = mmu.map_root(1, "أ", 32).unwrap();
        let baa = mmu.map_root(2, "ب", 64).unwrap();

        assert_eq!(alef, 0);
        assert_eq!(baa, ABJAD_PAGE_SIZE);
        assert_eq!(mmu.translate(AbjadPageKind::Roots, 1, 7), Some(7));
        assert_eq!(mmu.translate(AbjadPageKind::Roots, 2, 9), Some(ABJAD_PAGE_SIZE + 9));
        assert_eq!(mmu.root_pages(), 2);
    }

    #[test]
    fn keeps_morphological_weight_pages_after_root_pages() {
        let mut mmu = AbjadMMU::new();
        let root_page = mmu.map_root(53, "أحمد", 32).unwrap();
        let weight_page = mmu.map_weight_pattern("AlTaf3ila", 128).unwrap();

        assert_eq!(root_page, 0);
        assert_eq!(weight_page, ABJAD_PAGE_SIZE);
        let identity = super::stable_weight_identity("AlTaf3ila");
        assert_eq!(mmu.translate(AbjadPageKind::Weights, identity, 12), Some(ABJAD_PAGE_SIZE + 12));
        assert_eq!(mmu.root_pages(), 1);
        assert_eq!(mmu.weight_pages(), 1);
    }

    #[test]
    fn refuses_root_mappings_after_the_weight_region_begins() {
        let mut mmu = AbjadMMU::new();
        mmu.map_root(1, "أ", 8).unwrap();
        mmu.map_weight_pattern("AlTaf3ila", 8).unwrap();
        assert!(mmu.map_root(2, "ب", 8).is_err());
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod abjad_kernel_page_table_tests {
    use super::{
        calculate_abjad, compile_baremetal_program, AbjadPageKind, AbjadPageTable,
        ABJAD_KERNEL_BSS_BASE,
    };
    use crate::compiler::boot_sector::ABJAD_KERNEL_VIRTUAL_BASE;

    #[test]
    fn static_abjad_pages_stop_before_the_reserved_demand_arena() {
        let mut table = AbjadPageTable::new();
        for logical_id in 1..=super::super::mmu::STATIC_VIRTUAL_PAGE_COUNT as u64 {
            table.map_root(logical_id, "جذر", 1).unwrap();
        }
        assert!(table.map_root(10_000, "خارج-المجال", 1).is_err());
        assert_eq!(
            table.total_bytes(),
            super::super::mmu::STATIC_VIRTUAL_PAGE_COUNT * 4096
        );
    }

    #[test]
    fn maps_logical_roots_and_morphology_to_distinct_virtual_and_physical_pages() {
        let mut table = AbjadPageTable::new();
        let ahmed_id = calculate_abjad("أحمد");
        let ahmed_page = table.map_root(ahmed_id, "أحمد", 32).unwrap();
        assert_eq!(ahmed_page, ABJAD_KERNEL_VIRTUAL_BASE);
        assert_eq!(table.translate(AbjadPageKind::Roots, ahmed_id, 17), Some(ahmed_page + 17));
        assert_eq!(table.translate(AbjadPageKind::Roots, ahmed_id, 4096), None);
        assert_eq!(
            table.translate_physical(AbjadPageKind::Roots, ahmed_id, 0),
            Some(ABJAD_KERNEL_BSS_BASE)
        );

        let pattern_id = super::stable_weight_identity("AlTaf3ila");
        let pattern_page = table.map_weight(pattern_id, "AlTaf3ila", 128).unwrap();
        assert_eq!(pattern_page, ABJAD_KERNEL_VIRTUAL_BASE + 4096);
        assert_eq!(
            table.translate_physical(AbjadPageKind::Weights, pattern_id, 0),
            Some(ABJAD_KERNEL_BSS_BASE + 4096)
        );
        assert_eq!(table.root_pages(), 1);
        assert_eq!(table.weight_pages(), 1);
        assert_eq!(table.total_bytes(), 8192);

        let mappings = table.pte_mappings();
        assert_eq!(mappings, vec![
            (ABJAD_KERNEL_VIRTUAL_BASE, ABJAD_KERNEL_BSS_BASE, 0x03),
            (ABJAD_KERNEL_VIRTUAL_BASE + 4096, ABJAD_KERNEL_BSS_BASE + 4096, 0x01),
        ]);
        assert!(table.map_root(calculate_abjad("برهان"), "برهان", 32).is_err());
    }

    #[test]
    fn baremetal_variables_are_referenced_through_the_abjad_virtual_window() {
        let code = compile_baremetal_program(
            "اجعل أحمد = \"abc\"\nاحمل [أحمد] في المسجل_الأول",
        ).unwrap();
        let virtual_address = ABJAD_KERNEL_VIRTUAL_BASE.to_le_bytes();
        let mut store = vec![0xC6, 0x05];
        store.extend_from_slice(&virtual_address);
        store.push(b'a');
        assert!(code.windows(store.len()).any(|window| window == store.as_slice()));

        let mut pointer = vec![0xB8];
        pointer.extend_from_slice(&virtual_address);
        assert!(code.windows(pointer.len()).any(|window| window == pointer.as_slice()));

        // The preamble writes the first root-page PTE to the dedicated Abjad table.
        let root_pte = [
            0xC7, 0x05, 0x00, 0x50, 0x07, 0x00,
            0x03, 0x00, 0x60, 0x00,
        ];
        assert!(code.windows(root_pte.len()).any(|window| window == root_pte));
    }

    #[test]
    fn page_fault_vector_fourteen_is_installed_and_targets_the_cr2_resolver() {
        let code = compile_baremetal_program("اطبع \"PF\"").unwrap();
        let idtr_offset = code.len() - 6;
        let idt_address = u32::from_le_bytes(
            code[idtr_offset + 2..idtr_offset + 6].try_into().unwrap(),
        );
        let idt_offset =
            (idt_address - super::super::boot_sector::PAYLOAD_LOAD_ADDRESS) as usize;
        let gate = &code[idt_offset + 14 * 8..idt_offset + 14 * 8 + 8];

        assert_eq!(&gate[2..4], &0x0008u16.to_le_bytes());
        assert_eq!(gate[5], 0x8E);
        let handler = u32::from_le_bytes([gate[0], gate[1], gate[6], gate[7]]);
        assert!(handler >= super::super::boot_sector::PAYLOAD_LOAD_ADDRESS);
        assert!(handler < idt_address);

        assert!(code.windows(3).any(|bytes| bytes == [0x0F, 0x20, 0xD0])); // MOV EAX, CR2
        assert!(code.windows(3).any(|bytes| bytes == [0x0F, 0x01, 0x39])); // INVLPG [ECX]
        assert!(code.windows(3).any(|bytes| bytes == [0xFC, 0xF3, 0xAB])); // zero demand frame
        let allocator_init = [
            0xC7, 0x05, 0x00, 0x60, 0x07, 0x00,
            0x00, 0x00, 0xB0, 0x00,
        ];
        assert!(code.windows(allocator_init.len())
            .any(|bytes| bytes == allocator_init));
    }

    #[test]
    fn kernel_shell_burn_disables_paging_before_scrubbing_page_tables() {
        let code = compile_baremetal_program(
            "اجعل أحمد = \"abc\"\nاطبع \"جاهز\"",
        ).unwrap();
        assert!(code.windows(3).any(|window| window == [0x0F, 0x20, 0xC0])); // Read CR0
        assert!(code.windows(5).any(|window| window == [0x25, 0xFF, 0xFF, 0xFF, 0x7F])); // Clear PG
        assert!(code.windows(3).any(|window| window == [0x0F, 0x22, 0xC0])); // Write CR0
        assert!(code.windows(5).any(|window| window == [0xBF, 0x00, 0x00, 0x07, 0x00])); // Page directory
        assert!(code.windows(7).any(|window| window == [0x31, 0xC0, 0xB9, 0x00, 0x18, 0x00, 0x00])); // Six paging structures
        assert!(code.windows(3).any(|window| window == [0xFC, 0xF3, 0xAB])); // Bounded scrub
        assert!(code.windows(2).any(|window| window == [0x81, 0x25])); // Read-only identity alias
        assert!(code.windows(5).any(|window| window == [0x0D, 0x00, 0x00, 0x01, 0x00])); // CR0.WP
        assert!(code.windows(3).any(|window| window == [0x0F, 0x22, 0xDB])); // Reload CR3
        let weight_pte = [0xC7, 0x05, 0x04, 0x50, 0x07, 0x00, 0x01, 0x10, 0x60, 0x00];
        assert!(code.windows(weight_pte.len()).any(|window| window == weight_pte));
        let protected_identity_alias = [
            0x81, 0x25, 0x04, 0x28, 0x07, 0x00, 0xFD, 0xFF, 0xFF, 0xFF,
        ];
        assert!(code.windows(protected_identity_alias.len())
            .any(|window| window == protected_identity_alias));
        for character in "احرق".chars() {
            let codepoint = (character as u32).to_le_bytes();
            assert!(code.windows(4).any(|window| window == codepoint));
        }
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod fission_frontend_tests {
    use super::{compile_fission_program, translate_to_asm};

    #[test]
    fn translates_arabic_fission_and_catalyst_commands_through_the_compiler_entrypoint() {
        let source = concat!(
            "انشطر المهمة_الكبرى إلى 3 شظايا\n",
            "حفز التفاعل عند الوصول إلى الشظية_الثانية\n",
        );
        let program = compile_fission_program(source).unwrap();
        assert_eq!(program.tasks[0].fragment_count, 3);
        assert_eq!(program.catalysts[0].fragment_index, 1);

        let assembly = translate_to_asm(source);
        assert!(assembly.contains("FISSION TASK"));
        assert!(assembly.contains("CATALYZE REACTION"));
        assert!(assembly.contains("ON_FRAGMENT_REACHED"));
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod bootstrap_frontend_tests {
    use super::{
        build_static_print_positions, compile_baremetal_program, compile_bootstrap_compiler,
        compile_program, encode_baremetal_instruction, lex_arabic_words, parse_program,
        parse_program_with_options, ArabicAssembler,
    };
    use crate::compiler::elf_builder::build_elf_with_bss;

    #[test]
    fn bootstrap_mode_preserves_multiple_returns_on_plain_labels() {
        let source = concat!(
            "نادِ دالة_إجراء\n",
            "اقفز إلى نهاية_البرنامج\n",
            "دالة_إجراء:\n",
            "ارجع\n",
            "مسار_بديل:\n",
            "ارجع\n",
            "نهاية_البرنامج:\n",
        );
        let (statements, _, _) = parse_program_with_options(source, true).unwrap();

        assert!(statements.iter().any(|statement| matches!(
            statement,
            super::Statement::Call(name) if name == "دالة_إجراء"
        )));
        assert!(statements.iter().any(|statement| matches!(
            statement,
            super::Statement::Label(name) if name == "دالة_إجراء"
        )));
        assert_eq!(
            statements.iter()
                .filter(|statement| matches!(statement, super::Statement::Return))
                .count(),
            2
        );
        let payload =
            super::compile_baremetal_program_with_options(source, true).unwrap();
        assert!(!payload.is_empty());
        assert!(parse_program("ارجع").is_err());
    }

    #[test]
    fn stage_zero_compiles_the_stage_one_file_reader_seed() {
        let source = include_str!("../../compiler.burhan");
        let code = compile_bootstrap_compiler(source).unwrap();
        let contains = |needle: &[u8]| code.windows(needle.len()).any(|window| window == needle);

        assert!(!code.is_empty());
        assert!(contains(&[0xCD, 0x20])); // INT 20h guest exit.
        assert!(contains(&[0x8B, 0x06])); // Runtime reads [ESI] from guest RAM.
        assert!(contains(&[0x81, 0xE0, 0xFF, 0x00, 0x00, 0x00])); // Byte extraction.
    }

    #[test]
    fn stage_one_payload_contains_a_guest_file_lexer_and_terminal_codegen() {
        let source = include_str!("../../compiler.burhan");
        let code = compile_bootstrap_compiler(source).unwrap();
        let contains = |needle: &[u8]| code.windows(needle.len()).any(|window| window == needle);

        // The guest compiler scans externally loaded source and emits
        // MOV DL,imm8 / INT 30h records into the output buffer.
        assert!(contains(&[0x8B, 0x06])); // MOV EAX, [ESI]
        assert!(contains(&[0x81, 0xE0, 0xFF, 0x00, 0x00, 0x00])); // AND EAX, 255
        assert!(contains(&[0xC1, 0xE1, 0x08])); // SHL ECX, 8
        assert!(contains(&[0x09, 0xC8])); // OR EAX, ECX
        assert!(contains(&[0x89, 0x07])); // MOV [EDI], EAX
        assert!(contains(&[0x81, 0xF8, 0x22, 0x00, 0x00, 0x00])); // CMP EAX, quote
        assert!(contains(&[0x81, 0xF8, 0x0A, 0x00, 0x00, 0x00])); // CMP EAX, newline
        assert!(contains(&[0x46])); // INC ESI (next source byte)
        assert!(contains(&[0xCD, 0x20])); // INT 20h exits the compiler guest.
    }

    #[test]
    fn arabic_memory_and_bit_commands_translate_to_the_32_bit_subset() {
        let assembler = ArabicAssembler::new();
        let assembly = assembler.translate(concat!(
            "احمل [المسجل_الخامس] في المسجل_الأول\n",
            "خزّن المسجل_الأول في [المسجل_السادس]\n",
            "قناع 255 في المسجل_الأول\n",
            "أزح 8 في المسجل_الثالث\n",
            "ضم المسجل_الثالث في المسجل_الأول\n",
            "زد المسجل_الثاني\n",
        )).unwrap();

        assert_eq!(assembly, concat!(
            "MOV RAX, [RSI]\n",
            "MOV [RDI], RAX\n",
            "AND RAX, 255\n",
            "SHL RCX, 8\n",
            "OR RAX, RCX\n",
            "INC RBX",
        ));
        assert_eq!(encode_baremetal_instruction("MOV EAX, [ESI]").unwrap(), [0x8B, 0x06]);
        assert_eq!(encode_baremetal_instruction("MOV [EDI], EAX").unwrap(), [0x89, 0x07]);
        assert_eq!(encode_baremetal_instruction("SHL ECX, 8").unwrap(), [0xC1, 0xE1, 0x08]);
        assert_eq!(
            encode_baremetal_instruction("OR EAX, 0xC009").unwrap(),
            [0x81, 0xC8, 0x09, 0xC0, 0x00, 0x00]
        );
        assert_eq!(
            encode_baremetal_instruction("OR ECX, EAX").unwrap(),
            [0x09, 0xC1]
        );

    }

    #[test]
    fn arabic_interrupt_command_emits_the_exact_x86_int_encoding() {
        let assembler = ArabicAssembler::new();
        assert_eq!(assembler.translate("مقاطعة 0x20").unwrap(), "INT 0x20");
        assert_eq!(assembler.translate_to_bytes("مقاطعة 0x20").unwrap(), [0xCD, 0x20]);
    }

    #[test]
    fn core_burhan_examples_compile_to_baremetal_payloads() {
        let examples = [
            ("math.burhan", include_str!("../../examples/math.burhan")),
            ("loops.burhan", include_str!("../../examples/loops.burhan")),
            ("shell.burhan", include_str!("../../examples/shell.burhan")),
            ("bfs.burhan", include_str!("../../examples/bfs.burhan")),
            ("hello.burhan", include_str!("../../examples/hello.burhan")),
        ];

        for (name, source) in examples {
            let payload = compile_baremetal_program(source)
                .unwrap_or_else(|error| panic!("{name} failed to compile: {error}"));
            assert!(!payload.is_empty(), "{name} produced an empty payload");
            assert!(
                payload.len() <= super::super::boot_sector::MAX_BOOT_PAYLOAD_SIZE,
                "{name} exceeds the BIOS staging limit"
            );
        }
    }

    #[test]
    fn places_hello_prints_in_runtime_call_order_on_separate_vga_rows() {
        let source = concat!(
            "علامة_البداية:\n",
            "اطبع \"بداية التنفيذ\"\n",
            "نادِ دالة_التحية\n",
            "اطبع \"انتهى التنفيذ\"\n",
            "دالة_التحية:\n",
            "اطبع \"مرحباً بك\"\n",
            "ارجع\n",
        );
        let (statements, _, _) = parse_program(source).unwrap();
        let positions = build_static_print_positions(&statements).unwrap();

        let y_for = |needle: &str| {
            statements.iter().find_map(|statement| match statement {
                super::Statement::PrintLiteral { symbol, bytes }
                    if String::from_utf8_lossy(bytes).contains(needle) =>
                {
                    positions.get(symbol).copied()
                }
                _ => None,
            }).unwrap()
        };

        assert_eq!(y_for("بداية التنفيذ"), 8);
        assert_eq!(y_for("مرحباً بك"), 24);
        assert_eq!(y_for("انتهى التنفيذ"), 40);
    }

    #[test]
    fn lexes_arabic_words_on_whitespace_boundaries() {
        assert_eq!(
            lex_arabic_words("اطبع   التحية\nبرهان"),
            vec!["اطبع", "التحية", "برهان"]
        );
    }

    #[test]
    fn builds_hosted_elf_with_a_function_call_and_return() {
        let source = concat!(
            "دالة_التحية:\n",
            "اطبع \"مرحباً بك في عالم برهان السيادي.\\n\"\n",
            "ارجع\n",
            "علامة_البداية:\n",
            "اطبع \"بداية التنفيذ...\\n\"\n",
            "نادِ دالة_التحية\n",
            "اطبع \"انتهى التنفيذ.\\n\"\n",
        );
        let compiled = compile_program(source).unwrap();

        assert!(compiled.code.contains(&0xE8), "CALL rel32 must be emitted");
        assert!(compiled.code.contains(&0xC3), "RET must be emitted");
        let elf = build_elf_with_bss(compiled.code, compiled.data, compiled.bss_size);
        assert_eq!(&elf[..4], b"\x7FELF");
        assert_eq!(elf[4], 2, "ELFCLASS64");
        assert_eq!(elf[5], 1, "little endian");
    }

    #[test]
    fn lowers_the_burhan_lexer_directive_to_separate_token_prints() {
        let source = concat!(
            "دالة_المحلل_المعجمي:\n",
            "قسّم \"اطبع التحية\" إلى كلمات\n",
            "ارجع\n",
            "علامة_البداية:\n",
            "نادِ دالة_المحلل_المعجمي\n",
        );
        let compiled = compile_program(source).unwrap();

        assert!(compiled.data.windows("رمز 1: اطبع\n".len())
            .any(|window| window == "رمز 1: اطبع\n".as_bytes()));
        assert!(compiled.data.windows("رمز 2: التحية\n".len())
            .any(|window| window == "رمز 2: التحية\n".as_bytes()));
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod baremetal_bootstrap_tests {
    use super::compile_bootstrap_baremetal;

    #[test]
    fn compiler_seed_backend_still_emits_legacy_payload_bytes() {
        // The current BIOS boot milestone intentionally boots a separate 16-bit
        // A-only kernel; this compiler payload is no longer treated as boot code.
        let source = include_str!("../../compiler.burhan");
        let payload = compile_bootstrap_baremetal(source).unwrap();
        assert!(!payload.is_empty());
    }
}
