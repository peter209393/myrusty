//! Lightweight Markdown → ratatui renderer.
//!
//! Produces styled `Line`s for the elements most commonly emitted by an LLM:
//! ATX headings, **bold**, *italic*, `inline code`, fenced code blocks,
//! unordered/ordered lists, blockquotes, links, and horizontal rules.
//!
//! It is intentionally dependency-free and tuned for a terminal chat view
//! (inline formatting + word-wrapping that preserves per-character styles).

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

/// Color palette used by the markdown renderer.
#[derive(Clone, Copy)]
pub struct MdTheme {
    pub heading: Color,
    pub inline_code: Color,
    pub code_block: Color,
    pub quote: Color,
    pub link: Color,
    pub hr: Color,
    pub bullet: Color,
}

impl MdTheme {
    pub fn dark() -> Self {
        Self {
            heading: Color::Cyan,
            inline_code: Color::Yellow,
            code_block: Color::Green,
            quote: Color::DarkGray,
            link: Color::Blue,
            hr: Color::DarkGray,
            bullet: Color::Cyan,
        }
    }
}

/// Render a markdown string into styled terminal lines, wrapping to `width`.
pub fn render(text: &str, width: usize, theme: &MdTheme) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let width = width.max(1);

    let mut in_code = false;

    for raw in text.lines() {
        // ---- fenced code block (``` or ~~~) ----
        if is_fence(raw) {
            in_code = !in_code;
            // subtle rule to delineate the block
            push_rule(&mut out, width, theme);
            continue;
        }
        if in_code {
            // Render code verbatim: no wrapping, no inline parsing.
            let indent = Span::from("  ".to_string());
            let content = Span::styled(
                raw.to_string(),
                Style::default().fg(theme.code_block),
            );
            out.push(Line::from(vec![indent, content]));
            continue;
        }

        // ---- blank line ----
        if raw.trim().is_empty() {
            out.push(Line::from(""));
            continue;
        }

        // ---- horizontal rule ----
        if is_hr(raw) {
            push_rule(&mut out, width, theme);
            continue;
        }

        // ---- heading ----
        if let Some((level, content)) = parse_heading(raw) {
            let mut style = Style::default()
                .fg(theme.heading)
                .add_modifier(Modifier::BOLD);
            if level <= 2 {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            let chars = parse_inline(content, theme);
            let mut wrapped = wrap_styled(chars, width);
            for line in wrapped.iter_mut() {
                for (_, st) in line.iter_mut() {
                    *st = style;
                }
            }
            extend_with(&mut out, wrapped);
            continue;
        }

        // ---- blockquote ----
        if let Some(content) = strip_blockquote(raw) {
            let chars = parse_inline(content, theme);
            let mut wrapped = wrap_styled(chars, width.saturating_sub(2));
            // first line gets a bar, continuation gets indent
            for (idx, line) in wrapped.iter_mut().enumerate() {
                let bar = if idx == 0 { "▎ " } else { "  " };
                let mut new_line: Vec<(char, Style)> =
                    bar.chars().map(|c| (c, Style::default().fg(theme.quote))).collect();
                new_line.append(line);
                *line = new_line;
            }
            extend_with(&mut out, wrapped);
            continue;
        }

        // ---- list item ----
        if let Some((marker, content)) = parse_list_item(raw) {
            let marker_str = format!("{marker} ");
            let mut chars: Vec<(char, Style)> = marker_str
                .chars()
                .map(|c| (c, Style::default().fg(theme.bullet)))
                .collect();
            chars.extend(parse_inline(&content, theme));
            let wrapped = wrap_styled(chars, width);
            extend_with(&mut out, wrapped);
            continue;
        }

        // ---- normal paragraph ----
        let chars = parse_inline(raw, theme);
        let wrapped = wrap_styled(chars, width);
        extend_with(&mut out, wrapped);
    }

    // If the text ended while inside a code block, close the rule.
    if in_code {
        push_rule(&mut out, width, theme);
    }
    out
}

// ===========================================================================
// Block-level helpers
// ===========================================================================

