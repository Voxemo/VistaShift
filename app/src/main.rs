//! The VistaShift binary: a thin shell around the library so all the
//! logic — UI, data fetching, Windows integration — lives in `lib.rs`
//! where it can be tested (see `src/tests/` and `tests/`).

#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    vista_shift::run()
}