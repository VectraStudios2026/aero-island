#![cfg(windows)]

use crate::anim::{IslandAnimator, IslandMode, IslandTab};
use crate::config::{AppConfig, ACCENT_PRESETS};
use crate::modules::clipboard::ClipboardHistory;
use crate::modules::media::MediaState;
use crate::modules::reminders::ReminderStore;
use crate::modules::shelf::FileShelf;
use crate::render::{
    brush, draw_glass_capsule, draw_text, draw_text_right, rect_f, rgba, rrect, truncate_ellipsis,
    D2DContext, HitAction, HitRect,
};
use chrono::Local;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

pub const ISLAND_SURFACE_W: i32 = 580;
pub const ISLAND_SURFACE_H: i32 = 310;

#[allow(clippy::too_many_arguments)]
pub fn render_island(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    anim: &IslandAnimator,
    active_tab: IslandTab,
    settings_page: usize,
    cfg: &AppConfig,
    media: &MediaState,
    clips: &ClipboardHistory,
    shelf: &FileShelf,
    reminders: &ReminderStore,
    hits: &mut Vec<HitRect>,
) {
    hits.clear();

    let w = anim.width.value.max(40.0);
    let h = anim.height.value.max(5.0);
    let r = anim.radius.value.clamp(2.5, h * 0.5);
    let x = (ISLAND_SURFACE_W as f32 - w) * 0.5;
    let y = anim.y_offset.value;
    let accent = cfg.accent_rgb;

    draw_glass_capsule(
        rt,
        x,
        y,
        w,
        h,
        r,
        cfg.glass_theme.rgb(),
        cfg.glass_opacity,
        accent,
        anim.hover_glow.value,
        anim.shimmer_phase,
        anim.shimmer_active,
    );

    // Stealth line mode: render only the minimal glowing bar
    if h < 14.0 {
        return;
    }

    let content_a = anim.content_alpha.value.clamp(0.0, 1.0);

    // Collapsed / Peek pill content (fades out as island expands)
    let compact_a = (1.0 - content_a * 1.4).clamp(0.0, 1.0);
    if compact_a > 0.02 {
        if anim.toast.is_visible() && anim.mode == IslandMode::Peek {
            render_toast_banner(rt, ctx, anim, x, y, w, h, accent, compact_a);
        } else {
            render_collapsed_pill(rt, ctx, anim, cfg, media, x, y, w, h, accent, compact_a);
        }
    }

    // Expanded tabbed panel content (fades in smoothly as springs open)
    if content_a > 0.05 && h > 120.0 {
        render_expanded_body(
            rt,
            ctx,
            anim,
            active_tab,
            settings_page,
            cfg,
            media,
            clips,
            shelf,
            reminders,
            x,
            y,
            w,
            h,
            content_a,
            hits,
        );
    }
}

fn format_clock(use_24h: bool) -> String {
    if use_24h {
        Local::now().format("%H:%M").to_string()
    } else {
        Local::now().format("%I:%M").to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn render_collapsed_pill(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    anim: &IslandAnimator,
    cfg: &AppConfig,
    media: &MediaState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    accent: [u8; 3],
    alpha: f32,
) {
    let now = format_clock(cfg.use_24h_clock);

    // Left status pulse dot
    let pulse = 0.65 + 0.35 * (anim.pulse_time * 3.0).sin();
    let dot_color = if media.is_playing {
        rgba(accent[0], accent[1], accent[2], alpha * pulse)
    } else {
        rgba(120, 220, 165, alpha * 0.85)
    };
    if let Some(db) = brush(rt, dot_color) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(x + 15.0, y + (h - 7.0) * 0.5, 7.0, 7.0, 3.5), &db);
        }
    }

    // Center clock or active track snippet
    let center_text = if media.is_playing {
        truncate_ellipsis(&media.title, 18)
    } else {
        now
    };
    draw_text(
        rt,
        &ctx.font_clock,
        &center_text,
        rect_f(x + 28.0, y, w - 76.0, h),
        rgba(244, 247, 255, 0.96 * alpha),
    );

    // Right animated audio waveform bars
    let bar_count = anim.waveform.bars.len().min(5);
    let bar_w = 2.6f32;
    let gap = 2.4f32;
    let total_bw = bar_count as f32 * (bar_w + gap);
    let start_x = x + w - total_bw - 14.0;
    let max_bar_h = (h * 0.48).min(16.0);

    if let Some(wb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.92 * alpha)) {
        unsafe {
            for i in 0..bar_count {
                let level = anim.waveform.bars[i].value;
                let bh = (max_bar_h * level).max(3.0);
                let bx = start_x + i as f32 * (bar_w + gap);
                let by = y + (h - bh) * 0.5;
                rt.FillRoundedRectangle(&rrect(bx, by, bar_w, bh, 1.3), &wb);
            }
        }
    }
}

