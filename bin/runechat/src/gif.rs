// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Zero-config Tenor GIF search, trending feed, disk-cached animated previews, and Matrix/WhatsApp sending.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::worker::build_relates_to;
use chat_ui::{GifItem, UiState};
use gomuks_client::{GomuksClient, SendMessageParams};
use rune::AppHandle;
use tracing::{debug, warn};

const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub fn build_gif_http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn gif_cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("runechat").join("gifs");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".cache")
            .join("runechat")
            .join("gifs");
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.is_empty()
    {
        return PathBuf::from(local).join("runechat").join("gifs");
    }
    gomuks_client::GomuksConfig::private_temp_dir().join("gifs")
}

fn slugify_query(q: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in q.trim().chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn humanize_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|w| !w.is_empty() && *w != "gif")
        .take(5)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extracts deduplicated Tenor GIF items from a Tenor web page HTML response.
pub fn parse_tenor_html(html: &str, limit: usize) -> Vec<GifItem> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = html;

    while let Some(pos) = rest.find("tenor.com/") {
        let before = &rest[..pos];
        let after = &rest[pos + "tenor.com/".len()..];
        rest = after;

        // Only accept media*.tenor.com URLs
        let is_media = before.ends_with("media.")
            || before.ends_with("media1.")
            || before.ends_with("media2.")
            || before.ends_with("media3.");
        if !is_media {
            continue;
        }

        // Read until quote, whitespace, backslash, or angle bracket
        let end = after
            .find(['"', '\'', '\\', '<', '>', ' ', '\n', '\r', ')'])
            .unwrap_or(after.len());
        let path = &after[..end];
        if !path.ends_with(".gif") {
            continue;
        }
        let path_trimmed = path.strip_prefix("m/").unwrap_or(path);
        let Some((raw_id, filename)) = path_trimmed.split_once('/') else {
            continue;
        };
        if raw_id.len() < 6 || filename.contains('/') {
            continue;
        }
        let slug = filename.trim_end_matches(".gif");
        if slug.is_empty() {
            continue;
        }

        // Tenor format suffix is 5 chars: AAAA + {M=preview, C=full gif, D=medium, d=large}
        let base_id = if raw_id.len() > 5
            && raw_id.as_bytes()[raw_id.len() - 5..raw_id.len() - 1] == *b"AAAA"
        {
            &raw_id[..raw_id.len() - 5]
        } else {
            raw_id
        };
        if !base_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        if !seen.insert(base_id.to_owned()) {
            continue;
        }

        let preview_url = format!("https://media.tenor.com/{base_id}AAAAM/{slug}.gif");
        let full_url = format!("https://media.tenor.com/{base_id}AAAAC/{slug}.gif");
        let title = humanize_slug(slug);
        out.push(GifItem {
            id: base_id.to_owned(),
            title: if title.is_empty() {
                "GIF".to_owned()
            } else {
                title
            },
            preview_url,
            full_url,
        });
        if out.len() >= limit {
            break;
        }
    }

    out
}

pub async fn fetch_tenor_gifs(http: &reqwest::Client, query: &str) -> Result<Vec<GifItem>, String> {
    let trimmed = query.trim();
    let url = if trimmed.is_empty() {
        "https://tenor.com/".to_owned()
    } else {
        let slug = slugify_query(trimmed);
        if slug.is_empty() {
            "https://tenor.com/".to_owned()
        } else {
            format!("https://tenor.com/search/{slug}-gifs")
        }
    };

    let resp = http
        .get(&url)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
        .map_err(|e| format!("GIF search request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GIF search returned HTTP {}", resp.status()));
    }
    let html = resp
        .text()
        .await
        .map_err(|e| format!("GIF search body error: {e}"))?;
    let items = parse_tenor_html(&html, 24);
    if items.is_empty() {
        return Err("No GIFs found for that search".to_owned());
    }
    Ok(items)
}

