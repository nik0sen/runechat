// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod audio;
mod gif;
mod theme_watch;
mod worker;

use std::sync::OnceLock;

use chat_ui::{
    BubbleCardState, BubbleRailState, ThemeConfig, UiAction, UiState, build_card_overlay_spec,
    build_rail_overlay_spec, handle_global_key, handle_key_capture, load_bubble_settings, view,
};
use gomuks_client::GomuksConfig;
use rune::{
    App, AppSpec, ColorScheme, GpuBudget, ImageCache, ImageLimits, NetworkStatus, Tx, Waker,
};
use rune_notify::Identity;
use tracing_subscriber::EnvFilter;

static DEFAULT_HOMESERVER: OnceLock<String> = OnceLock::new();

fn init_ui_state() -> UiState {
    let hs = DEFAULT_HOMESERVER
        .get()
        .map(String::as_str)
        .unwrap_or("https://matrix.org");
    UiState::new(hs)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,runechat=debug,gomuks_client=info")),
        )
        .with_target(false)
        .init();

    if !rune::is_headless() && !rune::single_instance("runechat") {
        return;
    }

    let config = GomuksConfig::load();
    let _ = DEFAULT_HOMESERVER.set(config.default_homeserver.clone());
    let initial_dark = ThemeConfig::load().dark;

    let _ = rune_notify::register(&Identity::new("runechat", "RuneChat").icon_name("runechat"));
    rune_notify::prepare();

    ImageCache::set_gpu_budget(Some(GpuBudget {
        resident: 192 * 1024 * 1024,
        volatile: 64 * 1024 * 1024,
    }));

    let spec = AppSpec {
        min_size: Some((520.0, 480.0)),
        setup: Some(|st: &mut UiState, waker: Waker| {
            st.waker = Some(waker.clone());
            let limits = ImageLimits::new().with_stream_animations_over(2 * 1024 * 1024);
            st.images = Some(ImageCache::new(waker).with_default_limits(limits));
        }),
        poll: Some(|st: &mut UiState, t: f64, tx: &mut Tx| st.poll_timers(t, tx)),
        on_key: Some(handle_global_key),
        ..AppSpec::new("RuneChat", (1180.0, 820.0), init_ui_state, view)
    };

    let mut app = App::new(spec)
        .app_id("runechat")
        .prewarm_shaders(chat_ui::shaders::all_prewarm_shaders())
        .on_key_capture(handle_key_capture)
        .on_focus(|st: &mut UiState, focused: bool, tx: &mut Tx| {
            st.chat.window_focused = focused;
            st.on_main_window_focus_for_bubbles(focused);
            // Pause animated GIF frame scheduling while unfocused -> 0% idle GPU/CPU burn!
            tx.set_animated_images_paused(!focused);
            let mut marked = false;
            if focused
                && !st.scrolled_up
                && let Some(rid) = st
                    .chat
                    .selected_room()
                    .filter(|r| r.has_numeric_unread())
                    .map(|r| r.meta.room_id.clone())
            {
                st.mark_room_read(&rid, Some(tx));
                marked = true;
            }
            if !marked {
                tx.live_only();
            }
        })
        .on_network_change(|st: &mut UiState, status: NetworkStatus, tx: &mut Tx| {
            if status.online {
                st.emit(UiAction::ResetNetwork);
            }
            tx.live_only();
        })
        .on_rest(|st: &mut UiState, _tx: &mut Tx| st.trim_caches_at_rest(false))
        .on_memory_warning(|st: &mut UiState, _tx: &mut Tx| st.trim_caches_at_rest(true))
        .recover_panics(true)
        .trim_heap_at_rest(true);

    let handle = app.handle();
    let h_disp = handle.clone();
    app = app.on_displays(move |_ev, displays| {
        let Some(disp) = displays
            .iter()
            .find(|d| d.primary)
            .or_else(|| displays.first())
        else {
            return;
        };
        let scale = if disp.scale.is_finite() && disp.scale > 0.25 {
            disp.scale as f32
        } else {
            1.0
        };
        let new_vw = (disp.size.0 as f32 / scale).round();
        let new_vh = (disp.size.1 as f32 / scale).round();
        if new_vw >= 200.0 && new_vh >= 200.0 {
            h_disp.update_if(move |st, _| {
                if (st.bubbles.viewport_w - new_vw).abs() > 1.5
                    || (st.bubbles.viewport_h - new_vh).abs() > 1.5
                {
                    st.bubbles.viewport_w = new_vw;
                    st.bubbles.viewport_h = new_vh;
                    if st.bubbles.rail_visible {
                        st.sync_bubble_overlays(false);
                    }
                }
                false
            });
        }
    });
    handle.set_color_scheme(if initial_dark {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    });

    if !rune::is_headless() {
        let h_click = handle.clone();
        rune_notify::on_click(move |click| {
            if let Some(tok) = click.activation_token() {
                h_click.activate(tok);
            } else {
                h_click.open();
            }
            if let Some(room_id) = click.get("room_id").map(str::to_owned) {
                h_click.update(move |st, tx| {
                    st.select_room(&room_id, tx);
                    st.emit(UiAction::FocusMainWindow);
                });
            } else {
                h_click.update(|st, _| {
                    st.emit(UiAction::FocusMainWindow);
                });
            }
        });

        let initial_bubbles = load_bubble_settings();
        let h_caps = handle.clone();
        let rail_overlay = app.overlay(
            build_rail_overlay_spec(initial_bubbles.above_fullscreen).on_created(move |created| {
                let caps = created.capabilities;
                h_caps.update_if(move |st, _| {
                    st.on_bubble_rail_created(caps);
                    false
                });
            }),
            BubbleRailState {
                main_handle: Some(handle.clone()),
                ..Default::default()
            },
        );
        let rail_self = rail_overlay.clone();
        rail_overlay.update(move |rs, _| {
            rs.self_handle = Some(rail_self);
        });
        let card_overlay = app.overlay(
            build_card_overlay_spec(initial_bubbles.above_fullscreen),
            BubbleCardState {
                main_handle: Some(handle.clone()),
                ..Default::default()
            },
        );
        let card_self = card_overlay.clone();
        card_overlay.update(move |cs, _| {
            cs.self_handle = Some(card_self);
        });

        let sink = worker::spawn_backend_worker(config, handle.clone());
        theme_watch::spawn_theme_watcher(handle.clone());
        handle.update(move |st, _| {
            st.action_sink = Some(sink);
            st.attach_bubble_overlays(rail_overlay, card_overlay);
        });
    }

    app.run();
}
