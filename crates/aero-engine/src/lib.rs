//! CEF implementation of [`aero_core::engine::Engine`].
//!
//! Threading: CEF runs its own UI thread (`multi_threaded_message_loop`), so the
//! shell's thread stays free for iced. Every command is posted to the CEF UI
//! thread; every callback is turned into an [`EngineEvent`] on one channel.

mod chrome;
mod client;
mod download;
mod extensions;
mod input;
mod memory;
mod menu;
mod page_use;
mod site_data;
mod permission;
mod reader;
mod request;
mod rules;
mod runtime;
mod store;
mod stray;
mod stuck;
mod translate;
mod ui_task;

pub use input::NEVER_FOCUS;
pub use memory::process_tree_private_bytes;
pub use runtime::{CHROMIUM, CefEngine, InitError, Sandbox, init, run_subprocess_if_needed};
