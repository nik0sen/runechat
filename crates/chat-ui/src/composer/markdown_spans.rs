// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Linear O(N) live inline Markdown styling for Rune `text_input` fields.
//!
//! Produces native `Span`s (bold, italic, monospace, dimmed delimiters, code pills,
//! accent list markers, blockquotes, links, mentions) plus strikethrough ranges so
//! users see rich typography as they type while keeping raw Markdown 100% honest.

use std::rc::Rc;

use rune::{Color, Span};

use crate::theme::Palette;

#[derive(Clone, Default)]
pub struct ComposerMarkdownSpans {
    pub spans: Rc<[Span]>,
    pub strikes: Rc<[(usize, usize, Option<Color>)]>,
}

/// Memoizes parsed Markdown spans per `(text, theme_ver)` so 60fps view rebuilds do zero work.
#[derive(Default)]
pub struct MarkdownSpanCache {
    text: String,
    theme_ver: u64,
    cached: ComposerMarkdownSpans,
}

impl MarkdownSpanCache {
    pub fn get_or_parse(&mut self, src: &str, theme_ver: u64, pal: &Palette) -> ComposerMarkdownSpans {
        if self.theme_ver == theme_ver && self.text == src {
            return self.cached.clone();
        }
        self.text.clear();
        self.text.push_str(src);
        self.theme_ver = theme_ver;
        self.cached = parse_composer_markdown_spans(src, pal);
        self.cached.clone()
    }
}

/// Returns `true` when `src` contains Markdown constructs that WhatsApp bridges flatten
/// to plain text (ATX headings or pipe tables outside fenced code blocks).
pub fn has_wa_unsupported_markdown(src: &str) -> bool {
    let mut in_fence = false;
    let lines: Vec<&str> = src.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if parse_heading_prefix(line).is_some() {
            return true;
        }
        if trimmed.contains('|')
            && idx + 1 < lines.len()
            && is_markdown_table_separator(lines[idx + 1])
        {
            return true;
        }
    }
    false
}

fn is_markdown_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('-') || !trimmed.contains('|') {
        return false;
    }
    let mut has_dash_cell = false;
    for cell in trimmed.trim_matches('|').split('|') {
        let c = cell.trim();
        if c.is_empty() {
            continue;
        }
        let inner = c.trim_start_matches(':').trim_end_matches(':');
        if inner.is_empty() || !inner.bytes().all(|b| b == b'-') {
            return false;
        }
        has_dash_cell = true;
    }
    has_dash_cell
}

/// Upper bound for live per-keystroke inline styling (prevents quadratic scans on huge pastes).
const MAX_LIVE_SPAN_BYTES: usize = 64 * 1024;

