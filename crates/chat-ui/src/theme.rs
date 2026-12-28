// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chat_state::{BridgeAccount, BridgeKind};
use rune::tok::Family;
use rune::{Color, El, Shadow, TextStyle};
use rune_kit::{Kit, PaletteFocus, PaletteSeed};
use serde::Deserialize;

/// Primary UI sans family (`Geist`, with system sans-serif fallback).
pub const FONT_UI: Family = Family::Named("Geist");
/// Monospace family (`JetBrainsMono Nerd Font`, tabular numerals).
pub const FONT_MONO: Family = Family::Named("JetBrainsMono Nerd Font");

#[inline]
pub const fn ui_style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(FONT_UI)
}

#[inline]
pub const fn mono_style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(FONT_MONO)
        .features("'tnum' 1")
}

pub const TYPE_TITLE: TextStyle = TextStyle::new(15.5, 650.0).family(FONT_UI).tracking(-0.2);
pub const TYPE_ROOM: TextStyle = TextStyle::new(13.5, 600.0).family(FONT_UI).tracking(-0.1);
pub const TYPE_BODY: TextStyle = TextStyle::new(13.5, 400.0).family(FONT_UI);
pub const TYPE_SENDER: TextStyle = TextStyle::new(13.5, 650.0).family(FONT_UI).tracking(-0.1);
pub const TYPE_SUB: TextStyle = TextStyle::new(12.0, 450.0).family(FONT_UI);
pub const TYPE_CAPTION: TextStyle = TextStyle::new(11.0, 500.0).family(FONT_UI);
pub const TYPE_META: TextStyle = TextStyle::new(11.0, 500.0)
    .family(FONT_MONO)
    .features("'tnum' 1");
pub const TYPE_TIME: TextStyle = TextStyle::new(10.5, 450.0)
    .family(FONT_MONO)
    .features("'tnum' 1");
pub const TYPE_BADGE: TextStyle = TextStyle::new(10.0, 700.0)
    .family(FONT_MONO)
    .tracking(0.35);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MonokaiVariant {
    Standard,
    Machine,
    Octagon,
    Ristretto,
    #[default]
    Spectrum,
    Remastered,
}

