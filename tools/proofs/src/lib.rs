//! Proofs of the pure decisions in `zallet-core`.
//!
//! Kani cannot compile `zallet-core`, because it cannot compile the `backtrace` dependency.
//! This crate includes the source files of the pure decisions by path. A proof thus checks
//! the same source text that Zallet ships.
//!
//! Each proof compares the code with a model. The model comes from the documentation, and it
//! does not call the code that it checks. `SPEC-MAP.md` lists each rule with its proof.
//!
//! `check.py` runs the proofs, and `mutants.py` checks that they cover the code.
#![cfg(any(kani, test))]

#[cfg(kani)]
mod action_limit;
#[cfg(kani)]
mod boundary;
#[cfg(kani)]
mod dust;
mod fixed_point;
mod privacy;
mod step_pools;
mod steps;
#[cfg(kani)]
mod transparent_outputs;
