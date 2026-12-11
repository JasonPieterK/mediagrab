//! Core logic for mediagrab. No GUI code lives here.
//! Windows-only calls sit behind `cfg(windows)`, so this crate builds and tests on Linux.

pub mod badges;
pub mod cmd;
pub mod job;
pub mod lyrics;
pub mod share;
pub mod store;
pub mod system;
pub mod update;
pub mod ytdlp;
