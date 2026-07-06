//! UI rendering for the TUI.
//!
//! The interface is intentionally minimal — a Claude-style layout with a single
//! conversation area and an input box at the bottom.

use chrono::Local;
use ratatui::{
    layout::{Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use super::app::{App, MessageType};

// ============================================================================
// Color Scheme
// ============================================================================

pub struct Theme {
    pub border: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub info: Color,
    pub agent_action: Color,
    pub tool_result: Color,
    pub user_input: Color,
    pub timestamp: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            border: Color::Rgb(0, 136, 170),
            success: Color::Rgb(0, 170, 0),
            warning: Color::Rgb(170, 170, 0),
            error: Color::Rgb(170, 0, 0),
            info: Color::Rgb(0, 0, 170),
            agent_action: Color::Rgb(136, 0, 170),
            tool_result: Color::Rgb(0, 170, 170),
            user_input: Color::Rgb(255, 255, 255),
            timestamp: Color::Rgb(136, 136, 136),
        }
    }
}

// ============================================================================
// Main UI Render Function
// ============================================================================

pub fn render_ui(f: &mut Frame, app: &mut App) {
    let theme = Theme::dark();
    let size = f.size();

    // Borderless terminal layout with horizontal-rule separators:
    //   ────────────────  (top)
    //   conversation
    //   ────────────────  (above input)
    //   input
    //   ────────────────  (below input)
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // top separator
            Constraint::Min(3),    // conversation
            Constraint::Length(1), // separator above input
            Constraint::Length(4), // input
            Constraint::Length(1), // separator below input
        ]
        .as_slice())
        .split(size);

    render_separator(f, chunks[0]);
    render_conversation(f, chunks[1], app, &theme);
    render_separator(f, chunks[2]);
    render_input(f, chunks[3], app, &theme);
    render_separator(f, chunks[4]);
}

/// Render a full-width horizontal rule using box-drawing characters.
fn render_separator(f: &mut Frame, area: Rect) {
    let line: String = "─".repeat(area.width as usize);
    let p = Paragraph::new(line).style(Style::default().fg(Color::DarkGray));
    f.render_widget(p, area);
}

// ============================================================================
// Conversation Panel
// ============================================================================

fn color_for(mt: &MessageType, theme: &Theme) -> Color {
    match mt {
        MessageType::User => theme.user_input,
        MessageType::AgentAction => theme.agent_action,
        MessageType::ToolResult => theme.tool_result,
        MessageType::AgentResponse => Color::White,
        MessageType::Warning => theme.warning,
        MessageType::Error => theme.error,
        MessageType::Info => theme.info,
    }
}

/// Prepend a timestamp/icon span to the first line and an indent span to each
/// continuation line of a block (paragraph or markdown block).
fn prepend_prefix(
    body: Vec<Line<'static>>,
    first: Span<'static>,
    cont: Span<'static>,
) -> Vec<Line<'static>> {
    body.into_iter()
        .enumerate()
        .map(|(i, line)| {
            let p = if i == 0 { first.clone() } else { cont.clone() };
            let Line { spans, .. } = line;
            let mut new_spans = vec![p];
            new_spans.extend(spans);
            Line::from(new_spans)
        })
        .collect()
}

