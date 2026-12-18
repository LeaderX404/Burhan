//! نواة برهان: شجرة القضايا، الإعراب، الاستدلال، وأدوات الترجمة المباشرة.

// Rust is only a reference for parity with apps/lib/istidlal.burhan.
#[cfg(all(test, feature = "unit-tests"))]
mod athar;
#[cfg(all(test, feature = "unit-tests"))]
mod shajara;
#[cfg(all(test, feature = "unit-tests"))]
mod iraab;
#[cfg(all(test, feature = "unit-tests"))]
mod mantiq;
pub mod mujammi;
pub mod baremetal_compat;
pub mod mmu;
pub mod chemistry;
pub mod fission;
pub mod morphology;
pub mod encoder;
pub mod elf_builder;

pub mod boot_sector;
pub mod keyboard;
pub mod font;
pub mod shell;
pub mod bfs;

pub mod emulator;
#[cfg(test)]
pub mod stage1;
pub mod guest;
pub mod app;

#[cfg(all(test, feature = "unit-tests"))]
mod logic_parity;
