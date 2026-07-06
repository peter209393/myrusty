mod tools;
use futures_util::StreamExt;
use rig_core::{
    agent::{MultiTurnStreamItem, Text},
    client::CompletionClient,
    completion::Message,
    providers::anthropic,
    streaming::{StreamedAssistantContent, StreamingPrompt},
};
use std::io::Write;

use tools::{
    EditFile, ExtractContext, GetDiagnostics, GetSymbols, Grep, ListDir, ParseFile, ReadFile,
    SmartEdit, WriteFile,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Read the API key from the environment instead of hardcoding it.
    let api_key = std::env::var("ANTHROPIC_API_KEY").unwrap_or_else(|_| {
        eprintln!("Warning: ANTHROPIC_API_KEY not set.");
        eprintln!("Please set it with: export ANTHROPIC_API_KEY='your-key-here'");
        eprintln!("Or run the TUI version for offline preview mode: cargo run --bin myrusty-tui");
        std::process::exit(1);
    });

    let base_url = std::env::var("ANTHROPIC_BASE_URL").unwrap_or_else(|_| {
        eprintln!("Warning: ANTHROPIC_BASE_URL not set.");
        eprintln!("Please set it with: export ANTHROPIC_BASE_URL='https://api.anthropic.com'");
        std::process::exit(1);
    });

    let anthropic_client = anthropic::Client::builder()
        .base_url(&base_url)
        .api_key(&api_key)
        .build()?;

    let agent = anthropic_client
        .agent(anthropic::completion::CLAUDE_OPUS_4_8)
        .preamble(
            "You are a coding assistant operating inside a project directory. \
             Use the tools (list_dir, read_file, grep) to inspect the project \
             before answering questions about it. Use edit_file for small, \
             targeted changes to existing files; use write_file only to create \
             new files or replace an entire file's contents. \
             \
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
        .build();

    // Conversation history for multi-turn chat.
    let mut history: Vec<Message> = Vec::new();

    loop {
        print!("> ");
        std::io::stdout().flush()?;

        let mut input = String::new();
        if std::io::stdin().read_line(&mut input)? == 0 {
            break; // EOF (Ctrl-D)
        }
        let prompt = input.trim().to_string();
        if prompt.is_empty() {
            continue;
        }

        let mut response_stream = agent
            .stream_prompt(prompt.as_str())
            .with_history(history.clone())
            .multi_turn(100)
            .await;

        let mut acc = String::new();
        let mut new_history: Option<Vec<Message>> = None;

        while let Some(chunk) = response_stream.next().await {
            match chunk {
                Ok(MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(
                    Text { text, .. },
                ))) => {
                    print!("{text}");
                    std::io::stdout().flush()?;
                    acc.push_str(&text);
                }
                Ok(MultiTurnStreamItem::FinalResponse(final_response)) => {
                    new_history = final_response.history().map(|h| h.to_vec());
                }
                Err(e) => {
                    eprintln!("\n[error] {e}");
                    break;
                }
                _ => continue,
            }
        }
        println!();

        // Persist conversation state for the next turn.
        match new_history {
            Some(h) => history.extend(h),
            None => {
                history.push(Message::user(prompt));
                history.push(Message::assistant(acc.as_str()));
            }
        }
    }

    Ok(())
}
