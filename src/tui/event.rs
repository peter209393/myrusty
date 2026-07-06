//! Event handling for the TUI.
//!
//! A single tokio mpsc channel carries every event the main loop cares
//! about: keyboard input, periodic ticks, and agent streaming updates.

use crossterm::event::{self, Event as CrosstermEvent, KeyEvent, MouseEvent};
use std::thread;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone)]
pub enum Event {
    /// Key press event
    Key(KeyEvent),
    /// Mouse event (used for scroll-wheel scrolling of the conversation).
    Mouse(MouseEvent),
    /// Pasted text (bracketed paste) from the terminal.
    Paste(String),
    /// Tick event for periodic updates (e.g. uptime)
    Tick,
    /// A chunk of assistant text streamed from the model.
    AgentTextChunk(String),
    /// The agent finished a full response turn.
    AgentDone {
        response: String,
        input_tokens: usize,
        output_tokens: usize,
    },
    /// The agent encountered an error.
    AgentError(String),
    /// The agent invoked a tool.
    Tool {
        tool: String,
        target: String,
        progress: u8,
    },
    /// A tree-sitter parse completed.
    ParseComplete {
        language: String,
        file: String,
    },
    /// An LSP server changed connection state.
    LSPUpdate {
        language: String,
        connected: bool,
    },
}

/// Spawn a background thread that polls crossterm for terminal input and
/// emits `Tick` events at a fixed cadence. Everything is funneled into the
/// provided tokio channel so the async main loop can consume it uniformly.
///
/// The loop is deliberately panic-proof: a transient `poll`/`read` error (e.g.
/// an unparseable escape sequence right after enabling raw mode) never injects
/// a fake key — it just backs off and retries. Previously a read error fell
/// back to an `Esc`, which the main loop treated as "quit", killing the TUI.
pub fn spawn_input_loop(tick_rate_ms: u64, tx: UnboundedSender<Event>) {
    thread::spawn(move || {
        let tick_rate = Duration::from_millis(tick_rate_ms);
        let mut last_tick = std::time::Instant::now();

        loop {
            let timeout = tick_rate
                .checked_sub(last_tick.elapsed())
                .unwrap_or(Duration::ZERO);

            match event::poll(timeout) {
                Ok(true) => match event::read() {
                    Ok(CrosstermEvent::Key(key)) => {
                        if tx.send(Event::Key(key)).is_err() {
                            break; // receiver gone — main loop exited
                        }
                    }
                    Ok(CrosstermEvent::Paste(text)) => {
                        if tx.send(Event::Paste(text)).is_err() {
                            break;
                        }
                    }
                    Ok(CrosstermEvent::Mouse(m)) => {
                        if tx.send(Event::Mouse(m)).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {
                        // Resize / focus etc.: nothing to forward.
                    }
                    Err(_) => {
                        // Transient read error. Do NOT inject a key — back off
                        // briefly and continue so a flaky sequence can't quit
                        // the app.
                        thread::sleep(Duration::from_millis(16));
                    }
                },
                Ok(false) => {}
                Err(_) => thread::sleep(Duration::from_millis(16)),
            }

            if last_tick.elapsed() >= tick_rate {
                if tx.send(Event::Tick).is_err() {
                    break;
                }
                last_tick = std::time::Instant::now();
            }
        }
    });
}