fn render_conversation(f: &mut Frame, area: Rect, app: &mut App, theme: &Theme) {
    // Inset horizontally so text stays 1 char off the edges while the
    // separators above/below span the full width.
    let area = area.inner(Margin::new(1, 0));
    // Borderless: text fills the whole area, so the full width/height is usable.
    let inner_width = area.width as usize;
    let prefix_len = 10usize;
    let prefix = " ".repeat(prefix_len);

    let md_theme = super::markdown::MdTheme::dark();
    let mut lines: Vec<Line> = Vec::new();

    for msg in &app.messages {
        let timestamp = msg.timestamp.format("%H:%M:%S").to_string();
        let icon = msg.message_type.icon();
        let ts_span = Span::styled(format!("{timestamp} {icon} "), Style::default().fg(theme.timestamp));
        let cont_span = Span::from(prefix.clone());

        let wrap_w = inner_width.saturating_sub(prefix_len).max(10);

        // Render agent responses as markdown; everything else stays plain.
        let rendered: Vec<Line> = if msg.message_type == MessageType::AgentResponse {
            super::markdown::render(&msg.content, wrap_w, &md_theme)
        } else {
            wrap_text(&msg.content, wrap_w)
                .into_iter()
                .map(|s| {
                    Line::from(Span::styled(s, Style::default().fg(color_for(&msg.message_type, theme))))
                })
                .collect()
        };

        let with_prefix = prepend_prefix(rendered, ts_span, cont_span);
        lines.extend(with_prefix);
        lines.push(Line::from(""));
    }

    // Append the in-progress streaming response (if any) at the bottom.
    if !app.streaming_response.is_empty() {
        let timestamp = Local::now().format("%H:%M:%S").to_string();
        let icon = MessageType::AgentResponse.icon();
        let ts_span = Span::styled(format!("{timestamp} {icon} "), Style::default().fg(theme.timestamp));
        let cont_span = Span::from(prefix.clone());
        let wrap_w = inner_width.saturating_sub(prefix_len).max(10);

        let rendered = super::markdown::render(&app.streaming_response, wrap_w, &md_theme);
        let with_prefix = prepend_prefix(rendered, ts_span, cont_span);
        lines.extend(with_prefix);
    }

    // Live status line for the current agent activity. This is transient — it
    // appears as the last line while the agent is thinking or invoking a tool,
    // and is pushed out once the (streamed) answer text takes its place.
    if app.show_tool_status {
        if let Some((tool, target)) = &app.current_tool {
            let preview: String = target.chars().take(60).collect();
            lines.push(Line::from(vec![
                Span::styled("🔧 ", Style::default().fg(theme.tool_result)),
                Span::styled(tool.clone(), Style::default().fg(theme.tool_result)),
                Span::styled(
                    if target.is_empty() {
                        String::new()
                    } else {
                        format!("({preview})")
                    },
                    Style::default().fg(theme.timestamp),
                ),
            ]));
        }
    } else if app.streaming_response.is_empty()
        && matches!(app.agent_state, super::app::AgentState::Thinking)
    {
        lines.push(Line::from(Span::styled(
            "🤖 thinking...",
            Style::default().fg(theme.timestamp),
        )));
    }

    // Resolve the scroll offset from the app state. The renderer knows the true
    // wrapped line count and viewport height, so it supplies `max_scroll`.
    let visible_height = area.height as usize;
    let max_scroll = lines.len().saturating_sub(visible_height);
    app.convo_height = visible_height;
    app.convo_max_scroll = max_scroll;
    let scroll = app.effective_scroll(max_scroll);

    let convo = Paragraph::new(lines)
        .style(Style::default().fg(Color::White))
        .scroll((scroll as u16, 0));

    f.render_widget(convo, area);
}

/// Naive word-wrapper: splits `text` into lines no longer than `width` chars,
/// breaking at spaces when possible. Pure-char based (no unicode-width
/// bookkeeping) which is fine for a dev-focused chat view.
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in raw_line.split_whitespace() {
            if current.is_empty() {
                current = word.to_string();
            } else if current.chars().count() + 1 + word.chars().count() <= width {
                current.push(' ');
                current.push_str(word);
            } else {
                out.push(std::mem::take(&mut current));
                current = word.to_string();
            }
        }
        out.push(current);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

// ============================================================================
// Input Panel
// ============================================================================

fn render_input(f: &mut Frame, area: Rect, app: &App, _theme: &Theme) {
    // Inset horizontally to match the conversation text column.
    let area = area.inner(Margin::new(1, 0));
    // Borderless, no prompt arrow — just the raw input text. Wrapping lets long
    // prompts span the taller input region instead of being clipped.
    let input = Paragraph::new(app.input.as_str())
        .style(Style::default().fg(Color::White))
        .wrap(Wrap { trim: false });

    f.render_widget(input, area);

    // Place the cursor on the correct wrapped line/column.
    let inner_width = area.width.max(1) as usize;
    let row = (app.input_cursor / inner_width) as u16;
    let col = (app.input_cursor % inner_width) as u16;
    f.set_cursor(area.x + col, area.y + row);
}
