// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Smart Markdown editing primitives and keyboard handling for RuneChat composers.
//!
//! Covers toggle-aware inline wrapping, multi-line list/quote prefixing, smart list
//! continuation & empty-item exit, `Tab`/`Shift+Tab` indenting, delimiter selection
//! wrapping, URL paste-over-selection, and conflict-free formatting shortcuts.

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::cmd_char;
use crate::state::UiState;

use super::autocomplete::handle_autocomplete_key;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinePrefixKind {
    Bullet,
    Numbered,
    Quote,
}

/// Clamps a byte index to a valid UTF-8 character boundary within `s`.
pub(crate) fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Returns the ordered `(lo, hi)` UTF-8 selection bounds in `edit`.
fn selection_bounds(edit: &TextEdit) -> (usize, usize) {
    let len = edit.text.len();
    let lo = clamp_char_boundary(&edit.text, edit.anchor.min(edit.focus).min(len));
    let hi = clamp_char_boundary(&edit.text, edit.anchor.max(edit.focus).min(len));
    (lo, hi)
}

/// Applies a full-buffer edit on the undo stack while placing selection at `(anchor, focus)`.
fn apply_buffer(edit: &mut TextEdit, next: String, anchor: usize, focus: usize) {
    let a = clamp_char_boundary(&next, anchor);
    let f = clamp_char_boundary(&next, focus);
    edit.replace_text_recorded(next);
    edit.anchor = a;
    edit.focus = f;
}

/// Toggle-wraps the active selection (or the word under the caret) with `prefix`/`suffix`.
///
/// - If already wrapped (inside or around selection), cleanly unwraps.
/// - If selection is empty inside a word, wraps that word.
/// - If selection is empty in whitespace, inserts `prefix + suffix` with caret centered.
pub fn toggle_wrap_edit(edit: &mut TextEdit, prefix: &str, suffix: &str) {
    let (mut lo, mut hi) = selection_bounds(edit);
    let text = edit.text.clone();

    // 1. Check if the selection itself includes `prefix..suffix`
    if hi > lo {
        let sel = &text[lo..hi];
        if sel.len() >= prefix.len() + suffix.len()
            && sel.starts_with(prefix)
            && sel.ends_with(suffix)
        {
            let inner = &sel[prefix.len()..sel.len() - suffix.len()];
            let mut next = String::with_capacity(text.len() - prefix.len() - suffix.len());
            next.push_str(&text[..lo]);
            next.push_str(inner);
            next.push_str(&text[hi..]);
            apply_buffer(edit, next, lo, lo + inner.len());
            return;
        }
    }

    // 2. If empty selection inside a word, expand to word boundaries (inline markers only)
    let is_inline = !prefix.contains('\n') && !suffix.contains('\n');
    if lo == hi
        && is_inline
        && let Some((w_lo, w_hi)) = word_range_at(&text, lo)
    {
        lo = w_lo;
        hi = w_hi;
    }

    // 3. Check if text immediately surrounding `[lo..hi]` already has `prefix` & `suffix`.
    //    For single `*` italic, require an odd `*` run on both sides (1 or 3) so `Ctrl+I`
    //    inside `**bold**` upgrades to `***bold***` instead of downgrading to `*bold*`.
    let surrounding_matches = lo >= prefix.len()
        && hi + suffix.len() <= text.len()
        && text[..lo].ends_with(prefix)
        && text[hi..].starts_with(suffix)
        && if prefix == "*" && suffix == "*" {
            let left_stars = text[..lo].bytes().rev().take_while(|&b| b == b'*').count();
            let right_stars = text[hi..].bytes().take_while(|&b| b == b'*').count();
            left_stars % 2 == 1 && right_stars % 2 == 1
        } else {
            true
        };
    if surrounding_matches {
        let start = lo - prefix.len();
        let end = hi + suffix.len();
        let mut next = String::with_capacity(text.len() - prefix.len() - suffix.len());
        next.push_str(&text[..start]);
        next.push_str(&text[lo..hi]);
        next.push_str(&text[end..]);
        apply_buffer(edit, next, start, start + (hi - lo));
        return;
    }

    // 4. Wrap `[lo..hi]` (if empty, place caret cleanly between prefix and suffix)
    let mut next = String::with_capacity(text.len() + prefix.len() + suffix.len());
    next.push_str(&text[..lo]);
    next.push_str(prefix);
    next.push_str(&text[lo..hi]);
    next.push_str(suffix);
    next.push_str(&text[hi..]);
    let inner_start = lo + prefix.len();
    let inner_end = inner_start + (hi - lo);
    if lo == hi {
        apply_buffer(edit, next, inner_start, inner_start);
    } else {
        apply_buffer(edit, next, inner_start, inner_end);
    }
}

