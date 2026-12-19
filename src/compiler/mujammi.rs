//! Test-only compatibility namespace. First-generation seeds are release artifacts.
//! The historical Stage-0 code is documented in docs/SOVEREIGNTY.md.

#[cfg(all(test, feature = "unit-tests"))]
pub(super) use super::baremetal_compat::compile_baremetal_program;
