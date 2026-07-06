# AST Tools Usage Guide

This guide explains how to use the Tree-sitter and LSP-powered tools in myrusty for token-efficient code analysis and precise editing.

## Overview

The AST tools provide intelligent code understanding and manipulation capabilities:

| Tool | Purpose | Token Savings |
|------|---------|---------------|
| `parse_file` | Extract AST nodes (functions, classes, etc.) | Medium |
| `get_symbols` | List all symbols in a file | Low |
| `extract_context` | Extract focused code section | **High** |
| `smart_edit` | Edit code by symbol name | N/A |
| `get_diagnostics` | Get syntax errors and warnings | Low |

## Supported Languages

- **Rust** (`.rs`)
- **Go** (`.go`)
- **TypeScript** (`.ts`, `.tsx`)
- **JavaScript** (`.js`, `.jsx`)

## Tool Details

### 1. parse_file

Parse source code and extract AST nodes with line numbers.

**Usage:**
```
> Parse src/main.rs and show me all functions
> parse_file src/lib.rs with node_types ["function", "impl"] limit 20
```

**Returns:**
- `language`: Detected language
- `nodes`: Array of ASTNode with:
  - `node_type`: Type of node (function_definition, struct_item, etc.)
  - `name`: Symbol name (if available)
  - `line_start`, `line_end`: Line range
  - `text_preview`: First 100 chars of the node

**Example:**
```json
{
  "language": "Rust",
  "nodes": [
    {
      "node_type": "function_definition",
      "name": "main",
      "line_start": 42,
      "line_end": 55,
      "text_preview": "async fn main() -> Result<(), Box<dyn std::error::Error>> {"
    }
  ],
  "total_nodes": 1
}
```

### 2. get_symbols

List all symbols (functions, classes, structs) in a file.

**Usage:**
```
> What symbols are defined in src/tools.rs?
> get_symbols src/main.rs filtering by ["function", "struct"]
```

**Returns:**
- `symbols`: Array of Symbol with:
  - `name`: Symbol name
  - `symbol_type`: Type (function_definition, class_declaration, etc.)
  - `line`: Line number
  - `signature`: First line of the definition

**Example Use Cases:**
- Quick file overview before editing
- Find all functions in a large file
- Understand module structure

### 3. extract_context ⭐ (MOST TOKEN EFFICIENT)

Extract only the relevant code section for analysis/editing.

**Usage:**
```
> Extract the process_request function from src/server.rs
> extract_context src/main.rs focusing on "main" with 5 context lines
```

**Returns:**
- `focus_name`: The symbol that was extracted
- `extracted_code`: The focused code section
- `line_start`, `line_end`: Range in the original file
- `token_estimate`: Estimated token count

**When to Use:**
- You need to analyze a specific function
- Editing a particular class/method
- Understanding a single implementation
- Any time you'd otherwise read a large file

**Token Savings Example:**
```
# Instead of:
read_file src/lib.rs  # 10,000 tokens

# Use:
extract_context src/lib.rs "MyFunction"  # 200 tokens
```

### 4. smart_edit

Edit code by targeting specific symbols (functions, classes, etc.).

**Usage:**
```
> Replace the parse function in src/parser.rs with this new implementation
> smart_edit src/tools.rs targeting "ListDir" of type "struct" with operation "prepend" to add new field
```

**Operations:**
- `replace`: Replace the entire symbol definition
- `prepend`: Insert content before the symbol
- `append`: Insert content after the symbol

**Parameters:**
- `path`: File to edit
- `target_symbol`: Name of the symbol
- `target_type`: Type of symbol (function, class, struct, interface, etc.)
- `operation`: replace, prepend, or append
- `content`: Content to insert/replace

**Returns:**
- `success`: Whether the edit succeeded
- `lines_affected`: Range of lines modified
- `message`: Description of changes

### 5. get_diagnostics

Get syntax errors and basic diagnostics for a file.

**Usage:**
```
> Check for syntax errors in src/main.rs
> get_diagnostics src/server.go
```

**Returns:**
- `diagnostics`: Array of issues with:
  - `line`, `column`: Location
  - `severity`: error, warning, or info
  - `message`: Description
- `error_count`, `warning_count`: Summary

## Best Practices

### 1. Always Start with `get_symbols`
Before reading a large file, use `get_symbols` to understand its structure:

```
> get_symbols src/lib.rs
# Returns: 15 functions, 3 structs, 2 enums
```

