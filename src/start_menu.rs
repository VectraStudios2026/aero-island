#![cfg(windows)]

use crate::anim::Spring;
use crate::config::AppConfig;
use crate::modules::taskbar::StartApp;
use crate::render::{
    brush, draw_glass_capsule, draw_text, rect_f, rgba, rrect, truncate_ellipsis, D2DContext,
    HitAction, HitRect,
};
use chrono::Local;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

pub const START_SURFACE_W: i32 = 580;
pub const START_SURFACE_H: i32 = 420;
const APPS_PER_PAGE: usize = 12;

pub struct StartMenuState {
    pub open: bool,
    pub apps: Vec<StartApp>,
    pub page: usize,
    pub anim_open: Spring,
    pub shimmer_phase: f32,
    pub shimmer_active: bool,
}

impl StartMenuState {
    pub fn new(apps: Vec<StartApp>) -> Self {
        Self {
            open: false,
            apps,
            page: 0,
            anim_open: Spring::snappy(0.0),
            shimmer_phase: 0.0,
            shimmer_active: false,
        }
    }

    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.anim_open.set_target(if open { 1.0 } else { 0.0 });
        if open {
            self.shimmer_phase = 0.0;
            self.shimmer_active = true;
        }
    }

    pub fn total_pages(&self) -> usize {
        self.apps.len().div_ceil(APPS_PER_PAGE).max(1)
    }

    pub fn next_page(&mut self) {
        let total = self.total_pages();
        self.page = (self.page + 1) % total;
    }

    pub fn prev_page(&mut self) {
        let total = self.total_pages();
        self.page = if self.page == 0 { total - 1 } else { self.page - 1 };
    }

    pub fn update(&mut self, dt: f32) -> bool {
        let mut active = self.anim_open.step(dt);
        if self.shimmer_active {
            self.shimmer_phase += dt * 1.45;
            if self.shimmer_phase > 1.25 {
                self.shimmer_active = false;
                self.shimmer_phase = 0.0;
            } else {
                active = true;
            }
        }
        active
    }

    pub fn is_visible(&self) -> bool {
        self.open || self.anim_open.value > 0.03
    }
}

