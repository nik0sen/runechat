// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use gomuks_client::ConnectionStatus;
use rune::{El, Key, KeyEvent, Shadow, Tx, col, el, row, secret_input, text, text_input};

use crate::state::{UiAction, UiState};
use crate::theme::{Palette, TYPE_BODY, TYPE_META, TYPE_SUB, TYPE_TITLE, mono_style, ui_style};

pub fn build_auth_screen(s: &UiState, pal: &Palette) -> El {
    let conn_label = match &s.chat.connection {
        ConnectionStatus::Connected => ("Connected to gomuks daemon", pal.green),
        ConnectionStatus::Connecting => ("Connecting to gomuks daemon…", pal.yellow),
        ConnectionStatus::Reconnecting(e) => {
            let _ = e;
            ("Reconnecting to gomuks daemon…", pal.orange)
        }
    };

    let card = if !matches!(s.chat.connection, ConnectionStatus::Connected) {
        build_connecting_card(s, pal)
    } else if s.chat.client_state.is_logged_in && !s.chat.client_state.is_verified {
        build_verify_card(s, pal)
    } else {
        build_login_card(s, pal)
    };

    col()
        .key("auth-screen")
        .w_full()
        .h_full()
        .fill(pal.bg)
        .center()
        .padding(24.0)
        .gap(16.0)
        .child(card)
        .child(
            row()
                .center_y()
                .gap(8.0)
                .child(el().size(8.0, 8.0).radius(4.0).fill(conn_label.1))
                .child(text(conn_label.0).font(TYPE_META).color(pal.fg_muted)),
        )
}

fn build_connecting_card(s: &UiState, pal: &Palette) -> El {
    let detail = match &s.chat.connection {
        ConnectionStatus::Reconnecting(err) => err.as_str(),
        _ => "Waiting for gomuks daemon to respond",
    };
    col()
        .key("connecting-card")
        .w(440.0)
        .padding(28.0)
        .gap(12.0)
        .fill(pal.bg_sidebar)
        .radius(pal.radii.panel)
        .border(1.0, pal.border_subtle)
        .child(text("RuneChat").font(ui_style(22.0, 700.0)).color(pal.accent))
        .child(
            text("Connecting to gomuks daemon…")
                .font(TYPE_TITLE)
                .color(pal.fg),
        )
        .child(
            text(detail)
                .font(TYPE_SUB)
                .color(pal.fg_muted)
                .wrap_anywhere(),
        )
        .child(
            text("Verify gomuks is running and check ~/.config/runechat/config.toml")
                .font(TYPE_META)
                .color(pal.blue),
        )
}

fn build_login_card(s: &UiState, pal: &Palette) -> El {
    let hs_field = text_input(&s.login_homeserver, TYPE_BODY)
        .key("login-homeserver")
        .single_line()
        .w_full()
        .color(pal.fg)
        .placeholder("https://matrix.org", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|st: &mut UiState| &mut st.login_homeserver)
        .on_submit(|_: &mut UiState, tx: &mut Tx| {
            tx.focus("login-username", false);
        });

    let user_field = text_input(&s.login_username, TYPE_BODY)
        .key("login-username")
        .single_line()
        .w_full()
        .color(pal.fg)
        .placeholder("@alice:matrix.org or username", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|st: &mut UiState| &mut st.login_username)
        .on_submit(|_: &mut UiState, tx: &mut Tx| {
            tx.focus("login-password", false);
        });

    let pass_field = secret_input(&s.login_password, TYPE_BODY)
        .key("login-password")
        .w_full()
        .color(pal.fg)
        .placeholder("Password", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_secret_edit(|st: &mut UiState| &mut st.login_password)
        .on_input_key(|st: &mut UiState, ev: &KeyEvent, _tx: &mut Tx| {
            if ev.key == Key::Enter {
                st.submit_login();
                return true;
            }
            false
        })
        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
            st.submit_login();
        });

    let mut card = col()
        .key("login-card")
        .w(440.0)
        .padding(28.0)
        .gap(14.0)
        .fill(pal.bg_sidebar)
        .radius(pal.radii.panel)
        .border(1.0, pal.border_subtle)
        .box_shadow(Shadow {
            x: 0.0,
            y: 12.0,
            blur: 32.0,
            spread: 0.0,
            color: pal.tint(rune::Color::BLACK, 0.35),
            inset: false,
        })
        .child(
            col()
                .gap(4.0)
                .child(text("RuneChat").font(ui_style(22.0, 700.0)).color(pal.accent))
                .child(
                    text("Sign in to your Matrix homeserver via local gomuks daemon")
                        .w_full()
                        .wrap()
                        .font(TYPE_SUB)
                        .color(pal.fg_muted),
                ),
        )
        .child(labeled_field("Homeserver URL", hs_field, pal))
        .child(labeled_field("Username", user_field, pal))
        .child(labeled_field("Password", pass_field, pal));

    if let Some(err) = &s.login_error {
        card = card.child(
            el().w_full()
                .padding(10.0)
                .radius(pal.radii.control)
                .fill(pal.tint(pal.red, 0.14))
                .border(1.0, pal.tint(pal.red, 0.45))
                .child(text(err).font(TYPE_SUB).color(pal.red).wrap_anywhere()),
        );
    }

    let btn_label = if s.login_busy {
        "Signing in…"
    } else {
        "Sign in"
    };

    card.child(
        el().key("login-submit")
            .w_full()
            .h(38.0)
            .center()
            .radius(pal.radii.control)
            .fill(if s.login_busy {
                pal.tint(pal.accent, 0.5)
            } else {
                pal.accent
            })
            .hover_fill(pal.yellow)
            .press_scale(0.98)
            .on_press(|st: &mut UiState| st.submit_login())
            .child(
                text(btn_label)
                    .font(ui_style(13.5, 700.0))
                    .color(pal.on_accent()),
            ),
    )
}

