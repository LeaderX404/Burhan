//! Chemical bonding and deterministic catalyst dispatch for Burhan.
//! Reactions are explicit, bounded, and driven by named triggers.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtomKind {
    Variable,
    Function,
    Signal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atom {
    pub id: u64,
    pub name: String,
    pub kind: AtomKind,
    pub value: Vec<u8>,
}

impl Atom {
    pub fn new(id: u64, name: impl Into<String>, kind: AtomKind, value: Vec<u8>) -> Self {
        Self { id, name: name.into(), kind, value }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Molecule {
    pub id: u64,
    pub name: String,
    /// Atom identifiers; every member must exist in the engine registry.
    pub atom_ids: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub id: u64,
    pub trigger: String,
    pub molecule_id: Option<u64>,
    pub emitted_signal: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalystResult {
    pub reaction_id: u64,
    pub trigger: String,
    pub emitted_signal: String,
    pub atom_ids: Vec<u64>,
}

/// Registry and catalyst runtime. Trigger dispatch is exact-match and never
/// recursively executes reactions; callers can enqueue emitted signals safely.
#[derive(Debug, Default)]
pub struct ChemicalEngine {
    atoms: HashMap<u64, Atom>,
    molecules: HashMap<u64, Molecule>,
    reactions: HashMap<u64, Reaction>,
    trigger_index: HashMap<String, Vec<u64>>,
    fired_count: HashMap<u64, u64>,
}

impl ChemicalEngine {
    pub fn new() -> Self { Self::default() }

    pub fn register_atom(&mut self, atom: Atom) -> Result<(), String> {
        if atom.id == 0 || self.atoms.contains_key(&atom.id) {
            return Err(format!("Atom ID {} is zero or already registered.", atom.id));
        }
        self.atoms.insert(atom.id, atom);
        Ok(())
    }

    pub fn register_molecule(&mut self, molecule: Molecule) -> Result<(), String> {
        if molecule.id == 0 || self.molecules.contains_key(&molecule.id) {
            return Err(format!("Molecule ID {} is zero or already registered.", molecule.id));
        }
        if molecule.atom_ids.is_empty() || molecule.atom_ids.iter().any(|id| !self.atoms.contains_key(id)) {
            return Err("Molecule references an empty or unknown atom set.".to_owned());
        }
        let mut unique = HashSet::new();
        if molecule.atom_ids.iter().any(|id| !unique.insert(*id)) {
            return Err("Molecule contains duplicate atom references.".to_owned());
        }
        self.molecules.insert(molecule.id, molecule);
        Ok(())
    }

    pub fn register_reaction(&mut self, reaction: Reaction) -> Result<(), String> {
        if reaction.id == 0 || self.reactions.contains_key(&reaction.id) {
            return Err(format!("Reaction ID {} is zero or already registered.", reaction.id));
        }
        if reaction.trigger.trim().is_empty() || reaction.emitted_signal.trim().is_empty() {
            return Err("Reaction trigger and emitted signal must be non-empty.".to_owned());
        }
        if reaction.molecule_id.is_some_and(|id| !self.molecules.contains_key(&id)) {
            return Err("Reaction references an unknown molecule.".to_owned());
        }
        self.trigger_index.entry(reaction.trigger.clone()).or_default().push(reaction.id);
        self.reactions.insert(reaction.id, reaction);
        Ok(())
    }

    /// catalyze(reaction_id, trigger): fires only if the registered trigger matches.
    pub fn catalyze(&mut self, reaction_id: u64, trigger: &str) -> Result<CatalystResult, String> {
        let reaction = self.reactions.get(&reaction_id)
            .ok_or_else(|| format!("Unknown reaction ID {reaction_id}."))?;
        if reaction.trigger != trigger {
            return Err(format!("Trigger mismatch for reaction {reaction_id}."));
        }
        let atom_ids = reaction.molecule_id
            .and_then(|id| self.molecules.get(&id))
            .map(|molecule| molecule.atom_ids.clone())
            .unwrap_or_default();
        let count = self.fired_count.entry(reaction_id).or_default();
        *count = count.saturating_add(1);
        Ok(CatalystResult {
            reaction_id,
            trigger: trigger.to_owned(),
            emitted_signal: reaction.emitted_signal.clone(),
            atom_ids,
        })
    }

    pub fn reactions_for_trigger(&self, trigger: &str) -> &[u64] {
        self.trigger_index.get(trigger).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn fired_count(&self, reaction_id: u64) -> u64 {
        self.fired_count.get(&reaction_id).copied().unwrap_or(0)
    }

    pub fn atom(&self, id: u64) -> Option<&Atom> { self.atoms.get(&id) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalyst_fires_exact_registered_trigger_and_emits_signal() {
        let mut engine = ChemicalEngine::new();
        engine.register_atom(Atom::new(1, "الشظية_الثانية", AtomKind::Signal, vec![])).unwrap();
        engine.register_molecule(Molecule { id: 10, name: "مهمة_كبرى".into(), atom_ids: vec![1] }).unwrap();
        engine.register_reaction(Reaction {
            id: 7, trigger: "الشظية_الثانية".into(), molecule_id: Some(10),
            emitted_signal: "NEUTRON:fragment-2".into(),
        }).unwrap();
        let result = engine.catalyze(7, "الشظية_الثانية").unwrap();
        assert_eq!(result.atom_ids, vec![1]);
        assert_eq!(result.emitted_signal, "NEUTRON:fragment-2");
        assert_eq!(engine.fired_count(7), 1);
        assert!(engine.catalyze(7, "trigger-wrong").is_err());
    }
}
