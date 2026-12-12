//! Abjad page-fault policy, demand paging model, and 32-bit x86 fault stubs.
//!
//! The Rust model is the deterministic policy/test harness. The generated x86
//! entry/resolver below is the bare-metal fast path and is deliberately limited
//! to the reserved Abjad demand arena. It never treats a protection fault as
//! a missing-page fault.

use std::collections::{BTreeMap, HashMap, VecDeque};

use super::fission::{FissionEngine, Fragment};

pub const PAGE_SIZE: usize = 4096;
pub const ABJAD_VIRTUAL_BASE: u32 = 0x4000_0000;
pub const ABJAD_VIRTUAL_END: u32 = 0x4040_0000;
pub const STATIC_VIRTUAL_PAGE_COUNT: u32 = 768;
pub const DEMAND_ROOT_BASE: u32 = ABJAD_VIRTUAL_BASE + STATIC_VIRTUAL_PAGE_COUNT * PAGE_SIZE as u32;
pub const DEMAND_WEIGHT_BASE: u32 = DEMAND_ROOT_BASE + 128 * PAGE_SIZE as u32;
pub const DEMAND_VIRTUAL_END: u32 = ABJAD_VIRTUAL_END;
pub const FRAME_ALLOCATOR_CURSOR: u32 = 0x0007_6000;
pub const DEMAND_FRAME_POOL_BASE: u32 = 0x00B0_0000;
pub const DEMAND_FRAME_POOL_END: u32 = 0x00C0_0000;
pub const DEMAND_FRAME_COUNT: usize =
    ((DEMAND_FRAME_POOL_END - DEMAND_FRAME_POOL_BASE) / PAGE_SIZE as u32) as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageFaultErrorCode {
    pub protection_violation: bool,
    pub write: bool,
    pub user: bool,
    pub reserved_bit: bool,
    pub instruction_fetch: bool,
}

