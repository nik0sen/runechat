// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Matrix `org.matrix.custom.html` (`formatted_body`) to clean Markdown converter.
//!
//! Handles Element, Gomuks, and mautrix-whatsapp formatted HTML safely without unsafe code:
//! - Strips legacy `<mx-reply>...</mx-reply>` fallbacks (we render native reply quote chips)
//! - Strips `<p data-mx-forwarded-notice>...</p>` (we render a clean `↷ Forwarded` badge)
//! - Detects `<span data-mx-spoiler>` spoilers
//! - Converts `<strong>`/`<b>`, `<em>`/`<i>`, `<del>`/`<s>`, `<code>`, `<pre><code>`,
//!   `<blockquote>`, `<a href>`, `<br>`, `<p>`, `<h1>`..`<h6>`, `<ul>`/`<ol>`/`<li>`, `<hr>`
//! - Decodes standard HTML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, numeric `&#...;`)

#[derive(Debug, Clone)]
pub struct ConvertedHtml {
    pub markdown: String,
    pub has_spoiler: bool,
    pub is_forwarded: bool,
}

pub fn matrix_html_to_markdown(html: &str) -> ConvertedHtml {
    let mut has_spoiler = false;
    let mut is_forwarded = false;

    // 1. Strip <mx-reply>...</mx-reply>
    let cleaned = strip_tag_block(html, "mx-reply");

    // 2. Detect & strip <p data-mx-forwarded-notice>...</p>
    let cleaned = if cleaned.contains("data-mx-forwarded-notice") {
        is_forwarded = true;
        strip_forwarded_notice(&cleaned)
    } else {
        cleaned
    };

    let mut out = String::with_capacity(cleaned.len() + 16);
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    let mut in_pre = false;
    let mut in_code = false;
    let mut in_blockquote = false;
    let mut list_stack: Vec<Option<usize>> = Vec::new(); // None = ul, Some(n) = ol counter
    let mut link_href_stack: Vec<Option<String>> = Vec::new();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            let Some(rel_end) = cleaned[i..].find('>') else {
                out.push('<');
                i += 1;
                continue;
            };
            let raw_tag = &cleaned[i + 1..i + rel_end];
            i += rel_end + 1;

            let trimmed = raw_tag.trim();
            if trimmed.is_empty() || trimmed.starts_with('!') {
                continue;
            }
            let is_closing = trimmed.starts_with('/');
            let is_self_closing = trimmed.ends_with('/');
            let inner = trimmed
                .trim_start_matches('/')
                .trim_end_matches('/')
                .trim();
            let mut parts = inner.splitn(2, |c: char| c.is_ascii_whitespace());
            let tag_name = parts.next().unwrap_or("").to_ascii_lowercase();
            let attrs = parts.next().unwrap_or("");

            match tag_name.as_str() {
                "br" => {
                    if in_blockquote {
                        out.push_str("\n> ");
                    } else {
                        out.push_str("  \n");
                    }
                }
                "hr" => {
                    if !out.ends_with('\n') && !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str("---\n");
                }
                "p" | "div" => {
                    if is_closing {
                        if !out.ends_with("\n\n") && !out.is_empty() {
                            if out.ends_with('\n') {
                                out.push('\n');
                            } else {
                                out.push_str("\n\n");
                            }
                        }
                    } else if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    let level = tag_name.as_bytes()[1].saturating_sub(b'0').clamp(1, 6) as usize;
                    if !is_closing {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        for _ in 0..level {
                            out.push('#');
                        }
                        out.push(' ');
                    } else if !out.ends_with('\n') {
                        out.push_str("\n\n");
                    }
                }
                "strong" | "b" => {
                    if !in_pre && !in_code {
                        out.push_str("**");
                    }
                }
                "em" | "i" => {
                    if !in_pre && !in_code {
                        out.push('*');
                    }
                }
                "del" | "s" | "strike" => {
                    if !in_pre && !in_code {
                        out.push_str("~~");
                    }
                }
                "pre" => {
                    if !is_closing {
                        in_pre = true;
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        // Check if immediately followed by <code class="language-...">
                        let lang = peek_code_lang(&cleaned[i..]).unwrap_or_default();
                        out.push_str("```");
                        out.push_str(&lang);
                        out.push('\n');
                    } else {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str("```\n");
                        in_pre = false;
                    }
                }
                "code" => {
                    if in_pre {
                        // Handled by <pre>
                    } else if !is_closing {
                        in_code = true;
                        out.push('`');
                    } else {
                        in_code = false;
                        out.push('`');
                    }
                }
                "blockquote" => {
                    if !is_closing {
                        in_blockquote = true;
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str("> ");
                    } else {
                        in_blockquote = false;
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                }
                "ul" => {
                    if !is_closing {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        list_stack.push(None);
                    } else {
                        list_stack.pop();
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                }
                "ol" => {
                    if !is_closing {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        let start = extract_attr(attrs, "start")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1);
                        list_stack.push(Some(start));
                    } else {
                        list_stack.pop();
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                }
                "li" => {
                    if !is_closing {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        let indent = list_stack.len().saturating_sub(1) * 2;
                        for _ in 0..indent {
                            out.push(' ');
                        }
                        match list_stack.last_mut() {
                            Some(Some(num)) => {
                                out.push_str(&format!("{num}. "));
                                *num += 1;
                            }
                            _ => {
                                out.push_str("- ");
                            }
                        }
                    } else if !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                "a" => {
                    if !is_closing && !is_self_closing {
                        let href = extract_attr(attrs, "href")
                            .map(|h| decode_html_entities(&h))
                            .filter(|h| {
                                h.starts_with("http://")
                                    || h.starts_with("https://")
                                    || h.starts_with("mailto:")
                            });
                        if href.is_some() {
                            out.push('[');
                        }
                        link_href_stack.push(href);
                    } else if is_closing
                        && let Some(Some(href)) = link_href_stack.pop()
                    {
                        out.push_str("](");
                        out.push_str(&href);
                        out.push(')');
                    }
                }
                "span" => {
                    if !is_closing && attrs.contains("data-mx-spoiler") {
                        has_spoiler = true;
                        out.push_str("||");
                    } else if is_closing && has_spoiler && !out.ends_with("||") {
                        // Best-effort close marker
                    }
                }
                _ => {}
            }
        } else {
            let next_tag = cleaned[i..].find('<').map(|o| i + o).unwrap_or(bytes.len());
            let chunk = &cleaned[i..next_tag];
            i = next_tag;
            let decoded = decode_html_entities(chunk);
            if in_pre || in_code {
                out.push_str(&decoded);
            } else if in_blockquote {
                out.push_str(&decoded.replace('\n', "\n> "));
            } else {
                out.push_str(&decoded);
            }
        }
    }

    // Collapse excessive trailing newlines
    let markdown = out.trim_matches('\n').to_owned();
    ConvertedHtml {
        markdown,
        has_spoiler,
        is_forwarded,
    }
}

/// Strips legacy Matrix fallback reply quotes (`> <@user> ...\n\nactual message`) from plain `body`.
pub fn strip_plain_reply_fallback(body: &str, has_reply_relation: bool) -> &str {
    if !has_reply_relation || !body.starts_with("> ") {
        return body;
    }
    let mut offset = 0usize;
    let mut saw_quote = false;
    for line in body.split_inclusive('\n') {
        if line.starts_with('>') {
            saw_quote = true;
            offset += line.len();
        } else if saw_quote && line.trim().is_empty() {
            offset += line.len();
            break;
        } else {
            break;
        }
    }
    if saw_quote && offset < body.len() {
        body[offset..].trim_start_matches('\n')
    } else {
        body
    }
}

/// Strips leading forwarded notice lines (`↷ Forwarded`, `↷ Forwarded message`,
/// `↷ Forwarded many times`, etc., with optional `*`/`_` markdown emphasis wrappers)
/// from plain text or converted markdown when we render a dedicated badge.
pub fn strip_forwarded_prefix(body: &str) -> &str {
    let trimmed = body.trim_start();
    // Handle optional markdown emphasis around the forwarded notice (`*↷ Forwarded message*`)
    let (inner, had_wrap) = if let Some(rest) = trimmed.strip_prefix('*') {
        (rest, Some('*'))
    } else if let Some(rest) = trimmed.strip_prefix('_') {
        (rest, Some('_'))
    } else {
        (trimmed, None)
    };

    let after_arrow = inner
        .strip_prefix("↷ Forwarded")
        .or_else(|| inner.strip_prefix("↪ Forwarded"));
    let Some(mut rest) = after_arrow else {
        return body;
    };

    // Strip known trailing words on the same notice line (case-insensitive)
    let low = rest.to_ascii_lowercase();
    for suffix in [" many times", " message"] {
        if low.starts_with(suffix) {
            rest = &rest[suffix.len()..];
            break;
        }
    }
    if let Some(wrap) = had_wrap {
        rest = rest.strip_prefix(wrap).unwrap_or(rest);
    }
    rest.trim_start_matches(['\r', '\n', ' '])
}

/// Recognizes verbose bridge call notice strings (e.g. mautrix-whatsapp) and maps them
/// to a short, calm human-readable label.
pub fn parse_bridge_call_notice(body: &str) -> Option<&'static str> {
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.len() > 140 {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("incoming video call") {
        return Some("Incoming video call");
    }
    if low.starts_with("incoming voice call")
        || low.starts_with("incoming call.")
        || low == "incoming call"
    {
        return Some("Incoming call");
    }
    if low.starts_with("missed video call") {
        return Some("Missed video call");
    }
    if low.starts_with("missed voice call") {
        return Some("Missed voice call");
    }
    if low.starts_with("missed call") {
        return Some("Missed call");
    }
    None
}

/// Checks if a message consists purely of 1..=3 emoji characters (for big emoji rendering).
pub fn is_big_emoji_text(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return false;
    }
    let mut non_modifier_count = 0usize;
    let mut saw_emoji = false;
    for ch in trimmed.chars() {
        if ch.is_whitespace() || ch == '\u{200D}' || ch == '\u{FE0F}' || ch == '\u{FE0E}' {
            continue;
        }
        let cp = ch as u32;
        // Skin tone modifiers
        if (0x1F3FB..=0x1F3FF).contains(&cp) {
            continue;
        }
        let is_emoji = (0x1F300..=0x1FAFF).contains(&cp)
            || (0x2600..=0x27BF).contains(&cp)
            || (0x2300..=0x23FF).contains(&cp)
            || (0x1F1E6..=0x1F1FF).contains(&cp);
        if !is_emoji {
            return false;
        }
        saw_emoji = true;
        non_modifier_count += 1;
        if non_modifier_count > 3 {
            return false;
        }
    }
    saw_emoji
}

