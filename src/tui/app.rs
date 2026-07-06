//! Main application state and logic

use chrono::{DateTime, Local};

// ============================================================================
// Agent State
// ============================================================================

#[derive(Clone, Debug, PartialEq)]
pub enum AgentState {
    Idle,
    Thinking,
    UsingTool { tool_name: String, target: String, progress: u8 },
    Streaming,
    Error(String),
    Complete,
}

impl AgentState {
    pub fn icon(&self) -> &str {
        match self {
            AgentState::Idle => "💤",
            AgentState::Thinking => "🧠",
            AgentState::UsingTool { .. } => "🔧",
            AgentState::Streaming => "✍️",
            AgentState::Error(_) => "❌",
            AgentState::Complete => "✅",
        }
    }

    pub fn description(&self) -> String {
        match self {
            AgentState::Idle => "Agent idle. Waiting for input...".to_string(),
            AgentState::Thinking => "Agent is thinking...".to_string(),
            AgentState::UsingTool { tool_name, target, .. } => {
                format!("Using {} on {}", tool_name, target)
            }
            AgentState::Streaming => "Agent is streaming response...".to_string(),
            AgentState::Error(msg) => format!("Error: {}", msg),
            AgentState::Complete => "Action completed.".to_string(),
        }
    }
}

// ============================================================================
// Message Types
// ============================================================================

#[derive(Clone, Debug, PartialEq)]
pub enum MessageType {
    User,
    AgentAction,
    ToolResult,
    AgentResponse,
    Warning,
    Error,
    Info,
}

