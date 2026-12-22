//! CEF implementation of [`aero_core::engine::Engine`].
//!
//! Threading: CEF runs its own UI thread (`multi_threaded_message_loop`), so the
//! shell's thread stays free for iced. Every command is posted to the CEF UI
//! thread; every callback is turned into an [`EngineEvent`] on one channel.

mod client;
mod input;
mod request;
mod runtime;
mod ui_task;

pub use runtime::{CefEngine, init, run_subprocess_if_needed};
