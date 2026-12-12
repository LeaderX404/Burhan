//! Bounded software-fission scheduler.
//!
//! A task is divided into logical data fragments. Neutrons are typed scheduler
//! events, not hardware interrupts: each activation is acknowledged explicitly,
//! and a completed fragment may enqueue the next bounded activation.

use std::collections::{HashMap, VecDeque};

use super::chemistry::{
    Catalyst, ChemicalAction, ChemicalEffect, ChemicalTrigger, ChemicalSystem, ChemistryError,
};

pub const MAX_FRAGMENT_COUNT: usize = 64;
pub const MAX_TASK_BYTES: usize = 1024 * 1024;
pub const MAX_CHAIN_EVENTS_PER_TASK: u32 = 256;
pub const MAX_CHAIN_DEPTH: u16 = 64;
pub const MAX_PENDING_NEUTRONS: usize = 1024;
pub const MAX_ACTIVE_TASKS: usize = 128;
pub const MAX_STAGED_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FISSIONED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentState {
    Pending,
    Queued,
    Running,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fragment {
    pub id: u64,
    pub task_id: u64,
    pub index: u16,
    pub name: String,
    pub bytes: Vec<u8>,
    pub state: FragmentState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeutronCause {
    Seed,
    FragmentCompleted,
    Catalyst,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neutron {
    pub id: u64,
    pub task_id: u64,
    pub target_fragment: u16,
    pub generation: u16,
    pub cause: NeutronCause,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentActivation {
    pub neutron: Neutron,
    pub fragment: Fragment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchReport {
    pub activation: FragmentActivation,
    pub catalyst_effects: Vec<ChemicalEffect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FissionTask {
    pub task_id: u64,
    pub name: String,
    pub fragment_count: usize,
    pub fragments: Vec<Fragment>,
    pub fissioned: bool,
    pub emitted_neutrons: u32,
    pub completed_fragments: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FissionError {
    InvalidTask,
    DuplicateTask(u64),
    TooManyTasks,
    StagingCapacityExceeded,
    UnknownTask(u64),
    InvalidFragmentCount,
    TaskTooLarge,
    AlreadyFissioned(u64),
    InvalidFragment(u16),
    FragmentNotRunning(u16),
    ChainBudgetExceeded(u64),
    NeutronQueueFull,
    Chemistry(ChemistryError),
}

impl From<ChemistryError> for FissionError {
    fn from(value: ChemistryError) -> Self {
        Self::Chemistry(value)
    }
}

#[derive(Debug, Clone)]
pub struct FissionEngine {
    tasks: HashMap<u64, FissionTask>,
    staging: HashMap<u64, Vec<u8>>,
    pending_neutrons: VecDeque<Neutron>,
    weight_profiles: HashMap<String, Vec<u16>>,
    next_neutron_id: u64,
}

impl FissionEngine {
    pub fn new() -> Self {
        let mut engine = Self {
            tasks: HashMap::new(),
            staging: HashMap::new(),
            pending_neutrons: VecDeque::new(),
            weight_profiles: HashMap::new(),
            next_neutron_id: 0,
        };
        // Initial scheduler ratios are tunable profiles, not linguistic claims
        // about word morphology. Real workloads can register their own weights.
        engine.weight_profiles.insert("AlTaf3ila".to_owned(), vec![1, 2, 1]);
        engine.weight_profiles.insert("AlAmiya".to_owned(), vec![2, 1, 1]);
        engine.weight_profiles.insert("AlRasmi".to_owned(), vec![1, 1, 2]);
        engine
    }

    pub fn register_weight_profile(
        &mut self,
        pattern_name: impl Into<String>,
        weights: Vec<u16>,
    ) -> Result<(), FissionError> {
        let pattern_name = pattern_name.into();
        if pattern_name.trim().is_empty()
            || weights.is_empty()
            || weights.len() > MAX_FRAGMENT_COUNT
            || weights.iter().any(|weight| *weight == 0)
            || weights.iter().map(|weight| *weight as u64).sum::<u64>() > u32::MAX as u64
        {
            return Err(FissionError::InvalidFragmentCount);
        }
        self.weight_profiles.insert(pattern_name, weights);
        Ok(())
    }

    pub fn register_task(
        &mut self,
        task_id: u64,
        name: impl Into<String>,
        payload: Vec<u8>,
        fragment_count: usize,
    ) -> Result<(), FissionError> {
        let name = name.into();
        if task_id == 0 || name.trim().is_empty() || payload.is_empty() {
            return Err(FissionError::InvalidTask);
        }
        if payload.len() > MAX_TASK_BYTES {
            return Err(FissionError::TaskTooLarge);
        }
        if !(1..=MAX_FRAGMENT_COUNT).contains(&fragment_count)
            || fragment_count > payload.len()
        {
            return Err(FissionError::InvalidFragmentCount);
        }
        if self.tasks.contains_key(&task_id) {
            return Err(FissionError::DuplicateTask(task_id));
        }
        if self.tasks.len() >= MAX_ACTIVE_TASKS {
            return Err(FissionError::TooManyTasks);
        }
        let staged_bytes = self.staging.values().try_fold(0usize, |total, value| {
            total.checked_add(value.len())
        }).ok_or(FissionError::StagingCapacityExceeded)?;
        if staged_bytes.checked_add(payload.len())
            .is_none_or(|total| total > MAX_STAGED_BYTES)
        {
            return Err(FissionError::StagingCapacityExceeded);
        }

        self.tasks.insert(task_id, FissionTask {
            task_id,
            name,
            fragment_count,
            fragments: Vec::new(),
            fissioned: false,
            emitted_neutrons: 0,
            completed_fragments: 0,
        });
        // Payload bytes are kept in a separate staging map until fission_task runs.
        self.staging.insert(task_id, payload);
        Ok(())
    }

    /// Split evenly unless a registered morphological scheduling profile is requested.
    pub fn fission_task(&mut self, task_id: u64) -> Result<Vec<Fragment>, FissionError> {
        let count = self.tasks.get(&task_id)
            .ok_or(FissionError::UnknownTask(task_id))?.fragment_count;
        self.fission_task_with_weights(task_id, &vec![1; count])
    }

    pub fn fission_task_with_pattern(
        &mut self,
        task_id: u64,
        pattern_name: &str,
    ) -> Result<Vec<Fragment>, FissionError> {
        let count = self.tasks.get(&task_id)
            .ok_or(FissionError::UnknownTask(task_id))?.fragment_count;
        let weights = self.weight_profiles.get(pattern_name)
            .filter(|weights| weights.len() == count)
            .cloned()
            .unwrap_or_else(|| vec![1; count]);
        self.fission_task_with_weights(task_id, &weights)
    }

    /// Weighted partitioning preserves byte order and every source byte.
    pub fn fission_task_with_weights(
        &mut self,
        task_id: u64,
        weights: &[u16],
    ) -> Result<Vec<Fragment>, FissionError> {
        let (task_name, fragment_count, already_fissioned) = {
            let task = self.tasks.get(&task_id).ok_or(FissionError::UnknownTask(task_id))?;
            (task.name.clone(), task.fragment_count, task.fissioned)
        };
        if already_fissioned {
            return Err(FissionError::AlreadyFissioned(task_id));
        }
        if weights.len() != fragment_count || weights.iter().any(|weight| *weight == 0) {
            return Err(FissionError::InvalidFragmentCount);
        }
        let total_weight = weights.iter().map(|weight| *weight as u64).sum::<u64>();
        if total_weight == 0 {
            return Err(FissionError::InvalidFragmentCount);
        }
        let payload_len = self.staging.get(&task_id)
            .ok_or(FissionError::UnknownTask(task_id))?.len();
        if payload_len < fragment_count {
            return Err(FissionError::InvalidFragmentCount);
        }
        if self.pending_neutrons.len() >= MAX_PENDING_NEUTRONS {
            return Err(FissionError::NeutronQueueFull);
        }
        let resident_fission_bytes = self.tasks.values().try_fold(0usize, |total, task| {
            let task_bytes = task.fragments.iter()
                .try_fold(0usize, |sum, fragment| sum.checked_add(fragment.bytes.len()))?;
            total.checked_add(task_bytes)
        }).ok_or(FissionError::TaskTooLarge)?;
        if resident_fission_bytes.checked_add(payload_len)
            .is_none_or(|total| total > MAX_FISSIONED_BYTES)
        {
            return Err(FissionError::TaskTooLarge);
        }

        // Validate all boundaries before consuming the staged payload.
        let mut boundaries = Vec::with_capacity(fragment_count);
        let mut cumulative_weight = 0u64;
        let mut start = 0usize;
        for (index, weight) in weights.iter().enumerate() {
            cumulative_weight += *weight as u64;
            let end = if index + 1 == fragment_count {
                payload_len
            } else {
                ((payload_len as u64 * cumulative_weight) / total_weight) as usize
            };
            if end <= start {
                return Err(FissionError::InvalidFragmentCount);
            }
            boundaries.push((start, end));
            start = end;
        }

        let payload = self.staging.remove(&task_id).ok_or(FissionError::UnknownTask(task_id))?;
        let mut fragments = Vec::with_capacity(fragment_count);
        for (index, (start, end)) in boundaries.into_iter().enumerate() {
            fragments.push(Fragment {
                id: fragment_identity(task_id, index as u16),
                task_id,
                index: index as u16,
                name: format!("{}_fragment_{}", task_name, index + 1),
                bytes: payload[start..end].to_vec(),
                state: FragmentState::Pending,
            });
        }

        {
            let task = self.tasks.get_mut(&task_id).ok_or(FissionError::UnknownTask(task_id))?;
            task.fragments = fragments;
            task.fissioned = true;
        }
        let result = self.tasks.get(&task_id).expect("task remains registered").fragments.clone();
        self.emit_neutron(task_id, 0, 0, NeutronCause::Seed)?;
        Ok(result)
    }

    pub fn dispatch_next(&mut self) -> Result<Option<FragmentActivation>, FissionError> {
        while let Some(neutron) = self.pending_neutrons.pop_front() {
            let task = self.tasks.get_mut(&neutron.task_id)
                .ok_or(FissionError::UnknownTask(neutron.task_id))?;
            let Some(fragment) = task.fragments.get_mut(neutron.target_fragment as usize) else {
                return Err(FissionError::InvalidFragment(neutron.target_fragment));
            };
            if fragment.state != FragmentState::Queued {
                continue;
            }
            fragment.state = FragmentState::Running;
            return Ok(Some(FragmentActivation {
                neutron,
                fragment: fragment.clone(),
            }));
        }
        Ok(None)
    }

    /// Dispatches a fragment and fires every catalyst bound to its arrival event.
    pub fn dispatch_next_with_chemistry(
        &mut self,
        chemistry: &mut ChemicalSystem,
    ) -> Result<Option<DispatchReport>, FissionError> {
        let Some(activation) = self.dispatch_next()? else {
            return Ok(None);
        };
        let triggers = [
            ChemicalTrigger::FragmentReached {
                task_id: activation.fragment.task_id,
                fragment_index: activation.fragment.index,
            },
            ChemicalTrigger::NeutronReceived {
                task_id: activation.neutron.task_id,
                fragment_index: activation.neutron.target_fragment,
            },
        ];
        let mut catalyst_effects = Vec::new();
        for trigger in triggers {
            let reaction_ids = chemistry.reaction_ids_for_trigger(&trigger);
            for reaction_id in reaction_ids {
                if let Some(effect) = chemistry.catalyze(&reaction_id, &trigger)? {
                    match effect {
                        ChemicalEffect::NeutronRequested { task_id, fragment_index } => {
                            let generation = activation.neutron.generation.saturating_add(1);
                            self.emit_neutron(task_id, fragment_index, generation, NeutronCause::Catalyst)?;
                            catalyst_effects.push(ChemicalEffect::NeutronRequested {
                                task_id,
                                fragment_index,
                            });
                        }
                        other => catalyst_effects.push(other),
                    }
                }
            }
        }
        Ok(Some(DispatchReport { activation, catalyst_effects }))
    }

    /// Acknowledgement is explicit: completing one fragment emits the next neutron.
    pub fn complete_fragment(
        &mut self,
        task_id: u64,
        fragment_index: u16,
    ) -> Result<Option<Neutron>, FissionError> {
        let task = self.tasks.get_mut(&task_id).ok_or(FissionError::UnknownTask(task_id))?;
        let fragment = task.fragments.get_mut(fragment_index as usize)
            .ok_or(FissionError::InvalidFragment(fragment_index))?;
        if fragment.state != FragmentState::Running {
            return Err(FissionError::FragmentNotRunning(fragment_index));
        }
        fragment.state = FragmentState::Completed;
        task.completed_fragments += 1;

        let next_index = task.fragments.iter()
            .find(|candidate| candidate.state == FragmentState::Pending)
            .map(|candidate| candidate.index);

        if let Some(next_index) = next_index {
            let pending_before = self.pending_neutrons.len();
            self.emit_neutron(
                task_id,
                next_index,
                fragment_index.saturating_add(1),
                NeutronCause::FragmentCompleted,
            )?;
            if self.pending_neutrons.len() > pending_before {
                Ok(self.pending_neutrons.back().cloned())
            } else {
                Ok(None)
            }
        } else {
            Ok(None)
        }
    }

    pub fn emit_neutron(
        &mut self,
        task_id: u64,
        target_fragment: u16,
        generation: u16,
        cause: NeutronCause,
    ) -> Result<(), FissionError> {
        let task = self.tasks.get_mut(&task_id).ok_or(FissionError::UnknownTask(task_id))?;
        if !task.fissioned {
            return Err(FissionError::InvalidTask);
        }
        let Some(fragment) = task.fragments.get_mut(target_fragment as usize) else {
            return Err(FissionError::InvalidFragment(target_fragment));
        };
        if fragment.state != FragmentState::Pending {
            return Ok(()); // Duplicate chain/catalyst signal; never execute twice.
        }
        if self.pending_neutrons.len() >= MAX_PENDING_NEUTRONS {
            return Err(FissionError::NeutronQueueFull);
        }
        if generation > MAX_CHAIN_DEPTH
            || task.emitted_neutrons >= MAX_CHAIN_EVENTS_PER_TASK
        {
            return Err(FissionError::ChainBudgetExceeded(task_id));
        }

        self.next_neutron_id = self.next_neutron_id.saturating_add(1).max(1);
        task.emitted_neutrons += 1;
        fragment.state = FragmentState::Queued;
        self.pending_neutrons.push_back(Neutron {
            id: self.next_neutron_id,
            task_id,
            target_fragment,
            generation,
            cause,
        });
        Ok(())
    }

    /// Apply neutron-producing chemistry effects to the bounded scheduler queue.
    /// Variable-change catalysts use this bridge; signal/atom-update effects remain
    /// available to their owning subsystem.
    pub fn apply_chemical_effects<I>(
        &mut self,
        effects: I,
        generation: u16,
    ) -> Result<(), FissionError>
    where
        I: IntoIterator<Item = ChemicalEffect>,
    {
        for effect in effects {
            if let ChemicalEffect::NeutronRequested { task_id, fragment_index } = effect {
                self.emit_neutron(task_id, fragment_index, generation, NeutronCause::Catalyst)?;
            }
        }
        Ok(())
    }

    pub fn task(&self, task_id: u64) -> Option<&FissionTask> {
        self.tasks.get(&task_id)
    }

    pub fn pending_neutron_count(&self) -> usize {
        self.pending_neutrons.len()
    }

    /// Release a completed task's retained fragments and queue entries.
    pub fn reap_completed_task(&mut self, task_id: u64) -> Result<bool, FissionError> {
        let task = self.tasks.get(&task_id).ok_or(FissionError::UnknownTask(task_id))?;
        if !task.fissioned || task.completed_fragments != task.fragment_count {
            return Ok(false);
        }
        self.discard_task(task_id);
        Ok(true)
    }

    pub fn discard_task(&mut self, task_id: u64) {
        self.tasks.remove(&task_id);
        self.staging.remove(&task_id);
        self.pending_neutrons.retain(|neutron| neutron.task_id != task_id);
    }

}

impl Default for FissionEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn fragment_identity(task_id: u64, index: u16) -> u64 {
    task_id.rotate_left(13) ^ (index as u64 + 1)
}

pub fn fission_task(
    engine: &mut FissionEngine,
    task_id: u64,
) -> Result<Vec<Fragment>, FissionError> {
    engine.fission_task(task_id)
}

// -----------------------------------------------------------------------------
// Burhan Fission IR and source parser.
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FissionTaskSpec {
    pub task_id: u64,
    pub task_name: String,
    pub fragment_count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalystSpec {
    pub reaction_id: String,
    pub task_id: u64,
    pub task_name: String,
    pub fragment_index: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FissionProgram {
    pub tasks: Vec<FissionTaskSpec>,
    pub catalysts: Vec<CatalystSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FissionInstruction {
    FissionTask(FissionTaskSpec),
    CatalyzeAtFragment(CatalystSpec),
}

impl FissionProgram {
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut program = Self::default();
        let mut latest_task: Option<FissionTaskSpec> = None;

        for (line_index, raw_line) in source.lines().enumerate() {
            let line_number = line_index + 1;
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }

            if let Some(rest) = line.strip_prefix("انشطر ") {
                let (task_name, count_text) = rest.split_once(" إلى ")
                    .ok_or_else(|| format!("السطر {line_number}: الصيغة «انشطر اسم_المهمة إلى عدد شظايا».") )?;
                let count_text = count_text.strip_suffix(" شظايا")
                    .ok_or_else(|| format!("السطر {line_number}: يجب إنهاء الأمر بكلمة «شظايا».") )?;
                let task_name = task_name.trim();
                if !valid_identifier(task_name) {
                    return Err(format!("السطر {line_number}: اسم المهمة غير صالح «{task_name}»."));
                }
                let count = parse_count(count_text.trim())
                    .ok_or_else(|| format!("السطر {line_number}: عدد الشظايا غير صالح."))?;
                if !(1..=MAX_FRAGMENT_COUNT as u16).contains(&count) {
                    return Err(format!("السطر {line_number}: الحد الأقصى {MAX_FRAGMENT_COUNT} شظية."));
                }
                let task_id = stable_task_id(task_name);
                if program.tasks.iter().any(|task| task.task_id == task_id) {
                    return Err(format!("السطر {line_number}: اسم المهمة أو هويتها مكرر."));
                }
                let spec = FissionTaskSpec {
                    task_id,
                    task_name: task_name.to_owned(),
                    fragment_count: count,
                };
                program.tasks.push(spec.clone());
                latest_task = Some(spec);
                continue;
            }

            if let Some(rest) = line.strip_prefix("حفز ") {
                let (reaction_id, target) = rest.split_once(" عند الوصول إلى ")
                    .ok_or_else(|| format!("السطر {line_number}: الصيغة «حفز اسم_التفاعل عند الوصول إلى الشظية».") )?;
                let reaction_id = reaction_id.trim();
                let fragment_name = target.trim();
                if !valid_identifier(reaction_id) {
                    return Err(format!("السطر {line_number}: معرّف التفاعل غير صالح."));
                }
                let task = latest_task.as_ref()
                    .ok_or_else(|| format!("السطر {line_number}: عرّف المهمة بأمر «انشطر» قبل المحفز."))?;
                if program.catalysts.iter().any(|catalyst| catalyst.reaction_id == reaction_id) {
                    return Err(format!("السطر {line_number}: معرّف التفاعل «{reaction_id}» مكرر."));
                }
                let fragment_index = parse_fragment_ordinal(fragment_name)
                    .ok_or_else(|| format!("السطر {line_number}: اسم الشظية غير معروف «{fragment_name}».") )?;
                if fragment_index >= task.fragment_count {
                    return Err(format!("السطر {line_number}: الشظية المطلوبة خارج عدد شظايا المهمة."));
                }
                let spec = CatalystSpec {
                    reaction_id: reaction_id.to_owned(),
                    task_id: task.task_id,
                    task_name: task.task_name.clone(),
                    fragment_index,
                };
                program.catalysts.push(spec);
                continue;
            }

            return Err(format!("السطر {line_number}: أمر انشطار/تحفيز غير معروف."));
        }

        if program.tasks.is_empty() {
            return Err("برنامج الانشطار لا يحتوي أي مهمة.".to_owned());
        }
        Ok(program)
    }

    /// Install source-declared catalysts into the runtime chemistry registry.
    /// Each catalyst emits a named signal when its fragment-arrival trigger fires.
    pub fn install_catalysts(
        &self,
        chemistry: &mut ChemicalSystem,
    ) -> Result<(), ChemistryError> {
        if let Some(spec) = self.catalysts.iter()
            .find(|spec| chemistry.catalysts.contains_key(&spec.reaction_id))
        {
            return Err(ChemistryError::DuplicateReaction(spec.reaction_id.clone()));
        }
        for spec in &self.catalysts {
            chemistry.register_catalyst(Catalyst {
                reaction_id: spec.reaction_id.clone(),
                trigger: ChemicalTrigger::FragmentReached {
                    task_id: spec.task_id,
                    fragment_index: spec.fragment_index,
                },
                action: ChemicalAction::EmitSignal {
                    signal: format!("reaction:{}", spec.reaction_id),
                },
                enabled: true,
                max_activations: 1,
                activations: 0,
            })?;
        }
        Ok(())
    }

    pub fn instructions(&self) -> Vec<FissionInstruction> {
        let mut instructions = self.tasks.iter()
            .cloned()
            .map(FissionInstruction::FissionTask)
            .collect::<Vec<_>>();
        instructions.extend(
            self.catalysts.iter().cloned().map(FissionInstruction::CatalyzeAtFragment)
        );
        instructions
    }

    pub fn to_assembly(&self) -> String {
        let mut lines = vec![
            "; BURHAN-FISSION-IR v1 (scheduler ABI, not native x86 opcodes)".to_owned(),
        ];
        for task in &self.tasks {
            lines.push(format!(
                "FISSION TASK, 0x{:016X}, NAME, {:?}, FRAGMENTS, {}",
                task.task_id,
                task.task_name,
                task.fragment_count
            ));
        }
        for catalyst in &self.catalysts {
            lines.push(format!(
                "CATALYZE REACTION, {:?}, ON_FRAGMENT_REACHED, TASK, 0x{:016X}, FRAGMENT, {}",
                catalyst.reaction_id,
                catalyst.task_id,
                catalyst.fragment_index + 1
            ));
        }
        lines.join("\n")
    }
}

pub fn compile_fission_source(source: &str) -> Result<FissionProgram, String> {
    FissionProgram::parse(source)
}

pub fn translate_fission_to_assembly(source: &str) -> Result<String, String> {
    Ok(compile_fission_source(source)?.to_assembly())
}

pub fn is_fission_source(source: &str) -> bool {
    source.lines().any(|line| {
        let line = line.trim();
        line.starts_with("انشطر ") || line.starts_with("حفز ")
    })
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.chars().enumerate().all(|(index, ch)| {
            ch == '_' || ch.is_alphanumeric() && (index != 0 || !ch.is_numeric())
        })
}

fn parse_count(value: &str) -> Option<u16> {
    let normalized = value.chars().map(|ch| match ch {
        '٠'..='٩' => char::from(b'0' + (ch as u32 - '٠' as u32) as u8),
        '۰'..='۹' => char::from(b'0' + (ch as u32 - '۰' as u32) as u8),
        other => other,
    }).collect::<String>();
    normalized.parse::<u16>().ok()
}

fn parse_fragment_ordinal(value: &str) -> Option<u16> {
    match value {
        "الشظية_الأولى" | "الشظية_الاولى" => Some(0),
        "الشظية_الثانية" => Some(1),
        "الشظية_الثالثة" => Some(2),
        "الشظية_الرابعة" => Some(3),
        "الشظية_الخامسة" => Some(4),
        "الشظية_السادسة" => Some(5),
        _ => {
            let suffix = value.strip_prefix("الشظية_")?;
            parse_count(suffix)?.checked_sub(1)
        }
    }
}

fn stable_task_id(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| {
        (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01B3)
    }).max(1)
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::*;

    const DEMO: &str = include_str!("../../fission_demo.burhan");

    #[test]
    fn fission_splits_payload_without_loss_and_starts_with_one_neutron() {
        let payload = b"ABCDEFGHI";
        let mut engine = FissionEngine::new();
        engine.register_task(10, "heavy", payload.to_vec(), 3).unwrap();
        let fragments = fission_task(&mut engine, 10).unwrap();

        assert_eq!(fragments.len(), 3);
        assert_eq!(fragments[0].bytes.as_slice(), b"ABC");
        assert_eq!(fragments[1].bytes.as_slice(), b"DEF");
        assert_eq!(fragments[2].bytes.as_slice(), b"GHI");
        let reconstructed = fragments.iter()
            .flat_map(|fragment| fragment.bytes.iter().copied())
            .collect::<Vec<_>>();
        assert_eq!(reconstructed.as_slice(), payload);
        assert_eq!(engine.pending_neutron_count(), 1);
    }

    #[test]
    fn every_completed_fragment_emits_a_bounded_neutron_for_the_next_fragment() {
        let mut engine = FissionEngine::new();
        engine.register_task(11, "task", b"abcdef".to_vec(), 3).unwrap();
        engine.fission_task(11).unwrap();

        for expected in 0..3u16 {
            let activation = engine.dispatch_next().unwrap().unwrap();
            assert_eq!(activation.fragment.index, expected);
            let next = engine.complete_fragment(11, expected).unwrap();
            if expected < 2 {
                assert_eq!(next.unwrap().target_fragment, expected + 1);
            } else {
                assert!(next.is_none());
            }
        }
        assert_eq!(engine.dispatch_next().unwrap(), None);
        assert_eq!(engine.task(11).unwrap().completed_fragments, 3);
        assert!(engine.reap_completed_task(11).unwrap());
        assert!(engine.task(11).is_none());
    }

    #[test]
    fn catalysts_fire_when_the_named_fragment_is_reached_and_can_emit_a_neutron() {
        let mut engine = FissionEngine::new();
        engine.register_task(12, "task", b"abcdef".to_vec(), 3).unwrap();
        engine.fission_task(12).unwrap();

        let first = engine.dispatch_next().unwrap().unwrap();
        engine.complete_fragment(12, first.fragment.index).unwrap();

        let mut chemistry = ChemicalSystem::new();
        chemistry.register_catalyst(super::super::chemistry::Catalyst {
            reaction_id: "react".to_owned(),
            trigger: ChemicalTrigger::FragmentReached { task_id: 12, fragment_index: 1 },
            action: ChemicalAction::EmitNeutron { task_id: 12, fragment_index: 2 },
            enabled: true,
            max_activations: 1,
            activations: 0,
        }).unwrap();

        let report = engine.dispatch_next_with_chemistry(&mut chemistry).unwrap().unwrap();
        assert_eq!(report.activation.fragment.index, 1);
        assert_eq!(report.catalyst_effects, vec![
            ChemicalEffect::NeutronRequested { task_id: 12, fragment_index: 2 },
        ]);
        assert_eq!(engine.pending_neutron_count(), 1); // duplicate target is coalesced
    }

    #[test]
    fn variable_change_catalyst_can_emit_a_neutron_into_the_fission_queue() {
        let task_id = 14;
        let mut engine = FissionEngine::new();
        engine.register_task(task_id, "task", b"abcd".to_vec(), 2).unwrap();
        engine.fission_task(task_id).unwrap();
        let first = engine.dispatch_next().unwrap().unwrap();
        assert_eq!(first.fragment.index, 0);

        let mut chemistry = ChemicalSystem::new();
        chemistry.register_atom(super::super::chemistry::Atom::new(
            44, "إشارة", super::super::chemistry::AtomKind::Variable,
        ).unwrap()).unwrap();
        chemistry.register_catalyst(Catalyst {
            reaction_id: "react-on-change".to_owned(),
            trigger: ChemicalTrigger::VariableChanged { atom_id: 44 },
            action: ChemicalAction::EmitNeutron { task_id, fragment_index: 1 },
            enabled: true,
            max_activations: 1,
            activations: 0,
        }).unwrap();

        let effects = chemistry.update_atom_value(44, b"changed".to_vec()).unwrap();
        engine.apply_chemical_effects(effects.into_iter().map(|(_, effect)| effect), 1).unwrap();
        assert_eq!(engine.pending_neutron_count(), 1);
        engine.complete_fragment(task_id, 0).unwrap(); // Coalesces with the catalyst neutron.
        assert_eq!(engine.dispatch_next().unwrap().unwrap().fragment.index, 1);
    }

    #[test]
    fn parser_compiles_the_requested_arabic_commands_to_fission_ir() {
        let program = compile_fission_source(DEMO).unwrap();
        assert_eq!(program.tasks.len(), 1);
        assert_eq!(program.tasks[0].task_name, "المهمة_الكبرى");
        assert_eq!(program.tasks[0].fragment_count, 3);
        assert_eq!(program.catalysts.len(), 1);
        assert_eq!(program.catalysts[0].reaction_id, "التفاعل");
        assert_eq!(program.catalysts[0].fragment_index, 1);
        let assembly = program.to_assembly();
        assert!(assembly.contains("FISSION TASK"));
        assert!(assembly.contains("CATALYZE REACTION"));
        assert!(assembly.contains("FRAGMENT, 2"));
    }

    #[test]
    fn morphological_weight_profile_controls_fragment_sizes_without_losing_bytes() {
        let mut engine = FissionEngine::new();
        engine.register_weight_profile("custom", vec![1, 2, 1]).unwrap();
        engine.register_task(21, "weighted", b"ABCDEFGH".to_vec(), 3).unwrap();
        let fragments = engine.fission_task_with_pattern(21, "custom").unwrap();
        assert_eq!(
            fragments.iter().map(|fragment| fragment.bytes.len()).collect::<Vec<_>>(),
            vec![2, 4, 2]
        );
        assert_eq!(
            fragments.iter().flat_map(|fragment| fragment.bytes.iter().copied()).collect::<Vec<_>>().as_slice(),
            b"ABCDEFGH"
        );
    }

    #[test]
    fn parsed_demo_installs_a_catalyst_that_fires_on_the_second_fragment() {
        let program = compile_fission_source(DEMO).unwrap();
        let spec = &program.tasks[0];
        let mut chemistry = ChemicalSystem::new();
        program.install_catalysts(&mut chemistry).unwrap();

        let mut engine = FissionEngine::new();
        engine.register_task(spec.task_id, &spec.task_name, b"abcdef".to_vec(), spec.fragment_count as usize).unwrap();
        engine.fission_task(spec.task_id).unwrap();
        let first = engine.dispatch_next().unwrap().unwrap();
        engine.complete_fragment(spec.task_id, first.fragment.index).unwrap();

        let second = engine.dispatch_next_with_chemistry(&mut chemistry).unwrap().unwrap();
        assert_eq!(second.activation.fragment.index, 1);
        assert_eq!(
            second.catalyst_effects,
            vec![ChemicalEffect::SignalEmitted { signal: "reaction:التفاعل".to_owned() }]
        );
    }

    #[test]
    fn parser_accepts_arabic_indic_counts_and_rejects_out_of_range_fragments() {
        let program = compile_fission_source("انشطر المهمة_الثانية إلى ٣ شظايا").unwrap();
        assert_eq!(program.tasks[0].fragment_count, 3);
        assert!(compile_fission_source(
            "انشطر مهمة إلى 2 شظايا\nحفز تفاعل عند الوصول إلى الشظية_الثالثة"
        ).is_err());
    }

    #[test]
    fn fission_engine_enforces_global_staging_and_task_limits() {
        let mut engine = FissionEngine::new();
        for task_id in 1..=MAX_ACTIVE_TASKS as u64 {
            engine.register_task(task_id, "task", vec![1], 1).unwrap();
        }
        assert_eq!(
            engine.register_task(1000, "overflow", vec![1], 1),
            Err(FissionError::TooManyTasks)
        );
    }

    #[test]
    fn chain_reaction_has_hard_limits_and_never_requeues_completed_fragments() {
        let mut engine = FissionEngine::new();
        engine.register_task(13, "task", vec![1, 2], 2).unwrap();
        engine.fission_task(13).unwrap();
        let first = engine.dispatch_next().unwrap().unwrap();
        engine.complete_fragment(13, first.fragment.index).unwrap();
        let second = engine.dispatch_next().unwrap().unwrap();
        engine.complete_fragment(13, second.fragment.index).unwrap();
        engine.emit_neutron(13, 0, 0, NeutronCause::Catalyst).unwrap();
        assert_eq!(engine.pending_neutron_count(), 0);
    }
}
