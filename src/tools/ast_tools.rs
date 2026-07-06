//! AST and LSP tools for intelligent code analysis and editing.
//!
//! This module provides Tree-sitter based tools that integrate with the rig framework
//! for token-efficient context extraction and precise code edits.

use rig_core::{completion::ToolDefinition, tool::Tool};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::tools::ToolError;

// ============================================================================
// Language Detection and Parser Mapping
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Rust,
    Go,
    TypeScript,
    JavaScript,
    Unknown,
}

impl Language {
    pub fn from_path(path: &str) -> Self {
        let path_lower = path.to_lowercase();
        if path_lower.ends_with(".rs") {
            Language::Rust
        } else if path_lower.ends_with(".go") {
            Language::Go
        } else if path_lower.ends_with(".ts") || path_lower.ends_with(".tsx") {
            Language::TypeScript
        } else if path_lower.ends_with(".js") || path_lower.ends_with(".jsx") {
            Language::JavaScript
        } else {
            Language::Unknown
        }
    }

    pub fn parser(&self) -> Result<tree_sitter::Parser, ToolError> {
        let mut parser = tree_sitter::Parser::new();
        let result = match self {
            Language::Rust => parser.set_language(&tree_sitter_rust::language()),
            Language::Go => parser.set_language(&tree_sitter_go::language()),
            Language::TypeScript => {
                parser.set_language(&tree_sitter_typescript::language_typescript())
            }
            Language::JavaScript => {
                parser.set_language(&tree_sitter_javascript::language())
            }
            Language::Unknown => {
                return Err(ToolError::Io(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "Unknown language",
                )));
            }
        };
        result.map_err(|_| {
            ToolError::Io(std::io::Error::other("Failed to set language"))
        })?;
        Ok(parser)
    }
}

/// Recursively collect all descendant nodes of `node` in pre-order.
///
/// tree-sitter 0.22 removed `Node::descendants`, so we walk the tree
/// manually to provide an equivalent helper.
fn descendants(node: tree_sitter::Node) -> Vec<tree_sitter::Node> {
    let mut result = Vec::new();
    fn walk<'a>(node: tree_sitter::Node<'a>, out: &mut Vec<tree_sitter::Node<'a>>) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            out.push(child);
            walk(child, out);
        }
    }
    walk(node, &mut result);
    result
}

// ============================================================================
// ParseFile - Parse code and extract AST nodes
// ============================================================================

#[derive(Deserialize)]
pub struct ParseFileArgs {
    pub path: String,
    #[serde(default)]
    pub node_types: Vec<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    50
}

#[derive(Serialize)]
pub struct ASTNode {
    pub node_type: String,
    pub name: Option<String>,
    pub line_start: usize,
    pub line_end: usize,
    pub text_preview: String,
}

#[derive(Serialize)]
pub struct ParseFileResult {
    pub language: String,
    pub nodes: Vec<ASTNode>,
    pub total_nodes: usize,
}

pub struct ParseFile;

impl Tool for ParseFile {
    const NAME: &'static str = "parse_file";
    type Error = ToolError;
    type Args = ParseFileArgs;
    type Output = ParseFileResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: Self::NAME.to_string(),
            description: "Parse a source file using Tree-sitter to extract AST nodes. \
                Supports Rust, Go, TypeScript, and JavaScript. Returns functions, \
                classes, structs, and other code structures with line numbers. \
                Use this to understand code structure before editing."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path to parse"},
                    "node_types": {
                        "type": "array",
                        "description": "Node types to filter (e.g., [\"function\", \"class\", \"struct\"]). Empty means all.",
                        "items": {"type": "string"}
                    },
                    "limit": {"type": "number", "description": "Max nodes to return (default: 50)"}
                },
                "required": ["path"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let lang = Language::from_path(&args.path);
        if lang == Language::Unknown {
            return Ok(ParseFileResult {
                language: "unknown".to_string(),
                nodes: vec![],
                total_nodes: 0,
            });
        }

        let source = std::fs::read_to_string(&args.path)?;
        let mut parser = lang.parser()?;
        let tree = parser.parse(&source, None).ok_or_else(|| {
            ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Parse failed",
            ))
        })?;

        let mut nodes = Vec::new();
        let root = tree.root_node();
        let limit = std::cmp::min(args.limit, 100);

        for node in descendants(root).into_iter().take(limit * 5) {
            if nodes.len() >= limit {
                break;
            }

            let node_type = node.kind();

            // Filter by node types if specified
            if !args.node_types.is_empty() && !args.node_types.iter().any(|t| node_type.contains(t))
            {
                continue;
            }

            // Only include significant nodes
            let is_significant = matches!(
                node_type,
                "function_definition"
                    | "function_declaration"
                    | "method_definition"
                    | "struct_item"
                    | "class_declaration"
                    | "interface_declaration"
                    | "impl_item"
                    | "enum_item"
                    | "mod_item"
                    | "type_declaration"
                    | "trait_declaration"
                    | "arrow_function"
            );

            if is_significant {
                let name = node
                    .child_by_field_name("name")
                    .or_else(|| node.child(0))
                    .and_then(|n| n.utf8_text(source.as_bytes()).ok())
                    .map(|s| s.to_string());

                let text_preview = node
                    .utf8_text(source.as_bytes())
                    .unwrap_or("")
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(100)
                    .collect::<String>();

                nodes.push(ASTNode {
                    node_type: node_type.to_string(),
                    name,
                    line_start: node.start_position().row + 1,
                    line_end: node.end_position().row + 1,
                    text_preview,
                });
            }
        }

        let total_nodes = nodes.len();
        Ok(ParseFileResult {
            language: format!("{:?}", lang),
            nodes,
            total_nodes,
        })
    }
}