impl MessageType {
    pub fn icon(&self) -> &str {
        match self {
            MessageType::User => ">",
            MessageType::AgentAction => "🤖",
            MessageType::ToolResult => "✅",
            MessageType::AgentResponse => "📝",
            MessageType::Warning => "⚠️",
            MessageType::Error => "❌",
            MessageType::Info => "ℹ️",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Message {
    pub timestamp: DateTime<Local>,
    pub message_type: MessageType,
    pub content: String,
}

impl Message {
    pub fn new(message_type: MessageType, content: String) -> Self {
        Self {
            timestamp: Local::now(),
            message_type,
            content,
        }
    }

    pub fn user(content: String) -> Self {
        Self::new(MessageType::User, content)
    }

    pub fn info(content: String) -> Self {
        Self::new(MessageType::Info, content)
    }

    pub fn agent_response(content: String) -> Self {
        Self::new(MessageType::AgentResponse, content)
    }

    pub fn agent_action(content: String) -> Self {
        Self::new(MessageType::AgentAction, content)
    }

    pub fn tool_result(content: String) -> Self {
        Self::new(MessageType::ToolResult, content)
    }

    pub fn error(content: String) -> Self {
        Self::new(MessageType::Error, content)
    }
}

// ============================================================================
// Token Statistics
// ============================================================================

#[derive(Clone, Default)]
pub struct TokenStats {
    pub input_tokens: usize,
    pub output_tokens: usize,
    pub message_count: usize,
}

impl TokenStats {
    pub fn total(&self) -> usize {
        self.input_tokens + self.output_tokens
    }

    pub fn total_cost(&self) -> f64 {
        // Claude Opus: $3/1M input, $15/1M output
        let input_cost = (self.input_tokens as f64) * 0.000003;
        let output_cost = (self.output_tokens as f64) * 0.000015;
        input_cost + output_cost
    }
}

// ============================================================================
// Tree-sitter Status
// ============================================================================

#[derive(Clone, Debug, PartialEq, Default)]
pub enum ParserStatus {
    #[default]
    Idle,
    Ready,
    Parsing,
    Error(String),
}

impl ParserStatus {
    pub fn icon(&self) -> &str {
        match self {
            ParserStatus::Idle => "⚪",
            ParserStatus::Ready => "🟢",
            ParserStatus::Parsing => "🟡",
            ParserStatus::Error(_) => "🔴",
        }
    }
}

#[derive(Clone, Default)]
pub struct TreeSitterStatus {
    pub status: ParserStatus,
    pub active_language: String,
    pub active_file: Option<String>,
    pub node_counts: Vec<(String, usize)>,
    pub cache_hits: usize,
    pub cache_size: usize,
}

// ============================================================================
// LSP Status
// ============================================================================

#[derive(Clone, Debug, PartialEq)]
pub enum LSPState {
    Disconnected,
    Connecting,
    Connected,
    Error(String),
}

impl LSPState {
    pub fn icon(&self) -> &str {
        match self {
            LSPState::Disconnected => "🔴",
            LSPState::Connecting => "🟡",
            LSPState::Connected => "🟢",
            LSPState::Error(_) => "❌",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LSPServer {
    pub name: String,
    pub state: LSPState,
    pub url: String,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
}

#[derive(Clone, Default)]
pub struct LSPStatus {
    pub servers: Vec<LSPServer>,
}

impl LSPStatus {
    pub fn total_diagnostics(&self) -> (usize, usize, usize) {
        self.servers.iter().fold(
            (0, 0, 0),
            |(e, w, i), s| (e + s.error_count, w + s.warning_count, i + s.info_count),
        )
    }
}

// ============================================================================
// Main Application State
// ============================================================================

pub struct App {
    // Agent state
    pub agent_state: AgentState,
    pub messages: Vec<Message>,
    /// Assistant text accumulated during the current streaming turn.
    pub streaming_response: String,
    /// The tool the agent is currently invoking, if any: `(name, target)`.
    pub current_tool: Option<(String, String)>,
    /// When true, the renderer shows a live "🔧 tool(...)" status line.
    /// Cleared once text starts streaming again so the status is transient.
    pub show_tool_status: bool,

    // Input
    pub input: String,
    pub input_cursor: usize,
    pub input_history: Vec<String>,
    pub history_index: Option<usize>,

    // Statistics
    pub token_stats: TokenStats,
    pub files_read: usize,
    pub edits_made: usize,
    pub uptime_seconds: usize,

    // Tree-sitter
    pub treesitter_status: TreeSitterStatus,

    // LSP
    pub lsp_status: LSPStatus,

    // UI state
    pub show_help: bool,
    pub should_quit: bool,

    // Conversation scroll state. `follow_end` keeps the view pinned to the
    // newest content; once the user scrolls up we switch to a manual offset.
    pub follow_end: bool,
    pub scroll_offset: usize,
    /// Visible height of the conversation area (written by the renderer, read
    /// by PageUp/PageDown to scroll exactly one page).
    pub convo_height: usize,
    /// True max scroll offset (written by the renderer each frame).
    pub convo_max_scroll: usize,
}

impl App {
    pub fn new() -> Self {
        Self {
            agent_state: AgentState::Idle,
            messages: Vec::new(),
            streaming_response: String::new(),
            current_tool: None,
            show_tool_status: false,
            input: String::new(),
            input_cursor: 0,
            input_history: Vec::new(),
            history_index: None,
            token_stats: TokenStats::default(),
            files_read: 0,
            edits_made: 0,
            uptime_seconds: 0,
            treesitter_status: TreeSitterStatus::default(),
            lsp_status: LSPStatus::default(),
            show_help: false,
            should_quit: false,
            follow_end: true,
            scroll_offset: 0,
            convo_height: 0,
            convo_max_scroll: 0,
        }
    }

    pub fn add_message(&mut self, message: Message) {
        self.messages.push(message);
    }

    pub fn set_agent_state(&mut self, state: AgentState) {
        self.agent_state = state;
    }

    /// Begin a new turn: clear any prior transient state and mark the agent
    /// as thinking until the first token or tool call arrives.
    pub fn start_thinking(&mut self) {
        self.streaming_response.clear();
        self.current_tool = None;
        self.show_tool_status = false;
        self.agent_state = AgentState::Thinking;
    }

    /// Record a tool invocation. Shows a transient "🔧 tool(...)" status line
    /// that is replaced once the assistant starts streaming text again.
    pub fn on_tool_start(&mut self, tool: String, target: String) {
        self.agent_state = AgentState::UsingTool {
            tool_name: tool.clone(),
            target: target.clone(),
            progress: 0,
        };
        self.current_tool = Some((tool, target));
        self.show_tool_status = true;
    }

    pub fn set_tool_progress(&mut self, progress: u8) {
        if let AgentState::UsingTool { progress: p, .. } = &mut self.agent_state {
            *p = progress;
        }
    }

    /// Append a streamed text delta to the in-progress response. Receiving text
    /// means the tool status is no longer the freshest activity, so hide it.
    pub fn append_stream_chunk(&mut self, chunk: &str) {
        self.agent_state = AgentState::Streaming;
        self.show_tool_status = false;
        self.streaming_response.push_str(chunk);
    }

    /// Commit the accumulated streaming text as a conversation message.
    pub fn finalize_response(&mut self) -> String {
        let response = std::mem::take(&mut self.streaming_response);
        if !response.is_empty() {
            self.messages.push(Message::agent_response(response.clone()));
        }
        self.current_tool = None;
        self.show_tool_status = false;
        self.agent_state = AgentState::Idle;
        response
    }

    /// Drop the current streaming turn (e.g. on error).
    pub fn reset_stream(&mut self) {
        self.streaming_response.clear();
        self.current_tool = None;
        self.show_tool_status = false;
        self.agent_state = AgentState::Idle;
    }

    // ------------------------------------------------------------------
    // Conversation scrolling
    // ------------------------------------------------------------------

    /// Scroll up `n` lines. Leaves "follow end" mode so the view stays put
    /// even as new content streams in. When transitioning out of follow mode,
    /// we first seed the offset from the true bottom — otherwise the stale
    /// offset (0) would jump the view to the very top instead of one page up.
    pub fn scroll_up(&mut self, n: usize) {
        if self.follow_end {
            self.scroll_offset = self.convo_max_scroll;
            self.follow_end = false;
        }
        self.scroll_offset = self.scroll_offset.saturating_sub(n);
    }

    /// Scroll down `n` lines. If this reaches (or passes) the bottom, re-enter
    /// "follow end" mode so the view sticks to the newest content. If already
    /// following the end, this is a no-op (we're at the bottom).
    pub fn scroll_down(&mut self, n: usize) {
        if self.follow_end {
            return;
        }
        let max_scroll = self.convo_max_scroll;
        let new_offset = self.scroll_offset.saturating_add(n).min(max_scroll);
        if new_offset >= max_scroll {
            self.follow_end = true;
            self.scroll_offset = 0;
        } else {
            self.scroll_offset = new_offset;
        }
    }

    pub fn scroll_to_top(&mut self) {
        self.follow_end = false;
        self.scroll_offset = 0;
    }

    pub fn scroll_to_bottom(&mut self) {
        self.follow_end = true;
    }

    /// Re-pin to the bottom (e.g. when the user submits a new message).
    pub fn follow_bottom(&mut self) {
        self.follow_end = true;
    }

    /// Effective scroll offset for the renderer to use. `true_max` is the
    /// renderer's exact max (it knows the wrapped line count and viewport).
    pub fn effective_scroll(&self, true_max: usize) -> usize {
        if self.follow_end {
            true_max
        } else {
            self.scroll_offset.min(true_max)
        }
    }

    pub fn update_tokens(&mut self, input: usize, output: usize) {
        self.token_stats.input_tokens += input;
        self.token_stats.output_tokens += output;
        self.token_stats.message_count += 1;
    }

    pub fn tick(&mut self) {
        self.uptime_seconds += 1;
    }

    pub fn uptime_human(&self) -> String {
        let secs = self.uptime_seconds;
        let hours = secs / 3600;
        let mins = (secs % 3600) / 60;
        let secs = secs % 60;
        format!("{:02}:{:02}:{:02}", hours, mins, secs)
    }

    pub fn quit(&mut self) {
        self.should_quit = true;
    }

    // ------------------------------------------------------------------
    // Input editing
    // ------------------------------------------------------------------

    /// Take the current input as a submitted message: push it onto the
    /// history, clear the buffer, and return the submitted text.
    pub fn submit_input(&mut self) -> String {
        let submitted = std::mem::take(&mut self.input);
        self.input_cursor = 0;
        self.history_index = None;
        if !submitted.is_empty() {
            self.input_history.push(submitted.clone());
        }
        submitted
    }

    pub fn handle_char(&mut self, c: char) {
        self.input.insert(self.input_cursor, c);
        self.input_cursor += c.len_utf8();
    }

    pub fn handle_backspace(&mut self) {
        if self.input_cursor > 0 {
            // Find the previous char boundary.
            let mut idx = self.input_cursor - 1;
            while idx > 0 && !self.input.is_char_boundary(idx) {
                idx -= 1;
            }
            self.input.remove(idx);
            self.input_cursor = idx;
        }
    }

    pub fn handle_delete(&mut self) {
        if self.input_cursor < self.input.len() {
            self.input.remove(self.input_cursor);
        }
    }

    pub fn move_cursor_left(&mut self) {
        if self.input_cursor > 0 {
            let mut idx = self.input_cursor - 1;
            while idx > 0 && !self.input.is_char_boundary(idx) {
                idx -= 1;
            }
            self.input_cursor = idx;
        }
    }

    pub fn move_cursor_right(&mut self) {
        let len = self.input.len();
        if self.input_cursor < len {
            let mut idx = self.input_cursor + 1;
            while idx < len && !self.input.is_char_boundary(idx) {
                idx += 1;
            }
            self.input_cursor = idx;
        }
    }

    pub fn move_cursor_home(&mut self) {
        self.input_cursor = 0;
    }

    pub fn move_cursor_end(&mut self) {
        self.input_cursor = self.input.len();
    }

    // ------------------------------------------------------------------
    // Input history navigation
    // ------------------------------------------------------------------

    pub fn history_prev(&mut self) {
        if self.input_history.is_empty() {
            return;
        }
        let new_index = match self.history_index {
            None => self.input_history.len() - 1,
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_index = Some(new_index);
        self.input = self.input_history[new_index].clone();
        self.move_cursor_end();
    }

    pub fn history_next(&mut self) {
        match self.history_index {
            None => {}
            Some(i) => {
                if i + 1 >= self.input_history.len() {
                    self.history_index = None;
                    self.input.clear();
                } else {
                    self.history_index = Some(i + 1);
                    self.input = self.input_history[i + 1].clone();
                }
                self.move_cursor_end();
            }
        }
    }

    // ------------------------------------------------------------------
    // Tool / LSP event hooks (used by the event loop)
    // ------------------------------------------------------------------

    pub fn on_lsp_connect(&mut self, language: &str) {
        if let Some(server) = self
            .lsp_status
            .servers
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(language))
        {
            server.state = LSPState::Connected;
        } else {
            self.lsp_status.servers.push(LSPServer {
                name: language.to_string(),
                state: LSPState::Connected,
                url: String::new(),
                error_count: 0,
                warning_count: 0,
                info_count: 0,
            });
        }
    }

    pub fn on_lsp_disconnect(&mut self, language: &str) {
        if let Some(server) = self
            .lsp_status
            .servers
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(language))
        {
            server.state = LSPState::Disconnected;
        }
    }

    pub fn on_parse_complete(&mut self, language: &str, file: &str) {
        self.treesitter_status.status = ParserStatus::Ready;
        self.treesitter_status.active_language = language.to_string();
        self.treesitter_status.active_file = Some(file.to_string());
    }
}

impl Message {
    pub fn warning(content: String) -> Self {
        Self::new(MessageType::Warning, content)
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
