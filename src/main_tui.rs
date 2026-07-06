//! TUI-enabled main entry point for myrusty.
//!
//! Runs an async event loop that merges terminal input with streamed agent
//! updates, rendering the full dashboard on every event.

mod tools;
mod tui;

use std::io;
use std::time::Duration;

use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use tokio::sync::mpsc;

use tui::app::{AgentState, Message};
use tui::event::{spawn_input_loop, Event};
use tui::ui::render_ui;
use tui::App;

const MAX_TURNS: usize = 100;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Optional: fall back to offline preview when no credentials are set.
    let agent = tui::agent::build_agent();
    if agent.is_none() {
        eprintln!(
            "Warning: ANTHROPIC_API_KEY not set. Running in offline preview mode \
             (the agent will echo input instead of calling the model)."
        );
    }
    let history = tui::agent::History::default();
    let agent_state = agent.map(|a| (a, history.clone()));

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new();

    // Event channel: terminal input + agent streaming updates all flow here.
    let (tx, mut rx) = mpsc::unbounded_channel::<Event>();
    spawn_input_loop(100, tx.clone());

    // Main render/handle loop.
    loop {
        terminal.draw(|f| render_ui(f, &mut app))?;

        let Some(event) = rx.recv().await else { break };

        match event {
            Event::Key(key)
                if key.kind != crossterm::event::KeyEventKind::Press =>
            {
                // Ignore key Release/Repeat events. Terminals using the kitty
                // keyboard protocol send these, and treating them as presses
                // caused spurious quits (e.g. a 'q' release quitting the app).
            }
            Event::Key(key) => {
                use crossterm::event::KeyCode;
                let ctrl = key
                    .modifiers
                    .contains(crossterm::event::KeyModifiers::CONTROL);
                match key.code {
                    // Quit via combo keys only so plain letters (e.g. 'q') can be
                    // typed into the input box. Esc is also NOT a quit key — IME
                    // commits and stray escape sequences would otherwise kill the app.
                    KeyCode::Char('c') if ctrl => break,
                    KeyCode::Char('d') if ctrl => break,

                    // ---- Conversation scrolling (agreed scheme) ----
                    // ---- Conversation scrolling ----
                    // Arrow keys scroll the AI output (the intuitive default),
                    // PageUp/PageDown move a full page, Ctrl+Home/End jump.
                    KeyCode::Up => app.scroll_up(1),
                    KeyCode::Down => app.scroll_down(1),
                    KeyCode::PageUp => {
                        app.scroll_up(app.convo_height.max(1));
                    }
                    KeyCode::PageDown => {
                        app.scroll_down(app.convo_height.max(1));
                    }
                    KeyCode::Home if ctrl => app.scroll_to_top(),
                    KeyCode::End if ctrl => app.scroll_to_bottom(),

                    // Input history (readline-style, so arrows stay free for
                    // scrolling the conversation).
                    KeyCode::Char('p') if ctrl => app.history_prev(),
                    KeyCode::Char('n') if ctrl => app.history_next(),

                    // Submit input
                    KeyCode::Enter => {
                        if !app.input.is_empty()
                            && !matches!(
                                app.agent_state,
                                AgentState::Streaming
                                    | AgentState::Thinking
                                    | AgentState::UsingTool { .. }
                            )
                        {
                            let input = app.submit_input();
                            app.add_message(Message::user(input.clone()));
                            app.start_thinking();
                            app.follow_bottom();

                            match &agent_state {
                                Some((agent, history)) => {
                                    let agent = agent.clone();
                                    let history = history.clone();
                                    let tx = tx.clone();
                                    tokio::spawn(async move {
                                        tui::agent::run_prompt(
                                            agent, input, history, tx, MAX_TURNS,
                                        )
                                        .await;
                                    });
                                }
                                None => {
                                    // Offline preview: echo back the input.
                                    app.add_message(Message::agent_response(format!(
                                        "(offline) echo: {}",
                                        input
                                    )));
                                    app.set_agent_state(AgentState::Idle);
                                }
                            }
                        }
                    }

                    KeyCode::Char(c) => app.handle_char(c),
                    KeyCode::Backspace => app.handle_backspace(),
                    KeyCode::Delete => app.handle_delete(),
                    KeyCode::Left => app.move_cursor_left(),
                    KeyCode::Right => app.move_cursor_right(),
                    KeyCode::Home => app.move_cursor_home(),
                    KeyCode::End => app.move_cursor_end(),
                    KeyCode::F(1) => app.show_help = !app.show_help,
                    _ => {}
                }
            }

            Event::Tick => app.tick(),

            Event::Mouse(mouse) => {
                // Scroll-wheel support. Each notch moves a few lines; clicks
                // and drags are ignored so they don't disrupt reading.
                use crossterm::event::MouseEventKind;
                match mouse.kind {
                    MouseEventKind::ScrollUp => app.scroll_up(3),
                    MouseEventKind::ScrollDown => app.scroll_down(3),
                    _ => {}
                }
            }

            Event::Paste(text) => {
                // Insert pasted (or IME-committed) text at the cursor.
                for c in text.chars() {
                    app.handle_char(c);
                }
            }

            Event::AgentTextChunk(chunk) => app.append_stream_chunk(&chunk),

            Event::AgentDone {
                response,
                input_tokens,
                output_tokens,
            } => {
                // Replace the in-progress stream with the final response.
                app.streaming_response = response.clone();
                let _ = app.finalize_response();
                app.update_tokens(input_tokens, output_tokens);
            }

            Event::AgentError(msg) => {
                app.reset_stream();
                app.add_message(Message::error(format!("Agent error: {msg}")));
                app.set_agent_state(AgentState::Idle);
            }

            Event::Tool {
                tool,
                target,
                ..
            } => {
                // Transient tool-calling status (rendered live by the
                // conversation view); no permanent chat message.
                app.on_tool_start(tool, target);
            }

            Event::ParseComplete { language, file } => {
                app.on_parse_complete(&language, &file);
            }

            Event::LSPUpdate {
                language,
                connected,
            } => {
                if connected {
                    app.on_lsp_connect(&language);
                } else {
                    app.on_lsp_disconnect(&language);
                }
            }
        }

        if app.should_quit {
            break;
        }

        // Yield occasionally to keep the loop responsive under heavy streaming.
        tokio::time::sleep(Duration::from_millis(1)).await;
    }

    // Restore terminal
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    Ok(())
}