// ============================================================================
// GetSymbols - List all symbols in a file
// ============================================================================

#[derive(Deserialize)]
pub struct GetSymbolsArgs {
    pub path: String,
    #[serde(default)]
    pub symbol_types: Vec<String>,
}

#[derive(Serialize)]
pub struct Symbol {
    pub name: String,
    pub symbol_type: String,
    pub line: usize,
    pub signature: Option<String>,
}

#[derive(Serialize)]
pub struct GetSymbolsResult {
    pub symbols: Vec<Symbol>,
    pub language: String,
    pub file: String,
}

pub struct GetSymbols;

impl Tool for GetSymbols {
    const NAME: &'static str = "get_symbols";
    type Error = ToolError;
    type Args = GetSymbolsArgs;
    type Output = GetSymbolsResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: Self::NAME.to_string(),
            description: "List all symbols (functions, classes, structs, interfaces) \
                in a source file. Returns symbol names, types, line numbers, and signatures. \
                Use this to quickly understand what's defined in a file."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path to analyze"},
                    "symbol_types": {
                        "type": "array",
                        "description": "Filter by symbol type (e.g., [\"function\", \"class\"]). Empty means all.",
                        "items": {"type": "string"}
                    }
                },
                "required": ["path"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let lang = Language::from_path(&args.path);
        if lang == Language::Unknown {
            return Ok(GetSymbolsResult {
                symbols: vec![],
                language: "unknown".to_string(),
                file: args.path,
            });
        }

        let source = std::fs::read_to_string(&args.path)?;
        let mut parser = lang.parser()?;
        let tree = parser.parse(&source, None).ok_or_else(|| {
            ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Parse failed",
            ))
        })?;

        let mut symbols = Vec::new();
        let root = tree.root_node();

        for node in descendants(root) {
            let node_type = node.kind();

            let is_symbol = matches!(
                node_type,
                "function_definition"
                    | "function_declaration"
                    | "method_definition"
                    | "struct_item"
                    | "class_declaration"
                    | "interface_declaration"
                    | "impl_item"
                    | "enum_item"
                    | "mod_item"
                    | "type_declaration"
                    | "trait_declaration"
            );

            if is_symbol {
                // Filter by type if specified
                if !args.symbol_types.is_empty()
                    && !args
                        .symbol_types
                        .iter()
                        .any(|t| node_type.contains(t.as_str()))
                {
                    continue;
                }

                let name = node
                    .child_by_field_name("name")
                    .or_else(|| node.child(0))
                    .and_then(|n| n.utf8_text(source.as_bytes()).ok())
                    .unwrap_or("<anonymous>")
                    .to_string();

                let signature = node
                    .utf8_text(source.as_bytes())
                    .ok()
                    .and_then(|t| t.lines().next())
                    .map(|s| s.chars().take(200).collect::<String>());

                symbols.push(Symbol {
                    name,
                    symbol_type: node_type.to_string(),
                    line: node.start_position().row + 1,
                    signature,
                });
            }
        }

        symbols.sort_by_key(|s| s.line);

        Ok(GetSymbolsResult {
            symbols,
            language: format!("{:?}", lang),
            file: args.path,
        })
    }
}

// ============================================================================
// ExtractContext - Extract relevant code sections to save tokens
// ============================================================================

#[derive(Deserialize)]
pub struct ExtractContextArgs {
    pub path: String,
    pub focus: String, // e.g., "function_name" or "class_name"
    #[serde(default)]
    pub context_lines: usize,
}