### 2. Use `extract_context` for Focused Analysis
Instead of reading entire files:

```
❌ read_file src/large_file.rs
✅ extract_context src/large_file.rs "specific_function"
```

### 3. Chain Tools for Complex Tasks
```
# 1. Find symbols
> get_symbols src/parser.rs

# 2. Extract relevant code
> extract_context src/parser.rs "parse_function"

# 3. Make targeted edits
> smart_edit src/parser.rs targeting "parse_function" with operation "replace"
```

### 4. Verify with `get_diagnostics`
After edits, check for issues:

```
> get_diagnostics src/parser.rs
```

## Example Workflows

### Workflow 1: Understanding a New Codebase

```
# 1. List directory structure
> list_dir src

# 2. Get symbols from main file
> get_symbols src/main.rs

# 3. Parse specific file of interest
> parse_file src/tools.rs

# 4. Extract key functions
> extract_context src/tools.rs "ListDir" with 3 context lines
```

### Workflow 2: Token-Efficient Code Review

```
# Instead of reading entire files:
> read_file src/very_large_file.rs  # ❌ 5000+ tokens

# Use targeted extraction:
> get_symbols src/very_large_file.rs  # ✅ 200 tokens
> extract_context src/very_large_file.rs "process_request"  # ✅ 300 tokens
```

### Workflow 3: Precise Code Editing

```
# 1. Parse to find target
> parse_file src/parser.rs filtering by ["function"]

# 2. Extract to view current implementation
> extract_context src/parser.rs "parse_function" with 5 context lines

# 3. Smart edit to make changes
> smart_edit src/parser.rs targeting "parse_function" type "function" operation "replace" with new implementation

# 4. Verify
> get_diagnostics src/parser.rs
```

## Token Savings Comparison

| Method | Tokens for 1000-line file |
|--------|---------------------------|
| `read_file` | ~15,000 tokens |
| `get_symbols` | ~200 tokens |
| `extract_context` (single function) | ~150-500 tokens |
| **Savings** | **Up to 97%** |

## Agent Preamble

The agent's preamble has been updated to guide it to use AST tools:

```
For smart code analysis, use parse_file to understand code structure, 
get_symbols to list functions/classes, extract_context to save tokens 
by focusing on relevant code sections, and smart_edit for precise 
symbol-targeted edits.
```

This encourages the agent to prefer AST tools over naive file reading.

## Future Enhancements

Potential additions for even more power:

1. **LSP Integration**: Connect to real language servers for:
   - Type information
   - Go-to-definition/references
   - Code actions
   - Completion suggestions

2. **Cross-File Analysis**:
   - Find all usages of a symbol
   - Track imports/exports
   - Build call graphs

3. **Refactoring Tools**:
   - Rename symbol across project
   - Extract function/method
   - Move symbol to another file
   - Inline function

4. **Diff Generation**:
   - Show exact changes made by smart_edit
   - Generate unified diffs
   - Track edit history

## Troubleshooting

**Q: `parse_file` returns "Unknown language"**
- Ensure file extension is supported (.rs, .go, .ts, .tsx, .js, .jsx)

**Q: `extract_context` can't find my symbol**
- The symbol name must match exactly (case-sensitive)
- For functions, use the function name without parentheses
- Use `get_symbols` first to see exact names

**Q: `smart_edit` fails with "Symbol not found"**
- Check the target_type matches (function, class, struct, interface, etc.)
- Use `parse_file` or `get_symbols` to find exact symbol types
- Ensure the symbol name is spelled correctly

**Q: Parse errors reported but code looks fine**
- Check if language detection is correct
- Ensure Tree-sitter grammars are loaded properly
- Try `get_diagnostics` for more details

## Contributing

To add support for more languages:

1. Add Tree-sitter dependency in `Cargo.toml`:
```toml
tree-sitter-python = "0.21"
```

2. Add language variant in `src/tools/ast_tools.rs`:
```rust
pub enum Language {
    Rust,
    Go,
    TypeScript,
    JavaScript,
    Python,  // Add here
    Unknown,
}
```

3. Add parser mapping:
```rust
Language::Python => parser.set_language(tree_sitter_python::language()),
```

4. Add file extension detection:
```rust
pub fn from_path(path: &str) -> Self {
    // ...
    if path_lower.ends_with(".py") {
        Language::Python
    }
    // ...
}
```