pub async fn fetch_gif_bytes(
    http: &reqwest::Client,
    url: &str,
    cache_stem: &str,
) -> Result<Vec<u8>, String> {
    let dir = gif_cache_dir();
    let safe_stem: String = cache_stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let path = dir.join(format!("{safe_stem}.gif"));
    if let Ok(cached) = tokio::fs::read(&path).await
        && cached.len() > 64
    {
        return Ok(cached);
    }

    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("GIF download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GIF CDN returned HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("GIF read failed: {e}"))?
        .to_vec();
    if bytes.len() < 32 {
        return Err("Empty GIF response".to_owned());
    }
    static DIR_READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if DIR_READY.get().is_none() {
        let _ = tokio::fs::create_dir_all(&dir).await;
        let _ = DIR_READY.set(());
    }
    let _ = tokio::fs::write(&path, &bytes).await;
    Ok(bytes)
}

#[allow(clippy::too_many_arguments)]
pub async fn send_gif_flow(
    http: &reqwest::Client,
    client: &GomuksClient,
    handle: &AppHandle<UiState>,
    room_id: String,
    gif: GifItem,
    reply_to: Option<String>,
    thread_root: Option<String>,
    is_encrypted: bool,
) {
    // Prefer full-res AAAAC animated GIF, fall back cleanly to preview AAAAM if 404
    let bytes = match fetch_gif_bytes(http, &gif.full_url, &format!("full-{}", gif.id)).await {
        Ok(b) => b,
        Err(e) => {
            debug!("full GIF fetch failed ({e}), falling back to preview");
            match fetch_gif_bytes(http, &gif.preview_url, &format!("prev-{}", gif.id)).await {
                Ok(b) => b,
                Err(e2) => {
                    warn!("GIF download failed: {e2}");
                    handle.update(move |st, _| {
                        st.gif_picker.sending_id = None;
                        st.set_toast(format!("Couldn't download GIF: {e2}"));
                    });
                    return;
                }
            }
        }
    };

    let filename = format!("{}.gif", slugify_query(&gif.title).if_empty("reaction"));
    let base_content = match client
        .upload_media(bytes, &filename, "image/gif", is_encrypted, false)
        .await
    {
        Ok(c) => c,
        Err(e) => {
            warn!("GIF upload failed: {e}");
            handle.update(move |st, _| {
                st.gif_picker.sending_id = None;
                st.set_toast(format!("GIF upload failed: {e}"));
            });
            return;
        }
    };

    let relates_to = build_relates_to(reply_to.as_deref(), None, thread_root.as_deref());

    let params = SendMessageParams {
        room_id: room_id.clone(),
        base_content: Some(base_content),
        text: String::new(),
        relates_to,
        mentions: None,
        url_previews: Vec::new(),
        extra: None,
    };

    match client.send_message(params).await {
        Ok(ev) => {
            handle.update(move |st, _| {
                st.gif_picker.sending_id = None;
                st.chat.apply_local_echo(ev);
                st.queue_visible_media();
            });
        }
        Err(e) => {
            warn!("send GIF failed: {e}");
            handle.update(move |st, _| {
                st.gif_picker.sending_id = None;
                st.set_toast(format!("Failed to send GIF: {e}"));
            });
        }
    }
}

trait StrIfEmpty {
    fn if_empty(&self, fallback: &str) -> String;
}

impl StrIfEmpty for String {
    fn if_empty(&self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_owned()
        } else {
            self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tenor_media_urls_and_deduplicates_variants() {
        let sample = r#"
            <img src="https://media.tenor.com/X4ovqUkrBD0AAAAM/cat-celebrate.gif">
            <img src="https://media1.tenor.com/m/X4ovqUkrBD0AAAAC/cat-celebrate.gif">
            <img src="https://media.tenor.com/z-oBTP1WqfgAAAAM/excited-party.gif">
        "#;
        let items = parse_tenor_html(sample, 10);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "X4ovqUkrBD0");
        assert_eq!(items[0].title, "cat celebrate");
        assert_eq!(
            items[0].preview_url,
            "https://media.tenor.com/X4ovqUkrBD0AAAAM/cat-celebrate.gif"
        );
        assert_eq!(
            items[0].full_url,
            "https://media.tenor.com/X4ovqUkrBD0AAAAC/cat-celebrate.gif"
        );
        assert_eq!(items[1].id, "z-oBTP1Wqfg");
    }
}