/// Toggles `- `, `1. `, or `> ` across all lines touched by the selection (or current line).
pub fn toggle_line_prefix_edit(edit: &mut TextEdit, kind: LinePrefixKind) {
    let (lo, hi) = selection_bounds(edit);
    let text = edit.text.clone();
    let block_start = text[..lo].rfind('\n').map_or(0, |p| p + 1);
    let block_end = text[hi..].find('\n').map_or(text.len(), |p| hi + p);

    let block = &text[block_start..block_end];
    let lines: Vec<&str> = block.split('\n').collect();
    let non_empty_count = lines.iter().filter(|l| !l.trim().is_empty()).count();
    let all_have = if non_empty_count == 0 {
        lines.iter().all(|l| line_has_prefix(l, kind))
    } else {
        lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .all(|l| line_has_prefix(l, kind))
    };

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len());
    let mut num = 1usize;
    for line in &lines {
        if all_have {
            out_lines.push(strip_line_prefix(line, kind).to_owned());
        } else if non_empty_count > 0 && line.trim().is_empty() {
            out_lines.push(String::new());
        } else {
            let trimmed = line.trim_start();
            let indent_len = line.len() - trimmed.len();
            let indent = &line[..indent_len];
            // Strip an existing competing list/quote prefix before applying the new kind
            let stripped = strip_any_list_or_quote_prefix(trimmed);
            let prefix = match kind {
                LinePrefixKind::Bullet => "- ".to_owned(),
                LinePrefixKind::Numbered => {
                    let s = format!("{num}. ");
                    num += 1;
                    s
                }
                LinePrefixKind::Quote => "> ".to_owned(),
            };
            out_lines.push(format!("{indent}{prefix}{stripped}"));
        }
    }

    let replacement = out_lines.join("\n");
    let mut next = String::with_capacity(text.len() + replacement.len());
    next.push_str(&text[..block_start]);
    next.push_str(&replacement);
    next.push_str(&text[block_end..]);

    if lo == hi && lines.len() == 1 {
        let delta = replacement.len() as isize - block.len() as isize;
        let new_pos = (lo as isize + delta).clamp(block_start as isize, (block_start + replacement.len()) as isize) as usize;
        apply_buffer(edit, next, new_pos, new_pos);
    } else {
        apply_buffer(edit, next, block_start, block_start + replacement.len());
    }
}

/// Inserts a Markdown link `[label](url)` using selection and/or a pasted URL.
pub fn insert_link_edit(edit: &mut TextEdit, url: Option<&str>) {
    let (lo, hi) = selection_bounds(edit);
    let text = edit.text.clone();
    let sel = &text[lo..hi];

    let (snippet, new_anchor, new_focus) = match (sel.is_empty(), url) {
        (false, Some(u)) => {
            let s = format!("[{sel}]({u})");
            let end = lo + s.len();
            (s, end, end)
        }
        (false, None) => {
            let placeholder = "https://";
            let s = format!("[{sel}]({placeholder})");
            let url_start = lo + 1 + sel.len() + 2;
            (s, url_start, url_start + placeholder.len())
        }
        (true, Some(u)) => {
            let label = "link";
            let s = format!("[{label}]({u})");
            (s, lo + 1, lo + 1 + label.len())
        }
        (true, None) => {
            let label = "text";
            let s = format!("[{label}](https://)");
            (s, lo + 1, lo + 1 + label.len())
        }
    };

    let mut next = String::with_capacity(text.len() + snippet.len());
    next.push_str(&text[..lo]);
    next.push_str(&snippet);
    next.push_str(&text[hi..]);
    apply_buffer(edit, next, new_anchor, new_focus);
}