impl From<u32> for PageFaultErrorCode {
    fn from(value: u32) -> Self {
        Self {
            protection_violation: value & 0x01 != 0,
            write: value & 0x02 != 0,
            user: value & 0x04 != 0,
            reserved_bit: value & 0x08 != 0,
            instruction_fetch: value & 0x10 != 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageAccess {
    Read,
    Write,
    Execute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbjadPageKind {
    Root,
    Pattern,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrabState {
    Marfoo,
    Mansub,
    Majroor,
    Majzoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskRunState {
    Running,
    Runnable,
    BlockedOnPermission,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskContext {
    pub task_id: u64,
    pub irab_state: IrabState,
    pub run_state: TaskRunState,
    pub alive: bool,
}

impl TaskContext {
    pub fn new(task_id: u64, irab_state: IrabState) -> Self {
        Self {
            task_id,
            irab_state,
            run_state: TaskRunState::Running,
            alive: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MorphologicalPattern {
    pub name: String,
    pub root_hash: u64,
    pub radical_count: u8,
    pub template: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLocationInference {
    pub virtual_page: u32,
    pub logical_id: u64,
    pub kind: AbjadPageKind,
    pub root_name: String,
    pub selected_pattern: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBinding {
    pub virtual_page: u32,
    pub logical_id: u64,
    pub root_name: String,
    pub kind: AbjadPageKind,
    pub irab_state: IrabState,
    pub writable: bool,
    pub pinned: bool,
    pub initial_data: Vec<u8>,
    pub selected_pattern: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidentPage {
    pub physical_frame: u32,
    pub data: Box<[u8; PAGE_SIZE]>,
    pub last_used: u64,
    pub irab_state: IrabState,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageFaultError {
    OutsideAbjadWindow,
    InvalidPageClass,
    ProtectionViolation,
    OutOfFrames,
    InvalidBackingPage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FissionedPageFault {
    pub page_resolution: PageFaultResolution,
    /// Logical fragments within the resolved 4 KiB frame; x86 does not support
    /// sub-4-KiB hardware pages in this paging mode.
    pub fragments: Vec<Fragment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageFaultResolution {
    Mapped {
        virtual_page: u32,
        physical_frame: u32,
        selected_pattern: String,
        swapped_out: Option<u32>,
    },
    AlreadyMapped {
        virtual_page: u32,
        physical_frame: u32,
    },
    ContextSwitched {
        task_id: u64,
        next_task: Option<u64>,
        previous_case: IrabState,
        next_case: IrabState,
    },
    Rejected(PageFaultError),
}

/// Testable policy engine corresponding to the kernel's fixed Abjad demand arena.
#[derive(Debug, Clone)]
pub struct AbjadPageFaultHandler {
    pub patterns: Vec<MorphologicalPattern>,
    pub bindings: BTreeMap<u32, PageBinding>,
    pub resident: BTreeMap<u32, ResidentPage>,
    pub swapped: HashMap<u32, Vec<u8>>,
    free_frames: Vec<u32>,
    ready_tasks: VecDeque<u64>,
    clock: u64,
    pub fault_count: u64,
}

impl AbjadPageFaultHandler {
    pub fn new() -> Self {
        Self::with_frame_pool(
            (0..DEMAND_FRAME_COUNT)
                .map(|index| DEMAND_FRAME_POOL_BASE + index as u32 * PAGE_SIZE as u32)
                .collect(),
        )
    }

    pub fn with_frame_pool(frames: Vec<u32>) -> Self {
        let mut handler = Self {
            patterns: Vec::new(),
            bindings: BTreeMap::new(),
            resident: BTreeMap::new(),
            swapped: HashMap::new(),
            free_frames: frames,
            ready_tasks: VecDeque::new(),
            clock: 0,
            fault_count: 0,
        };
        handler.install_default_patterns();
        handler
    }

    fn install_default_patterns(&mut self) {
        self.patterns = vec![
            MorphologicalPattern {
                name: "AlTaf3ila".to_owned(),
                root_hash: stable_root_hash("فعل"),
                radical_count: 3,
                template: "فَعَلَ".as_bytes().to_vec(),
            },
            MorphologicalPattern {
                name: "AlAmiya".to_owned(),
                root_hash: stable_root_hash("فعّل"),
                radical_count: 3,
                template: "فَعَّلَ".as_bytes().to_vec(),
            },
            MorphologicalPattern {
                name: "AlRasmi".to_owned(),
                root_hash: stable_root_hash("استفعل"),
                radical_count: 3,
                template: "اِسْتَفْعَلَ".as_bytes().to_vec(),
            },
        ];
    }

    pub fn add_pattern(&mut self, pattern: MorphologicalPattern) -> Result<(), PageFaultError> {
        if pattern.template.len() > PAGE_SIZE || pattern.name.is_empty() {
            return Err(PageFaultError::InvalidBackingPage);
        }
        self.patterns.push(pattern);
        Ok(())
    }

    pub fn enqueue_ready_task(&mut self, task_id: u64) {
        if !self.ready_tasks.contains(&task_id) {
            self.ready_tasks.push_back(task_id);
        }
    }

    pub fn register_page(
        &mut self,
        virtual_address: u32,
        logical_id: u64,
        root_name: &str,
        kind: AbjadPageKind,
        irab_state: IrabState,
        writable: bool,
        initial_data: Vec<u8>,
    ) -> Result<(), PageFaultError> {
        let virtual_page = align_page(virtual_address);
        if !is_demand_page(virtual_page) {
            return Err(PageFaultError::OutsideAbjadWindow);
        }
        let expected_kind = page_kind_for(virtual_page).ok_or(PageFaultError::InvalidPageClass)?;
        if expected_kind != kind || logical_id == 0 || root_name.is_empty() {
            return Err(PageFaultError::InvalidPageClass);
        }
        if initial_data.len() > PAGE_SIZE || (kind == AbjadPageKind::Pattern && writable) {
            return Err(PageFaultError::InvalidBackingPage);
        }
        if self.bindings.contains_key(&virtual_page) {
            return Err(PageFaultError::InvalidPageClass);
        }

        let selected_pattern = self.closest_pattern(stable_root_hash(root_name), 3)
            .map(|pattern| pattern.name.clone())
            .unwrap_or_else(|| "none".to_owned());
        self.bindings.insert(virtual_page, PageBinding {
            virtual_page,
            logical_id,
            root_name: root_name.to_owned(),
            kind,
            irab_state,
            writable,
            pinned: false,
            initial_data,
            selected_pattern,
        });
        Ok(())
    }

    /// Infer the page class and closest registered pattern from its backing metadata.
    /// An address alone cannot identify a lexical root or reconstruct its contents.
    pub fn infer_page_location(
        &self,
        address: usize,
    ) -> Result<PageLocationInference, PageFaultError> {
        let address = u32::try_from(address).map_err(|_| PageFaultError::OutsideAbjadWindow)?;
        let virtual_page = align_page(address);
        if !is_demand_page(virtual_page) {
            return Err(PageFaultError::OutsideAbjadWindow);
        }
        let kind = page_kind_for(virtual_page).ok_or(PageFaultError::InvalidPageClass)?;
        let binding = self.bindings.get(&virtual_page)
            .ok_or(PageFaultError::InvalidBackingPage)?;
        Ok(PageLocationInference {
            virtual_page,
            logical_id: binding.logical_id,
            kind,
            root_name: binding.root_name.clone(),
            selected_pattern: binding.selected_pattern.clone(),
        })
    }

    /// Resolve a read fault by default. Use resolve_page_fault_with_access when
    /// the hardware error code distinguishes reads from writes.
    pub fn resolve_page_fault(
        &mut self,
        address: usize,
    ) -> Result<PageFaultResolution, PageFaultError> {
        self.resolve_page_fault_with_access(address, PageAccess::Read)
    }

    pub fn resolve_page_fault_with_access(
        &mut self,
        address: usize,
        access: PageAccess,
    ) -> Result<PageFaultResolution, PageFaultError> {
        self.fault_count = self.fault_count.saturating_add(1);
        let address = u32::try_from(address).map_err(|_| PageFaultError::OutsideAbjadWindow)?;
        let virtual_page = align_page(address);
        if !is_demand_page(virtual_page) {
            return Err(PageFaultError::OutsideAbjadWindow);
        }

        if let Some(page) = self.resident.get(&virtual_page) {
            if access == PageAccess::Write {
                let binding = self.bindings.get(&virtual_page);
                if binding.is_some_and(|entry| !entry.writable || entry.kind == AbjadPageKind::Pattern) {
                    return Ok(PageFaultResolution::Rejected(PageFaultError::ProtectionViolation));
                }
            }
            return Ok(PageFaultResolution::AlreadyMapped {
                virtual_page,
                physical_frame: page.physical_frame,
            });
        }

        self.infer_page_location(address as usize)?;
        let binding = self.bindings.get(&virtual_page)
            .cloned().ok_or(PageFaultError::InvalidBackingPage)?;
        if access == PageAccess::Write && (!binding.writable || binding.kind == AbjadPageKind::Pattern) {
            return Ok(PageFaultResolution::Rejected(PageFaultError::ProtectionViolation));
        }

        let (frame, swapped_out) = self.allocate_frame()?;
        let mut page_data = Box::new([0u8; PAGE_SIZE]);
        let source = if let Some(swapped) = self.swapped.remove(&virtual_page) {
            swapped
        } else if binding.kind == AbjadPageKind::Pattern && binding.initial_data.is_empty() {
            self.patterns.iter()
                .find(|pattern| pattern.name == binding.selected_pattern)
                .map(|pattern| pattern.template.clone())
                .unwrap_or_default()
        } else {
            binding.initial_data
        };
        if source.len() > PAGE_SIZE {
            self.free_frames.push(frame);
            return Err(PageFaultError::InvalidBackingPage);
        }
        page_data[..source.len()].copy_from_slice(&source);
        self.clock = self.clock.saturating_add(1);
        self.resident.insert(virtual_page, ResidentPage {
            physical_frame: frame,
            data: page_data,
            last_used: self.clock,
            irab_state: binding.irab_state,
            pinned: binding.pinned,
        });
        Ok(PageFaultResolution::Mapped {
            virtual_page,
            physical_frame: frame,
            selected_pattern: binding.selected_pattern,
            swapped_out,
        })
    }

    /// Resolve a registered backing page and split its payload into bounded
    /// logical fragments. The hardware MMU still maps one 4 KiB frame; the
    /// fragment engine schedules smaller payload slices within that frame.
    pub fn resolve_page_fault_with_fission(
        &mut self,
        address: usize,
        access: PageAccess,
        fission: &mut FissionEngine,
        task_id: u64,
        fragment_count: usize,
    ) -> Result<FissionedPageFault, PageFaultError> {
        let address_u32 = u32::try_from(address)
            .map_err(|_| PageFaultError::OutsideAbjadWindow)?;
        let virtual_page = align_page(address_u32);
        if !is_demand_page(virtual_page) {
            return Err(PageFaultError::OutsideAbjadWindow);
        }

        if self.resident.contains_key(&virtual_page) {
            return Ok(FissionedPageFault {
                page_resolution: self.resolve_page_fault_with_access(address, access)?,
                fragments: Vec::new(),
            });
        }

        let binding = self.bindings.get(&virtual_page)
            .cloned().ok_or(PageFaultError::InvalidBackingPage)?;
        if access == PageAccess::Write && (!binding.writable || binding.kind == AbjadPageKind::Pattern) {
            return Ok(FissionedPageFault {
                page_resolution: PageFaultResolution::Rejected(PageFaultError::ProtectionViolation),
                fragments: Vec::new(),
            });
        }

        let payload = if let Some(swapped) = self.swapped.get(&virtual_page) {
            swapped.clone()
        } else if binding.kind == AbjadPageKind::Pattern && binding.initial_data.is_empty() {
            self.patterns.iter()
                .find(|pattern| pattern.name == binding.selected_pattern)
                .map(|pattern| pattern.template.clone())
                .unwrap_or_default()
        } else {
            binding.initial_data.clone()
        };
        if payload.is_empty() || fragment_count == 0 || fragment_count > payload.len() {
            return Err(PageFaultError::InvalidBackingPage);
        }

        fission.register_task(
            task_id,
            binding.root_name.clone(),
            payload,
            fragment_count,
        ).map_err(|_| PageFaultError::InvalidBackingPage)?;
        // The selected morphology pattern supplies a bounded scheduler weight profile.
        let fragments = match fission.fission_task_with_pattern(task_id, &binding.selected_pattern) {
            Ok(fragments) => fragments,
            Err(_) => {
                fission.discard_task(task_id);
                return Err(PageFaultError::InvalidBackingPage);
            }
        };

        let page_resolution = match self.resolve_page_fault_with_access(address, access) {
            Ok(resolution) => resolution,
            Err(error) => {
                fission.discard_task(task_id);
                return Err(error);
            }
        };
        if matches!(page_resolution, PageFaultResolution::Rejected(_)) {
            fission.discard_task(task_id);
            return Ok(FissionedPageFault {
                page_resolution,
                fragments: Vec::new(),
            });
        }
        Ok(FissionedPageFault { page_resolution, fragments })
    }

    pub fn handle_task_fault(
        &mut self,
        task: &mut TaskContext,
        address: usize,
        access: PageAccess,
    ) -> Result<PageFaultResolution, PageFaultError> {
        let address_u32 = u32::try_from(address).map_err(|_| PageFaultError::OutsideAbjadWindow)?;
        let page = align_page(address_u32);
        let binding = self.bindings.get(&page).cloned();
        let _inferred_kind = binding.as_ref().map(|entry| entry.kind)
            .or_else(|| page_kind_for(page))
            .ok_or(PageFaultError::OutsideAbjadWindow)?;

        let requires_marfoo =
            access == PageAccess::Write && task.irab_state != IrabState::Marfoo;
        if requires_marfoo {
            let previous_case = task.irab_state;
            task.irab_state = IrabState::Majroor;
            task.run_state = TaskRunState::BlockedOnPermission;
            let next_task = self.ready_tasks.pop_front();
            return Ok(PageFaultResolution::ContextSwitched {
                task_id: task.task_id,
                next_task,
                previous_case,
                next_case: task.irab_state,
            });
        }

        self.resolve_page_fault_with_access(address, access)
    }

    pub fn read_page(&self, address: usize, length: usize) -> Option<&[u8]> {
        let address = u32::try_from(address).ok()?;
        let virtual_page = align_page(address);
        let offset = (address - virtual_page) as usize;
        let end = offset.checked_add(length)?;
        self.resident.get(&virtual_page)?.data.get(offset..end)
    }

    fn closest_pattern(&self, root_hash: u64, radical_count: u8) -> Option<&MorphologicalPattern> {
        self.patterns.iter().min_by_key(|pattern| {
            let radical_penalty = pattern.radical_count.abs_diff(radical_count) as u32 * 64;
            radical_penalty + (pattern.root_hash ^ root_hash).count_ones()
        })
    }

    fn allocate_frame(&mut self) -> Result<(u32, Option<u32>), PageFaultError> {
        if let Some(frame) = self.free_frames.pop() {
            return Ok((frame, None));
        }
        let victim = self.resident.iter()
            .filter(|(_, page)| page.irab_state == IrabState::Majroor && !page.pinned)
            .min_by_key(|(_, page)| page.last_used)
            .map(|(virtual_page, page)| (*virtual_page, page.clone()));
        let Some((virtual_page, page)) = victim else {
            return Err(PageFaultError::OutOfFrames);
        };
        self.swapped.insert(virtual_page, page.data.to_vec());
        self.resident.remove(&virtual_page);
        Ok((page.physical_frame, Some(virtual_page)))
    }
}

impl Default for AbjadPageFaultHandler {
    fn default() -> Self {
        Self::new()
    }
}

/// Public policy entry point corresponding to the kernel's vector-14 callback.
/// The bare-metal IDT calls the generated x86 resolver; this wrapper is used by
/// the host-side harness and unit tests with explicit handler state.
pub fn resolve_page_fault(
    handler: &mut AbjadPageFaultHandler,
    address: usize,
) -> Result<PageFaultResolution, PageFaultError> {
    handler.resolve_page_fault(address)
}

/// Resolve registered linguistic metadata for a virtual fault address.
pub fn infer_page_location(
    handler: &AbjadPageFaultHandler,
    address: usize,
) -> Result<PageLocationInference, PageFaultError> {
    handler.infer_page_location(address)
}

fn align_page(address: u32) -> u32 {
    address & !((PAGE_SIZE as u32) - 1)
}

fn is_demand_page(address: u32) -> bool {
    (DEMAND_ROOT_BASE..DEMAND_VIRTUAL_END).contains(&address)
}

fn page_kind_for(address: u32) -> Option<AbjadPageKind> {
    if !(DEMAND_ROOT_BASE..DEMAND_VIRTUAL_END).contains(&address) {
        return None;
    }
    Some(if address < DEMAND_WEIGHT_BASE {
        AbjadPageKind::Root
    } else {
        AbjadPageKind::Pattern
    })
}

fn stable_root_hash(root: &str) -> u64 {
    root.chars().fold(0xCBF2_9CE4_8422_2325u64, |hash, character| {
        (hash ^ character as u64).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

fn emit_near_branch(code: &mut Vec<u8>, opcode: [u8; 2]) -> usize {
    code.extend_from_slice(&opcode);
    let displacement = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    displacement
}

fn patch_branch(code: &mut [u8], displacement: usize, target: usize) -> Result<(), String> {
    let next = displacement.checked_add(4)
        .ok_or_else(|| "إزاحة فرع معالج الصفحات تجاوز المجال.".to_owned())?;
    let relative = i32::try_from(target as i64 - next as i64)
        .map_err(|_| "فرع معالج الصفحات خارج مجال rel32.".to_owned())?;
    code.get_mut(displacement..next)
        .ok_or_else(|| "موضع فرع معالج الصفحات خارج الشيفرة.".to_owned())?
        .copy_from_slice(&relative.to_le_bytes());
    Ok(())
}

/// 32-bit exception entry for vector 14. The CPU has already pushed the error code.
/// On successful resolution it discards that code and IRETDs to retry the faulting
/// instruction; an unhandled/protection fault enters a terminal kernel stop.
pub fn build_page_fault_entry(
    entry_offset: usize,
    resolver_offset: usize,
) -> Result<Vec<u8>, String> {
    let mut code = vec![
        0x60,                   // PUSHAD
        0x0F, 0x20, 0xD0,       // MOV EAX, CR2
        0x8B, 0x5C, 0x24, 0x20, // MOV EBX, [ESP + 32] (CPU error code)
        0x53,                   // PUSH EBX (second cdecl argument)
        0x50,                   // PUSH EAX (first cdecl argument: fault address)
        0xE8,                   // CALL resolver
    ];
    let call_displacement = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    code.extend_from_slice(&[
        0x83, 0xC4, 0x08,       // ADD ESP, 8
        0x85, 0xC0,             // TEST EAX, EAX
        0x0F, 0x84,             // JZ fatal
    ]);
    let fatal_displacement = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    code.extend_from_slice(&[
        0x61,                   // POPAD
        0x83, 0xC4, 0x04,       // discard CPU-pushed error code
        0xCF,                   // IRETD; retry faulting instruction
    ]);
    let fatal = code.len();
    code.extend_from_slice(&[0xFA, 0xF4, 0xEB, 0xFD]); // CLI; HLT; JMP $

    let call_next = entry_offset + call_displacement + 4;
    let call_rel = i32::try_from(resolver_offset as i64 - call_next as i64)
        .map_err(|_| "عنوان محلّل خطأ الصفحة خارج مجال rel32.".to_owned())?;
    code[call_displacement..call_displacement + 4].copy_from_slice(&call_rel.to_le_bytes());
    patch_branch(&mut code, fatal_displacement, fatal)?;
    Ok(code)
}

/// Bare-metal resolver for the fixed 1 MiB demand arena:
/// lower half is zero-filled writable root pages; upper half is supervisor
/// read-only pattern pages. It rejects protection, user, reserved-bit and
/// instruction-fetch faults. Full linguistic inference/backing-store restoration
/// is modeled by the Rust policy engine above, pending native-kernel linkage.
pub fn build_page_fault_resolver() -> Result<Vec<u8>, String> {
    let mut code = Vec::new();
    let mut failure_branches = Vec::new();

    code.extend_from_slice(&[
        0x8B, 0x54, 0x24, 0x04,       // MOV EDX, [ESP + 4] (fault address)
        0x8B, 0x44, 0x24, 0x08,       // MOV EAX, [ESP + 8] (error code)
        0xF7, 0xC0, 0x1D, 0, 0, 0,   // TEST EAX, 0x1D (non-recoverable error flags)
    ]);
    failure_branches.push(emit_near_branch(&mut code, [0x0F, 0x85])); // JNZ fail

    code.extend_from_slice(&[0x81, 0xFA]); // CMP EDX, DEMAND_ROOT_BASE
    code.extend_from_slice(&DEMAND_ROOT_BASE.to_le_bytes());
    failure_branches.push(emit_near_branch(&mut code, [0x0F, 0x82])); // JB fail
    code.extend_from_slice(&[0x81, 0xFA]); // CMP EDX, DEMAND_VIRTUAL_END
    code.extend_from_slice(&DEMAND_VIRTUAL_END.to_le_bytes());
    failure_branches.push(emit_near_branch(&mut code, [0x0F, 0x83])); // JAE fail

    code.extend_from_slice(&[
        0x89, 0xD3,                         // MOV EBX, EDX
        0x81, 0xE3, 0x00, 0xF0, 0xFF, 0xFF, // AND EBX, 0xFFFFF000
        0xBD, 0x03, 0, 0, 0,                // MOV EBP, 3 (P | RW)
        0x81, 0xFB,                         // CMP EBX, DEMAND_WEIGHT_BASE
    ]);
    code.extend_from_slice(&DEMAND_WEIGHT_BASE.to_le_bytes());
    let root_page_branch = emit_near_branch(&mut code, [0x0F, 0x82]); // JB flags_ready
    code.extend_from_slice(&[
        0xA9, 0x02, 0, 0, 0,                // TEST EAX, 2 (write access?)
    ]);
    failure_branches.push(emit_near_branch(&mut code, [0x0F, 0x85])); // JNZ fail: RO pattern
    code.extend_from_slice(&[0xBD, 0x01, 0, 0, 0]); // MOV EBP, 1 (present, read-only)
    let flags_ready = code.len();
    patch_branch(&mut code, root_page_branch, flags_ready)?;

    code.extend_from_slice(&[0x8B, 0x35]); // MOV ESI, [FRAME_ALLOCATOR_CURSOR]
    code.extend_from_slice(&FRAME_ALLOCATOR_CURSOR.to_le_bytes());
    code.extend_from_slice(&[0x81, 0xFE]); // CMP ESI, FRAME_POOL_END
    code.extend_from_slice(&DEMAND_FRAME_POOL_END.to_le_bytes());
    failure_branches.push(emit_near_branch(&mut code, [0x0F, 0x83])); // JAE fail

    code.extend_from_slice(&[
        0x53,                               // PUSH EBX (faulting virtual page)
        0x55,                               // PUSH EBP (PTE flags)
        0x89, 0xF7,                         // MOV EDI, ESI (physical frame)
        0x81, 0xC6, 0x00, 0x10, 0, 0,       // ADD ESI, PAGE_SIZE
        0x89, 0x35,                         // MOV [FRAME_ALLOCATOR_CURSOR], ESI
    ]);
    code.extend_from_slice(&FRAME_ALLOCATOR_CURSOR.to_le_bytes());
    code.extend_from_slice(&[
        0x31, 0xC0,                         // XOR EAX, EAX
        0xB9, 0x00, 0x04, 0, 0,             // MOV ECX, 1024
        0xFC, 0xF3, 0xAB,                   // CLD; REP STOSD (zero physical frame)
        0x5D,                               // POP EBP
        0x59,                               // POP ECX (faulting virtual page)
        0x89, 0xCF,                         // MOV EDI, ECX
        0x81, 0xEF,                         // SUB EDI, ABJAD_VIRTUAL_BASE
    ]);
    code.extend_from_slice(&ABJAD_VIRTUAL_BASE.to_le_bytes());
    code.extend_from_slice(&[
        0xC1, 0xEF, 0x0C,                   // SHR EDI, 12
        0xC1, 0xE7, 0x02,                   // SHL EDI, 2
        0x81, 0xC7,                         // ADD EDI, Abjad PTE table
    ]);
    code.extend_from_slice(&0x0007_5000u32.to_le_bytes());
    code.extend_from_slice(&[
        0x89, 0xF0,                         // MOV EAX, ESI (next frame cursor)
        0x2D, 0x00, 0x10, 0, 0,             // SUB EAX, PAGE_SIZE (allocated frame)
        0x09, 0xE8,                         // OR EAX, EBP (PTE flags)
        0x89, 0x07,                         // MOV [EDI], EAX
        0x0F, 0x01, 0x39,                   // INVLPG [ECX]
        0xB8, 0x01, 0, 0, 0,                // MOV EAX, 1 (resolved)
        0xC3,                               // RET
    ]);

    let fail = code.len();
    code.extend_from_slice(&[0x31, 0xC0, 0xC3]); // XOR EAX, EAX; RET
    for displacement in failure_branches {
        patch_branch(&mut code, displacement, fail)?;
    }
    Ok(code)
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::*;

    #[test]
    fn missing_root_page_is_inferred_allocated_and_populated() {
        let mut handler = AbjadPageFaultHandler::new();
        let address = DEMAND_ROOT_BASE as usize + 0x35;
        handler.register_page(
            address as u32, 0x42, "كتب", AbjadPageKind::Root,
            IrabState::Marfoo, true, b"بيانات-الجذر".to_vec(),
        ).unwrap();

        let inference = handler.infer_page_location(address).unwrap();
        assert_eq!(inference.logical_id, 0x42);
        assert_eq!(inference.kind, AbjadPageKind::Root);
        assert!(!inference.selected_pattern.is_empty());

        assert!(matches!(
            resolve_page_fault(&mut handler, address).unwrap(),
            PageFaultResolution::Mapped { virtual_page: DEMAND_ROOT_BASE, .. }
        ));
        assert_eq!(handler.read_page(DEMAND_ROOT_BASE as usize, b"بيانات-الجذر".len()).unwrap(), b"بيانات-الجذر");
        assert_eq!(handler.fault_count, 1);
    }

    #[test]
    fn absent_pattern_page_uses_closest_pattern_and_is_read_only() {
        let mut handler = AbjadPageFaultHandler::new();
        let address = DEMAND_WEIGHT_BASE as usize + 12;
        handler.register_page(
            DEMAND_WEIGHT_BASE, 0x99, "فعل", AbjadPageKind::Pattern,
            IrabState::Majroor, false, Vec::new(),
        ).unwrap();
        let inference = handler.infer_page_location(address).unwrap();
        assert_eq!(inference.kind, AbjadPageKind::Pattern);
        let expected = handler.patterns.iter()
            .find(|pattern| pattern.name == inference.selected_pattern)
            .unwrap().template.clone();

        assert!(matches!(
            handler.resolve_page_fault(address).unwrap(),
            PageFaultResolution::Mapped { .. }
        ));
        assert_eq!(handler.read_page(DEMAND_WEIGHT_BASE as usize, expected.len()).unwrap(), expected.as_slice());
        assert!(matches!(
            handler.resolve_page_fault_with_access(address, PageAccess::Write).unwrap(),
            PageFaultResolution::Rejected(PageFaultError::ProtectionViolation)
        ));
    }

    #[test]
    fn majroor_pages_are_swapped_before_other_resident_pages() {
        let first = DEMAND_ROOT_BASE;
        let second = first + PAGE_SIZE as u32;
        let mut handler = AbjadPageFaultHandler::with_frame_pool(vec![DEMAND_FRAME_POOL_BASE]);
        handler.register_page(first, 1, "كتب", AbjadPageKind::Root, IrabState::Majroor, true, b"قديم".to_vec()).unwrap();
        handler.register_page(second, 2, "قرأ", AbjadPageKind::Root, IrabState::Majroor, true, b"جديد".to_vec()).unwrap();

        handler.resolve_page_fault(first as usize).unwrap();
        let second_resolution = handler.resolve_page_fault(second as usize).unwrap();
        assert!(matches!(
            second_resolution,
            PageFaultResolution::Mapped { swapped_out: Some(address), .. } if address == first
        ));
        assert!(handler.swapped.contains_key(&first));
        handler.resolve_page_fault(first as usize).unwrap();
        assert_eq!(handler.read_page(first as usize, "قديم".len()).unwrap(), "قديم".as_bytes());
    }

    #[test]
    fn missing_marfoo_permission_demotes_context_and_switches_without_killing_task() {
        let address = DEMAND_ROOT_BASE as usize;
        let mut handler = AbjadPageFaultHandler::new();
        handler.register_page(
            address as u32, 77, "أحمد", AbjadPageKind::Root,
            IrabState::Marfoo, true, b"محمي".to_vec(),
        ).unwrap();
        handler.enqueue_ready_task(9);
        let mut task = TaskContext::new(4, IrabState::Mansub);

        let outcome = handler.handle_task_fault(&mut task, address, PageAccess::Write).unwrap();
        assert!(matches!(
            outcome,
            PageFaultResolution::ContextSwitched {
                task_id: 4, next_task: Some(9),
                previous_case: IrabState::Mansub,
                next_case: IrabState::Majroor,
            }
        ));
        assert!(task.alive);
        assert_eq!(task.run_state, TaskRunState::BlockedOnPermission);
    }

    #[test]
    fn page_fault_can_split_registered_backing_payload_into_logical_fragments() {
        use super::super::fission::FissionEngine;
        let mut handler = AbjadPageFaultHandler::new();
        handler.register_page(
            DEMAND_ROOT_BASE, 0x55, "كتب", AbjadPageKind::Root,
            IrabState::Marfoo, true, b"ABCDEFGHI".to_vec(),
        ).unwrap();
        let mut fission = FissionEngine::new();
        let result = handler.resolve_page_fault_with_fission(
            DEMAND_ROOT_BASE as usize + 3,
            PageAccess::Read,
            &mut fission,
            500,
            3,
        ).unwrap();

        assert!(matches!(result.page_resolution, PageFaultResolution::Mapped { .. }));
        assert_eq!(result.fragments.len(), 3);
        assert_eq!(result.fragments[0].bytes, b"ABC");
        assert_eq!(result.fragments[1].bytes, b"DEF");
        assert_eq!(result.fragments[2].bytes, b"GHI");
        assert_eq!(
            result.fragments.iter().flat_map(|fragment| fragment.bytes.iter().copied()).collect::<Vec<_>>(),
            b"ABCDEFGHI"
        );
        assert_eq!(fission.pending_neutron_count(), 1);
    }

    #[test]
    fn unknown_address_without_backing_metadata_is_not_filled_with_fabricated_data() {
        let handler = AbjadPageFaultHandler::new();
        assert_eq!(
            handler.infer_page_location(DEMAND_ROOT_BASE as usize),
            Err(PageFaultError::InvalidBackingPage)
        );
    }

    #[test]
    fn marfoo_task_still_cannot_write_to_a_read_only_pattern_page() {
        let address = DEMAND_WEIGHT_BASE as usize;
        let mut handler = AbjadPageFaultHandler::new();
        handler.register_page(
            DEMAND_WEIGHT_BASE, 88, "فعل", AbjadPageKind::Pattern,
            IrabState::Majroor, false, Vec::new(),
        ).unwrap();
        let mut task = TaskContext::new(5, IrabState::Marfoo);
        let result = handler.handle_task_fault(&mut task, address, PageAccess::Write).unwrap();
        assert_eq!(
            result,
            PageFaultResolution::Rejected(PageFaultError::ProtectionViolation)
        );
        assert_eq!(task.irab_state, IrabState::Marfoo);
        assert!(task.alive);
    }

    #[test]
    fn hardware_error_code_distinguishes_not_present_from_protection_fault() {
        assert!(!PageFaultErrorCode::from(0b0000).protection_violation);
        let write_protection = PageFaultErrorCode::from(0b0011);
        assert!(write_protection.protection_violation);
        assert!(write_protection.write);
        assert!(PageFaultErrorCode::from(0b0100).user);
    }

    #[test]
    fn generated_x86_entry_and_resolver_have_the_required_hardware_paths() {
        let entry = build_page_fault_entry(0x1000, 0x1100).unwrap();
        assert!(entry.windows(3).any(|bytes| bytes == [0x0F, 0x20, 0xD0])); // CR2
        assert!(entry.windows(2).any(|bytes| bytes == [0x61, 0x83])); // POPAD + error cleanup
        assert!(entry.contains(&0xCF)); // IRETD

        let resolver = build_page_fault_resolver().unwrap();
        assert!(resolver.windows(3).any(|bytes| bytes == [0x0F, 0x01, 0x39])); // INVLPG
        assert!(resolver.windows(3).any(|bytes| bytes == [0xFC, 0xF3, 0xAB])); // frame clear
        assert!(resolver.windows(4).any(|bytes| bytes == DEMAND_WEIGHT_BASE.to_le_bytes()));
        assert!(resolver.windows(4).any(|bytes| bytes == DEMAND_FRAME_POOL_END.to_le_bytes()));
    }
}