fn strip_tag_block(input: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut s = input.to_owned();
    while let Some(start) = s.find(&open) {
        if let Some(end_rel) = s[start..].find(&close) {
            let end = start + end_rel + close.len();
            s.replace_range(start..end, "");
        } else {
            break;
        }
    }
    s
}

fn strip_forwarded_notice(input: &str) -> String {
    let mut s = input.to_owned();
    while let Some(idx) = s.find("data-mx-forwarded-notice") {
        let start = s[..idx].rfind('<').unwrap_or(idx);
        let tag_rest = &s[start + 1..];
        let tag_len = tag_rest
            .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .unwrap_or(0);
        let tag_name = &tag_rest[..tag_len];
        if tag_name.is_empty() {
            break;
        }
        let close_tag = format!("</{tag_name}>");
        if let Some(close_rel) = s[start..].find(&close_tag) {
            s.replace_range(start..start + close_rel + close_tag.len(), "");
        } else {
            break;
        }
    }
    s
}

fn peek_code_lang(rest: &str) -> Option<String> {
    let trimmed = rest.trim_start();
    if !trimmed.starts_with("<code") {
        return None;
    }
    let gt = trimmed.find('>')?;
    let attrs = &trimmed[5..gt];
    let cls = extract_attr(attrs, "class")?;
    for token in cls.split_whitespace() {
        if let Some(lang) = token.strip_prefix("language-") {
            return Some(lang.to_owned());
        }
    }
    None
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=");
    let pos = attrs.find(&needle)?;
    let after = &attrs[pos + needle.len()..];
    let quote = after.chars().next()?;
    if quote == '"' || quote == '\'' {
        let rest = &after[1..];
        let end = rest.find(quote)?;
        Some(rest[..end].to_owned())
    } else {
        let end = after
            .find(|c: char| c.is_ascii_whitespace() || c == '>')
            .unwrap_or(after.len());
        Some(after[..end].to_owned())
    }
}

pub fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';')
            && semi <= 12
        {
            let ent = &after[..semi];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" | "#x27" => Some('\''),
                "nbsp" => Some(' '),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_whatsapp_and_element_html() {
        let html = "This <strong>Monday 28</strong><br><br>See <a href=\"https://example.com\">link</a> &amp; <code>code</code>";
        let res = matrix_html_to_markdown(html);
        assert_eq!(
            res.markdown,
            "This **Monday 28**  \n  \nSee [link](https://example.com) & `code`"
        );
    }

    #[test]
    fn strips_mx_reply_and_forwarded() {
        let html = "<mx-reply><blockquote>old</blockquote></mx-reply><p data-mx-forwarded-notice><em>↷ Forwarded</em></p><p>Hello <em>world</em></p>";
        let res = matrix_html_to_markdown(html);
        assert!(res.is_forwarded);
        assert_eq!(res.markdown, "Hello *world*");
    }

    #[test]
    fn detects_big_emoji() {
        assert!(is_big_emoji_text("🔥"));
        assert!(is_big_emoji_text("😂😂"));
        assert!(!is_big_emoji_text("hello 🔥"));
    }
}