fn is_fence(raw: &str) -> bool {
    let t = raw.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

fn is_hr(raw: &str) -> bool {
    let t = raw.trim();
    if t.len() < 3 {
        return false;
    }
    let first = match t.chars().next() {
        Some(c) if c == '-' || c == '*' || c == '_' => c,
        _ => return false,
    };
    let mark_count = t.chars().filter(|&c| c == first).count();
    t.chars().all(|c| c == first || c == ' ') && mark_count >= 3
}

/// Returns `(level, content)` for an ATX heading line.
fn parse_heading(raw: &str) -> Option<(usize, &str)> {
    let t = raw.trim_start();
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &t[hashes..];
    if rest.is_empty() || rest.starts_with(' ') {
        Some((hashes, rest.trim_start()))
    } else {
        None
    }
}

fn strip_blockquote(raw: &str) -> Option<&str> {
    let t = raw.trim_start();
    let rest = t.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

/// Returns `(marker, content)` for a list item, e.g. `("- ", "item")` or
/// `("1. ", "item")`. Supports leading indentation for one level of nesting.
fn parse_list_item(raw: &str) -> Option<(String, String)> {
    let t = raw.trim_start();
    let indent_len = raw.len() - t.len();
    let indent = " ".repeat(indent_len);

    for marker in ["-", "*", "+"] {
        if let Some(rest) = t.strip_prefix(marker) {
            if let Some(content) = rest.strip_prefix(' ') {
                return Some((format!("{indent}•"), content.to_string()));
            }
        }
    }

    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let after = &t[digits..];
        let sep = if after.starts_with(". ") {
            ". "
        } else if after.starts_with(") ") {
            ") "
        } else {
            return None;
        };
        let num = &t[..digits];
        let content = &after[sep.len()..];
        return Some((format!("{indent}{num}."), content.to_string()));
    }
    None
}

fn push_rule(out: &mut Vec<Line<'static>>, width: usize, theme: &MdTheme) {
    let bar: String = "─".repeat(width);
    out.push(Line::from(Span::styled(
        bar,
        Style::default().fg(theme.hr),
    )));
}

// ===========================================================================
// Inline parsing
// ===========================================================================

/// Parse a line of inline markdown into `(char, Style)` pairs (style per char).
fn parse_inline(s: &str, theme: &MdTheme) -> Vec<(char, Style)> {
    let chars: Vec<char> = s.chars().collect();
    let segments = parse_inline_segments(&chars, theme);
    let mut out = Vec::with_capacity(chars.len());
    for (text, style) in segments {
        for c in text.chars() {
            out.push((c, style));
        }
    }
    out
}

fn parse_inline_segments(chars: &[char], theme: &MdTheme) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut buf = String::new();
    let buf_style = Style::default();
    let flush = |buf: &mut String, buf_style: Style, out: &mut Vec<(String, Style)>| {
        if !buf.is_empty() {
            out.push((std::mem::take(buf), buf_style));
        }
    };

    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];

        // inline code: `...`
        if c == '`' {
            if let Some(end) = find_char(chars, '`', i + 1) {
                flush(&mut buf, buf_style, &mut out);
                let code: String = chars[i + 1..end].iter().collect();
                out.push((code, Style::default().fg(theme.inline_code)));
                i = end + 1;
                continue;
            }
        }

        // link: [text](url)
        if c == '[' {
            if let Some(close) = find_char(chars, ']', i + 1) {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(paren_close) = find_char(chars, ')', close + 2) {
                        flush(&mut buf, buf_style, &mut out);
                        let text: String = chars[i + 1..close].iter().collect();
                        out.push((text, Style::default().fg(theme.link)));
                        i = paren_close + 1;
                        continue;
                    }
                }
            }
        }

        // bold: **text**
        if c == '*' && chars.get(i + 1) == Some(&'*') {
            if let Some(end) = find_substr(chars, "**", i + 2) {
                flush(&mut buf, buf_style, &mut out);
                let inner: Vec<char> = chars[i + 2..end].to_vec();
                for (t, st) in parse_inline_segments(&inner, theme) {
                    out.push((t, st.add_modifier(Modifier::BOLD)));
                }
                i = end + 2;
                continue;
            }
        }

        // italic: *text* or _text_
        if (c == '*' || c == '_')
            && chars.get(i + 1) != Some(&'*')
            && chars.get(i + 1).is_some()
        {
            if let Some(end) = find_char(chars, c, i + 1) {
                flush(&mut buf, buf_style, &mut out);
                let inner: Vec<char> = chars[i + 1..end].to_vec();
                for (t, st) in parse_inline_segments(&inner, theme) {
                    out.push((t, st.add_modifier(Modifier::ITALIC)));
                }
                i = end + 1;
                continue;
            }
        }

        // strikethrough: ~~text~~
        if c == '~' && chars.get(i + 1) == Some(&'~') {
            if let Some(end) = find_substr(chars, "~~", i + 2) {
                flush(&mut buf, buf_style, &mut out);
                let inner: Vec<char> = chars[i + 2..end].to_vec();
                for (t, st) in parse_inline_segments(&inner, theme) {
                    out.push((t, st.add_modifier(Modifier::CROSSED_OUT)));
                }
                i = end + 2;
                continue;
            }
        }

        buf.push(c);
        i += 1;
    }
    flush(&mut buf, buf_style, &mut out);
    out
}

