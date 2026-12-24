# RuneChat

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-red.svg)](LICENSE)

**A fast, GPU-rendered native Wayland Matrix client built in Rust on [`anomalyco/rune`](https://github.com/anomalyco/rune) over the [`gomuks`](https://github.com/maunium/gomuks) daemon.**

No Electron. No WebView. No idle GPU burn. `gomuks` owns the Matrix sync loop, SQLite cache, and E2EE state in Go; RuneChat renders a crisp Vulkan/Wayland UI with spring motion, custom WGSL shaders, and full Element & `mautrix` bridge ergonomics.

## Highlights

- **Native GPU UI & Zero Idle Burn** — Built on `anomalyco/rune` (Wayland + Vulkan) with memoized views, virtualized timelines/sidebars, animated GIF pausing when unfocused, and `#![forbid(unsafe_code)]` across the entire workspace.
- **Full Matrix + E2EE Parity** — Login, device verification via recovery key, replies, edits, redactions, reactions, threads, polls (MSC3381), pinned messages, read receipts, typing indicators, forwarded message attribution (MSC4553), local & server search, and full media/lightbox viewer.
- **Element-Compatible Organization** — Two-way sync with Element Web custom folders (`im.vector.web.settings` + room tags), Matrix Spaces rail, Favourites / Low Priority, Unread-First / Recent Activity / Alphabetical sidebar sorting, and drag-resizable contact sidebar.
- **Bridge-First Craft (`mautrix-whatsapp` & friends)** — Crisp vector bridge badges with multi-account color coding, automatic WhatsApp progressive-JPEG sanitization, caption handling, and dedicated bridge-bot quick actions.
- **WGSL Acoustic Voice Notes** — Custom GPU shaders (`voice_waveform.wgsl`, `voice_play_orb.wgsl`, `voice_record_wave.wgsl`) driven by 40-bar perceptual PCM waveform extraction, live 40 Hz RMS bloom, click/drag scrubbing, speed control (`1×` / `1.5×` / `2×`), and PipeWire (`pw-record`) voice note recording.
- **Inline GPU Video & Animated GIF Picker** — Play videos inline with one-click expand to a Cinema Lightbox (`Space`, `←`/`→`, `M`, `Esc`), plus a zero-config animated GIF picker (`Ctrl+G`).
- **Native Desktop Notifications** — Freedesktop `org.freedesktop.Notifications` integration with unread-aware room focus on click and proper `global.override` mute handling.
- **Monokai Pro Theme Engine** — 6 dark Monokai Pro variants + Light mode with specular glass surfaces and live reload from `~/.config/runechat/theme.toml`.

## Quick Start

### 1. Prerequisites

- **Rust** (Edition 2024 — pinned via [`rust-toolchain.toml`](rust-toolchain.toml))
- **Linux / Wayland:** Vulkan driver and dev headers (`pkg-config`, `fontconfig`, `libxkbcommon`, `libwayland`, `libvulkan`), GStreamer plugins (for inline GPU video playback), `xdg-open` (for external links/files), and optional `pw-record` + `ffmpeg` (for voice note recording)
- **Fonts (optional):** `Geist` and `JetBrainsMono Nerd Font` (falls back cleanly to system fonts via fontconfig)
- **Backend:** A running [`gomuks`](https://github.com/maunium/gomuks) daemon bound to loopback (default `http://127.0.0.1:29325`)

### 2. Configure

Copy the example config and fill in your local `gomuks` credentials:

```bash
mkdir -p ~/.config/runechat
cp examples/config.toml.example ~/.config/runechat/config.toml
chmod 600 ~/.config/runechat/config.toml
```

Optional theme override (`~/.config/runechat/theme.toml`, live-reloaded on save):

```toml
variant = "spectrum"      # standard | machine | octagon | ristretto | spectrum | remastered
mode = "dark"             # dark | light
corner_style = "squared"  # sharp | squared | rounded

[overrides]
accent = "#FFD866"
```

*(If `~/.config/runechat/theme.toml` is absent and `~/.local/state/runeshell/theme.toml` exists, RuneChat automatically follows it.)*

### 3. Build & Run

```bash
cargo build --release
./target/release/runechat
```

Optional desktop install:

```bash
install -Dm755 target/release/runechat ~/.local/bin/runechat
install -Dm644 examples/runechat.desktop ~/.local/share/applications/runechat.desktop
```

## Keyboard Shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl+K` | Quick Switcher (fuzzy jump to any room or DM) |
| `Ctrl+F` or `/` | Search messages |
| `Ctrl+G` | Open GIF picker |
| `Ctrl+I` | Toggle Room Info / Members / Media / Pins drawer |
| `Ctrl+N` | New DM / Join Room |
| `Ctrl+B` | Collapse / expand contact sidebar |
| `Ctrl+,` | Settings |
| `Ctrl+Shift+M` | Mute / unmute active room |
| `Alt+↑` / `Alt+↓` | Previous / next room (`Alt+Shift+↑/↓` for unread rooms) |
| `↑` (empty composer) | Edit your last sent message |
| `←` / `→` (image lightbox) | Previous / next photo in room |
| `Space` / `←` `→` / `M` | Play/pause · ±5s seek · mute (in Cinema Video Lightbox) |
| `Esc` | Dismiss lightbox, modal, drawer, reply/edit bar, or filter |
| `Ctrl+Q` | Quit |

## Architecture

- [`crates/gomuks-client`](crates/gomuks-client) — Async WebSocket + HTTP client, media cache/downloader, and config loader for `gomuks`.
- [`crates/chat-state`](crates/chat-state) — Pure Matrix state projection: timeline folding (edits, redactions, reactions, polls, threads), unread & push-rule resolution, Element custom folders, spaces, and bridge detection.
- [`crates/chat-ui`](crates/chat-ui) — GPU-rendered Rune UI views, custom WGSL shaders, Monokai Pro glass theme system, and headless UI tests.
- [`bin/runechat`](bin/runechat) — Desktop binary, async backend worker, PipeWire/PCM audio engine, Tenor GIF fetcher, desktop notifications, and live theme watcher.

## Development & Tests

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Security

See [`SECURITY.md`](SECURITY.md) for credential handling, local daemon transport, local caches/drafts, and E2EE boundaries.

## Third-Party Notices

See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for full upstream license texts (Lucide ISC, Feather MIT, bridge marks CC0-1.0) and trademark disclaimers. Built with [`anomalyco/rune`](https://github.com/anomalyco/rune) and powered by [`maunium/gomuks`](https://github.com/maunium/gomuks).

## License

Licensed under the **MIT + No Capture License (`MITNC-1.1`)** — see [`LICENSE`](LICENSE) for full terms.

`MITNC-1.1` grants MIT-style rights to use, copy, modify, merge, publish, distribute, sublicense, and sell this software for everyone except Excluded Parties as defined in Section 2, and reserves text-and-data-mining rights under EU Directive 2019/790 Art. 4(3). It is a **source-available** license (not OSI-approved open source).
