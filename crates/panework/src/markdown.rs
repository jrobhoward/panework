//! Texts in Markdown, such as the documentation of a module.
//!
//! ```ignore
//! egui::CentralPanel::default().show(ui, |ui| {
//!     egui::ScrollArea::vertical().show(ui, |ui| {
//!         markdown::show(ui, include_str!("help.md"));
//!     });
//! });
//! ```
//!
//! This needs the feature `markdown`, or `markdown-035` for egui 0.35.

pub use pw_markdown::show;

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod markdown_tests;
