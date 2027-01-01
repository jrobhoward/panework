//! Fonts for the shell and its modules, in place of egui's own (question 3 in `PLAN.md`).
//!
//! It holds only bytes and does not depend on egui, so that modules can use any egui version.
#![forbid(unsafe_code)]

/// Roboto Regular 2.138, a TrueType font under Apache-2.0. See `assets/README.md`.
pub const ROBOTO_REGULAR: &[u8] = include_bytes!("../assets/Roboto-Regular.ttf");
