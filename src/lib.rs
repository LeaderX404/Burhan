//! Shared Burhan compiler and emulator library.
//!
//! The native CLI and the WebAssembly browser API both use this module tree.

pub mod compiler;

#[cfg(target_arch = "wasm32")]
pub mod web_api;
