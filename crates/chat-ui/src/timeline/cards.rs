// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::media::build_markdown_block;

use std::rc::Rc;

use chat_state::{
    BundleItem, TimelineMessage, format_bytes,
};
use gomuks_client::EncryptedFileKeys;
use rune::{
    Color, DragItem, El, FileDialogOptions, Icon, Tx,
    col, el, row, spacer, text,
};
use rune_kit::Kit;

use crate::icons::{self, ui_icon};
use crate::state::{
    ActiveModal, UiAction, UiState,
};
use crate::theme::{
    Palette, TYPE_BADGE, TYPE_BODY, TYPE_META, TYPE_SENDER, TYPE_TIME,
};

struct FileRowSpec<'a> {
    room_id: &'a str,
    event_id: &'a str,
    filename: &'a str,
    mimetype: Option<&'a str>,
    size: Option<u64>,
    mxc: Option<&'a str>,
    encrypted: bool,
    keys: Option<&'a EncryptedFileKeys>,
    is_pending: bool,
}

fn build_file_row_inner(spec: FileRowSpec<'_>, pal: &Palette) -> El {
    let (short_type, type_color) = friendly_file_type(spec.filename, spec.mimetype, pal);
    let mut meta = match spec.size {
        Some(sz) => format!("{short_type} · {}", format_bytes(sz)),
        None => short_type.to_owned(),
    };
    if spec.is_pending {
        meta.push_str(" · sending…");
    }

    let fname_open = spec.filename.to_owned();
    let fname_save = spec.filename.to_owned();
    let mxc_open = spec.mxc.map(str::to_owned);
    let mxc_save = spec.mxc.map(str::to_owned);
    let enc = spec.encrypted;
    let keys_open = spec.keys.cloned();
    let keys_save = spec.keys.cloned();
    let drag_cache_key = spec.mxc.map(|m| UiState::media_cache_key(m, false));
    let rid_ctx = spec.room_id.to_owned();
    let eid_ctx = spec.event_id.to_owned();
    let is_real = !spec.event_id.starts_with('~');

    row()
        .w_full()
        .min_w(0.0)
        .px(11.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .hover_group()
        .hover_fill(pal.tint(pal.bg_elevated, 0.72))
        .drag_out(move |st: &UiState| {
            drag_cache_key
                .as_deref()
                .and_then(|k| st.media_disk_paths.get(k))
                .map(|p| DragItem::new().file(p))
        })
        .on_secondary_press(move |st: &mut UiState, press, tx: &mut Tx| {
            if is_real {
                let selected_text = tx
                    .text_selection()
                    .map(|sel| sel.text().to_owned())
                    .filter(|t| !t.trim().is_empty());
                st.context_anchor = Some([press.x, press.y]);
                st.active_modal = Some(ActiveModal::MessageMenu {
                    room_id: rid_ctx.clone(),
                    event_id: eid_ctx.clone(),
                    selected_text,
                    target_bundle_item: true,
                });
            }
        })
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(10.0)
                .center_y()
                .on_press(move |st: &mut UiState| {
                    if let Some(m) = mxc_open.clone() {
                        st.emit(UiAction::OpenMediaExternally {
                            mxc: m,
                            encrypted: enc,
                            keys: keys_open.clone(),
                            filename: fname_open.clone(),
                        });
                    }
                })
                .child(
                    el().size(34.0, 34.0)
                        .min_w(34.0)
                        .min_h(34.0)
                        .center()
                        .radius(pal.radii.control)
                        .fill(pal.tint(type_color, 0.13))
                        .child(ui_icon(file_type_icon(short_type), 16.0, type_color)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(spec.filename)
                                .font(TYPE_BODY)
                                .color(pal.fg)
                                .truncate_middle()
                                .help_when_truncated(spec.filename)
                                .selectable(true)
                                .selection_color(pal.selection_color()),
                        )
                        .child(text(&meta).font(TYPE_TIME).color(pal.fg_muted).truncate()),
                ),
        )
        .child(
            el().size(28.0, 28.0)
                .min_w(28.0)
                .center()
                .radius(pal.radii.control)
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.bg_elevated)
                .group_opacity(0.45, 1.0)
                .help("Save file…")
                .on_press(move |_: &mut UiState, tx: &mut Tx| {
                    let Some(mxc_val) = mxc_save.clone() else {
                        return;
                    };
                    let k_cb = keys_save.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Save file".into(),
                            file_name: Some(fname_save.clone()),
                            ..Default::default()
                        },
                        move |st: &mut UiState, res, _| {
                            if let Ok(Some(dest)) = res {
                                st.emit(UiAction::SaveMediaToPath {
                                    mxc: mxc_val,
                                    encrypted: enc,
                                    keys: k_cb,
                                    dest,
                                });
                            }
                        },
                    );
                })
                .child(ui_icon(&icons::DOWNLOAD, 14.5, pal.fg_muted)),
        )
}

