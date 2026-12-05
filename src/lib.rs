//! A2AMX: terminal multiplexer and message exchange for agent harness sessions.
//!
//! Terminal-core modules expose the screen model, PTY sessions, local daemon,
//! framing, prefix handling, and human client.

/// Git description of this build, or the package version when git metadata is unavailable.
pub const VERSION: &str = env!("A2AMX_VERSION");

pub mod activity;
pub mod agy;
pub mod attach;
pub mod bridge;
mod channel;
pub mod chat;
mod chat_http;
mod chat_ws;
pub mod cli;
pub mod client;
pub mod codex;
pub mod commands;
pub mod config;
pub mod confine;
pub mod daemon;
mod delivery;
pub mod discord;
pub mod emulator;
pub mod gateway;
pub mod gateway_launch;
pub mod gateway_proc;
pub mod grant;
pub mod harness;
pub mod hook;
pub mod layout;
pub mod lookup;
pub mod mcp;
pub mod messaging;
pub mod mouse;
pub mod names;
pub mod omp;
pub mod picker;
pub mod prefix;
pub mod privilege;
pub mod quota;
pub mod relay;
pub mod relay_files;
pub mod session;
pub mod slack;
pub mod status;
pub mod statusline;
mod store;
pub mod suggest;
pub mod table;
pub mod team;
pub mod terminal;
pub mod viewer;
pub mod wire;
