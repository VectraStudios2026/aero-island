use crate::anim::DockItemAnimator;
use crate::config::DockPosition;
use crate::modules::taskbar::{OpenWindow, PowerStatus};

/// Represents a pinned application tile on the Daily Glass Taskbar.
#[derive(Debug, Clone)]
pub struct DockApp {
    pub label: String,
    pub badge: String,
    pub command: String,
    pub color: [u8; 3],
    pub running: bool,
    pub anim: DockItemAnimator,
}

pub struct DockState {
    pub apps: Vec<DockApp>,
    pub open_windows: Vec<(OpenWindow, DockItemAnimator)>,
    pub power: PowerStatus,
    pub hovered_pinned: Option<usize>,
    pub hovered_window: Option<usize>,
    /// Cursor coordinate along the dock's primary axis (X for Bottom, Y for Left/Right).
    pub cursor_axis: Option<f32>,
    pub shimmer_phase: f32,
    pub shimmer_active: bool,
}

impl DockState {
    pub fn new() -> Self {
        let defaults = [
            ("Explorer", "EX", "explorer.exe", [245, 194, 66]),
            ("Edge", "ED", "msedge.exe", [56, 189, 248]),
            ("Terminal", ">_", "wt.exe", [52, 211, 153]),
            ("Notepad", "NP", "notepad.exe", [147, 197, 253]),
            ("Settings", "ST", "ms-settings:", [148, 163, 184]),
        ];

        let apps = defaults
            .into_iter()
            .map(|(label, badge, command, color)| DockApp {
                label: label.to_string(),
                badge: badge.to_string(),
                command: command.to_string(),
                color,
                running: label == "Explorer",
                anim: DockItemAnimator::new(),
            })
            .collect();

        Self {
            apps,
            open_windows: Vec::new(),
            power: PowerStatus::default(),
            hovered_pinned: None,
            hovered_window: None,
            cursor_axis: None,
            shimmer_phase: 0.0,
            shimmer_active: false,
        }
    }

    /// Synchronize live open Windows 11 apps while preserving smooth spring state per HWND.
    pub fn sync_open_windows(&mut self, fresh: Vec<OpenWindow>) {
        let mut next = Vec::with_capacity(fresh.len().min(7));
        for win in fresh.into_iter().take(7) {
            let anim = self
                .open_windows
                .iter()
                .find(|(w, _)| w.hwnd_raw == win.hwnd_raw)
                .map(|(_, a)| a.clone())
                .unwrap_or_else(DockItemAnimator::new);
            next.push((win, anim));
        }
        self.open_windows = next;
    }

    pub fn total_slots(&self) -> usize {
        // Start button (1) + pinned apps + live open windows
        1 + self.apps.len() + self.open_windows.len()
    }

    pub fn update(&mut self, dt: f32, first_app_start: f32, slot_stride: f32) -> bool {
        let mut active = false;
        self.hovered_pinned = None;
        self.hovered_window = None;

        for (i, app) in self.apps.iter_mut().enumerate() {
            let center = first_app_start + (i as f32 + 0.5) * slot_stride;
            let dist = self.cursor_axis.map(|c| (c - center).abs());
            if let Some(d) = dist {
                if d < slot_stride * 0.5 {
                    self.hovered_pinned = Some(i);
                }
            }
            active |= app.anim.update_proximity(dist, dt);
        }

        let win_offset = first_app_start
            + self.apps.len() as f32 * slot_stride
            + if self.open_windows.is_empty() { 0.0 } else { 14.0 };
        for (j, (_, anim)) in self.open_windows.iter_mut().enumerate() {
            let center = win_offset + (j as f32 + 0.5) * slot_stride;
            let dist = self.cursor_axis.map(|c| (c - center).abs());
            if let Some(d) = dist {
                if d < slot_stride * 0.5 {
                    self.hovered_window = Some(j);
                }
            }
            active |= anim.update_proximity(dist, dt);
        }

        if self.shimmer_active {
            self.shimmer_phase += dt * 1.4;
            if self.shimmer_phase > 1.25 {
                self.shimmer_active = false;
                self.shimmer_phase = 0.0;
            } else {
                active = true;
            }
        }
        active
    }