impl MonokaiVariant {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "standard" | "classic" | "pro" => Self::Standard,
            "machine" => Self::Machine,
            "octagon" => Self::Octagon,
            "ristretto" => Self::Ristretto,
            "remastered" => Self::Remastered,
            _ => Self::Spectrum,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CornerStyle {
    Sharp,
    #[default]
    Squared,
    Rounded,
}

impl CornerStyle {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "sharp" => Self::Sharp,
            "rounded" => Self::Rounded,
            _ => Self::Squared,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerRadii {
    pub panel: f32,
    pub card: f32,
    pub pill: f32,
    pub control: f32,
    pub micro: f32,
}

impl CornerRadii {
    pub const fn for_style(style: CornerStyle) -> Self {
        match style {
            CornerStyle::Sharp => Self {
                panel: 0.0,
                card: 0.0,
                pill: 0.0,
                control: 0.0,
                micro: 0.0,
            },
            CornerStyle::Squared => Self {
                panel: 6.0,
                card: 4.0,
                pill: 4.0,
                control: 4.0,
                micro: 2.0,
            },
            CornerStyle::Rounded => Self {
                panel: 14.0,
                card: 10.0,
                pill: 999.0,
                control: 8.0,
                micro: 4.0,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThemeConfig {
    pub variant: MonokaiVariant,
    pub dark: bool,
    pub corners: CornerStyle,
    pub accent_override: Option<u32>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            variant: MonokaiVariant::Spectrum,
            dark: true,
            corners: CornerStyle::Squared,
            accent_override: None,
        }
    }
}

#[derive(Deserialize)]
struct ThemeTomlFile {
    variant: Option<String>,
    mode: Option<String>,
    corner_style: Option<String>,
    overrides: Option<ThemeTomlOverrides>,
}

#[derive(Deserialize)]
struct ThemeTomlOverrides {
    accent: Option<String>,
}

impl ThemeConfig {
    pub fn config_theme_path() -> PathBuf {
        if let Ok(cfg_home) = std::env::var("XDG_CONFIG_HOME")
            && !cfg_home.is_empty()
        {
            return PathBuf::from(cfg_home).join("runechat/theme.toml");
        }
        let home = std::env::var_os("HOME").unwrap_or_default();
        PathBuf::from(home).join(".config/runechat/theme.toml")
    }

    pub fn runeshell_theme_path() -> PathBuf {
        if let Ok(state_home) = std::env::var("XDG_STATE_HOME")
            && !state_home.is_empty()
        {
            return PathBuf::from(state_home).join("runeshell/theme.toml");
        }
        let home = std::env::var_os("HOME").unwrap_or_default();
        PathBuf::from(home).join(".local/state/runeshell/theme.toml")
    }

    /// Loads theme overrides from `~/.config/runechat/theme.toml`, falling back to
    /// `~/.local/state/runeshell/theme.toml` when present.
    pub fn load() -> Self {
        for path in [Self::config_theme_path(), Self::runeshell_theme_path()] {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                return Self::parse_toml(&raw);
            }
        }
        Self::default()
    }

    pub fn parse_toml(raw: &str) -> Self {
        let file = match toml::from_str::<ThemeTomlFile>(raw) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!(error = %e, "failed to parse theme.toml; using default theme");
                return Self::default();
            }
        };
        let variant = file
            .variant
            .as_deref()
            .map(MonokaiVariant::parse)
            .unwrap_or(MonokaiVariant::Spectrum);
        let dark = !matches!(
            file.mode
                .as_deref()
                .map(|m| m.trim().to_ascii_lowercase())
                .as_deref(),
            Some("light")
        );
        let corners = file
            .corner_style
            .as_deref()
            .map(CornerStyle::parse)
            .unwrap_or(CornerStyle::Squared);
        let accent_override = file
            .overrides
            .and_then(|o| o.accent)
            .and_then(|hex| parse_hex_rgb(&hex));
        Self {
            variant,
            dark,
            corners,
            accent_override,
        }
    }

