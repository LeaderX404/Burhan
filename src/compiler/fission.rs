//! Bounded software-fission scheduler: task fragments emit neutron signals.
//! This is a cooperative runtime model, not a hardware nuclear/interrupt primitive.

use std::collections::{HashMap, VecDeque};

pub const MAX_FRAGMENTS_PER_TASK: usize = 256;
pub const MAX_CHAIN_STEPS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neutron {
    pub sequence: u64,
    pub source_task: u64,
    pub source_fragment: usize,
    pub target_fragment: Option<usize>,
    pub signal: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fragment {
    pub id: usize,
    pub payload: Vec<u8>,
    pub activated: bool,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FissionTask {
    pub task_id: u64,
    pub fragments: Vec<Fragment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FissionReport {
    pub task_id: u64,
    pub completed_fragments: usize,
    pub emitted_neutrons: Vec<Neutron>,
    pub chain_steps: usize,
}

#[derive(Debug, Default)]
pub struct FissionEngine {
    tasks: HashMap<u64, FissionTask>,
    neutron_queue: VecDeque<Neutron>,
    sequence: u64,
}

impl FissionEngine {
    pub fn new() -> Self { Self::default() }

    pub fn register_task(&mut self, task_id: u64, payload: Vec<u8>) -> Result<(), String> {
        if task_id == 0 || self.tasks.contains_key(&task_id) {
            return Err("Task ID is zero or already registered.".to_owned());
        }
        self.tasks.insert(task_id, FissionTask {
            task_id,
            fragments: vec![Fragment { id: 0, payload, activated: false, completed: false }],
        });
        Ok(())
    }

    /// fission_task(task_id): split a registered payload into count bounded fragments.
    pub fn fission_task(&mut self, task_id: u64, count: usize) -> Result<&FissionTask, String> {
        if count == 0 || count > MAX_FRAGMENTS_PER_TASK {
            return Err(format!("Fragment count must be in 1..={MAX_FRAGMENTS_PER_TASK}."));
        }
        let task = self.tasks.get_mut(&task_id).ok_or_else(|| "Unknown task ID.".to_owned())?;
        let payload = task.fragments.iter().flat_map(|fragment| fragment.payload.iter().copied()).collect::<Vec<_>>();
        let base = payload.len() / count;
        let remainder = payload.len() % count;
        let mut offset = 0usize;
        let mut fragments = Vec::with_capacity(count);
        for id in 0..count {
            let length = base + usize::from(id < remainder);
            let end = offset.checked_add(length).ok_or_else(|| "Fragment boundary overflow.".to_owned())?;
            fragments.push(Fragment {
                id,
                payload: payload[offset..end].to_vec(),
                activated: id == 0,
                completed: false,
            });
            offset = end;
        }
        task.fragments = fragments;
        Ok(task)
    }

    /// Execute one activated fragment and enqueue a neutron to the next dormant one.
    pub fn execute_fragment(&mut self, task_id: u64, fragment_id: usize) -> Result<Neutron, String> {
        let task = self.tasks.get_mut(&task_id).ok_or_else(|| "Unknown task ID.".to_owned())?;
        let fragment = task.fragments.get_mut(fragment_id).ok_or_else(|| "Unknown fragment ID.".to_owned())?;
        if !fragment.activated || fragment.completed {
            return Err("Fragment is dormant or already completed.".to_owned());
        }
        fragment.completed = true;
        let target = task.fragments.iter_mut().find(|candidate| !candidate.activated && !candidate.completed);
        let target_fragment = target.map(|candidate| {
            candidate.activated = true;
            candidate.id
        });
        self.sequence = self.sequence.saturating_add(1);
        let neutron = Neutron {
            sequence: self.sequence,
            source_task: task_id,
            source_fragment: fragment_id,
            target_fragment,
            signal: format!("NEUTRON:{task_id}:{fragment_id}"),
        };
        self.neutron_queue.push_back(neutron.clone());
        Ok(neutron)
    }

    /// Drain a chain reaction with a hard step limit to prevent runaway execution.
    pub fn run_chain(&mut self, task_id: u64) -> Result<FissionReport, String> {
        let mut emitted = Vec::new();
        let mut steps = 0usize;
        loop {
            if steps >= MAX_CHAIN_STEPS { return Err("Fission chain step budget exceeded.".to_owned()); }
            let next = self.tasks.get(&task_id)
                .and_then(|task| task.fragments.iter().find(|fragment| fragment.activated && !fragment.completed))
                .map(|fragment| fragment.id);
            let Some(fragment_id) = next else { break; };
            emitted.push(self.execute_fragment(task_id, fragment_id)?);
            let _ = self.neutron_queue.pop_front();
            steps += 1;
        }
        let completed_fragments = self.tasks.get(&task_id)
            .map(|task| task.fragments.iter().filter(|fragment| fragment.completed).count())
            .unwrap_or(0);
        Ok(FissionReport { task_id, completed_fragments, emitted_neutrons: emitted, chain_steps: steps })
    }

    pub fn task(&self, task_id: u64) -> Option<&FissionTask> { self.tasks.get(&task_id) }
    pub fn pending_neutrons(&self) -> usize { self.neutron_queue.len() }
}

/// Morphological weights split backing bytes into weighted segments. The returned
/// segments preserve source order and concatenate losslessly to the original bytes.
pub fn fission_payload_by_weights(payload: &[u8], weights: &[usize]) -> Result<Vec<Vec<u8>>, String> {
    if weights.is_empty() || weights.iter().any(|weight| *weight == 0) {
        return Err("Morphological weights must be a non-empty list of positive values.".to_owned());
    }
    let total_weight = weights.iter().try_fold(0usize, |sum, weight| sum.checked_add(*weight))
        .ok_or_else(|| "Weight sum overflow.".to_owned())?;
    let mut result = Vec::with_capacity(weights.len());
    let mut offset = 0usize;
    let mut remaining = payload.len();
    let mut remaining_weight = total_weight;
    for (index, weight) in weights.iter().copied().enumerate() {
        let length = if index + 1 == weights.len() {
            remaining
        } else {
            remaining.checked_mul(weight).ok_or_else(|| "Weighted split overflow.".to_owned())? / remaining_weight
        };
        let end = offset.checked_add(length).ok_or_else(|| "Weighted split boundary overflow.".to_owned())?;
        result.push(payload[offset..end].to_vec());
        offset = end;
        remaining -= length;
        remaining_weight -= weight;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragments_emit_neutrons_and_complete_a_bounded_chain() {
        let mut engine = FissionEngine::new();
        engine.register_task(42, b"heavy-work-item".to_vec()).unwrap();
        let task = engine.fission_task(42, 3).unwrap();
        assert_eq!(task.fragments.len(), 3);
        let report = engine.run_chain(42).unwrap();
        assert_eq!(report.completed_fragments, 3);
        assert_eq!(report.emitted_neutrons.len(), 3);
        assert_eq!(report.chain_steps, 3);
        assert_eq!(report.emitted_neutrons[0].target_fragment, Some(1));
    }

    #[test]
    fn weighted_data_fission_is_lossless() {
        let payload = b"morphological backing payload";
        let parts = fission_payload_by_weights(payload, &[1, 2, 3]).unwrap();
        assert_eq!(parts.concat(), payload);
    }
}
