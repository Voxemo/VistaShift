//! Unit tests for VistaShift, kept out of the production modules so the
//! source stays readable. One file per module:
//!
//! - [`app`]      — the crate root: dates, the feed, picture choice,
//!                  settings, the screenshot option, generated pictures.
//! - [`components`] — the screen sections' pure decisions.
//! - [`theme`]    — the design tokens and their contrast rules.
//! - [`widgets`]  — the pure geometry helpers.
//!
//! Public-surface tests live in `tests/` (integration tests).

mod app;
mod components;
mod theme;
mod widgets;