fn file_card_shell(pal: &Palette, max_col_w: f32) -> El {
    let mut shell = col()
        .w_full()
        .max_w(max_col_w)
        .radius(pal.radii.card)
        .clip_corners([pal.radii.card; 4])
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle);
    if pal.radii.card > 0.5 {
        shell = shell.continuous_corners();
    }
    shell
}

pub(super) fn build_file_body(
    s: &UiState,
    room_id: &str,
    msg: &TimelineMessage,
    pal: &Palette,
    kit: &Rc<Kit>,
    max_col_w: f32,
) -> El {
    let fname = msg
        .media_filename
        .as_deref()
        .unwrap_or(msg.body.as_str());
    let card = file_card_shell(pal, max_col_w).child(build_file_row_inner(
        FileRowSpec {
            room_id,
            event_id: &msg.event_id,
            filename: fname,
            mimetype: msg.media_mimetype.as_deref(),
            size: msg.media_size,
            mxc: msg.media_mxc.as_deref(),
            encrypted: msg.media_encrypted,
            keys: msg.media_keys.as_ref(),
            is_pending: msg.is_pending,
        },
        pal,
    ));

    let mut out = col().w_full().min_w(0.0).gap(6.0).child(card);
    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

pub(super) fn build_file_bundle_body(
    s: &UiState,
    room_id: &str,
    msg: &TimelineMessage,
    pal: &Palette,
    kit: &Rc<Kit>,
    max_col_w: f32,
) -> El {
    if msg.bundle_items.is_empty() {
        return build_file_body(s, room_id, msg, pal, kit, max_col_w);
    }
    let mut card = file_card_shell(pal, max_col_w);
    for (idx, item) in msg.bundle_items.iter().enumerate() {
        if idx > 0 {
            card = card.child(
                el().w_full()
                    .h(1.0)
                    .fill(pal.tint(pal.border_subtle, 0.7)),
            );
        }
        let fname = bundle_item_filename(item, idx);
        card = card.child(build_file_row_inner(
            FileRowSpec {
                room_id,
                event_id: &item.event_id,
                filename: &fname,
                mimetype: item.mimetype.as_deref(),
                size: item.size,
                mxc: item.mxc.as_deref(),
                encrypted: item.encrypted,
                keys: item.keys.as_ref(),
                is_pending: item.is_pending,
            },
            pal,
        ));
    }

    let mut out = col().w_full().min_w(0.0).gap(6.0).child(card);
    if let Some(cap_md) = &msg.media_caption_markdown {
        out = out.child(build_markdown_block(
            s,
            &format!("{}-cap", msg.event_id),
            cap_md,
            pal,
            kit,
        ));
    }
    out
}

fn bundle_item_filename(item: &BundleItem, idx: usize) -> String {
    item.filename
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("Attachment {}", idx + 1))
}

