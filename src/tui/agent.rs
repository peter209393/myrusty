//! Agent integration for the TUI.
//!
//! Builds the rig agent (Anthropic + filesystem/AST tools) and runs a single
//! multi-turn prompt to completion, streaming events back to the UI through a
//! tokio channel.

use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use rig_core::{
    agent::{Agent, MultiTurnStreamItem, Text},
    client::CompletionClient,
    completion::{CompletionModel, Message},
    providers::anthropic,
    streaming::{StreamedAssistantContent, StreamingPrompt},
    wasm_compat::WasmCompatSend,
};
use tokio::sync::mpsc::UnboundedSender;

use super::event::Event;
use crate::tools::{
    EditFile, ExtractContext, GetDiagnostics, GetSymbols, Grep, ListDir, ParseFile, ReadFile,
    SmartEdit, WriteFile,
};

/// Shared conversation history across turns.
pub type History = Arc<Mutex<Vec<Message>>>;

/// Build and configure the Anthropic-backed coding agent.
///
/// Returns `None` (instead of panicking) when credentials are missing so the
/// TUI can still run in an offline "preview" mode.
pub fn build_agent() -> Option<Agent<anthropic::completion::CompletionModel>> {
    let api_key = std::env::var("ANTHROPIC_API_KEY").ok()?;
    let base_url = std::env::var("ANTHROPIC_BASE_URL")
        .unwrap_or_else(|_| "https://claude.jeczg888.uk".to_string());

    let client = anthropic::Client::builder()
        .base_url(&base_url)
        .api_key(&api_key)
        .build()
        .ok()?;

    Some(
        client
            .agent(anthropic::completion::CLAUDE_OPUS_4_8)
            .preamble(
                "You are a coding assistant operating inside a project directory. \
                 Use the tools (list_dir, read_file, grep) to inspect the project \
                 before answering questions about it. Use edit_file for small, \
                 targeted changes to existing files; use write_file only to create \
                 new files or replace an entire file's contents. \
                 For smart code analysis, use parse_file to understand code structure, \
                 get_symbols to list functions/classes, extract_context to save tokens \
                 by focusing on relevant code sections, and smart_edit for precise \
                 symbol-targeted edits.",
            )
            .tool(ListDir)
            .tool(ReadFile)
            .tool(Grep)
            .tool(WriteFile)
            .tool(EditFile)
            .tool(ParseFile)
            .tool(GetSymbols)
            .tool(ExtractContext)
            .tool(SmartEdit)
            .tool(GetDiagnostics)
            .build(),
    )
}

/// Run one prompt against the agent, streaming updates through `tx`.
///
/// - Text deltas become `Event::AgentTextChunk`.
/// - Tool invocations become `Event::ToolEvent`.
/// - The final response becomes `Event::AgentDone` (carrying token usage).
/// - Errors become `Event::AgentError`.
///
/// Conversation history is kept in the shared `History` so subsequent prompts
/// retain context.
pub async fn run_prompt<M>(
    agent: Agent<M>,
    prompt: String,
    history: History,
    tx: UnboundedSender<Event>,
    max_turns: usize,
) where
    M: CompletionModel + WasmCompatSend + 'static,
{
    let history_snapshot = history.lock().map(|h| h.clone()).unwrap_or_default();

    let mut response_stream = agent
        .stream_prompt(prompt.as_str())
        .with_history(history_snapshot)
        .multi_turn(max_turns)
        .await;

    let mut acc = String::new();
    let mut new_history: Option<Vec<Message>> = None;
    let mut input_tokens = 0usize;
    let mut output_tokens = 0usize;

    while let Some(chunk) = response_stream.next().await {
        match chunk {
            Ok(MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(
                Text { text, .. },
            ))) => {
                acc.push_str(&text);
                let _ = tx.send(Event::AgentTextChunk(text));
            }
            Ok(MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::ToolCall {
                tool_call, ..
            })) => {
                let _ = tx.send(Event::Tool {
                    tool: tool_call.function.name,
                    target: tool_call.function.arguments.to_string(),
                    progress: 50,
                });
            }
            Ok(MultiTurnStreamItem::FinalResponse(final_response)) => {
                let usage = final_response.usage();
                input_tokens = usage.input_tokens as usize;
                output_tokens = usage.output_tokens as usize;
                new_history = final_response.history().map(|h| h.to_vec());
            }
            Err(e) => {
                let _ = tx.send(Event::AgentError(e.to_string()));
                return;
            }
            _ => continue,
        }
    }

    // Persist conversation state for the next turn.
    if let Ok(mut guard) = history.lock() {
        match new_history {
            Some(h) => guard.extend(h),
            None => {
                guard.push(Message::user(prompt));
                guard.push(Message::assistant(acc.as_str()));
            }
        }
    }

    let _ = tx.send(Event::AgentDone {
        response: acc,
        input_tokens,
        output_tokens,
    });
}
