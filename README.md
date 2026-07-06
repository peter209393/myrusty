# myrusty

An AI-powered coding assistant CLI tool built with Rust and the `rig` framework.

## Overview

**myrusty** is an interactive command-line assistant that can inspect, search, and modify files within your project directory. It connects to Anthropic's Claude Opus 4.8 model to provide intelligent coding assistance.

Two interfaces are available:
- **CLI (`myrusty`)**: Simple REPL for quick interactions
- **TUI (`myrusty-tui`)**: Full terminal UI with dashboard, streaming, and scroll history

## Features

- **Interactive REPL**: Chat with the AI in a continuous session
- **Filesystem Tools**: The agent can read, write, and edit your project files
- **Multi-turn Conversations**: Maintains context across multiple exchanges
- **Streaming Responses**: See answers appear in real-time
- **Sandboxed Operations**: All file operations are restricted to the project root

## Available Tools

### Filesystem Tools

| Tool | Description |
|------|-------------|
| `list_dir` | List entries of a directory (returns names and directory status) |
| `read_file` | Read the full contents of a file |
| `grep` | Search file contents using regular expressions |
| `write_file` | Create new files or overwrite existing ones |
| `edit_file` | Replace exact text snippets (ideal for targeted changes) |

### AST & Code Analysis Tools ⭐

| Tool | Description | Token Savings |
|------|-------------|----------------|
| `parse_file` | Parse source files and extract AST nodes (functions, classes, etc.) | Medium |
| `get_symbols` | List all symbols (functions, classes, structs) in a file | Low |
| `extract_context` | Extract focused code sections to save tokens | **High (up to 97%)** |
| `smart_edit` | Edit code by targeting specific symbols | N/A |
| `get_diagnostics` | Get syntax errors and warnings | Low |

**Supported Languages:** Rust, Go, TypeScript, JavaScript

See [AST_TOOLS_GUIDE.md](AST_TOOLS_GUIDE.md) for detailed usage.

## Installation

### Prerequisites

- Rust (edition 2021 or later)
- ANTHROPIC_API_KEY environment variable set

### Build from source

```bash
cargo build --release
```

## Usage

### CLI Version

1. Set your API key:
```bash
export ANTHROPIC_API_KEY="your-api-key-here"
export ANTHROPIC_BASE_URL="https://api.anthropic.com"
```

2. Run the assistant:
```bash
cargo run
# or
cargo run --bin myrusty
```

3. Interact with the prompt:
```
> List all files in the src directory
> Find all TODO comments in the project
> Read the main.rs file
```

### TUI Version (Terminal UI)

For a richer experience with scroll history and real-time streaming:

```bash
cargo run --bin myrusty-tui
```

TUI features:
- Scroll conversation with arrow keys, PageUp/PageDown, or mouse wheel
- Input history navigation (Ctrl+P/N for prev/next)
- Live agent status and token tracking
- Offline preview mode when API key is not set

TUI Key bindings:
- `Ctrl+C` or `Ctrl+D` - Quit
- `Enter` - Submit input
- Arrow keys - Scroll conversation
- `PageUp/PageDown` - Scroll by page
- `Ctrl+P/N` - Navigate input history
- `F1` - Toggle help

### Optional: Custom Base URL

To use a custom API endpoint:

```bash
export ANTHROPIC_BASE_URL="https://your-custom-endpoint.com"
```

## Example Session

```
> List all files in the src directory
The project contains:
- Cargo.toml
- src/
  - main.rs
  - tools.rs

> Read main.rs and explain what it does
[Streams the file contents and provides an explanation...]

# Using AST tools for token-efficient analysis:
> Get all symbols from src/tools.rs
Returns: 5 functions (list_dir, read_file, grep, write_file, edit_file)

> Extract the ListDir function from tools.rs
[Shows only the ListDir implementation - saves 90%+ tokens compared to reading the whole file]

> Parse src/main.rs to see all function definitions
[Shows AST nodes: main function, all imports, etc.]

> Smart edit src/tools.rs: prepend a doc comment to the ListDir struct
[Successfully targeted edit applied to the exact symbol]
```

## Project Structure

```
myrusty/
├── Cargo.toml          # Project dependencies
├── README.md           # This file
├── LICENSE             # MIT License
├── AST_TOOLS_GUIDE.md  # AST tools documentation
└── src/
    ├── main.rs         # CLI application and agent setup
    ├── main_tui.rs     # TUI application entry point
    └── tools/
        ├── mod.rs      # Filesystem tools
        └── ast_tools.rs # AST parsing and code analysis tools
    └── tui/            # Terminal UI modules
        ├── agent.rs    # Agent integration
        ├── app.rs      # Application state
        ├── event.rs    # Event handling
        └── ui.rs       # UI rendering
```

## Dependencies

- `rig-core` / `rig` - AI agent framework with Anthropic provider
- `tokio` - Async runtime
- `serde` / `serde_json` - Serialization
- `regex` - Pattern matching for grep
- `thiserror` - Error handling
- `tracing` / `tracing-subscriber` - Logging
- `tree-sitter` + language grammars - AST parsing (Rust, Go, TypeScript, JavaScript)
- `lsp-types` - Language Server Protocol types
- `tokio-tungstenite` - WebSocket for LSP communication
- `anyhow` - Error handling
- `uuid` - Unique identifiers

## License

MIT License - see [LICENSE](LICENSE) file for details.