fn build_verify_card(s: &UiState, pal: &Palette) -> El {
    let key_field = text_input(&s.verify_key, mono_style(12.5, 450.0))
        .key("verify-key")
        .single_line()
        .w_full()
        .color(pal.fg)
        .placeholder("EsT… recovery key or Security Passphrase", pal.fg_muted)
        .caret(pal.accent, pal.tint(pal.accent, 0.25))
        .on_edit(|st: &mut UiState| &mut st.verify_key)
        .on_submit(|st: &mut UiState, _tx: &mut Tx| {
            st.submit_verify();
        });

    let mut card = col()
        .key("verify-card")
        .w(480.0)
        .padding(28.0)
        .gap(14.0)
        .fill(pal.bg_sidebar)
        .radius(pal.radii.panel)
        .border(1.0, pal.border_subtle)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("Verify this device")
                        .font(ui_style(20.0, 700.0))
                        .color(pal.accent),
                )
                .child(
                    text(format!(
                        "Signed in as {}. Enter your active Matrix Recovery Key or Security Passphrase to decrypt room history.",
                        s.chat.client_state.user_id
                    ))
                    .w_full()
                    .wrap()
                    .font(TYPE_SUB)
                    .color(pal.fg_muted),
                ),
        )
        .child(labeled_field("Recovery Key / Passphrase", key_field, pal));

    if let Some(err) = &s.verify_error {
        let hint = if err.contains("incorrect SSSS key") {
            "That key/passphrase doesn't match your account's active Secure Backup key. Try your Security Passphrase or check Element → Settings → Security & Privacy for your latest Recovery Key."
        } else {
            ""
        };
        let mut err_box = col()
            .w_full()
            .padding(10.0)
            .gap(6.0)
            .radius(pal.radii.control)
            .fill(pal.tint(pal.red, 0.14))
            .border(1.0, pal.tint(pal.red, 0.45))
            .child(text(err).w_full().font(TYPE_SUB).color(pal.red).wrap_anywhere());
        if !hint.is_empty() {
            err_box = err_box.child(text(hint).w_full().wrap().font(TYPE_META).color(pal.fg_mid));
        }
        card = card.child(err_box);
    }

    let btn_label = if s.verify_busy {
        "Verifying…"
    } else {
        "Verify & Decrypt History"
    };

    card.child(
        row()
            .w_full()
            .gap(10.0)
            .child(
                el().key("verify-submit")
                    .grow(1.0)
                    .h(38.0)
                    .center()
                    .radius(pal.radii.control)
                    .fill(if s.verify_busy {
                        pal.tint(pal.green, 0.5)
                    } else {
                        pal.green
                    })
                    .press_scale(0.98)
                    .on_press(|st: &mut UiState| st.submit_verify())
                    .child(
                        text(btn_label)
                            .font(ui_style(13.5, 700.0))
                            .color(pal.on_accent()),
                    ),
            )
            .child(
                el().key("verify-logout")
                    .px(14.0)
                    .h(38.0)
                    .center()
                    .radius(pal.radii.control)
                    .fill(pal.bg_mid)
                    .hover_fill(pal.bg_elevated)
                    .border(1.0, pal.border_subtle)
                    .on_press(|st: &mut UiState| {
                        st.verify_error = None;
                        st.emit(UiAction::Logout);
                    })
                    .child(text("Log out").font(TYPE_META).color(pal.fg_mid)),
            ),
    )
}

fn labeled_field(label: &str, input: El, pal: &Palette) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(text(label).font(TYPE_META).color(pal.fg_mid))
        .child(
            el().w_full()
                .px(12.0)
                .py(9.0)
                .radius(pal.radii.control)
                .fill(pal.bg)
                .border(1.0, pal.border_strong)
                .child(input),
        )
}
