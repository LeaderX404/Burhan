//! Chemical bonding and bounded catalyst dispatch for Burhan's runtime.
//!
//! Atoms model named variables/functions. Molecules group atoms through explicit
//! bonds. Catalysts react to typed events; they never execute arbitrary code from
//! an interrupt context. Effects are returned to the scheduler for bounded dispatch.

use std::collections::HashMap;

pub type AtomId = u64;
pub const MAX_CATALYST_ACTIVATIONS: u32 = 4096;
pub const MAX_CHEMICAL_ATOMS: usize = 4096;
pub const MAX_CHEMICAL_MOLECULES: usize = 1024;
pub const MAX_ATOMS_PER_MOLECULE: usize = 256;
pub const MAX_BONDS_PER_MOLECULE: usize = 256;
pub const MAX_CHEMICAL_CATALYSTS: usize = 1024;
pub const MAX_ATOM_VALUE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomKind {
    Variable,
    Function,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atom {
    pub id: AtomId,
    pub name: String,
    pub kind: AtomKind,
    pub value: Vec<u8>,
}

impl Atom {
    pub fn new(id: AtomId, name: impl Into<String>, kind: AtomKind) -> Result<Self, ChemistryError> {
        let name = name.into();
        if id == 0 || name.trim().is_empty() {
            return Err(ChemistryError::InvalidAtom);
        }
        Ok(Self { id, name, kind, value: Vec::new() })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BondOrder {
    Single,
    Double,
    Triple,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChemicalBond {
    pub left: AtomId,
    pub right: AtomId,
    pub order: BondOrder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Molecule {
    pub id: u64,
    pub name: String,
    pub atoms: Vec<AtomId>,
    pub bonds: Vec<ChemicalBond>,
}

impl Molecule {
    pub fn new(id: u64, name: impl Into<String>) -> Result<Self, ChemistryError> {
        let name = name.into();
        if id == 0 || name.trim().is_empty() {
            return Err(ChemistryError::InvalidMolecule);
        }
        Ok(Self { id, name, atoms: Vec::new(), bonds: Vec::new() })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChemicalTrigger {
    VariableChanged { atom_id: AtomId },
    FragmentReached { task_id: u64, fragment_index: u16 },
    NeutronReceived { task_id: u64, fragment_index: u16 },
    Manual { signal: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChemicalAction {
    EmitNeutron { task_id: u64, fragment_index: u16 },
    SetAtomValue { atom_id: AtomId, value: Vec<u8> },
    EmitSignal { signal: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalyst {
    pub reaction_id: String,
    pub trigger: ChemicalTrigger,
    pub action: ChemicalAction,
    pub enabled: bool,
    pub max_activations: u32,
    pub activations: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChemicalEffect {
    NeutronRequested { task_id: u64, fragment_index: u16 },
    AtomUpdated { atom_id: AtomId },
    SignalEmitted { signal: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChemistryError {
    InvalidAtom,
    InvalidMolecule,
    DuplicateAtom(AtomId),
    UnknownAtom(AtomId),
    DuplicateMolecule(u64),
    DuplicateBond,
    InvalidBond,
    DuplicateReaction(String),
    UnknownReaction(String),
    InvalidCatalystLimit,
    ActivationLimitReached(String),
    CapacityExceeded,
}

#[derive(Debug, Clone, Default)]
pub struct ChemicalSystem {
    pub atoms: HashMap<AtomId, Atom>,
    pub molecules: HashMap<u64, Molecule>,
    pub catalysts: HashMap<String, Catalyst>,
}

impl ChemicalSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_atom(&mut self, atom: Atom) -> Result<(), ChemistryError> {
        if self.atoms.len() >= MAX_CHEMICAL_ATOMS || atom.value.len() > MAX_ATOM_VALUE_BYTES {
            return Err(ChemistryError::CapacityExceeded);
        }
        if self.atoms.contains_key(&atom.id) {
            return Err(ChemistryError::DuplicateAtom(atom.id));
        }
        self.atoms.insert(atom.id, atom);
        Ok(())
    }

    pub fn set_atom_value(&mut self, atom_id: AtomId, value: Vec<u8>) -> Result<(), ChemistryError> {
        if value.len() > MAX_ATOM_VALUE_BYTES {
            return Err(ChemistryError::CapacityExceeded);
        }
        let atom = self.atoms.get_mut(&atom_id).ok_or(ChemistryError::UnknownAtom(atom_id))?;
        atom.value = value;
        Ok(())
    }

    /// Update an atom and run catalysts subscribed to the resulting variable-change event.
    pub fn update_atom_value(
        &mut self,
        atom_id: AtomId,
        value: Vec<u8>,
    ) -> Result<Vec<(String, ChemicalEffect)>, ChemistryError> {
        self.set_atom_value(atom_id, value)?;
        let trigger = ChemicalTrigger::VariableChanged { atom_id };
        let reaction_ids = self.reaction_ids_for_trigger(&trigger);
        let mut effects = Vec::new();
        for reaction_id in reaction_ids {
            if let Some(effect) = self.catalyze(&reaction_id, &trigger)? {
                effects.push((reaction_id, effect));
            }
        }
        Ok(effects)
    }

    pub fn register_molecule(&mut self, molecule: Molecule) -> Result<(), ChemistryError> {
        if self.molecules.len() >= MAX_CHEMICAL_MOLECULES
            || molecule.atoms.len() > MAX_ATOMS_PER_MOLECULE
            || molecule.bonds.len() > MAX_BONDS_PER_MOLECULE
        {
            return Err(ChemistryError::CapacityExceeded);
        }
        if self.molecules.contains_key(&molecule.id) {
            return Err(ChemistryError::DuplicateMolecule(molecule.id));
        }
        self.molecules.insert(molecule.id, molecule);
        Ok(())
    }

    pub fn add_atom_to_molecule(
        &mut self,
        molecule_id: u64,
        atom_id: AtomId,
    ) -> Result<(), ChemistryError> {
        if !self.atoms.contains_key(&atom_id) {
            return Err(ChemistryError::UnknownAtom(atom_id));
        }
        let molecule = self.molecules.get_mut(&molecule_id)
            .ok_or(ChemistryError::InvalidMolecule)?;
        if !molecule.atoms.contains(&atom_id) {
            if molecule.atoms.len() >= MAX_ATOMS_PER_MOLECULE {
                return Err(ChemistryError::CapacityExceeded);
            }
            molecule.atoms.push(atom_id);
        }
        Ok(())
    }

    pub fn bond_atoms(
        &mut self,
        molecule_id: u64,
        left: AtomId,
        right: AtomId,
        order: BondOrder,
    ) -> Result<(), ChemistryError> {
        if left == right {
            return Err(ChemistryError::InvalidBond);
        }
        if !self.atoms.contains_key(&left) {
            return Err(ChemistryError::UnknownAtom(left));
        }
        if !self.atoms.contains_key(&right) {
            return Err(ChemistryError::UnknownAtom(right));
        }
        let molecule = self.molecules.get_mut(&molecule_id)
            .ok_or(ChemistryError::InvalidMolecule)?;
        if !molecule.atoms.contains(&left) || !molecule.atoms.contains(&right) {
            return Err(ChemistryError::InvalidBond);
        }
        if molecule.bonds.iter().any(|bond| {
            (bond.left == left && bond.right == right)
                || (bond.left == right && bond.right == left)
        }) {
            return Err(ChemistryError::DuplicateBond);
        }
        if molecule.bonds.len() >= MAX_BONDS_PER_MOLECULE {
            return Err(ChemistryError::CapacityExceeded);
        }
        molecule.bonds.push(ChemicalBond { left, right, order });
        Ok(())
    }

    pub fn register_catalyst(&mut self, catalyst: Catalyst) -> Result<(), ChemistryError> {
        if self.catalysts.len() >= MAX_CHEMICAL_CATALYSTS {
            return Err(ChemistryError::CapacityExceeded);
        }
        if catalyst.reaction_id.trim().is_empty()
            || catalyst.max_activations == 0
            || catalyst.max_activations > MAX_CATALYST_ACTIVATIONS
        {
            return Err(ChemistryError::InvalidCatalystLimit);
        }
        if self.catalysts.contains_key(&catalyst.reaction_id) {
            return Err(ChemistryError::DuplicateReaction(catalyst.reaction_id));
        }
        match &catalyst.action {
            ChemicalAction::SetAtomValue { atom_id, .. }
                if !self.atoms.contains_key(atom_id) =>
            {
                return Err(ChemistryError::UnknownAtom(*atom_id));
            }
            _ => {}
        }
        self.catalysts.insert(catalyst.reaction_id.clone(), catalyst);
        Ok(())
    }

    pub fn reaction_ids_for_trigger(&self, trigger: &ChemicalTrigger) -> Vec<String> {
        let mut reaction_ids = self.catalysts.values()
            .filter(|catalyst| catalyst.enabled && &catalyst.trigger == trigger)
            .map(|catalyst| catalyst.reaction_id.clone())
            .collect::<Vec<_>>();
        reaction_ids.sort_unstable();
        reaction_ids
    }

    /// Execute one matching catalyst. Activation counts prevent reaction loops.
    pub fn catalyze(
        &mut self,
        reaction_id: &str,
        trigger: &ChemicalTrigger,
    ) -> Result<Option<ChemicalEffect>, ChemistryError> {
        let catalyst = self.catalysts.get(reaction_id)
            .ok_or_else(|| ChemistryError::UnknownReaction(reaction_id.to_owned()))?;
        if !catalyst.enabled || &catalyst.trigger != trigger {
            return Ok(None);
        }
        if catalyst.activations >= catalyst.max_activations {
            return Err(ChemistryError::ActivationLimitReached(reaction_id.to_owned()));
        }

        let action = catalyst.action.clone();
        let catalyst = self.catalysts.get_mut(reaction_id).expect("catalyst was checked above");
        catalyst.activations += 1;

        let effect = match action {
            ChemicalAction::EmitNeutron { task_id, fragment_index } => {
                ChemicalEffect::NeutronRequested { task_id, fragment_index }
            }
            ChemicalAction::SetAtomValue { atom_id, value } => {
                let atom = self.atoms.get_mut(&atom_id).ok_or(ChemistryError::UnknownAtom(atom_id))?;
                atom.value = value;
                ChemicalEffect::AtomUpdated { atom_id }
            }
            ChemicalAction::EmitSignal { signal } => ChemicalEffect::SignalEmitted { signal },
        };
        Ok(Some(effect))
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::*;

    #[test]
    fn atoms_form_molecules_through_validated_chemical_bonds() {
        let mut system = ChemicalSystem::new();
        system.register_atom(Atom::new(1, "المهمة_الكبرى", AtomKind::Variable).unwrap()).unwrap();
        system.register_atom(Atom::new(2, "معالج_المهمة", AtomKind::Function).unwrap()).unwrap();
        system.register_molecule(Molecule::new(10, "جزيء_المهمة").unwrap()).unwrap();
        system.add_atom_to_molecule(10, 1).unwrap();
        system.add_atom_to_molecule(10, 2).unwrap();
        system.bond_atoms(10, 1, 2, BondOrder::Single).unwrap();
        assert_eq!(system.molecules[&10].bonds.len(), 1);
    }

    #[test]
    fn variable_update_automatically_dispatches_matching_catalysts() {
        let mut system = ChemicalSystem::new();
        system.register_atom(Atom::new(9, "عداد", AtomKind::Variable).unwrap()).unwrap();
        system.register_catalyst(Catalyst {
            reaction_id: "تحديث_آلي".to_owned(),
            trigger: ChemicalTrigger::VariableChanged { atom_id: 9 },
            action: ChemicalAction::EmitSignal { signal: "تغيرت_القيمة".to_owned() },
            enabled: true,
            max_activations: 2,
            activations: 0,
        }).unwrap();

        let effects = system.update_atom_value(9, b"new".to_vec()).unwrap();
        assert_eq!(system.atoms[&9].value.as_slice(), b"new");
        assert_eq!(effects, vec![(
            "تحديث_آلي".to_owned(),
            ChemicalEffect::SignalEmitted { signal: "تغيرت_القيمة".to_owned() },
        )]);
    }

    #[test]
    fn catalyst_fires_only_for_its_trigger_and_stops_at_its_activation_limit() {
        let mut system = ChemicalSystem::new();
        system.register_atom(Atom::new(7, "عداد", AtomKind::Variable).unwrap()).unwrap();
        system.register_catalyst(Catalyst {
            reaction_id: "تفاعل_التحديث".to_owned(),
            trigger: ChemicalTrigger::VariableChanged { atom_id: 7 },
            action: ChemicalAction::SetAtomValue { atom_id: 7, value: b"updated".to_vec() },
            enabled: true,
            max_activations: 1,
            activations: 0,
        }).unwrap();

        assert_eq!(
            system.catalyze("تفاعل_التحديث", &ChemicalTrigger::Manual { signal: "other".into() }).unwrap(),
            None
        );
        assert_eq!(
            system.catalyze("تفاعل_التحديث", &ChemicalTrigger::VariableChanged { atom_id: 7 }).unwrap(),
            Some(ChemicalEffect::AtomUpdated { atom_id: 7 })
        );
        assert_eq!(system.atoms[&7].value.as_slice(), b"updated");
        assert_eq!(
            system.catalyze("تفاعل_التحديث", &ChemicalTrigger::VariableChanged { atom_id: 7 }),
            Err(ChemistryError::ActivationLimitReached("تفاعل_التحديث".into()))
        );
    }
}
