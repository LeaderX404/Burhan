//! نواة برهان: شجرة القضايا، الإعراب، الاستدلال، وأدوات الترجمة المباشرة.

pub mod athar;
pub mod shajara;
pub mod iraab;
pub mod mantiq;
pub mod mujammi;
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