fn find_char(chars: &[char], target: char, from: usize) -> Option<usize> {
    (from..chars.len()).find(|&i| chars[i] == target)
}

fn find_substr(chars: &[char], pat: &str, from: usize) -> Option<usize> {
    let pat: Vec<char> = pat.chars().collect();
    if pat.is_empty() || pat.len() > chars.len() {
        return None;
    }
    let last_start = chars.len() - pat.len();
    for start in from..=last_start {
        let mut ok = true;
        for (j, pc) in pat.iter().enumerate() {
            if chars[start + j] != *pc {
                ok = false;
                break;
            }
        }
        if ok {
            return Some(start);
        }
    }
    None
}

// ===========================================================================
// Word wrapping with per-character styles
// ===========================================================================

/// Greedily wrap a stream of `(char, style)` into lines no wider than `width`,
/// breaking at spaces. Returns one `Vec<(char, Style)>` per visual line.
fn wrap_styled(chars: Vec<(char, Style)>, width: usize) -> Vec<Vec<(char, Style)>> {
    let width = width.max(1);
    let mut lines: Vec<Vec<(char, Style)>> = vec![Vec::new()];
    let mut cur_width = 0usize;
    let mut i = 0;
    let n = chars.len();

    while i < n {
        // collect one word (non-space run)
        let word_start = i;
        while i < n && chars[i].0 != ' ' {
            i += 1;
        }
        let word = &chars[word_start..i.min(n)];
        if word.is_empty() {
            // a stray space — skip
            i += 1;
            continue;
        }

        let space_before = if cur_width == 0 { 0 } else { 1 };
        if cur_width + space_before + word.len() > width && cur_width > 0 {
            // wrap to a new line
            lines.push(Vec::new());
            cur_width = 0;
            lines.last_mut().unwrap().extend_from_slice(word);
            cur_width += word.len();
        } else {
            if space_before == 1 {
                lines
                    .last_mut()
                    .unwrap()
                    .push((' ', Style::default()));
                cur_width += 1;
            }
            lines.last_mut().unwrap().extend_from_slice(word);
            cur_width += word.len();
        }

        // skip the space(s) after the word
        while i < n && chars[i].0 == ' ' {
            i += 1;
        }
    }
    lines
}

/// Convert a wrapped line (chars with styles) into a ratatui `Line`, coalescing
/// adjacent equal-styled chars into single spans.
fn line_from_styled(chars: &[(char, Style)]) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut buf = String::new();
    let mut cur: Option<Style> = None;
    for (c, st) in chars {
        if Some(*st) != cur {
            if !buf.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut buf), cur.unwrap()));
            }
            cur = Some(*st);
        }
        buf.push(*c);
    }
    if !buf.is_empty() {
        spans.push(Span::styled(buf, cur.unwrap()));
    }
    Line::from(spans)
}

/// Append wrapped lines (as styled chars) into the output as ratatui lines.
fn extend_with(out: &mut Vec<Line<'static>>, wrapped: Vec<Vec<(char, Style)>>) {
    for w in wrapped {
        out.push(line_from_styled(&w));
    }
}