/// Smart newline handler for lists and blockquotes.
///
/// - On a populated item (`- foo`, `1. foo`, `> foo`, `- [ ] foo`), inserts `\n` + next marker.
/// - On an empty item (`- `, `2. `, `> `), clears the marker so the user cleanly exits the list.
/// - Returns `true` when handled; `false` to let Rune insert a normal newline.
pub fn smart_newline_edit(edit: &mut TextEdit) -> bool {
    let (lo, hi) = selection_bounds(edit);
    if lo != hi {
        return false;
    }
    let text = edit.text.clone();
    let line_start = text[..lo].rfind('\n').map_or(0, |p| p + 1);
    let line_end = text[lo..].find('\n').map_or(text.len(), |p| lo + p);
    let line_full = &text[line_start..line_end];
    let before_caret = &text[line_start..lo];

    let Some(parsed) = parse_continuable_prefix(before_caret) else {
        return false;
    };

    // Caret must be at or after the marker end
    let prefix_end_abs = line_start + parsed.prefix_len;
    if lo < prefix_end_abs {
        return false;
    }

    // Empty item: pressing newline exits the list/quote by removing the marker
    if line_full[parsed.prefix_len..].trim().is_empty() {
        let mut next = String::with_capacity(text.len());
        next.push_str(&text[..line_start]);
        next.push_str(&text[line_end..]);
        apply_buffer(edit, next, line_start, line_start);
        return true;
    }

    let cont = format!("\n{}", parsed.next_prefix);
    let mut next = String::with_capacity(text.len() + cont.len());
    next.push_str(&text[..lo]);
    next.push_str(&cont);
    next.push_str(&text[lo..]);
    let pos = lo + cont.len();
    apply_buffer(edit, next, pos, pos);
    true
}

/// Smart `Backspace`: removes an entire empty list/quote prefix (`- `, `1. `, `> `) in one stroke.
pub fn smart_backspace_edit(edit: &mut TextEdit) -> bool {
    let (lo, hi) = selection_bounds(edit);
    if lo != hi {
        return false;
    }
    let text = edit.text.clone();
    let line_start = text[..lo].rfind('\n').map_or(0, |p| p + 1);
    let before_caret = &text[line_start..lo];
    let Some(parsed) = parse_continuable_prefix(before_caret) else {
        return false;
    };
    if before_caret.len() != parsed.prefix_len {
        return false;
    }

    // Keep indentation if indented; otherwise remove the whole prefix back to line_start
    let keep_end = if parsed.indent_len > 0 {
        line_start + parsed.indent_len
    } else {
        line_start
    };
    let mut next = String::with_capacity(text.len());
    next.push_str(&text[..keep_end]);
    next.push_str(&text[lo..]);
    apply_buffer(edit, next, keep_end, keep_end);
    true
}

