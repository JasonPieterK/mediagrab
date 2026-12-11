//! Core logic for mediagrab. No GUI code lives here.
//! Windows-only calls sit behind `cfg(windows)`, so this crate builds and tests on Linux.

pub mod badges;
pub mod cmd;
pub mod engine;
pub mod fun;
pub mod job;
pub mod library;
pub mod lyrics;
pub mod sched;
pub mod share;
pub mod store;
pub mod subs;
pub mod system;
pub mod tags;
pub mod update;
pub mod ytdlp;