fn render_toast_banner(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    anim: &IslandAnimator,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    accent: [u8; 3],
    alpha: f32,
) {
    let s = anim.toast.scale.value.clamp(0.6, 1.15);
    let text = truncate_ellipsis(&anim.toast.message, 38);
    draw_text(
        rt,
        &ctx.font_clock,
        &text,
        rect_f(x + 18.0, y + 4.0, w - 36.0, h - 14.0),
        rgba(248, 250, 255, (alpha * s).clamp(0.0, 1.0)),
    );

    // Smooth shrinking progress bar along bottom edge
    let prog = anim.toast.progress();
    let bar_w = (w - 44.0) * prog;
    if bar_w > 2.0 {
        if let Some(pb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.85 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(x + 22.0, y + h - 7.5, bar_w, 2.8, 1.4), &pb);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_expanded_body(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    anim: &IslandAnimator,
    active_tab: IslandTab,
    settings_page: usize,
    cfg: &AppConfig,
    media: &MediaState,
    clips: &ClipboardHistory,
    shelf: &FileShelf,
    reminders: &ReminderStore,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    alpha: f32,
    hits: &mut Vec<HitRect>,
) {
    let accent = cfg.accent_rgb;
    let pad = 16.0f32;
    let tab_bar_y = y + 12.0;
    let tab_bar_h = 30.0f32;
    let tab_bar_w = w - pad * 2.0 - 58.0; // leave space for live clock on right
    let tab_count = IslandTab::ALL.len() as f32;
    let tab_w = tab_bar_w / tab_count;

    // Tab bar glass track
    if let Some(track) = brush(rt, rgba(255, 255, 255, 0.06 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(x + pad, tab_bar_y, tab_bar_w, tab_bar_h, 15.0), &track);
        }
    }

    // Elastic spring-sliding active tab highlight pill (stretches with velocity!)
    let stretch = anim.tab_pill_stretch();
    let pill_w = (tab_w - 4.0) * stretch;
    let pill_center = x + pad + (anim.tab_pill_x.value + 0.5) * tab_w;
    let pill_x = (pill_center - pill_w * 0.5)
        .clamp(x + pad + 2.0, x + pad + tab_bar_w - pill_w - 2.0);
    if let Some(pb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.28 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(pill_x, tab_bar_y + 2.0, pill_w, tab_bar_h - 4.0, 13.0), &pb);
        }
    }
    if let Some(pr) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.55 * alpha)) {
        unsafe {
            rt.DrawRoundedRectangle(
                &rrect(pill_x + 0.5, tab_bar_y + 2.5, pill_w - 1.0, tab_bar_h - 5.0, 13.0),
                &pr,
                0.9,
                None,
            );
        }
    }

    // Tab labels & hit zones
    for (i, tab) in IslandTab::ALL.iter().enumerate() {
        let tx = x + pad + i as f32 * tab_w;
        let tr = rect_f(tx, tab_bar_y, tab_w, tab_bar_h);
        hits.push(HitRect {
            rect: tr,
            action: HitAction::SelectTab(i),
        });
        let color = if *tab == active_tab {
            rgba(255, 255, 255, 0.98 * alpha)
        } else {
            rgba(180, 190, 210, 0.78 * alpha)
        };
        draw_text(rt, &ctx.font_badge, tab.label(), tr, color);
    }

    // Top-right live clock
    let clock = format_clock(cfg.use_24h_clock);
    draw_text(
        rt,
        &ctx.font_clock,
        &clock,
        rect_f(x + w - pad - 52.0, tab_bar_y, 52.0, tab_bar_h),
        rgba(220, 230, 248, 0.9 * alpha),
    );

    // Content viewport
    let body_x = x + pad;
    let body_y = tab_bar_y + tab_bar_h + 12.0;
    let body_w = w - pad * 2.0;
    let body_h = (y + h - pad) - body_y;

    match active_tab {
        IslandTab::Music => render_music_tab(rt, ctx, anim, media, accent, body_x, body_y, body_w, body_h, alpha, hits),
        IslandTab::Clipboard => render_clipboard_tab(rt, ctx, clips, accent, body_x, body_y, body_w, body_h, alpha, hits),
        IslandTab::Shelf => render_shelf_tab(rt, ctx, shelf, accent, body_x, body_y, body_w, body_h, alpha, hits),
        IslandTab::Reminders => render_reminders_tab(rt, ctx, reminders, accent, body_x, body_y, body_w, body_h, alpha, hits),
        IslandTab::Settings => render_settings_tab(rt, ctx, cfg, settings_page, accent, body_x, body_y, body_w, body_h, alpha, hits),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_music_tab(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    anim: &IslandAnimator,
    media: &MediaState,
    accent: [u8; 3],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    alpha: f32,
    hits: &mut Vec<HitRect>,
) {
    // Album art stylized glass card with animated equalizer
    let art_size = 92.0f32;
    if let Some(ab) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.18 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(x, y + 6.0, art_size, art_size, 18.0), &ab);
        }
    }
    if let Some(ar) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.45 * alpha)) {
        unsafe {
            rt.DrawRoundedRectangle(&rrect(x + 0.5, y + 6.5, art_size - 1.0, art_size - 1.0, 18.0), &ar, 1.0, None);
        }
    }

    // 7-bar animated visualizer inside the album card
    let bar_count = anim.waveform.bars.len();
    let bw = 5.0f32;
    let gap = 5.0f32;
    let total_w = bar_count as f32 * (bw + gap) - gap;
    let sx = x + (art_size - total_w) * 0.5;
    if let Some(wb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.92 * alpha)) {
        unsafe {
            for (i, bar) in anim.waveform.bars.iter().enumerate() {
                let bh = (46.0 * bar.value).max(6.0);
                let bx = sx + i as f32 * (bw + gap);
                let by = y + 6.0 + (art_size - bh) * 0.5;
                rt.FillRoundedRectangle(&rrect(bx, by, bw, bh, 2.5), &wb);
            }
        }
    }

    // Track title & artist
    let tx = x + art_size + 16.0;
    let tw = w - art_size - 16.0;
    draw_text(
        rt,
        &ctx.font_title,
        &truncate_ellipsis(&media.title, 34),
        rect_f(tx, y + 10.0, tw, 24.0),
        rgba(248, 250, 255, 0.98 * alpha),
    );
    draw_text(
        rt,
        &ctx.font_body,
        &truncate_ellipsis(&media.artist, 42),
        rect_f(tx, y + 36.0, tw, 20.0),
        rgba(175, 190, 215, 0.85 * alpha),
    );

    let status_label = if media.is_playing {
        "Playing via Windows Media Session"
    } else if media.has_session {
        "Paused — Click Play to resume"
    } else {
        "Ready — Start Spotify, YouTube, or any media app"
    };
    draw_text(
        rt,
        &ctx.font_small,
        status_label,
        rect_f(tx, y + 62.0, tw, 18.0),
        rgba(accent[0], accent[1], accent[2], 0.88 * alpha),
    );

    // Transport control buttons (Prev / Play-Pause / Next)
    let btn_y = y + h - 46.0;
    let btn_h = 36.0;
    let buttons = [
        ("Prev", HitAction::MediaPrev, x, 110.0, false),
        (
            if media.is_playing { "Pause" } else { "Play" },
            HitAction::MediaPlayPause,
            x + 122.0,
            w - 244.0,
            true,
        ),
        ("Next", HitAction::MediaNext, x + w - 110.0, 110.0, false),
    ];

    for (label, action, bx, bw, primary) in buttons {
        let r = rect_f(bx, btn_y, bw, btn_h);
        hits.push(HitRect { rect: r, action });
        let fill = if primary {
            rgba(accent[0], accent[1], accent[2], 0.30 * alpha)
        } else {
            rgba(255, 255, 255, 0.08 * alpha)
        };
        if let Some(b) = brush(rt, fill) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(bx, btn_y, bw, btn_h, 12.0), &b);
            }
        }
        draw_text(rt, &ctx.font_clock, label, r, rgba(246, 249, 255, 0.96 * alpha));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_clipboard_tab(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    clips: &ClipboardHistory,
    accent: [u8; 3],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    alpha: f32,
    hits: &mut Vec<HitRect>,
) {
    draw_text(
        rt,
        &ctx.font_small,
        "Click any snippet to copy back • Pin keeps items on top",
        rect_f(x, y, w - 80.0, 20.0),
        rgba(170, 182, 204, 0.82 * alpha),
    );

    let clear_r = rect_f(x + w - 74.0, y, 74.0, 20.0);
    hits.push(HitRect {
        rect: clear_r,
        action: HitAction::ClearClips,
    });
    if let Some(cb) = brush(rt, rgba(255, 255, 255, 0.08 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(clear_r.left, clear_r.top, 74.0, 20.0, 8.0), &cb);
        }
    }
    draw_text(rt, &ctx.font_badge, "Clear", clear_r, rgba(235, 160, 170, 0.95 * alpha));

    if clips.items.is_empty() {
        draw_text(
            rt,
            &ctx.font_body,
            "Nothing copied yet — press Ctrl+C anywhere to capture.",
            rect_f(x, y + 48.0, w, 30.0),
            rgba(160, 174, 198, 0.78 * alpha),
        );
        return;
    }

    let row_h = 34.0f32;
    let gap = 6.0f32;
    let max_rows = ((h - 26.0) / (row_h + gap)).floor() as usize;

    for (i, entry) in clips.items.iter().take(max_rows.min(4)).enumerate() {
        let ry = y + 26.0 + i as f32 * (row_h + gap);
        let row_r = rect_f(x, ry, w - 44.0, row_h);
        hits.push(HitRect {
            rect: row_r,
            action: HitAction::CopyClip(i),
        });

        let fill = if entry.pinned {
            rgba(accent[0], accent[1], accent[2], 0.16 * alpha)
        } else {
            rgba(255, 255, 255, 0.06 * alpha)
        };
        if let Some(rb) = brush(rt, fill) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(x, ry, w - 44.0, row_h, 10.0), &rb);
            }
        }
        draw_text(
            rt,
            &ctx.font_body,
            &truncate_ellipsis(&entry.text, 50),
            rect_f(x + 12.0, ry, w - 64.0, row_h),
            rgba(242, 246, 255, 0.95 * alpha),
        );

        let pin_r = rect_f(x + w - 38.0, ry, 38.0, row_h);
        hits.push(HitRect {
            rect: pin_r,
            action: HitAction::PinClip(i),
        });
        if let Some(pb) = brush(rt, rgba(255, 255, 255, 0.07 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(pin_r.left, ry, 38.0, row_h, 10.0), &pb);
            }
        }
        draw_text(
            rt,
            &ctx.font_badge,
            if entry.pinned { "PIN" } else { "Pin" },
            pin_r,
            if entry.pinned {
                rgba(accent[0], accent[1], accent[2], 0.98 * alpha)
            } else {
                rgba(170, 180, 200, 0.8 * alpha)
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_shelf_tab(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    shelf: &FileShelf,
    accent: [u8; 3],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    alpha: f32,
    hits: &mut Vec<HitRect>,
) {
    draw_text(
        rt,
        &ctx.font_small,
        "Drag & drop any files onto the Island to stash them here",
        rect_f(x, y, w - 80.0, 20.0),
        rgba(170, 182, 204, 0.82 * alpha),
    );

    let clear_r = rect_f(x + w - 74.0, y, 74.0, 20.0);
    hits.push(HitRect {
        rect: clear_r,
        action: HitAction::ClearShelf,
    });
    if let Some(cb) = brush(rt, rgba(255, 255, 255, 0.08 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(clear_r.left, clear_r.top, 74.0, 20.0, 8.0), &cb);
        }
    }
    draw_text(rt, &ctx.font_badge, "Clear", clear_r, rgba(235, 160, 170, 0.95 * alpha));

    if shelf.files.is_empty() {
        // Dashed-style dropzone card
        if let Some(dz) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.08 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(x, y + 28.0, w, h - 32.0, 16.0), &dz);
            }
        }
        if let Some(dr) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.35 * alpha)) {
            unsafe {
                rt.DrawRoundedRectangle(&rrect(x + 0.5, y + 28.5, w - 1.0, h - 33.0, 16.0), &dr, 1.0, None);
            }
        }
        draw_text(
            rt,
            &ctx.font_clock,
            "Drop files here to keep on the Shelf",
            rect_f(x, y + 28.0, w, h - 32.0),
            rgba(215, 228, 250, 0.88 * alpha),
        );
        return;
    }

    let row_h = 34.0f32;
    let gap = 6.0f32;
    for (i, f) in shelf.files.iter().take(4).enumerate() {
        let ry = y + 26.0 + i as f32 * (row_h + gap);
        let row_r = rect_f(x, ry, w - 38.0, row_h);
        hits.push(HitRect {
            rect: row_r,
            action: HitAction::OpenShelf(i),
        });
        if let Some(rb) = brush(rt, rgba(255, 255, 255, 0.07 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(x, ry, w - 38.0, row_h, 10.0), &rb);
            }
        }
        // Extension badge
        if let Some(eb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.25 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(x + 6.0, ry + 6.0, 44.0, row_h - 12.0, 6.0), &eb);
            }
        }
        draw_text(
            rt,
            &ctx.font_badge,
            &truncate_ellipsis(&f.ext, 5),
            rect_f(x + 6.0, ry + 6.0, 44.0, row_h - 12.0),
            rgba(240, 246, 255, 0.96 * alpha),
        );
        draw_text(
            rt,
            &ctx.font_body,
            &truncate_ellipsis(&f.name, 42),
            rect_f(x + 58.0, ry, w - 102.0, row_h),
            rgba(242, 246, 255, 0.95 * alpha),
        );

        let rm_r = rect_f(x + w - 32.0, ry, 32.0, row_h);
        hits.push(HitRect {
            rect: rm_r,
            action: HitAction::RemoveShelf(i),
        });
        if let Some(rmb) = brush(rt, rgba(255, 255, 255, 0.07 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(rm_r.left, ry, 32.0, row_h, 10.0), &rmb);
            }
        }
        draw_text(rt, &ctx.font_badge, "X", rm_r, rgba(240, 150, 160, 0.9 * alpha));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_reminders_tab(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    reminders: &ReminderStore,
    accent: [u8; 3],
    x: f32,
    y: f32,
    w: f32,
    _h: f32,
    alpha: f32,
    hits: &mut Vec<HitRect>,
) {
    // Quick one-click reminder chips
    let presets = [("+5m", 5), ("+15m", 15), ("+30m", 30), ("+1h", 60)];
    let chip_w = (w - 24.0) / 4.0;
    for (i, (label, mins)) in presets.iter().enumerate() {
        let cx = x + i as f32 * (chip_w + 8.0);
        let r = rect_f(cx, y, chip_w, 28.0);
        hits.push(HitRect {
            rect: r,
            action: HitAction::QuickRemind(*mins),
        });
        if let Some(cb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.22 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(cx, y, chip_w, 28.0, 10.0), &cb);
            }
        }
        draw_text(rt, &ctx.font_badge, label, r, rgba(245, 249, 255, 0.96 * alpha));
    }

    if reminders.items.is_empty() {
        draw_text(
            rt,
            &ctx.font_body,
            "Tap a quick timer above to schedule a Dynamic Island alert.",
            rect_f(x, y + 52.0, w, 30.0),
            rgba(165, 178, 200, 0.8 * alpha),
        );
        return;
    }

    let row_h = 34.0f32;
    let gap = 6.0f32;
    for (i, item) in reminders.items.iter().take(4).enumerate() {
        let ry = y + 36.0 + i as f32 * (row_h + gap);
        let row_r = rect_f(x, ry, w - 38.0, row_h);
        hits.push(HitRect {
            rect: row_r,
            action: HitAction::ToggleRemind(i),
        });
        let bg = if item.done {
            rgba(100, 210, 150, 0.14 * alpha)
        } else {
            rgba(255, 255, 255, 0.06 * alpha)
        };
        if let Some(rb) = brush(rt, bg) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(x, ry, w - 38.0, row_h, 10.0), &rb);
            }
        }
        let prefix = if item.done { "[Done] " } else { "" };
        draw_text(
            rt,
            &ctx.font_body,
            &format!("{prefix}{}", truncate_ellipsis(&item.title, 34)),
            rect_f(x + 12.0, ry, w - 115.0, row_h),
            rgba(244, 247, 255, if item.done { 0.65 } else { 0.96 } * alpha),
        );
        let due_str = item.due.format("%H:%M").to_string();
        draw_text_right(
            rt,
            ctx,
            &due_str,
            rect_f(x + w - 112.0, ry, 64.0, row_h),
            rgba(accent[0], accent[1], accent[2], 0.9 * alpha),
        );

        let rm_r = rect_f(x + w - 32.0, ry, 32.0, row_h);
        hits.push(HitRect {
            rect: rm_r,
            action: HitAction::RemoveRemind(i),
        });
        if let Some(rmb) = brush(rt, rgba(255, 255, 255, 0.07 * alpha)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(rm_r.left, ry, 32.0, row_h, 10.0), &rmb);
            }
        }
        draw_text(rt, &ctx.font_badge, "X", rm_r, rgba(240, 150, 160, 0.9 * alpha));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_settings_tab(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    cfg: &AppConfig,
    settings_page: usize,
    accent: [u8; 3],
    x: f32,
    y: f32,
    w: f32,
    _h: f32,
    alpha: f32,
    hits: &mut Vec<HitRect>,
) {
    // Sub-page pill bar: Layout | Appearance | Behavior
    let sub_tabs = ["Layout", "Appearance", "Behavior"];
    let sub_h = 26.0f32;
    let sub_w = (w - 12.0) / 3.0;
    for (i, label) in sub_tabs.iter().enumerate() {
        let sx = x + i as f32 * (sub_w + 6.0);
        let r = rect_f(sx, y, sub_w, sub_h);
        hits.push(HitRect {
            rect: r,
            action: HitAction::SettingsSubPage(i),
        });
        let active = settings_page == i;
        let fill = if active {
            rgba(accent[0], accent[1], accent[2], 0.28 * alpha)
        } else {
            rgba(255, 255, 255, 0.06 * alpha)
        };
        if let Some(b) = brush(rt, fill) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(sx, y, sub_w, sub_h, 11.0), &b);
            }
        }
        draw_text(
            rt,
            &ctx.font_badge,
            label,
            r,
            if active {
                rgba(255, 255, 255, 0.98 * alpha)
            } else {
                rgba(182, 194, 216, 0.8 * alpha)
            },
        );
    }

    let content_y = y + sub_h + 10.0;
    let row_h = 34.0f32;
    let gap = 7.0f32;

    match settings_page {
        // --- Page 0: Layout & Placement ---
        0 => {
            draw_cycle_row(
                rt, ctx, "Island Location", cfg.island_position.label(),
                x, content_y, w, row_h, accent, alpha, HitAction::CycleIslandPosition, hits,
            );
            draw_cycle_row(
                rt, ctx, "Glass Dock Edge", cfg.dock_position.label(),
                x, content_y + (row_h + gap), w, row_h, accent, alpha, HitAction::CycleDockPosition, hits,
            );
            draw_toggle_row(
                rt, ctx, "Follow Mouse Across Monitors", cfg.follow_mouse_monitor,
                x, content_y + 2.0 * (row_h + gap), w, row_h, accent, alpha, HitAction::ToggleFollowMonitor, hits,
            );
            // Bottom compact dual toggles: Glass Dock | Replace Taskbar
            let half_w = (w - 8.0) * 0.5;
            let ry3 = content_y + 3.0 * (row_h + gap);
            draw_toggle_row(
                rt, ctx, "Glass Dock", cfg.dock_enabled,
                x, ry3, half_w, row_h, accent, alpha, HitAction::ToggleDock, hits,
            );
            draw_toggle_row(
                rt, ctx, "Hide Taskbar", cfg.replace_taskbar,
                x + half_w + 8.0, ry3, half_w, row_h, accent, alpha, HitAction::ToggleReplaceTaskbar, hits,
            );
        }
        // --- Page 1: Appearance (Color, Theme, Opacity) ---
        1 => {
            // Row 0: Accent Color Swatches
            if let Some(bg) = brush(rt, rgba(255, 255, 255, 0.06 * alpha)) {
                unsafe {
                    rt.FillRoundedRectangle(&rrect(x, content_y, w, 44.0, 12.0), &bg);
                }
            }
            draw_text(
                rt,
                &ctx.font_body,
                "Accent Color",
                rect_f(x + 14.0, content_y, 120.0, 44.0),
                rgba(242, 246, 255, 0.95 * alpha),
            );
            let sw_size = 24.0f32;
            let sw_gap = 12.0f32;
            let total_sw = ACCENT_PRESETS.len() as f32 * (sw_size + sw_gap) - sw_gap;
            let start_sx = x + w - total_sw - 14.0;
            for (i, (_name, rgb)) in ACCENT_PRESETS.iter().enumerate() {
                let sx = start_sx + i as f32 * (sw_size + sw_gap);
                let sy = content_y + (44.0 - sw_size) * 0.5;
                hits.push(HitRect {
                    rect: rect_f(sx - 3.0, sy - 3.0, sw_size + 6.0, sw_size + 6.0),
                    action: HitAction::SelectAccent(i),
                });
                let selected = cfg.accent_rgb == *rgb;
                if let Some(b) = brush(rt, rgba(rgb[0], rgb[1], rgb[2], 0.95 * alpha)) {
                    unsafe {
                        rt.FillRoundedRectangle(&rrect(sx, sy, sw_size, sw_size, sw_size * 0.5), &b);
                    }
                }
                if selected {
                    if let Some(ring) = brush(rt, rgba(255, 255, 255, 0.95 * alpha)) {
                        unsafe {
                            rt.DrawRoundedRectangle(
                                &rrect(sx - 2.5, sy - 2.5, sw_size + 5.0, sw_size + 5.0, (sw_size + 5.0) * 0.5),
                                &ring,
                                1.8,
                                None,
                            );
                        }
                    }
                }
            }

            // Row 1: Glass Theme tint preset
            let ry1 = content_y + 52.0;
            draw_cycle_row(
                rt, ctx, "Glass Tint Theme", cfg.glass_theme.label(),
                x, ry1, w, row_h + 4.0, accent, alpha, HitAction::CycleGlassTheme, hits,
            );

            // Row 2: Live Glass Opacity Stepper Bar
            let ry2 = ry1 + row_h + 12.0;
            let op_h = 44.0f32;
            if let Some(bg) = brush(rt, rgba(255, 255, 255, 0.06 * alpha)) {
                unsafe {
                    rt.FillRoundedRectangle(&rrect(x, ry2, w, op_h, 12.0), &bg);
                }
            }
            let pct = (cfg.glass_opacity * 100.0).round() as i32;
            draw_text(
                rt,
                &ctx.font_body,
                &format!("Glass Opacity  {pct}%"),
                rect_f(x + 14.0, ry2, 165.0, op_h),
                rgba(242, 246, 255, 0.95 * alpha),
            );
            let minus_r = rect_f(x + 188.0, ry2 + 8.0, 32.0, 28.0);
            let plus_r = rect_f(x + w - 44.0, ry2 + 8.0, 32.0, 28.0);
            hits.push(HitRect { rect: minus_r, action: HitAction::OpacityDown });
            hits.push(HitRect { rect: plus_r, action: HitAction::OpacityUp });
            for (r, sym) in [(minus_r, "-"), (plus_r, "+")] {
                if let Some(b) = brush(rt, rgba(255, 255, 255, 0.12 * alpha)) {
                    unsafe {
                        rt.FillRoundedRectangle(&rrect(r.left, r.top, 32.0, 28.0, 9.0), &b);
                    }
                }
                draw_text(rt, &ctx.font_clock, sym, r, rgba(248, 250, 255, 0.96 * alpha));
            }
            // Visual progress bar between - and +
            let bar_x = minus_r.right + 10.0;
            let bar_w = (plus_r.left - 10.0) - bar_x;
            let bar_y = ry2 + op_h * 0.5 - 4.0;
            if let Some(tr) = brush(rt, rgba(255, 255, 255, 0.12 * alpha)) {
                unsafe {
                    rt.FillRoundedRectangle(&rrect(bar_x, bar_y, bar_w, 8.0, 4.0), &tr);
                }
            }
            let frac = ((cfg.glass_opacity - 0.45) / 0.55).clamp(0.05, 1.0);
            if let Some(fl) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.90 * alpha)) {
                unsafe {
                    rt.FillRoundedRectangle(&rrect(bar_x, bar_y, bar_w * frac, 8.0, 4.0), &fl);
                }
            }
        }
        // --- Page 2: Behavior & Animations ---
        _ => {
            draw_cycle_row(
                rt, ctx, "Spring Animation Feel", cfg.anim_style.label(),
                x, content_y, w, row_h, accent, alpha, HitAction::CycleAnimStyle, hits,
            );
            draw_toggle_row(
                rt, ctx, "Expand Automatically on Hover", cfg.hover_to_expand,
                x, content_y + (row_h + gap), w, row_h, accent, alpha, HitAction::ToggleHoverExpand, hits,
            );
            let half_w = (w - 8.0) * 0.5;
            let ry2 = content_y + 2.0 * (row_h + gap);
            draw_toggle_row(
                rt, ctx, "24-Hour Clock", cfg.use_24h_clock,
                x, ry2, half_w, row_h, accent, alpha, HitAction::ToggleClock24h, hits,
            );
            draw_toggle_row(
                rt, ctx, "OLED Stealth", cfg.oled_stealth_mode,
                x + half_w + 8.0, ry2, half_w, row_h, accent, alpha, HitAction::ToggleOledStealth, hits,
            );
            let ry3 = content_y + 3.0 * (row_h + gap);
            draw_toggle_row(
                rt, ctx, "Fullscreen Hide", cfg.hide_in_fullscreen,
                x, ry3, half_w, row_h, accent, alpha, HitAction::ToggleFullscreenHide, hits,
            );
            draw_toggle_row(
                rt, ctx, "Run on Startup", cfg.start_with_windows,
                x + half_w + 8.0, ry3, half_w, row_h, accent, alpha, HitAction::ToggleStartWithWindows, hits,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cycle_row(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    label: &str,
    value: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    accent: [u8; 3],
    alpha: f32,
    action: HitAction,
    hits: &mut Vec<HitRect>,
) {
    let r = rect_f(x, y, w, h);
    hits.push(HitRect { rect: r, action });
    if let Some(bg) = brush(rt, rgba(255, 255, 255, 0.06 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(x, y, w, h, 11.0), &bg);
        }
    }
    draw_text(
        rt,
        &ctx.font_body,
        label,
        rect_f(x + 14.0, y, w - 130.0, h),
        rgba(242, 246, 255, 0.95 * alpha),
    );
    let pill_w = 104.0f32;
    let pill_h = h - 10.0;
    let px = x + w - pill_w - 10.0;
    let py = y + 5.0;
    if let Some(pb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.25 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(px, py, pill_w, pill_h, 9.0), &pb);
        }
    }
    draw_text(
        rt,
        &ctx.font_badge,
        value,
        rect_f(px, py, pill_w, pill_h),
        rgba(246, 250, 255, 0.98 * alpha),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    label: &str,
    on: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    accent: [u8; 3],
    alpha: f32,
    action: HitAction,
    hits: &mut Vec<HitRect>,
) {
    let r = rect_f(x, y, w, h);
    hits.push(HitRect { rect: r, action });
    if let Some(bg) = brush(rt, rgba(255, 255, 255, 0.06 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(x, y, w, h, 11.0), &bg);
        }
    }
    draw_text(
        rt,
        &ctx.font_body,
        label,
        rect_f(x + 12.0, y, w - 66.0, h),
        rgba(242, 246, 255, 0.95 * alpha),
    );

    let sw_w = 40.0f32;
    let sw_h = 20.0f32;
    let sw_x = x + w - sw_w - 10.0;
    let sw_y = y + (h - sw_h) * 0.5;
    let track_color = if on {
        rgba(accent[0], accent[1], accent[2], 0.85 * alpha)
    } else {
        rgba(255, 255, 255, 0.16 * alpha)
    };
    if let Some(tb) = brush(rt, track_color) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(sw_x, sw_y, sw_w, sw_h, 10.0), &tb);
        }
    }
    let knob_x = if on { sw_x + sw_w - 17.0 } else { sw_x + 3.0 };
    if let Some(kb) = brush(rt, rgba(255, 255, 255, 0.98 * alpha)) {
        unsafe {
            rt.FillRoundedRectangle(&rrect(knob_x, sw_y + 3.0, 14.0, 14.0, 7.0), &kb);
        }
    }
}