#[derive(Serialize)]
pub struct ExtractContextResult {
    pub focus_name: String,
    pub extracted_code: String,
    pub line_start: usize,
    pub line_end: usize,
    pub token_estimate: usize,
}

pub struct ExtractContext;

impl Tool for ExtractContext {
    const NAME: &'static str = "extract_context";
    type Error = ToolError;
    type Args = ExtractContextArgs;
    type Output = ExtractContextResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: Self::NAME.to_string(),
            description: "Extract a focused code section (function, class, etc.) to save tokens. \
                Instead of reading an entire file, extract only the relevant function or class \
                plus optional context lines. Use this when you need to analyze or modify specific \
                code without loading the whole file."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path"},
                    "focus": {"type": "string", "description": "Name of the function/class to extract"},
                    "context_lines": {
                        "type": "number",
                        "description": "Additional lines before/after to include (default: 0)",
                        "default": 0
                    }
                },
                "required": ["path", "focus"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let lang = Language::from_path(&args.path);
        let source = std::fs::read_to_string(&args.path)?;

        if lang == Language::Unknown {
            // Fallback: use grep-like search
            let lines: Vec<&str> = source.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if line.contains(&args.focus) {
                    let start = i.saturating_sub(args.context_lines);
                    let end = (i + args.context_lines + 1).min(lines.len());
                    let extracted: Vec<&str> = lines[start..end].to_vec();

                    return Ok(ExtractContextResult {
                        focus_name: args.focus.clone(),
                        extracted_code: extracted.join("\n"),
                        line_start: start + 1,
                        line_end: end,
                        token_estimate: extracted.join("").len() / 4,
                    });
                }
            }

            return Err(ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Focus '{}' not found", args.focus),
            )));
        }

        let mut parser = lang.parser()?;
        let tree = parser.parse(&source, None).ok_or_else(|| {
            ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Parse failed",
            ))
        })?;

        let root = tree.root_node();

        for node in descendants(root) {
            if let Some(name_node) = node.child_by_field_name("name").or_else(|| node.child(0)) {
                if let Ok(name) = name_node.utf8_text(source.as_bytes()) {
                    if name == args.focus {
                        let start_line = node.start_position().row;
                        let end_line = node.end_position().row;

                        let lines: Vec<&str> = source.lines().collect();
                        let extract_start = start_line.saturating_sub(args.context_lines);
                        let extract_end = (end_line + args.context_lines + 1).min(lines.len());

                        let extracted: Vec<&str> = lines[extract_start..extract_end].to_vec();
                        let extracted_code = extracted.join("\n");
                        let token_estimate = extracted_code.len() / 4;

                        return Ok(ExtractContextResult {
                            focus_name: args.focus,
                            extracted_code,
                            line_start: extract_start + 1,
                            line_end: extract_end,
                            token_estimate,
                        });
                    }
                }
            }
        }

        Err(ToolError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Focus '{}' not found", args.focus),
        )))
    }
}

// ============================================================================
// SmartEdit - Symbol-based code editing
// ============================================================================

#[derive(Deserialize)]
pub struct SmartEditArgs {
    pub path: String,
    pub target_symbol: String,
    pub target_type: String, // "function", "class", "struct", etc.
    pub operation: String,   // "replace", "prepend", "append"
    pub content: String,
}

#[derive(Serialize)]
pub struct SmartEditResult {
    pub path: String,
    pub operation: String,
    pub target: String,
    pub lines_affected: Vec<usize>,
    pub success: bool,
    pub message: String,
}

pub struct SmartEdit;

