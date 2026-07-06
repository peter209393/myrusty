//! TUI module for myrusty - Terminal User Interface
//!
//! Provides a comprehensive terminal UI showing:
//! - Agent activity and status
//! - Token usage tracking
//! - Tree-sitter parsing status
//! - LSP connection status
//! - Conversation history
//! - Input area with auto-complete

pub mod agent;
pub mod app;
pub mod event;
pub mod markdown;
pub mod ui;

pub use app::App;