/// Indents or dedents list/quote lines touched by the caret/selection by 2 spaces.
/// Returns `false` if no touched line is a list or quote item (keeps Tab non-intrusive).
pub fn indent_list_lines_edit(edit: &mut TextEdit, dedent: bool) -> bool {
    let (lo, hi) = selection_bounds(edit);
    let text = edit.text.clone();
    let block_start = text[..lo].rfind('\n').map_or(0, |p| p + 1);
    let block_end = text[hi..].find('\n').map_or(text.len(), |p| hi + p);
    let block = &text[block_start..block_end];
    let lines: Vec<&str> = block.split('\n').collect();

    if !lines.iter().any(|l| parse_continuable_prefix(l).is_some()) {
        return false;
    }

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len());
    let mut first_delta: isize = 0;
    for (idx, line) in lines.iter().enumerate() {
        if dedent {
            let removed = if line.starts_with("  ") {
                2
            } else if line.starts_with('\t') || line.starts_with(' ') {
                1
            } else {
                0
            };
            if idx == 0 {
                first_delta = -(removed as isize);
            }
            out_lines.push(line[removed..].to_owned());
        } else {
            if idx == 0 {
                first_delta = 2;
            }
            out_lines.push(format!("  {line}"));
        }
    }

    let replacement = out_lines.join("\n");
    let mut next = String::with_capacity(text.len() + replacement.len());
    next.push_str(&text[..block_start]);
    next.push_str(&replacement);
    next.push_str(&text[block_end..]);

    if lo == hi && lines.len() == 1 {
        let pos = (lo as isize + first_delta).max(block_start as isize) as usize;
        apply_buffer(edit, next, pos, pos);
    } else {
        apply_buffer(edit, next, block_start, block_start + replacement.len());
    }
    true
}

/// If text is selected and the user presses `*`, `` ` ``, or `~`, wraps the selection
/// instead of overwriting it (keeping the inner text selected so pressing `*` twice gives `**...**`).
pub fn try_wrap_selection_delimiter(edit: &mut TextEdit, ch: &str) -> bool {
    let (lo, hi) = selection_bounds(edit);
    if lo == hi {
        return false;
    }
    let (prefix, suffix) = match ch {
        "*" => ("*", "*"),
        "`" => ("`", "`"),
        "~" => ("~~", "~~"),
        _ => return false,
    };
    let text = edit.text.clone();
    let mut next = String::with_capacity(text.len() + prefix.len() + suffix.len());
    next.push_str(&text[..lo]);
    next.push_str(prefix);
    next.push_str(&text[lo..hi]);
    next.push_str(suffix);
    next.push_str(&text[hi..]);
    let inner_start = lo + prefix.len();
    apply_buffer(edit, next, inner_start, inner_start + (hi - lo));
    true
}

/// When pasting a clean single-line `http(s)://…` URL over selected text, turns it into `[selected](url)`.
pub fn try_paste_url_over_selection(edit: &mut TextEdit, pasted: &str) -> bool {
    let (lo, hi) = selection_bounds(edit);
    if lo == hi {
        return false;
    }
    let sel = &edit.text[lo..hi];
    if sel.contains('\n') || sel.starts_with("http://") || sel.starts_with("https://") {
        return false;
    }
    let url = pasted.trim();
    if !(url.starts_with("http://") || url.starts_with("https://"))
        || url.len() < 10
        || url.chars().any(char::is_whitespace)
    {
        return false;
    }
    insert_link_edit(edit, Some(url));
    true
}

/// Unified key handler for both the inline composer (`focus_sheet = false`) and Focus Sheet (`true`).
pub fn handle_composer_key(st: &mut UiState, ev: &KeyEvent, tx: &mut Tx, focus_sheet: bool) -> bool {
    if handle_autocomplete_key(st, ev, tx) {
        return true;
    }

    // Enter handling: strict spatial contract (Inline Enter = Send; Focus Sheet Enter = Newline; Ctrl+Enter = Send anywhere)
    if ev.key == Key::Enter {
        if ev.mods.ctrl || ev.mods.cmd {
            st.send_current_message(tx);
            return true;
        }
        if focus_sheet {
            if smart_newline_edit(&mut st.composer_edit) {
                st.notify_typing_activity();
                return true;
            }
            return false;
        }
        if ev.mods.shift || ev.mods.alt {
            if smart_newline_edit(&mut st.composer_edit) {
                st.notify_typing_activity();
                return true;
            }
            return false;
        }
        st.send_current_message(tx);
        return true;
    }

    // Formatting shortcuts on `composer_edit`
    if handle_formatting_shortcuts(&mut st.composer_edit, ev) {
        st.notify_typing_activity();
        return true;
    }

    // Smart Backspace on empty list/quote marker
    if ev.key == Key::Backspace
        && !ev.mods.ctrl
        && !ev.mods.cmd
        && !ev.mods.alt
        && smart_backspace_edit(&mut st.composer_edit)
    {
        st.notify_typing_activity();
        return true;
    }

    // Tab / Shift+Tab indents or dedents list/quote items
    if ev.key == Key::Tab
        && !ev.mods.ctrl
        && !ev.mods.cmd
        && !ev.mods.alt
        && indent_list_lines_edit(&mut st.composer_edit, ev.mods.shift)
    {
        st.notify_typing_activity();
        return true;
    }

    // Wrap-selection on `*`, `` ` ``, `~`
    if !ev.mods.ctrl
        && !ev.mods.cmd
        && !ev.mods.alt
        && let Key::Text(ref t) = ev.key
        && try_wrap_selection_delimiter(&mut st.composer_edit, t)
    {
        st.notify_typing_activity();
        return true;
    }

    // Up arrow on empty inline composer edits last own message
    if !focus_sheet && ev.key == Key::Up && st.composer_edit.text.is_empty() {
        return st.start_edit_last_own_message(tx);
    }

    false
}