    pub fn palette(self) -> Palette {
        Palette::from_config(self)
    }
}

fn parse_hex_rgb(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() == 6 {
        u32::from_str_radix(hex, 16).ok()
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct RawMonokai {
    bg: u32,
    bg_darker: u32,
    bg_mid: u32,
    bg_elevated: u32,
    fg: u32,
    fg_mid: u32,
    fg_muted: u32,
    border_strong: u32,
    border_subtle: u32,
    red: u32,
    orange: u32,
    yellow: u32,
    green: u32,
    blue: u32,
    purple: u32,
    accent: u32,
    accent2: u32,
}

const fn raw_palette(variant: MonokaiVariant, dark: bool) -> RawMonokai {
    if !dark {
        let (accent, accent2) = match variant {
            MonokaiVariant::Remastered => (0xA84A00, 0x6246B0),
            _ => (0x8F5200, 0x106B7D),
        };
        return RawMonokai {
            bg: 0xFAF4F2,
            bg_darker: 0xEDE6E3,
            bg_mid: 0xF0E9E6,
            bg_elevated: 0xFFFDFB,
            fg: 0x29242A,
            fg_mid: 0x3F3940,
            fg_muted: 0x665E67,
            border_strong: 0xA8A0A3,
            border_subtle: 0xDAD2CF,
            red: 0xBE2353,
            orange: 0xAB3D14,
            yellow: 0x8F5200,
            green: 0x17734A,
            blue: 0x106B7D,
            purple: 0x6246B0,
            accent,
            accent2,
        };
    }

    match variant {
        MonokaiVariant::Standard => RawMonokai {
            bg: 0x2D2A2E,
            bg_darker: 0x221F22,
            bg_mid: 0x373439,
            bg_elevated: 0x423E44,
            fg: 0xFCFCFA,
            fg_mid: 0xCCCCCB,
            fg_muted: 0x9F9DA0,
            border_strong: 0x666368,
            border_subtle: 0x3E3B40,
            red: 0xFF6B90,
            orange: 0xFC9867,
            yellow: 0xFFD866,
            green: 0xA9DC76,
            blue: 0x78DCE8,
            purple: 0xAB9DF2,
            accent: 0xFFD866,
            accent2: 0x78DCE8,
        },
        MonokaiVariant::Machine => RawMonokai {
            bg: 0x273136,
            bg_darker: 0x1D2528,
            bg_mid: 0x313C42,
            bg_elevated: 0x3B484F,
            fg: 0xF2FFFC,
            fg_mid: 0xC3D0CF,
            fg_muted: 0x99A7A9,
            border_strong: 0x5D696D,
            border_subtle: 0x374349,
            red: 0xFF7A8A,
            orange: 0xFFB270,
            yellow: 0xFFED72,
            green: 0xA2E57B,
            blue: 0x7CD5F1,
            purple: 0xBAA0F8,
            accent: 0xFFED72,
            accent2: 0x7CD5F1,
        },
        MonokaiVariant::Octagon => RawMonokai {
            bg: 0x282A3A,
            bg_darker: 0x1E1F2B,
            bg_mid: 0x323547,
            bg_elevated: 0x3D4156,
            fg: 0xEAF2F1,
            fg_mid: 0xBDC4C7,
            fg_muted: 0x999EA7,
            border_strong: 0x5C6070,
            border_subtle: 0x3A3D50,
            red: 0xFF7085,
            orange: 0xFF9B5E,
            yellow: 0xFFD76D,
            green: 0xBAD761,
            blue: 0x9CD1BB,
            purple: 0xC39AC9,
            accent: 0xFFD76D,
            accent2: 0x9CD1BB,
        },
        MonokaiVariant::Ristretto => RawMonokai {
            bg: 0x2C2525,
            bg_darker: 0x211C1C,
            bg_mid: 0x372F2F,
            bg_elevated: 0x433939,
            fg: 0xFFF1F3,
            fg_mid: 0xCEC2C4,
            fg_muted: 0xA09697,
            border_strong: 0x665D5D,
            border_subtle: 0x403737,
            red: 0xFD6D87,
            orange: 0xF38D70,
            yellow: 0xF9CC6C,
            green: 0xADDA78,
            blue: 0x85DACC,
            purple: 0xA8A9EB,
            accent: 0xF9CC6C,
            accent2: 0x85DACC,
        },
        MonokaiVariant::Spectrum => RawMonokai {
            bg: 0x222222,
            bg_darker: 0x191919,
            bg_mid: 0x2D2C2E,
            bg_elevated: 0x38363A,
            fg: 0xF7F1FF,
            fg_mid: 0xC6C1CC,
            fg_muted: 0x96929A,
            border_strong: 0x5D5A60,
            border_subtle: 0x353437,
            red: 0xFC6690,
            orange: 0xFD9353,
            yellow: 0xFCE566,
            green: 0x7BD88F,
            blue: 0x5AD4E6,
            purple: 0x948AE3,
            accent: 0xFCE566,
            accent2: 0x5AD4E6,
        },
        MonokaiVariant::Remastered => RawMonokai {
            bg: 0x0C0C0C,
            bg_darker: 0x050505,
            bg_mid: 0x1A1A1A,
            bg_elevated: 0x262626,
            fg: 0xD9D9D9,
            fg_mid: 0xC4C5B5,
            fg_muted: 0x88897C,
            border_strong: 0x424242,
            border_subtle: 0x242424,
            red: 0xFF3878,
            orange: 0xFD971F,
            yellow: 0xE0D561,
            green: 0x98E024,
            blue: 0x58D1EB,
            purple: 0x9D65FF,
            accent: 0xFC971F,
            accent2: 0x9D65FF,
        },
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub radii: CornerRadii,
    pub bg: Color,
    pub bg_rail: Color,
    pub bg_sidebar: Color,
    pub bg_mid: Color,
    pub bg_elevated: Color,
    pub fg: Color,
    pub fg_mid: Color,
    pub fg_muted: Color,
    pub border_subtle: Color,
    pub border_strong: Color,
    pub accent: Color,
    pub accent2: Color,
    pub red: Color,
    pub orange: Color,
    pub yellow: Color,
    pub green: Color,
    pub blue: Color,
    pub purple: Color,
}

impl Palette {
    pub fn from_config(cfg: ThemeConfig) -> Self {
        let r = raw_palette(cfg.variant, cfg.dark);
        let accent = cfg.accent_override.unwrap_or(r.accent);
        Self {
            dark: cfg.dark,
            radii: CornerRadii::for_style(cfg.corners),
            bg: Color::srgb(r.bg),
            bg_rail: Color::srgb(r.bg_darker),
            bg_sidebar: Color::srgb(r.bg_darker),
            bg_mid: Color::srgb(r.bg_mid),
            bg_elevated: Color::srgb(r.bg_elevated),
            fg: Color::srgb(r.fg),
            fg_mid: Color::srgb(r.fg_mid),
            fg_muted: Color::srgb(r.fg_muted),
            border_subtle: Color::srgb(r.border_subtle),
            border_strong: Color::srgb(r.border_strong),
            accent: Color::srgb(accent),
            accent2: Color::srgb(r.accent2),
            red: Color::srgb(r.red),
            orange: Color::srgb(r.orange),
            yellow: Color::srgb(r.yellow),
            green: Color::srgb(r.green),
            blue: Color::srgb(r.blue),
            purple: Color::srgb(r.purple),
        }
    }

    pub const fn tint(&self, c: Color, alpha: f32) -> Color {
        Color { a: alpha, ..c }
    }

    /// High-contrast foreground color for text/icons placed on a solid `pal.accent` fill.
    pub fn on_accent(&self) -> Color {
        if self.dark {
            Color::srgb(0x191919)
        } else {
            Color::srgb(0xFFFDFB)
        }
    }

    /// High-contrast, theme-aware text selection highlight used uniformly across
    /// plain text, Markdown blocks, threads, and floating PiP bubble cards.
    #[inline]
    pub fn selection_color(&self) -> Color {
        self.tint(self.accent, if self.dark { 0.32 } else { 0.28 })
    }

    /// Subtle brightening hover fill for buttons resting on `bg_elevated` surfaces
    /// (avoids dark-mode inversion against `border_subtle`).
    #[inline]
    pub fn hover_elevated(&self) -> Color {
        self.tint(self.fg, if self.dark { 0.12 } else { 0.08 })
    }

    pub fn sender_color(&self, seed: &str) -> Color {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in seed.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        // Keep red (error/danger) and yellow (unread/accent) out of random group sender hues
        let choices = [self.blue, self.green, self.orange, self.purple];
        self.tint(choices[(h as usize) % choices.len()], 0.92)
    }

    pub fn bridge_color(&self, bridge: &BridgeKind) -> Color {
        match bridge {
            BridgeKind::WhatsApp => self.green,
            BridgeKind::Telegram => self.blue,
            BridgeKind::Signal => self.blue,
            BridgeKind::Discord => self.purple,
            BridgeKind::Slack => self.orange,
            BridgeKind::Instagram => self.red,
            BridgeKind::Messenger => self.blue,
            BridgeKind::Other(_) => self.fg_muted,
        }
    }

    /// Distinguishes multiple accounts of the same bridge (e.g. Personal vs Work spaces)
    /// with distinct high-contrast colors while keeping single-account bridges on their brand color.
    pub fn bridge_account_color(
        &self,
        bridge: &BridgeKind,
        account: Option<&BridgeAccount>,
    ) -> Color {
        let Some(acc) = account.filter(|a| a.account_count > 1) else {
            return self.bridge_color(bridge);
        };
        let cycle = match bridge {
            BridgeKind::WhatsApp => [self.green, self.blue, self.orange, self.purple, self.yellow],
            _ => [self.blue, self.green, self.orange, self.purple, self.yellow],
        };
        cycle[acc.account_index % cycle.len()]
    }

    pub fn cached_kit(&self, cfg: ThemeConfig) -> Rc<Kit> {
        thread_local! {
            static KIT_CACHE: RefCell<Option<(ThemeConfig, Rc<Kit>)>> = const { RefCell::new(None) };
        }
        KIT_CACHE.with(|cell| {
            if let Some((cached_cfg, kit)) = cell.borrow().as_ref()
                && *cached_cfg == cfg
            {
                return Rc::clone(kit);
            }
            let kit = Rc::new(self.to_kit());
            *cell.borrow_mut() = Some((cfg, Rc::clone(&kit)));
            kit
        })
    }

    pub fn to_kit(&self) -> Kit {
        let mut kit = Kit::from_palette_focus(
            PaletteSeed {
                bg: self.bg,
                fg: self.fg,
                accent: self.accent,
            },
            PaletteFocus::Accent,
        );
        kit.c.page = self.bg;
        kit.c.bg_base = self.bg;
        kit.c.layer_01 = self.bg_mid;
        kit.c.layer_02 = self.bg_elevated;
        kit.c.success.fg = self.green;
        kit.c.danger.fg = self.red;
        kit.c.warning.fg = self.yellow;
        kit.c.info.fg = self.blue;
        kit.radius.sm = self.radii.control;
        kit.radius.md = self.radii.card;
        kit.radius.lg = self.radii.panel;
        kit
    }
}

/// Applies Monokai Pro specular glass surface styling:
/// continuous squircle corners, top-lit specular sheen gradient, directional border gradient,
/// and crisp 1px inset top rim highlight.
pub fn glass_panel(mut panel: El, pal: &Palette, radius: f32, base_fill: Color) -> El {
    panel = panel.radius(radius).fill(base_fill);
    if radius > 0.0 {
        panel = panel.continuous_corners();
    }
    let (top_sheen, bottom_sheen) = if pal.dark {
        (
            pal.tint(pal.fg, 0.032),
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.06,
            },
        )
    } else {
        (
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.24,
            },
            Color::TRANSPARENT,
        )
    };
    let (top_rim, bottom_rim) = if pal.dark {
        (pal.tint(pal.fg, 0.16), pal.tint(pal.fg, 0.045))
    } else {
        (pal.border_strong, pal.tint(pal.fg, 0.12))
    };
    let inset_rim = if pal.dark {
        pal.tint(pal.fg, 0.07)
    } else {
        Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.65,
        }
    };
    panel
        .gradient(top_sheen, bottom_sheen)
        .border_gradient(1.0, top_rim, bottom_rim)
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: inset_rim,
            inset: true,
        })
}