/// Parses Markdown syntax into styled `Span`s and strikethrough ranges for live editing.
pub fn parse_composer_markdown_spans(src: &str, pal: &Palette) -> ComposerMarkdownSpans {
    if src.is_empty() || src.len() > MAX_LIVE_SPAN_BYTES || !might_contain_markdown(src) {
        return ComposerMarkdownSpans::default();
    }

    let mut spans: Vec<Span> = Vec::new();
    let mut strikes: Vec<(usize, usize, Option<Color>)> = Vec::new();
    let marker_dim = pal.tint(pal.fg_muted, 0.52);
    let url_dim = pal.tint(pal.fg_muted, 0.45);
    let code_bg = pal.bg_elevated;
    let fence_bg = pal.tint(pal.bg_sidebar, 0.72);
    let mention_bg = pal.tint(pal.accent, 0.14);

    let mut in_fence = false;
    let mut offset = 0usize;
    let mut line_idx = 0usize;

    for raw_line_crlf in src.split('\n') {
        let raw_line = raw_line_crlf.strip_suffix('\r').unwrap_or(raw_line_crlf);
        let raw_len = raw_line_crlf.len();
        let line_len = raw_line.len();
        let line_end = offset + line_len;
        let next_offset = offset + raw_len + 1;
        let trimmed = raw_line.trim_start();
        let indent = line_len - trimmed.len();

        // Fenced code block delimiter (```lang)
        if trimmed.starts_with("```") {
            let fence_start = offset + indent;
            let fence_end = fence_start + 3;
            spans.push(Span::new(fence_start, fence_end).mono().color(marker_dim));
            if fence_end < line_end {
                let lang_slice = raw_line[indent + 3..].trim_end();
                if !lang_slice.is_empty() {
                    let lang_end = fence_end + lang_slice.len();
                    spans.push(Span::new(fence_end, lang_end).mono().color(pal.purple));
                }
            }
            in_fence = !in_fence;
            offset = next_offset;
            line_idx += 1;
            continue;
        }

        if in_fence {
            if line_len > 0 {
                spans.push(
                    Span::new(offset, line_end)
                        .mono()
                        .color(pal.fg_mid)
                        .bg(fence_bg, 2.0),
                );
            }
            offset = next_offset;
            line_idx += 1;
            continue;
        }

        // Leading slash command or `!wa` bridge command on line 0
        if line_idx == 0 {
            if raw_line.starts_with('/') && !raw_line.starts_with("//") {
                let cmd_end = raw_line.find(char::is_whitespace).unwrap_or(line_len);
                if cmd_end > 1 {
                    spans.push(Span::new(offset, offset + cmd_end).mono().color(pal.accent));
                    parse_inline(
                        src,
                        offset + cmd_end,
                        line_end,
                        pal,
                        marker_dim,
                        url_dim,
                        code_bg,
                        mention_bg,
                        &mut spans,
                        &mut strikes,
                    );
                    offset = next_offset;
                    line_idx += 1;
                    continue;
                }
            } else if raw_line.starts_with("!wa")
                && raw_line
                    .as_bytes()
                    .get(3)
                    .is_none_or(|b| b.is_ascii_whitespace())
            {
                let mut cmd_end = 3usize;
                if let Some(rest) = raw_line.get(3..).and_then(|r| r.strip_prefix(' ')) {
                    let sub_len = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    if sub_len > 0 {
                        cmd_end = 4 + sub_len;
                    }
                }
                spans.push(
                    Span::new(offset, offset + cmd_end)
                        .mono()
                        .weight(650.0)
                        .color(pal.green),
                );
                offset = next_offset;
                line_idx += 1;
                continue;
            }
        }

        // Block-level prefix styling (Heading, Quote, Bullet/Task/Numbered list)
        let mut content_start = offset;
        if let Some((hash_end, body_start)) = parse_heading_prefix(raw_line) {
            spans.push(Span::new(offset + indent, offset + hash_end).color(marker_dim));
            if offset + body_start < line_end {
                spans.push(
                    Span::new(offset + body_start, line_end)
                        .weight(700.0)
                        .color(pal.fg),
                );
            }
            content_start = offset + body_start;
        } else if let Some((marker_end, body_start)) = parse_quote_prefix(raw_line) {
            spans.push(
                Span::new(offset + indent, offset + marker_end)
                    .weight(650.0)
                    .color(pal.blue),
            );
            if offset + body_start < line_end {
                spans.push(
                    Span::new(offset + body_start, line_end)
                        .italic()
                        .color(pal.fg_mid),
                );
            }
            content_start = offset + body_start;
        } else if let Some((marker_end, body_start)) = parse_list_prefix(raw_line) {
            spans.push(
                Span::new(offset + indent, offset + marker_end)
                    .mono()
                    .weight(650.0)
                    .color(pal.accent),
            );
            content_start = offset + body_start;
        }

        if content_start < line_end {
            parse_inline(
                src,
                content_start,
                line_end,
                pal,
                marker_dim,
                url_dim,
                code_bg,
                mention_bg,
                &mut spans,
                &mut strikes,
            );
        }

        offset = next_offset;
        line_idx += 1;
    }

    ComposerMarkdownSpans {
        spans: Rc::from(spans),
        strikes: Rc::from(strikes),
    }
}

fn might_contain_markdown(src: &str) -> bool {
    src.bytes().any(|b| {
        matches!(
            b,
            b'*' | b'_' | b'~' | b'`' | b'#' | b'>' | b'-' | b'+' | b'[' | b'@' | b'/' | b'!' | b':'
        ) || b.is_ascii_digit()
    })
}

fn parse_heading_prefix(line: &str) -> Option<(usize, usize)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        Some((indent + hashes, indent + hashes + 1))
    } else {
        None
    }
}

fn parse_quote_prefix(line: &str) -> Option<(usize, usize)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    if trimmed.starts_with("> ") {
        Some((indent + 1, indent + 2))
    } else if trimmed == ">" {
        Some((indent + 1, indent + 1))
    } else {
        None
    }
}