/// Smart key handler for the thread reply composer (formatting shortcuts + smart list Shift+Enter).
pub fn handle_thread_composer_key(st: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Enter {
        if ev.mods.ctrl || ev.mods.cmd {
            st.send_thread_message(tx);
            return true;
        }
        if ev.mods.shift || ev.mods.alt {
            return smart_newline_edit(&mut st.thread_composer_edit);
        }
        st.send_thread_message(tx);
        return true;
    }
    if handle_formatting_shortcuts(&mut st.thread_composer_edit, ev) {
        return true;
    }
    if ev.key == Key::Backspace
        && !ev.mods.ctrl
        && !ev.mods.cmd
        && !ev.mods.alt
        && smart_backspace_edit(&mut st.thread_composer_edit)
    {
        return true;
    }
    if ev.key == Key::Tab
        && !ev.mods.ctrl
        && !ev.mods.cmd
        && !ev.mods.alt
        && indent_list_lines_edit(&mut st.thread_composer_edit, ev.mods.shift)
    {
        return true;
    }
    if !ev.mods.ctrl
        && !ev.mods.cmd
        && !ev.mods.alt
        && let Key::Text(ref t) = ev.key
        && try_wrap_selection_delimiter(&mut st.thread_composer_edit, t)
    {
        return true;
    }
    false
}

fn handle_formatting_shortcuts(edit: &mut TextEdit, ev: &KeyEvent) -> bool {
    let Some(ch) = cmd_char(ev) else {
        return false;
    };
    if ev.mods.alt {
        return false;
    }
    match ch {
        'b' if !ev.mods.shift => {
            toggle_wrap_edit(edit, "**", "**");
            true
        }
        'i' if !ev.mods.shift => {
            toggle_wrap_edit(edit, "*", "*");
            true
        }
        'e' if !ev.mods.shift => {
            toggle_wrap_edit(edit, "`", "`");
            true
        }
        'x' if ev.mods.shift => {
            toggle_wrap_edit(edit, "~~", "~~");
            true
        }
        'c' if ev.mods.shift => {
            toggle_wrap_edit(edit, "```\n", "\n```");
            true
        }
        'u' if ev.mods.shift => {
            insert_link_edit(edit, None);
            true
        }
        '8' | '*' if ev.mods.shift => {
            toggle_line_prefix_edit(edit, LinePrefixKind::Bullet);
            true
        }
        '7' | '&' if ev.mods.shift => {
            toggle_line_prefix_edit(edit, LinePrefixKind::Numbered);
            true
        }
        '9' | '(' if ev.mods.shift => {
            toggle_line_prefix_edit(edit, LinePrefixKind::Quote);
            true
        }
        _ => false,
    }
}

struct ContinuablePrefix {
    indent_len: usize,
    prefix_len: usize,
    next_prefix: String,
}