    pub fn launch(&mut self, idx: usize) {
        if let Some(app) = self.apps.get_mut(idx) {
            app.anim.trigger_bounce();
            app.running = true;
            self.shimmer_active = true;
            self.shimmer_phase = 0.0;
            #[cfg(windows)]
            launch_command(&app.command);
        }
    }
}

#[cfg(windows)]
pub fn launch_command(cmd: &str) {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let target = HSTRING::from(cmd);
    unsafe {
        ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
    }
}

/// Safely hides or restores the native Windows 11 taskbar (`Shell_TrayWnd` and
/// `Shell_SecondaryTrayWnd`). Always called with `visible = true` on exit/panic!
#[cfg(windows)]
pub fn set_windows_taskbar_visible(visible: bool) {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, ShowWindow, SW_HIDE, SW_SHOW,
    };

    let cmd = if visible { SW_SHOW } else { SW_HIDE };
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            let _ = ShowWindow(primary, cmd);
        }
        let mut secondary = windows::Win32::Foundation::HWND::default();
        while let Ok(hwnd) = FindWindowExW(None, secondary, w!("Shell_SecondaryTrayWnd"), None) {
            if hwnd.0.is_null() {
                break;
            }
            let _ = ShowWindow(hwnd, cmd);
            secondary = hwnd;
        }
    }
}

/// Compute the pixel layout metrics of the Daily Taskbar capsule.
pub fn taskbar_capsule_len(dock: &DockState, is_vertical: bool) -> f32 {
    let slot_stride = 54.0f32;
    let start_w = 54.0f32;
    let pinned_w = dock.apps.len() as f32 * slot_stride;
    let sep_w = if dock.open_windows.is_empty() { 0.0 } else { 14.0 };
    let open_w = dock.open_windows.len() as f32 * slot_stride;
    let status_w = if is_vertical { 54.0 } else { 176.0 };
    (start_w + pinned_w + sep_w + open_w + status_w + 32.0).max(320.0)
}