fn parse_list_prefix(line: &str) -> Option<(usize, usize)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    // Bullet or task checkbox: `- `, `* `, `+ `, `- [ ] `, `- [x] `
    if let Some(first) = trimmed.as_bytes().first()
        && matches!(first, b'-' | b'*' | b'+')
        && trimmed.as_bytes().get(1) == Some(&b' ')
    {
        let rest = &trimmed[2..];
        if rest.len() >= 4
            && rest.as_bytes()[0] == b'['
            && matches!(rest.as_bytes()[1], b' ' | b'x' | b'X')
            && rest.as_bytes()[2] == b']'
            && rest.as_bytes()[3] == b' '
        {
            return Some((indent + 5, indent + 6));
        }
        return Some((indent + 1, indent + 2));
    }
    // Numbered list: `1. ` .. `999. `
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits)
        && trimmed.as_bytes().get(digits) == Some(&b'.')
        && trimmed.as_bytes().get(digits + 1) == Some(&b' ')
    {
        return Some((indent + digits + 1, indent + digits + 2));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn parse_inline(
    src: &str,
    start: usize,
    end: usize,
    pal: &Palette,
    marker_dim: Color,
    url_dim: Color,
    code_bg: Color,
    mention_bg: Color,
    spans: &mut Vec<Span>,
    strikes: &mut Vec<(usize, usize, Option<Color>)>,
) {
    let bytes = src.as_bytes();
    let mut i = start;

    while i < end {
        let b = bytes[i];

        // Escape sequence `\*` (UTF-8 safe: skip full next scalar, never land mid-char!)
        if b == b'\\' && i + 1 < end {
            let escaped_len = src[i + 1..end]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
            i += 1 + escaped_len;
            continue;
        }

        // Inline code: `` `code` ``
        if b == b'`'
            && let Some(close) = find_byte_in(bytes, i + 1, end, b'`')
            && close > i + 1
        {
            spans.push(Span::new(i, i + 1).mono().color(marker_dim).bg(code_bg, 1.5));
            spans.push(
                Span::new(i + 1, close)
                    .mono()
                    .color(pal.orange)
                    .bg(code_bg, 1.5),
            );
            spans.push(
                Span::new(close, close + 1)
                    .mono()
                    .color(marker_dim)
                    .bg(code_bg, 1.5),
            );
            i = close + 1;
            continue;
        }

        // Markdown link: `[label](url)`
        if b == b'['
            && let Some((label_end, url_end)) = parse_markdown_link(bytes, i, end)
        {
            spans.push(Span::new(i, i + 1).color(url_dim));
            if label_end > i + 1 {
                spans.push(Span::new(i + 1, label_end).color(pal.blue).underline(pal.blue));
            }
            spans.push(Span::new(label_end, url_end).color(url_dim));
            i = url_end;
            continue;
        }

        // Bare URL: `https://...` or `http://...`
        if b == b'h'
            && is_word_boundary_before(src, start, i)
            && (src[i..end].starts_with("https://") || src[i..end].starts_with("http://"))
        {
            let url_end = scan_bare_url_end(src, i, end);
            if url_end > i + 8 {
                spans.push(Span::new(i, url_end).color(pal.blue).underline(pal.blue));
                i = url_end;
                continue;
            }
        }

        // Bold + Italic: `***text***`
        if b == b'*'
            && i + 2 < end
            && bytes[i + 1] == b'*'
            && bytes[i + 2] == b'*'
            && let Some(close) = find_delim(src, bytes, i + 3, end, b"***")
            && close > i + 3
            && !bytes[i + 3].is_ascii_whitespace()
            && !bytes[close - 1].is_ascii_whitespace()
        {
            spans.push(Span::new(i, i + 3).color(marker_dim));
            spans.push(Span::new(i + 3, close).weight(700.0).italic());
            spans.push(Span::new(close, close + 3).color(marker_dim));
            i = close + 3;
            continue;
        }

        // Bold: `**text**`
        if b == b'*'
            && i + 1 < end
            && bytes[i + 1] == b'*'
            && let Some(close) = find_delim(src, bytes, i + 2, end, b"**")
            && close > i + 2
            && !bytes[i + 2].is_ascii_whitespace()
            && !bytes[close - 1].is_ascii_whitespace()
        {
            spans.push(Span::new(i, i + 2).color(marker_dim));
            spans.push(Span::new(i + 2, close).weight(700.0));
            spans.push(Span::new(close, close + 2).color(marker_dim));
            i = close + 2;
            continue;
        }

        // Strikethrough: `~~text~~`
        if b == b'~'
            && i + 1 < end
            && bytes[i + 1] == b'~'
            && let Some(close) = find_delim(src, bytes, i + 2, end, b"~~")
            && close > i + 2
            && !bytes[i + 2].is_ascii_whitespace()
            && !bytes[close - 1].is_ascii_whitespace()
        {
            spans.push(Span::new(i, i + 2).color(marker_dim));
            spans.push(Span::new(i + 2, close).color(pal.fg_muted));
            strikes.push((i + 2, close, Some(pal.fg_muted)));
            spans.push(Span::new(close, close + 2).color(marker_dim));
            i = close + 2;
            continue;
        }

        // Italic: `*text*` or word-boundary `_text_` (never matches `snake_case_id`)
        if (b == b'*' || (b == b'_' && is_word_boundary_before(src, start, i)))
            && i + 1 < end
            && bytes[i + 1] != b
            && !bytes[i + 1].is_ascii_whitespace()
            && let Some(close) = find_single_italic_close(src, bytes, i + 1, end, b)
            && close > i + 1
        {
            spans.push(Span::new(i, i + 1).color(marker_dim));
            spans.push(Span::new(i + 1, close).italic());
            spans.push(Span::new(close, close + 1).color(marker_dim));
            i = close + 1;
            continue;
        }

        // Mentions: `@room` or `@handle` at start or after whitespace / opening paren
        if b == b'@' && is_mention_boundary_before(bytes, start, i) {
            let m_end = scan_mention_end(src, i + 1, end);
            if m_end > i + 1 {
                spans.push(
                    Span::new(i, m_end)
                        .weight(600.0)
                        .color(pal.accent)
                        .bg(mention_bg, 2.0),
                );
                i = m_end;
                continue;
            }
        }

        // Advance to next UTF-8 character boundary
        let ch_len = src[i..end]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        i += ch_len;
    }
}

fn find_byte_in(bytes: &[u8], start: usize, end: usize, needle: u8) -> Option<usize> {
    (start..end).find(|&idx| bytes[idx] == needle)
}

fn find_delim(src: &str, bytes: &[u8], start: usize, end: usize, delim: &[u8]) -> Option<usize> {
    let dlen = delim.len();
    if end < start + dlen {
        return None;
    }
    let mut i = start;
    while i + dlen <= end {
        if bytes[i] == b'\\' && i + 1 < end {
            let next_len = src[i + 1..end].chars().next().map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }
        if &bytes[i..i + dlen] == delim {
            return Some(i);
        }
        i += src[i..end].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn find_single_italic_close(
    src: &str,
    bytes: &[u8],
    start: usize,
    end: usize,
    delim: u8,
) -> Option<usize> {
    let mut i = start;
    while i < end {
        if bytes[i] == b'\\' && i + 1 < end {
            let next_len = src[i + 1..end].chars().next().map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }
        if bytes[i] == delim {
            // Skip double markers (`**`, `__`)
            if i + 1 < end && bytes[i + 1] == delim {
                i += 2;
                continue;
            }
            if bytes[i - 1].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if delim == b'_' && !is_word_boundary_after(src, i + 1, end) {
                i += 1;
                continue;
            }
            return Some(i);
        }
        i += src[i..end].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn parse_markdown_link(bytes: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let close_bracket = find_byte_in(bytes, start + 1, end, b']')?;
    if close_bracket + 2 >= end || bytes[close_bracket + 1] != b'(' {
        return None;
    }
    let close_paren = find_byte_in(bytes, close_bracket + 2, end, b')')?;
    if close_paren <= close_bracket + 2 {
        return None;
    }
    Some((close_bracket, close_paren + 1))
}

fn scan_bare_url_end(src: &str, start: usize, end: usize) -> usize {
    let mut cur = start;
    for (rel, ch) in src[start..end].char_indices() {
        if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'') {
            break;
        }
        cur = start + rel + ch.len_utf8();
    }
    // Trim common sentence-ending punctuation
    while cur > start
        && matches!(
            src.as_bytes()[cur - 1],
            b'.' | b',' | b';' | b':' | b'!' | b'?' | b')'
        )
    {
        cur -= 1;
    }
    cur
}

fn is_word_boundary_before(src: &str, start: usize, idx: usize) -> bool {
    if idx <= start {
        return true;
    }
    src[start..idx]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

fn is_word_boundary_after(src: &str, idx: usize, end: usize) -> bool {
    if idx >= end {
        return true;
    }
    src[idx..end]
        .chars()
        .next()
        .is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

fn is_mention_boundary_before(bytes: &[u8], start: usize, idx: usize) -> bool {
    if idx <= start {
        return true;
    }
    matches!(bytes[idx - 1], b' ' | b'\t' | b'(' | b'[' | b',' | b';')
}

fn scan_mention_end(src: &str, start: usize, end: usize) -> usize {
    let mut cur = start;
    for (rel, ch) in src[start..end].char_indices() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':') {
            cur = start + rel + ch.len_utf8();
        } else {
            break;
        }
    }
    while cur > start && matches!(src.as_bytes()[cur - 1], b'.' | b':') {
        cur -= 1;
    }
    cur
}