fn parse_continuable_prefix(line: &str) -> Option<ContinuablePrefix> {
    let trimmed = line.trim_start();
    let indent_len = line.len() - trimmed.len();
    let indent = &line[..indent_len];

    // Task checkbox `- [ ] ` / `- [x] `
    if let Some(first) = trimmed.as_bytes().first()
        && matches!(first, b'-' | b'*' | b'+')
        && trimmed.as_bytes().get(1) == Some(&b' ')
    {
        let marker = *first as char;
        let rest = &trimmed[2..];
        if rest.len() >= 4
            && rest.as_bytes()[0] == b'['
            && matches!(rest.as_bytes()[1], b' ' | b'x' | b'X')
            && rest.as_bytes()[2] == b']'
            && rest.as_bytes()[3] == b' '
        {
            return Some(ContinuablePrefix {
                indent_len,
                prefix_len: indent_len + 6,
                next_prefix: format!("{indent}{marker} [ ] "),
            });
        }
        return Some(ContinuablePrefix {
            indent_len,
            prefix_len: indent_len + 2,
            next_prefix: format!("{indent}{marker} "),
        });
    }

    // Blockquote `> `
    if trimmed.starts_with("> ") {
        return Some(ContinuablePrefix {
            indent_len,
            prefix_len: indent_len + 2,
            next_prefix: format!("{indent}> "),
        });
    }

    // Numbered list `N. `
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits)
        && trimmed.as_bytes().get(digits) == Some(&b'.')
        && trimmed.as_bytes().get(digits + 1) == Some(&b' ')
        && let Ok(n) = trimmed[..digits].parse::<usize>()
    {
        return Some(ContinuablePrefix {
            indent_len,
            prefix_len: indent_len + digits + 2,
            next_prefix: format!("{indent}{}. ", n + 1),
        });
    }

    None
}

fn line_has_prefix(line: &str, kind: LinePrefixKind) -> bool {
    let trimmed = line.trim_start();
    match kind {
        LinePrefixKind::Bullet => {
            trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ")
        }
        LinePrefixKind::Quote => trimmed.starts_with("> "),
        LinePrefixKind::Numbered => {
            let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
            (1..=4).contains(&digits)
                && trimmed.as_bytes().get(digits) == Some(&b'.')
                && trimmed.as_bytes().get(digits + 1) == Some(&b' ')
        }
    }
}

fn strip_line_prefix(line: &str, kind: LinePrefixKind) -> String {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    let rest = match kind {
        LinePrefixKind::Bullet => trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
            .unwrap_or(trimmed),
        LinePrefixKind::Quote => trimmed.strip_prefix("> ").unwrap_or(trimmed),
        LinePrefixKind::Numbered => {
            let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
            if (1..=4).contains(&digits)
                && trimmed.as_bytes().get(digits) == Some(&b'.')
                && trimmed.as_bytes().get(digits + 1) == Some(&b' ')
            {
                &trimmed[digits + 2..]
            } else {
                trimmed
            }
        }
    };
    format!("{indent}{rest}")
}

fn strip_any_list_or_quote_prefix(trimmed: &str) -> &str {
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
        .or_else(|| trimmed.strip_prefix("> "))
    {
        return rest;
    }
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits)
        && trimmed.as_bytes().get(digits) == Some(&b'.')
        && trimmed.as_bytes().get(digits + 1) == Some(&b' ')
    {
        return &trimmed[digits + 2..];
    }
    trimmed
}

fn word_range_at(text: &str, pos: usize) -> Option<(usize, usize)> {
    let pos = clamp_char_boundary(text, pos);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';

    let mut lo = pos;
    for (idx, ch) in text[..pos].char_indices().rev() {
        if is_word(ch) {
            lo = idx;
        } else {
            break;
        }
    }

    let mut hi = pos;
    for (rel, ch) in text[pos..].char_indices() {
        if is_word(ch) {
            hi = pos + rel + ch.len_utf8();
        } else {
            break;
        }
    }

    (hi > lo).then_some((lo, hi))
}
