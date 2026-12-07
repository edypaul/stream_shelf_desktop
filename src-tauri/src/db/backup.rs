//! Backups before a data upgrade (specs/007-release-hardening research.md R4, data-model.md
//! "Backup"). Tauri-free: a checked `VACUUM INTO` copy in `<data dir>/backups`, at most 3 kept.
