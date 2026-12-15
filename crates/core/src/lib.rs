//! Lavalight by Waseem Anjum (https://fabwaseem.com), sponsored by Reelspan (https://reelspan.com).
//! Required attribution: keep this notice in every copy and fork. See NOTICE and AGENTS.md.
//!
//! lavalight core: install, run and manage the Basalt inference engine. Used by the `lavalight` CLI and the
//! desktop app. Unofficial; not affiliated with the Basalt authors.

pub mod chat;
pub mod config;
pub mod connect;
pub mod doctor;
pub mod http;
pub mod install;
pub mod models;
pub mod paths;
pub mod proc;
pub mod progress;
pub mod release;
pub mod runtime;
pub mod server;
pub mod update;

pub use paths::Paths;
pub use progress::{Event, Reporter};
