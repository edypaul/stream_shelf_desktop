//! Opt-in channel logos (research.md R6–R8): safe downloads and a size-limited disk cache.
//! The `logo` URI scheme handler in `lib.rs` is the only Tauri-facing part; this module
//! has no Tauri types (constitution Principle V).

pub mod cache;
pub mod fetch;
