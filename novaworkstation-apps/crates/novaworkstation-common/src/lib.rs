//! novaworkstation-common — shared helpers for the Nova Workstation system apps.
//!
//! No GUI code lives here: the three apps (novaworkstation-setup, novaworkstation-updates,
//! novaworkstation-snapshots) are GTK front-ends over these helpers, so the logic
//! is unit-testable with plain `cargo test`.
//!
//! Modules:
//! - `system`: run commands, with or without pkexec, captured or streamed.
//! - `snapper`: `snapper list` parsing (JSON o testuale) + comandi di
//!   gestione snapshot (crea, elimina, rollback, protezione).
//! - `osrelease`: /etc/os-release parsing, current desktop detection.
//! - `de`: the five Nova Workstation desktops and their dnf install targets.
//! - `flags`: per-app "done" flags (first-run seen, package installed).
//! - `dates`: epoch → Italian local date/time (pure Rust, no chrono).
//! - `notify`: `notify-send` wrapper (best effort).

pub mod dates;
pub mod de;
pub mod flags;
pub mod notify;
pub mod osrelease;
pub mod snapper;
pub mod system;