impl Tool for SmartEdit {
    const NAME: &'static str = "smart_edit";
    type Error = ToolError;
    type Args = SmartEditArgs;
    type Output = SmartEditResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: Self::NAME.to_string(),
            description: "Edit code by targeting specific symbols (functions, classes, structs). \
                Supports operations: replace (replace the entire symbol), prepend (add before), \
                append (add after). Use this for precise edits when you know the symbol name."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path to edit"},
                    "target_symbol": {"type": "string", "description": "Name of function/class to target"},
                    "target_type": {"type": "string", "description": "Type: function, class, struct, interface, etc."},
                    "operation": {"type": "string", "description": "Operation: replace, prepend, or append"},
                    "content": {"type": "string", "description": "Content to insert/replace"}
                },
                "required": ["path", "target_symbol", "target_type", "operation", "content"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let lang = Language::from_path(&args.path);
        if lang == Language::Unknown {
            return Err(ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "Unsupported language",
            )));
        }

        let source = std::fs::read_to_string(&args.path)?;
        let mut parser = lang.parser()?;
        let tree = parser.parse(&source, None).ok_or_else(|| {
            ToolError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Parse failed",
            ))
        })?;

        let root = tree.root_node();

        for node in descendants(root) {
            if !node.kind().contains(&args.target_type) {
                continue;
            }

            if let Some(name_node) = node.child_by_field_name("name").or_else(|| node.child(0)) {
                if let Ok(name) = name_node.utf8_text(source.as_bytes()) {
                    if name == args.target_symbol {
                        let byte_start = node.start_byte();
                        let byte_end = node.end_byte();
                        let line_start = node.start_position().row + 1;
                        let line_end = node.end_position().row + 1;

                        let new_content = match args.operation.as_str() {
                            "replace" => {
                                let mut result = source.clone();
                                result.replace_range(byte_start..byte_end, &args.content);
                                result
                            }
                            "prepend" => {
                                let mut result = source.clone();
                                result.insert_str(byte_start, &args.content);
                                result
                            }
                            "append" => {
                                let mut result = source.clone();
                                result.insert_str(byte_end, &args.content);
                                result
                            }
                            _ => {
                                return Err(ToolError::Io(std::io::Error::new(
                                    std::io::ErrorKind::InvalidInput,
                                    format!("Unknown operation: {}", args.operation),
                                )));
                            }
                        };

                        std::fs::write(&args.path, new_content)?;

                        let message = format!(
                            "Successfully {} {} '{}'",
                            args.operation, args.target_type, args.target_symbol
                        );

                        return Ok(SmartEditResult {
                            path: args.path,
                            operation: args.operation,
                            target: args.target_symbol,
                            lines_affected: (line_start..=line_end).collect(),
                            success: true,
                            message,
                        });
                    }
                }
            }
        }

        Err(ToolError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "Symbol '{}' of type '{}' not found",
                args.target_symbol, args.target_type
            ),
        )))
    }
}

// ============================================================================
// GetDiagnostics - Get syntax errors and warnings
// ============================================================================

#[derive(Deserialize)]
pub struct GetDiagnosticsArgs {
    pub path: String,
}

#[derive(Serialize)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub severity: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct GetDiagnosticsResult {
    pub file: String,
    pub diagnostics: Vec<Diagnostic>,
    pub error_count: usize,
    pub warning_count: usize,
}

pub struct GetDiagnostics;

impl Tool for GetDiagnostics {
    const NAME: &'static str = "get_diagnostics";
    type Error = ToolError;
    type Args = GetDiagnosticsArgs;
    type Output = GetDiagnosticsResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: Self::NAME.to_string(),
            description: "Get syntax errors and basic diagnostics for a source file. \
                Uses Tree-sitter to detect parse errors, syntax issues, and common problems. \
                Supports Rust, Go, TypeScript, and JavaScript."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path to diagnose"}
                },
                "required": ["path"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let lang = Language::from_path(&args.path);
        let source = std::fs::read_to_string(&args.path)?;

        let mut diagnostics = Vec::new();

        if lang != Language::Unknown {
            let mut parser = lang.parser()?;
            match parser.parse(&source, None) {
                Some(tree) => {
                    let root = tree.root_node();

                    for node in descendants(root) {
                        if node.is_error() || node.is_missing() {
                            diagnostics.push(Diagnostic {
                                line: node.start_position().row + 1,
                                column: node.start_position().column,
                                severity: "error".to_string(),
                                message: format!("Syntax error: {} node", node.kind()),
                            });
                        }
                    }
                }
                None => {
                    diagnostics.push(Diagnostic {
                        line: 1,
                        column: 0,
                        severity: "error".to_string(),
                        message: "Failed to parse file".to_string(),
                    });
                }
            }
        }

        // Check for TODO/FIXME comments
        for (i, line) in source.lines().enumerate() {
            if line.contains("TODO") || line.contains("FIXME") {
                diagnostics.push(Diagnostic {
                    line: i + 1,
                    column: line
                        .find("TODO")
                        .or_else(|| line.find("FIXME"))
                        .unwrap_or(0),
                    severity: "info".to_string(),
                    message: line.trim().to_string(),
                });
            }
        }

        let error_count = diagnostics.iter().filter(|d| d.severity == "error").count();
        let warning_count = diagnostics
            .iter()
            .filter(|d| d.severity == "warning")
            .count();

        Ok(GetDiagnosticsResult {
            file: args.path,
            diagnostics,
            error_count,
            warning_count,
        })
    }
}