pub fn render_start_menu(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    menu: &StartMenuState,
    cfg: &AppConfig,
    hits: &mut Vec<HitRect>,
) {
    hits.clear();
    let t = menu.anim_open.value.clamp(0.0, 1.0);
    if t < 0.02 {
        return;
    }

    let accent = cfg.accent_rgb;
    let w = 540.0f32;
    let h = 384.0f32;
    let x = (START_SURFACE_W as f32 - w) * 0.5;
    let slide_y = (1.0 - t) * 26.0;
    let y = 16.0 + slide_y;

    draw_glass_capsule(
        rt,
        x,
        y,
        w,
        h,
        26.0,
        cfg.glass_theme.rgb(),
        cfg.glass_opacity * t,
        accent,
        0.55 * t,
        menu.shimmer_phase,
        menu.shimmer_active,
    );

    let pad = 20.0f32;
    let header_y = y + 16.0;

    // Header: Title + live date
    draw_text(
        rt,
        &ctx.font_title,
        "AeroIsland Start",
        rect_f(x + pad, header_y, 220.0, 26.0),
        rgba(248, 250, 255, 0.96 * t),
    );
    let date_str = Local::now().format("%A, %b %d").to_string();
    draw_text(
        rt,
        &ctx.font_small,
        &date_str,
        rect_f(x + pad, header_y + 22.0, 220.0, 18.0),
        rgba(175, 190, 215, 0.85 * t),
    );

    // Page controls (< Page 1/3 >)
    let total_pages = menu.total_pages();
    let prev_r = rect_f(x + w - pad - 118.0, header_y + 4.0, 30.0, 26.0);
    let next_r = rect_f(x + w - pad - 30.0, header_y + 4.0, 30.0, 26.0);
    hits.push(HitRect { rect: prev_r, action: HitAction::StartPagePrev });
    hits.push(HitRect { rect: next_r, action: HitAction::StartPageNext });

    for (r, sym) in [(prev_r, "<"), (next_r, ">")] {
        if let Some(b) = brush(rt, rgba(255, 255, 255, 0.09 * t)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(r.left, r.top, 30.0, 26.0, 9.0), &b);
            }
        }
        draw_text(rt, &ctx.font_badge, sym, r, rgba(240, 246, 255, 0.95 * t));
    }
    draw_text(
        rt,
        &ctx.font_badge,
        &format!("{}/{}", menu.page + 1, total_pages),
        rect_f(prev_r.right + 4.0, header_y + 4.0, 50.0, 26.0),
        rgba(195, 208, 230, 0.88 * t),
    );

    // 4x3 App Grid
    let grid_y = header_y + 52.0;
    let cols = 4usize;
    let gap = 10.0f32;
    let tile_w = (w - pad * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    let tile_h = 74.0f32;

    let start_idx = menu.page * APPS_PER_PAGE;
    for slot in 0..APPS_PER_PAGE {
        let app_idx = start_idx + slot;
        let Some(app) = menu.apps.get(app_idx) else {
            break;
        };
        let col = slot % cols;
        let row = slot / cols;
        let tx = x + pad + col as f32 * (tile_w + gap);
        let ty = grid_y + row as f32 * (tile_h + gap);
        let tr = rect_f(tx, ty, tile_w, tile_h);

        hits.push(HitRect {
            rect: tr,
            action: HitAction::StartLaunch(app_idx),
        });

        if let Some(bg) = brush(rt, rgba(255, 255, 255, 0.06 * t)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(tx, ty, tile_w, tile_h, 14.0), &bg);
            }
        }
        // Colored icon badge circle/squircle
        let icon_sz = 34.0f32;
        let ix = tx + (tile_w - icon_sz) * 0.5;
        let iy = ty + 10.0;
        if let Some(ib) = brush(rt, rgba(app.color[0], app.color[1], app.color[2], 0.25 * t)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(ix, iy, icon_sz, icon_sz, 10.0), &ib);
            }
        }
        if let Some(ir) = brush(rt, rgba(app.color[0], app.color[1], app.color[2], 0.70 * t)) {
            unsafe {
                rt.DrawRoundedRectangle(&rrect(ix, iy, icon_sz, icon_sz, 10.0), &ir, 1.1, None);
            }
        }
        draw_text(
            rt,
            &ctx.font_badge,
            &app.badge,
            rect_f(ix, iy, icon_sz, icon_sz),
            rgba(248, 250, 255, 0.96 * t),
        );
        draw_text(
            rt,
            &ctx.font_badge,
            &truncate_ellipsis(&app.name, 14),
            rect_f(tx + 4.0, ty + 48.0, tile_w - 8.0, 20.0),
            rgba(232, 240, 252, 0.92 * t),
        );
    }

    // Bottom Power & Utility Bar
    let bar_y = y + h - 54.0;
    let bar_h = 36.0f32;
    let actions = [
        ("Lock", HitAction::PowerLock, false),
        ("Sleep", HitAction::PowerSleep, false),
        ("Restart", HitAction::PowerRestart, false),
        ("Shut Down", HitAction::PowerShutdown, true),
        ("Settings", HitAction::OpenIslandSettings, false),
    ];
    let btn_gap = 8.0f32;
    let btn_w = (w - pad * 2.0 - btn_gap * (actions.len() as f32 - 1.0)) / actions.len() as f32;

    for (i, (lbl, act, danger)) in actions.into_iter().enumerate() {
        let bx = x + pad + i as f32 * (btn_w + btn_gap);
        let r = rect_f(bx, bar_y, btn_w, bar_h);
        hits.push(HitRect { rect: r, action: act });
        let fill = if danger {
            rgba(239, 68, 68, 0.25 * t)
        } else {
            rgba(255, 255, 255, 0.08 * t)
        };
        if let Some(b) = brush(rt, fill) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(bx, bar_y, btn_w, bar_h, 11.0), &b);
            }
        }
        let txt_col = if danger {
            rgba(254, 202, 202, 0.98 * t)
        } else {
            rgba(238, 244, 255, 0.95 * t)
        };
        draw_text(rt, &ctx.font_badge, lbl, r, txt_col);
    }
}
