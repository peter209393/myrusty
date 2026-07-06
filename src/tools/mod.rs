//! Filesystem tools module.
//!
//! This module provides both basic filesystem tools and AST-based tools
//! for the AI agent.

pub mod ast_tools;

// Re-export AST tools
pub use ast_tools::{ParseFile, GetSymbols, ExtractContext, SmartEdit, GetDiagnostics};

// ============================================================================
// Basic Filesystem Tools
// ============================================================================

use std::path::{Path, PathBuf};
use rig_core::{completion::ToolDefinition, tool::Tool};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Errors any of the tools can return.
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("path escapes the working directory: {0}")]
    PathEscape(String),
    #[error("invalid regex: {0}")]
    Regex(#[from] regex::Error),
    #[error("old_string not found in {path}")]
    EditNotFound { path: String },
    #[error("old_string matched {count} places in {path}; expected exactly one. \
        Make the snippet more specific or set replace_all=true.")]
    EditAmbiguous { path: String, count: usize },
    #[error("old_string and new_string are identical")]
    EditNoChange,
}

/// Resolve a user-supplied path against the current working directory and
/// reject anything that escapes it. Keeps the agent sandboxed to the project.
fn resolve_in_cwd(input: &str) -> Result<PathBuf, ToolError> {
    let cwd = std::env::current_dir()?;
    let joined = cwd.join(input);
    let candidate = joined.canonicalize().unwrap_or(joined);
    let root = cwd.canonicalize().unwrap_or(cwd);
    if !candidate.starts_with(&root) {
        return Err(ToolError::PathEscape(input.to_string()));
    }
    Ok(candidate)
}

// ----------------------------------------------------------------------------
// list_dir
// ----------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct ListDirArgs {
    pub path: String,
}

#[derive(Serialize)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

pub struct ListDir;

impl Tool for ListDir {
    const NAME: &'static str = "list_dir";
    type Error = ToolError;
    type Args = ListDirArgs;
    type Output = Vec<DirEntry>;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: "list_dir".to_string(),
            description: "List the entries of a directory within the project. \
                Returns each entry's name and whether it is a directory."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Directory path relative to the project root. Use \".\" for the root."
                    }
                },
                "required": ["path"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let dir = resolve_in_cwd(&args.path)?;
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type()?.is_dir();
            out.push(DirEntry { name, is_dir });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
        Ok(out)
    }
}

// ----------------------------------------------------------------------------
// read_file
// ----------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct ReadFileArgs {
    pub path: String,
}

pub struct ReadFile;

impl Tool for ReadFile {
    const NAME: &'static str = "read_file";
    type Error = ToolError;
    type Args = ReadFileArgs;
    type Output = String;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: "read_file".to_string(),
            description: "Read the full text contents of a file within the project.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path relative to the project root."}
                },
                "required": ["path"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let path = resolve_in_cwd(&args.path)?;
        Ok(std::fs::read_to_string(&path)?)
    }
}

// ----------------------------------------------------------------------------
// grep
// ----------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct GrepArgs {
    pub pattern: String,
    #[serde(default = "default_dot")]
    pub path: String,
}

fn default_dot() -> String {
    ".".to_string()
}

#[derive(Serialize)]
pub struct GrepMatch {
    pub file: String,
    pub line: usize,
    pub text: String,
}

pub struct Grep;

impl Grep {
    fn walk(dir: &Path, root: &Path, re: &regex::Regex, out: &mut Vec<GrepMatch>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || matches!(name.as_str(), "target" | "node_modules") {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                Self::walk(&path, root, re, out);
            } else if ft.is_file() {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let rel = path.strip_prefix(root).unwrap_or(&path);
                    for (i, line) in content.lines().enumerate() {
                        if re.is_match(line) {
                            out.push(GrepMatch {
                                file: rel.to_string_lossy().to_string(),
                                line: i + 1,
                                text: line.trim().chars().take(300).collect(),
                            });
                            if out.len() >= 200 { return; }
                        }
                    }
                }
            }
        }
    }
}

impl Tool for Grep {
    const NAME: &'static str = "grep";
    type Error = ToolError;
    type Args = GrepArgs;
    type Output = Vec<GrepMatch>;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: "grep".to_string(),
            description: "Search file contents by regular expression within the project. \
                Skips hidden files, target/, and node_modules/."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "Regular expression to search for."},
                    "path": {"type": "string", "description": "Directory to search under. Defaults to \".\"."}
                },
                "required": ["pattern"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let re = regex::Regex::new(&args.pattern)?;
        let start = resolve_in_cwd(&args.path)?;
        let root = std::env::current_dir()?.canonicalize()?;
        let mut out = Vec::new();
        Self::walk(&start, &root, &re, &mut out);
        Ok(out)
    }
}

// ----------------------------------------------------------------------------
// write_file
// ----------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct WriteFileArgs {
    pub path: String,
    pub content: String,
}

#[derive(Serialize)]
pub struct WriteResult {
    pub path: String,
    pub bytes: usize,
    pub created: bool,
}

pub struct WriteFile;

impl Tool for WriteFile {
    const NAME: &'static str = "write_file";
    type Error = ToolError;
    type Args = WriteFileArgs;
    type Output = WriteResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: "write_file".to_string(),
            description: "Write text contents to a file within the project. \
                Creates parent directories if needed. Overwrites existing files."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path relative to the project root."},
                    "content": {"type": "string", "description": "Full text contents to write."}
                },
                "required": ["path", "content"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        let path = resolve_in_cwd(&args.path)?;
        let existed = path.exists();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &args.content)?;
        Ok(WriteResult {
            path: args.path,
            bytes: args.content.len(),
            created: !existed,
        })
    }
}

// ----------------------------------------------------------------------------
// edit_file
// ----------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct EditFileArgs {
    pub path: String,
    pub old_string: String,
    pub new_string: String,
    #[serde(default)]
    pub replace_all: bool,
}

#[derive(Serialize)]
pub struct EditResult {
    pub path: String,
    pub replacements: usize,
}

pub struct EditFile;

impl Tool for EditFile {
    const NAME: &'static str = "edit_file";
    type Error = ToolError;
    type Args = EditFileArgs;
    type Output = EditResult;

    async fn definition(&self, _prompt: String) -> ToolDefinition {
        ToolDefinition {
            name: "edit_file".to_string(),
            description: "Edit a file by replacing an exact text snippet. \
                By default old_string must match exactly one location."
                .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path to edit."},
                    "old_string": {"type": "string", "description": "Exact text to find."},
                    "new_string": {"type": "string", "description": "Text to substitute."},
                    "replace_all": {"type": "boolean", "description": "Replace all occurrences."}
                },
                "required": ["path", "old_string", "new_string"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        if args.old_string == args.new_string {
            return Err(ToolError::EditNoChange);
        }
        let path = resolve_in_cwd(&args.path)?;
        let content = std::fs::read_to_string(&path)?;
        let count = content.matches(&args.old_string).count();
        if count == 0 {
            return Err(ToolError::EditNotFound { path: args.path });
        }
        if count > 1 && !args.replace_all {
            return Err(ToolError::EditAmbiguous { path: args.path, count });
        }

        let new_content = if args.replace_all {
            content.replace(&args.old_string, &args.new_string)
        } else {
            content.replacen(&args.old_string, &args.new_string, 1)
        };
        std::fs::write(&path, new_content)?;
        Ok(EditResult {
            path: args.path,
            replacements: if args.replace_all { count } else { 1 },
        })
    }
}
