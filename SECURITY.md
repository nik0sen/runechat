# Security Policy

## Architecture & Trust Boundaries

RuneChat is a native Wayland frontend for a local [`gomuks`](https://github.com/maunium/gomuks) daemon:

- **End-to-End Encryption (E2EE):** Megolm/Olm session keys, cross-signing, key backup, and Matrix sync storage live inside `gomuks`, not in RuneChat's UI layer.
- **Local Daemon Transport:** By default RuneChat connects to `http://127.0.0.1:29325` using HTTP Basic Auth configured in `~/.config/runechat/config.toml`. Always keep `gomuks` bound to loopback (or behind TLS / a private mesh VPN) and set `chmod 600 ~/.config/runechat/config.toml`.
- **Local State & Caches:**
  - `$XDG_CACHE_HOME/runechat/media` (including `videos/`) — downloaded/decrypted media cache for fast timeline rendering.
  - `$XDG_CACHE_HOME/runechat/gifs` — cached Tenor animated GIF previews.
  - `$XDG_DATA_HOME/runechat/` — `drafts.json` (**unsent message drafts stored in plaintext JSON**), `gif_favorites.json`, and `layout.json` (sidebar width).
  - `$XDG_RUNTIME_DIR/runechat/` (mode `0700`, falling back to `$XDG_CACHE_HOME/runechat/tmp/`) — transient files written with mode `0600` when opening attachments via `xdg-open` or recording voice notes.
- **No Telemetry:** RuneChat sends zero analytics or crash reports. Outbound network traffic goes only to your configured `gomuks` daemon and, when you explicitly open the GIF picker, to Tenor (`tenor.com` / `media.tenor.com`).
- **Memory Safety:** The entire Rust workspace enforces `#![forbid(unsafe_code)]` via `[workspace.lints.rust]`.

## Reporting a Vulnerability

If you discover a security issue in RuneChat, please open a private security advisory on GitHub rather than filing a public issue.
