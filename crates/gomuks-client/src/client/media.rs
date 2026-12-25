// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::path::PathBuf;

use serde_json::Value;

use super::GomuksClient;
use crate::error::{GomuksError, Result};
use crate::types::EncryptedFileKeys;

impl GomuksClient {
    // -----------------------------------------------------------------------
    // HTTP Media Download (with E2EE decryption) & Upload
    // -----------------------------------------------------------------------

    pub fn parse_mxc(mxc: &str) -> Result<(&str, &str)> {
        let rest = mxc
            .strip_prefix("mxc://")
            .ok_or_else(|| GomuksError::InvalidMxc(mxc.to_owned()))?;
        let (server, media_id) = rest
            .split_once('/')
            .ok_or_else(|| GomuksError::InvalidMxc(mxc.to_owned()))?;
        if server.is_empty() || media_id.is_empty() {
            return Err(GomuksError::InvalidMxc(mxc.to_owned()));
        }
        Ok((server, media_id))
    }

    pub fn cache_key_path(&self, mxc: &str, encrypted: bool, avatar_thumb: bool) -> PathBuf {
        let safe: String = mxc
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let suffix = match (encrypted, avatar_thumb) {
            (_, true) => "avatar.webp",
            (true, false) => "enc.bin",
            (false, false) => "plain.bin",
        };
        self.media_cache_dir.join(format!("{safe}.{suffix}"))
    }

    /// Strips zero-payload JPEG DHT (`0xFF 0xC4 0x00 0x02`) markers emitted between scans
    /// by WhatsApp's progressive JPEG encoder off the UI thread before caching on disk.
    pub fn sanitize_jpeg_empty_dht_bytes(bytes: Vec<u8>) -> Vec<u8> {
        if bytes.len() < 6 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
            return bytes;
        }
        let mut out: Option<Vec<u8>> = None;
        let mut i = 2usize;
        let len = bytes.len();

        while i < len {
            if bytes[i] != 0xFF {
                if let Some(buf) = &mut out {
                    buf.push(bytes[i]);
                }
                i += 1;
                continue;
            }
            let marker_start = i;
            while i < len && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= len {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            let marker = bytes[i];
            i += 1;

            if marker == 0xD9 {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..i]);
                }
                continue;
            }
            if i + 2 > len {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > len {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            let seg_end = i + seg_len;

            if marker == 0xC4 && seg_len == 2 {
                let _ = out.get_or_insert_with(|| {
                    let mut v = Vec::with_capacity(len);
                    v.extend_from_slice(&bytes[..marker_start]);
                    v
                });
                i = seg_end;
                continue;
            }

            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..seg_end]);
            }
            i = seg_end;

            if marker == 0xDA {
                let scan_start = i;
                while i < len {
                    if bytes[i] == 0xFF {
                        if i + 1 >= len {
                            i = len;
                            break;
                        }
                        let next = bytes[i + 1];
                        if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                            i += 2;
                            continue;
                        }
                        if next == 0xFF {
                            i += 1;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[scan_start..i]);
                }
            }
        }

        out.unwrap_or(bytes)
    }

    /// Downloads media via `gomuks` (transparently decrypts E2EE attachments) and caches on disk.
    pub async fn download_media(
        &self,
        mxc: &str,
        encrypted: bool,
        avatar_thumb: bool,
    ) -> Result<Vec<u8>> {
        self.download_media_with_keys(mxc, encrypted, avatar_thumb, None)
            .await
    }

    /// Downloads media via `gomuks`, optionally passing v2 `EncryptedFileKeys` as fallback query
    /// parameters so uncached/paginated encrypted files and thumbnails always decrypt reliably.
    pub async fn download_media_with_keys(
        &self,
        mxc: &str,
        encrypted: bool,
        avatar_thumb: bool,
        keys: Option<&EncryptedFileKeys>,
    ) -> Result<Vec<u8>> {
        let cache_path = self.cache_key_path(mxc, encrypted, avatar_thumb);
        if let Ok(bytes) = tokio::fs::read(&cache_path).await
            && !bytes.is_empty()
        {
            let orig_len = bytes.len();
            let clean = Self::sanitize_jpeg_empty_dht_bytes(bytes);
            if clean.len() != orig_len {
                let _ = tokio::fs::write(&cache_path, &clean).await;
            }
            return Ok(clean);
        }

        let (server, media_id) = Self::parse_mxc(mxc)?;
        let mut url = format!(
            "{}/_gomuks/media/{}/{}?encrypted={}",
            self.config.base_url.trim_end_matches('/'),
            urlencoding::encode(server),
            urlencoding::encode(media_id),
            if encrypted { "true" } else { "false" }
        );
        if avatar_thumb {
            url.push_str("&thumbnail=avatar");
        }
        if encrypted
            && let Some(k) = keys
        {
            url.push_str("&crypto_version=v2&crypto_key=");
            url.push_str(&urlencoding::encode(&k.key));
            url.push_str("&crypto_iv=");
            url.push_str(&urlencoding::encode(&k.iv));
            url.push_str("&crypto_hash=");
            url.push_str(&urlencoding::encode(&k.sha256));
        }

        let mut req = self.http.get(&url);
        if let Some(img_tok) = self.image_auth_token.read().await.clone() {
            req = req.header("Authorization", format!("Image {img_tok}"));
        } else if let Some((k, v)) = self.cookie_or_auth_header().await? {
            req = req.header(k, v);
        }

        let resp = req.send().await?;
        let resp = if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            *self.auth_token.write().await = None;
            let mut retry = self.http.get(&url);
            if let Some((k, v)) = self.cookie_or_auth_header().await? {
                retry = retry.header(k, v);
            }
            retry.send().await?
        } else {
            resp
        };

        if !resp.status().is_success() {
            return Err(GomuksError::Rpc {
                command: "media_download".into(),
                message: format!("HTTP {} for {mxc}", resp.status()),
            });
        }
        let bytes = Self::sanitize_jpeg_empty_dht_bytes(resp.bytes().await?.to_vec());
        if !bytes.is_empty() {
            let _ = tokio::fs::write(&cache_path, &bytes).await;
        }
        Ok(bytes)
    }

    /// Uploads raw file bytes via `POST /_gomuks/upload`, returning `base_content` for `send_message`.
    pub async fn upload_media(
        &self,
        bytes: Vec<u8>,
        filename: &str,
        content_type: &str,
        encrypt: bool,
        voice_message: bool,
    ) -> Result<Value> {
        let mut url = format!(
            "{}/_gomuks/upload?filename={}&encrypt={}",
            self.config.base_url.trim_end_matches('/'),
            urlencoding::encode(filename),
            if encrypt { "true" } else { "false" }
        );
        if voice_message {
            url.push_str("&voice_message=true");
        }

        let mut req = self
            .http
            .post(&url)
            .header("Content-Type", content_type)
            .body(bytes);
        if let Some((k, v)) = self.cookie_or_auth_header().await? {
            req = req.header(k, v);
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(GomuksError::Rpc {
                command: "upload".into(),
                message: format!("HTTP {status}: {text}"),
            });
        }
        Ok(resp.json().await?)
    }
}