/// Accent-rimmed glass card for active/playing media instruments and highlighted surfaces.
pub fn glass_card_accent(
    mut card: El,
    pal: &Palette,
    accent: Color,
    radius: f32,
    active: bool,
) -> El {
    card = card.radius(radius).fill(if active {
        pal.bg_mid
    } else {
        pal.tint(pal.bg_mid, 0.94)
    });
    if radius > 0.0 {
        card = card.continuous_corners();
    }
    let (top_sheen, bottom_sheen) = if active {
        (
            pal.tint(accent, if pal.dark { 0.075 } else { 0.09 }),
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: if pal.dark { 0.08 } else { 0.02 },
            },
        )
    } else if pal.dark {
        (
            pal.tint(pal.fg, 0.028),
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.05,
            },
        )
    } else {
        (
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.22,
            },
            Color::TRANSPARENT,
        )
    };
    let (top_rim, bottom_rim) = if active {
        (
            pal.tint(accent, if pal.dark { 0.68 } else { 0.62 }),
            pal.tint(accent, if pal.dark { 0.24 } else { 0.28 }),
        )
    } else if pal.dark {
        (pal.tint(pal.fg, 0.14), pal.tint(pal.fg, 0.04))
    } else {
        (pal.border_strong, pal.tint(pal.fg, 0.10))
    };
    let inset_rim = if active {
        pal.tint(accent, if pal.dark { 0.18 } else { 0.22 })
    } else if pal.dark {
        pal.tint(pal.fg, 0.06)
    } else {
        Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.60,
        }
    };
    card.gradient(top_sheen, bottom_sheen)
        .border_gradient(1.0, top_rim, bottom_rim)
        .box_shadow(Shadow {
            x: 0.0,
            y: 1.0,
            blur: 0.0,
            spread: 0.0,
            color: inset_rim,
            inset: true,
        })
}