/// Renders the full Daily Taskbar (Start Orb + Pinned Apps + Live Open Windows + System Status Strip).
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn render_dock(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    ctx: &crate::render::D2DContext,
    dock: &DockState,
    start_open: bool,
    use_24h: bool,
    position: DockPosition,
    surface_w: f32,
    surface_h: f32,
    base_rgb: [u8; 3],
    opacity: f32,
    accent: [u8; 3],
    hits: &mut Vec<crate::render::HitRect>,
) {
    use crate::render::{
        brush, draw_glass_capsule, draw_text, rect_f, rgba, rrect, truncate_ellipsis, HitAction,
        HitRect,
    };
    use chrono::Local;

    hits.clear();
    let is_vert = position.is_vertical();
    let slot_stride = 54.0f32;
    let pad = 16.0f32;
    let capsule_len = taskbar_capsule_len(dock, is_vert)
        .min(if is_vert { surface_h - 12.0 } else { surface_w - 16.0 });
    let capsule_thick = 62.0f32;

    let (capsule_x, capsule_y, capsule_w, capsule_h) = match position {
        DockPosition::Bottom => (
            (surface_w - capsule_len) * 0.5,
            surface_h - capsule_thick - 10.0,
            capsule_len,
            capsule_thick,
        ),
        DockPosition::Left => (
            10.0,
            (surface_h - capsule_len) * 0.5,
            capsule_thick,
            capsule_len,
        ),
        DockPosition::Right => (
            surface_w - capsule_thick - 10.0,
            (surface_h - capsule_len) * 0.5,
            capsule_thick,
            capsule_len,
        ),
    };

    draw_glass_capsule(
        rt,
        capsule_x,
        capsule_y,
        capsule_w,
        capsule_h,
        22.0,
        base_rgb,
        opacity,
        accent,
        if dock.cursor_axis.is_some() || start_open { 0.75 } else { 0.15 },
        dock.shimmer_phase,
        dock.shimmer_active,
    );

    let start_axis = if is_vert { capsule_y + pad } else { capsule_x + pad };

    // 1. Start Menu Orb button
    let orb_sz = 42.0f32;
    let (orb_x, orb_y) = if is_vert {
        (capsule_x + (capsule_thick - orb_sz) * 0.5, start_axis)
    } else {
        (start_axis, capsule_y + (capsule_thick - orb_sz) * 0.5)
    };
    let orb_r = rect_f(orb_x, orb_y, orb_sz, orb_sz);
    hits.push(HitRect {
        rect: orb_r,
        action: HitAction::ToggleStartMenu,
    });
    unsafe {
        let orb_alpha = if start_open { 0.45 } else { 0.24 };
        if let Some(ob) = brush(rt, rgba(accent[0], accent[1], accent[2], orb_alpha)) {
            rt.FillRoundedRectangle(&rrect(orb_x, orb_y, orb_sz, orb_sz, 13.0), &ob);
        }
        if let Some(orim) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.85)) {
            rt.DrawRoundedRectangle(&rrect(orb_x + 0.5, orb_y + 0.5, orb_sz - 1.0, orb_sz - 1.0, 13.0), &orim, 1.4, None);
        }
        // Crisp 4-pane Windows-style Start grid inside the orb
        if let Some(g) = brush(rt, rgba(248, 251, 255, 0.96)) {
            let gx = orb_x + 12.0;
            let gy = orb_y + 12.0;
            let cell = 8.0f32;
            let gap = 2.5f32;
            rt.FillRoundedRectangle(&rrect(gx, gy, cell, cell, 2.0), &g);
            rt.FillRoundedRectangle(&rrect(gx + cell + gap, gy, cell, cell, 2.0), &g);
            rt.FillRoundedRectangle(&rrect(gx, gy + cell + gap, cell, cell, 2.0), &g);
            rt.FillRoundedRectangle(&rrect(gx + cell + gap, gy + cell + gap, cell, cell, 2.0), &g);
        }
    }

    // 2. Pinned App Tiles
    let first_app_axis = start_axis + 52.0;
    for (i, app) in dock.apps.iter().enumerate() {
        let scale = app.anim.scale.value;
        let offset = app.anim.lift_y.value + app.anim.bounce_y.value;
        let size = 40.0 * scale;
        let (cx, cy) = match position {
            DockPosition::Bottom => (
                first_app_axis + (i as f32 + 0.5) * slot_stride,
                capsule_y + capsule_thick * 0.5 - 2.0 + offset,
            ),
            DockPosition::Left => (
                capsule_x + capsule_thick * 0.5 + 2.0 - offset,
                first_app_axis + (i as f32 + 0.5) * slot_stride,
            ),
            DockPosition::Right => (
                capsule_x + capsule_thick * 0.5 - 2.0 + offset,
                first_app_axis + (i as f32 + 0.5) * slot_stride,
            ),
        };
        draw_taskbar_tile(
            rt, ctx, position, capsule_x, capsule_y, capsule_w, capsule_h, cx, cy, size,
            &app.badge, &app.label, app.color, accent, base_rgb, app.running, false,
            dock.hovered_pinned == Some(i), HitAction::DockLaunch(i), hits,
        );
    }

    // 3. Divider + Live Open Windows
    let sep_axis = first_app_axis + dock.apps.len() as f32 * slot_stride;
    if !dock.open_windows.is_empty() {
        if let Some(div) = brush(rt, rgba(255, 255, 255, 0.16)) {
            unsafe {
                if is_vert {
                    rt.FillRoundedRectangle(&rrect(capsule_x + 14.0, sep_axis + 5.0, capsule_w - 28.0, 2.0, 1.0), &div);
                } else {
                    rt.FillRoundedRectangle(&rrect(sep_axis + 5.0, capsule_y + 14.0, 2.0, capsule_h - 28.0, 1.0), &div);
                }
            }
        }
        let win_start = sep_axis + 14.0;
        for (j, (win, anim)) in dock.open_windows.iter().enumerate() {
            let scale = anim.scale.value;
            let offset = anim.lift_y.value + anim.bounce_y.value;
            let size = 40.0 * scale;
            let (cx, cy) = match position {
                DockPosition::Bottom => (
                    win_start + (j as f32 + 0.5) * slot_stride,
                    capsule_y + capsule_thick * 0.5 - 2.0 + offset,
                ),
                DockPosition::Left => (
                    capsule_x + capsule_thick * 0.5 + 2.0 - offset,
                    win_start + (j as f32 + 0.5) * slot_stride,
                ),
                DockPosition::Right => (
                    capsule_x + capsule_thick * 0.5 - 2.0 + offset,
                    win_start + (j as f32 + 0.5) * slot_stride,
                ),
            };
            let tip = truncate_ellipsis(&win.title, 26);
            draw_taskbar_tile(
                rt, ctx, position, capsule_x, capsule_y, capsule_w, capsule_h, cx, cy, size,
                &win.badge, &tip, win.color, accent, base_rgb, true, win.is_active,
                dock.hovered_window == Some(j), HitAction::FocusWindow(win.hwnd_raw), hits,
            );
        }
    }

    // 4. Right System Status Strip (Clock, Date, Battery, Mute, Show Desktop)
    if !is_vert {
        let strip_x = capsule_x + capsule_w - 172.0;
        let strip_y = capsule_y + 10.0;
        let strip_h = capsule_h - 20.0;

        // Subtle divider before status strip
        if let Some(div) = brush(rt, rgba(255, 255, 255, 0.14)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(strip_x - 8.0, capsule_y + 14.0, 1.5, capsule_h - 28.0, 1.0), &div);
            }
        }

        // Mute button
        let mute_r = rect_f(strip_x, strip_y + 6.0, 34.0, 30.0);
        hits.push(HitRect { rect: mute_r, action: HitAction::ToggleMute });
        if let Some(mb) = brush(rt, rgba(255, 255, 255, 0.08)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(mute_r.left, mute_r.top, 34.0, 30.0, 9.0), &mb);
            }
        }
        draw_text(rt, &ctx.font_badge, "VOL", mute_r, rgba(225, 236, 252, 0.92));

        // Live Clock + Date (click opens Island Settings)
        let clk_r = rect_f(strip_x + 40.0, strip_y, 92.0, strip_h);
        hits.push(HitRect { rect: clk_r, action: HitAction::OpenIslandSettings });
        let time_str = if use_24h {
            Local::now().format("%H:%M").to_string()
        } else {
            Local::now().format("%I:%M").to_string()
        };
        let sub_str = if dock.power.has_battery {
            format!(
                "{}%{}",
                dock.power.percent,
                if dock.power.charging { "+" } else { "" }
            )
        } else {
            Local::now().format("%b %d").to_string()
        };
        draw_text(rt, &ctx.font_clock, &time_str, rect_f(clk_r.left, strip_y, 92.0, 22.0), rgba(248, 250, 255, 0.96));
        draw_text(rt, &ctx.font_badge, &sub_str, rect_f(clk_r.left, strip_y + 22.0, 92.0, 18.0), rgba(accent[0], accent[1], accent[2], 0.92));

        // Show Desktop sliver button on far right
        let desk_r = rect_f(capsule_x + capsule_w - 28.0, strip_y + 6.0, 18.0, 30.0);
        hits.push(HitRect { rect: desk_r, action: HitAction::ShowDesktop });
        if let Some(db) = brush(rt, rgba(255, 255, 255, 0.12)) {
            unsafe {
                rt.FillRoundedRectangle(&rrect(desk_r.left, desk_r.top, 18.0, 30.0, 6.0), &db);
            }
        }
    } else {
        // Compact vertical clock at bottom of side dock
        let clk_y = capsule_y + capsule_h - 46.0;
        let clk_r = rect_f(capsule_x + 4.0, clk_y, capsule_w - 8.0, 34.0);
        hits.push(HitRect { rect: clk_r, action: HitAction::OpenIslandSettings });
        let time_str = Local::now().format("%H:%M").to_string();
        draw_text(rt, &ctx.font_badge, &time_str, clk_r, rgba(240, 246, 255, 0.95));
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn draw_taskbar_tile(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    ctx: &crate::render::D2DContext,
    position: DockPosition,
    capsule_x: f32,
    capsule_y: f32,
    capsule_w: f32,
    capsule_h: f32,
    cx: f32,
    cy: f32,
    size: f32,
    badge: &str,
    tooltip: &str,
    color: [u8; 3],
    accent: [u8; 3],
    base_rgb: [u8; 3],
    running: bool,
    active: bool,
    hovered: bool,
    action: crate::render::HitAction,
    hits: &mut Vec<crate::render::HitRect>,
) {
    use crate::render::{brush, draw_text, rect_f, rgba, rrect, HitRect};

    let ix = cx - size * 0.5;
    let iy = cy - size * 0.5;
    let tile_rect = rect_f(ix, iy, size, size);
    hits.push(HitRect { rect: tile_rect, action });

    unsafe {
        if active || hovered {
            let glow_a = if active { 0.30 } else { 0.22 };
            if let Some(gb) = brush(rt, rgba(color[0], color[1], color[2], glow_a)) {
                rt.FillRoundedRectangle(&rrect(ix - 3.0, iy - 3.0, size + 6.0, size + 6.0, 14.0), &gb);
            }
        }
        let fill_a = if active { 0.36 } else { 0.22 };
        if let Some(ib) = brush(rt, rgba(color[0], color[1], color[2], fill_a)) {
            rt.FillRoundedRectangle(&rrect(ix, iy, size, size, 12.0), &ib);
        }
        let rim_a = if active { 0.95 } else { 0.60 };
        if let Some(border) = brush(rt, rgba(color[0], color[1], color[2], rim_a)) {
            rt.DrawRoundedRectangle(&rrect(ix + 0.5, iy + 0.5, size - 1.0, size - 1.0, 12.0), &border, 1.3, None);
        }
        draw_text(rt, &ctx.font_clock, badge, tile_rect, rgba(246, 250, 255, 0.96));

        if running {
            let pill_len = if active { 14.0 } else { 5.0 };
            if let Some(dot) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.96)) {
                let dot_r = match position {
                    DockPosition::Bottom => rrect(cx - pill_len * 0.5, capsule_y + capsule_h - 6.5, pill_len, 3.0, 1.5),
                    DockPosition::Left => rrect(capsule_x + 4.0, cy - pill_len * 0.5, 3.0, pill_len, 1.5),
                    DockPosition::Right => rrect(capsule_x + capsule_w - 7.0, cy - pill_len * 0.5, 3.0, pill_len, 1.5),
                };
                rt.FillRoundedRectangle(&dot_r, &dot);
            }
        }

        if hovered {
            let tip_w = (tooltip.len() as f32 * 7.2 + 24.0).clamp(84.0, 210.0);
            let tip_h = 24.0;
            let (tip_x, tip_y) = match position {
                DockPosition::Bottom => (cx - tip_w * 0.5, iy - tip_h - 8.0),
                DockPosition::Left => (ix + size + 10.0, cy - tip_h * 0.5),
                DockPosition::Right => (ix - tip_w - 10.0, cy - tip_h * 0.5),
            };
            if let Some(tb) = brush(rt, rgba(base_rgb[0], base_rgb[1], base_rgb[2], 0.95)) {
                rt.FillRoundedRectangle(&rrect(tip_x, tip_y, tip_w, tip_h, 12.0), &tb);
            }
            if let Some(tr) = brush(rt, rgba(255, 255, 255, 0.20)) {
                rt.DrawRoundedRectangle(&rrect(tip_x, tip_y, tip_w, tip_h, 12.0), &tr, 0.9, None);
            }
            draw_text(rt, &ctx.font_badge, tooltip, rect_f(tip_x, tip_y, tip_w, tip_h), rgba(244, 248, 255, 0.96));
        }
    }
}