pub(super) fn build_location_body(msg: &TimelineMessage, pal: &Palette) -> El {
    let Some(loc) = &msg.location else {
        return text(&msg.body)
            .font(TYPE_BODY)
            .color(pal.fg)
            .selectable(true)
            .selection_color(pal.selection_color());
    };
    let osm_url = format!(
        "https://www.openstreetmap.org/?mlat={}&mlon={}#map=16/{}/{}",
        loc.lat, loc.lon, loc.lat, loc.lon
    );
    row()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .max_w(440.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .child(
            el().size(32.0, 32.0)
                .center()
                .radius(pal.radii.control)
                .fill(pal.tint(pal.green, 0.16))
                .child(ui_icon(&icons::MAP_PIN, 16.0, pal.green)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(&loc.description)
                        .font(TYPE_BODY)
                        .color(pal.fg)
                        .wrap()
                        .selectable(true)
                        .selection_color(pal.selection_color()),
                )
                .child(
                    text(format!("{:.5}, {:.5}", loc.lat, loc.lon))
                        .font(TYPE_TIME)
                        .color(pal.fg_muted)
                        .selectable(true)
                        .selection_color(pal.selection_color()),
                ),
        )
        .child(
            el().px(9.0)
                .py(5.0)
                .radius(pal.radii.control)
                .fill(pal.bg_elevated)
                .border(1.0, pal.border_subtle)
                .hover_fill(pal.hover_elevated())
                .on_press(move |st: &mut UiState| {
                    st.emit(UiAction::OpenExternalUrl(osm_url.clone()));
                })
                .child(text("Map").font(TYPE_META).color(pal.fg)),
        )
}

pub(super) fn build_poll_body(room_id: &str, msg: &TimelineMessage, pal: &Palette) -> El {
    let Some(poll) = &msg.poll else {
        return text(&msg.body)
            .font(TYPE_BODY)
            .color(pal.fg)
            .selectable(true)
            .selection_color(pal.selection_color());
    };
    let mut card = col()
        .max_w(440.0)
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(pal.radii.card)
        .fill(pal.bg_mid)
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(ui_icon(&icons::BAR_CHART_2, 13.0, pal.accent))
                .child(text("POLL").font(TYPE_BADGE).color(pal.accent))
                .child(spacer())
                .child(
                    text(if poll.ended {
                        "Ended".to_owned()
                    } else {
                        format!(
                            "{} vote{}",
                            poll.total_votes,
                            if poll.total_votes == 1 { "" } else { "s" }
                        )
                    })
                    .font(TYPE_TIME)
                    .color(pal.fg_muted),
                ),
        )
        .child(
            text(&poll.question)
                .font(TYPE_SENDER)
                .color(pal.fg)
                .wrap()
                .selectable(true)
                .selection_color(pal.selection_color()),
        );

    for ans in &poll.answers {
        let pct = if poll.total_votes > 0 {
            ((ans.votes as f32 / poll.total_votes as f32) * 100.0).round() as u32
        } else {
            0
        };
        let rid = room_id.to_owned();
        let poll_id = msg.event_id.clone();
        let ans_id = ans.id.clone();
        let ended = poll.ended;
        card = card.child(
            col()
                .w_full()
                .px(9.0)
                .py(7.0)
                .gap(4.0)
                .radius(pal.radii.control)
                .fill(if ans.own_voted {
                    pal.tint(pal.accent, 0.10)
                } else {
                    pal.bg
                })
                .hover_fill(pal.bg_elevated)
                .border(
                    1.0,
                    if ans.own_voted {
                        pal.tint(pal.accent, 0.45)
                    } else {
                        pal.border_subtle
                    },
                )
                .on_press(move |st: &mut UiState| {
                    if !ended {
                        st.emit(UiAction::VotePoll {
                            room_id: rid.clone(),
                            poll_event_id: poll_id.clone(),
                            answer_id: ans_id.clone(),
                        });
                    }
                })
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(ui_icon(
                            if ans.own_voted {
                                &icons::CHECK_CIRCLE_2
                            } else {
                                &icons::CIRCLE
                            },
                            15.0,
                            if ans.own_voted { pal.accent } else { pal.fg_muted },
                        ))
                        .child(
                            text(&ans.text)
                                .font(TYPE_BODY)
                                .color(pal.fg)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap(),
                        )
                        .child(
                            text(format!("{pct}% ({})", ans.votes))
                                .font(TYPE_TIME)
                                .color(pal.fg_muted),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .h(4.0)
                        .radius(2.0)
                        .fill(pal.bg_elevated)
                        .child(
                            el().grow(pct as f32)
                                .h_full()
                                .radius(2.0)
                                .fill(if ans.own_voted {
                                    pal.accent
                                } else {
                                    pal.tint(pal.fg_muted, 0.65)
                                }),
                        )
                        .child(el().grow((100 - pct) as f32).h_full()),
                ),
        );
    }

    card
}

pub(crate) fn file_type_icon(short_type: &str) -> &'static Icon {
    match short_type {
        "VIDEO" => &icons::FILM,
        "IMAGE" => &icons::IMAGE,
        "AUDIO" => &icons::MIC,
        _ => &icons::FILE_TEXT,
    }
}

pub(crate) fn friendly_file_type(
    filename: &str,
    mime: Option<&str>,
    pal: &Palette,
) -> (&'static str, Color) {
    let ext = filename
        .rsplit('.')
        .next()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => ("PDF", pal.red),
        "vcf" => ("CONTACT", pal.green),
        "doc" | "docx" | "odt" | "rtf" => ("DOC", pal.blue),
        "xls" | "xlsx" | "ods" | "csv" => ("SHEET", pal.green),
        "ppt" | "pptx" | "odp" => ("SLIDES", pal.orange),
        "zip" | "tar" | "gz" | "xz" | "7z" | "rar" => ("ARCHIVE", pal.purple),
        "mp3" | "ogg" | "opus" | "wav" | "flac" | "m4a" => ("AUDIO", pal.accent2),
        "mp4" | "mkv" | "webm" | "mov" => ("VIDEO", pal.purple),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => ("IMAGE", pal.blue),
        "json" | "toml" | "yaml" | "yml" | "rs" | "ts" | "py" | "go" | "md" | "txt" => {
            ("TEXT", pal.fg_mid)
        }
        _ => match mime {
            Some(m) if m.contains("pdf") => ("PDF", pal.red),
            Some(m) if m.contains("spreadsheet") || m.contains("excel") => ("SHEET", pal.green),
            Some(m) if m.contains("word") || m.contains("document") => ("DOC", pal.blue),
            Some(m) if m.contains("zip") || m.contains("compressed") => ("ARCHIVE", pal.purple),
            _ => ("FILE", pal.blue),
        },
    }
}
