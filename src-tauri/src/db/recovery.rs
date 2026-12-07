//! Recovery from a data file that can't be opened (specs/007-release-hardening research.md R5,
//! data-model.md "Recovery actions"). Tauri-free: moves the damaged file aside (never deletes
//! it) and restores the newest readable backup.
