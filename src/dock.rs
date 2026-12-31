use crate::anim::DockItemAnimator;
use crate::config::DockPosition;

/// Represents a pinned or running application tile in the Glass Dock.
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
    pub hovered_index: Option<usize>,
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
            ("Calculator", "+=", "calc.exe", [192, 132, 252]),
            ("Settings", "ST", "ms-settings:", [148, 163, 184]),
            ("Task Mgr", "TM", "taskmgr.exe", [251, 113, 133]),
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
            hovered_index: None,
            cursor_axis: None,
            shimmer_phase: 0.0,
            shimmer_active: false,
        }
    }

    pub fn update(&mut self, dt: f32, base_start: f32, slot_stride: f32) -> bool {
        let mut active = false;
        self.hovered_index = None;
        for (i, app) in self.apps.iter_mut().enumerate() {
            let center = base_start + (i as f32 + 0.5) * slot_stride;
            let dist = self.cursor_axis.map(|c| (c - center).abs());
            if let Some(d) = dist {
                if d < slot_stride * 0.5 {
                    self.hovered_index = Some(i);
                }
            }
            active |= app.anim.update_proximity(dist, dt);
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
fn launch_command(cmd: &str) {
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

/// Renders the floating Glass Dock on the Bottom, Left, or Right screen edge
/// with parabolic magnification, launch bounce, running indicator dots, and hover tooltips.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn render_dock(
    rt: &windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget,
    ctx: &crate::render::D2DContext,
    dock: &DockState,
    position: DockPosition,
    surface_w: f32,
    surface_h: f32,
    base_rgb: [u8; 3],
    opacity: f32,
    accent: [u8; 3],
    hits: &mut Vec<crate::render::HitRect>,
) {
    use crate::render::{
        brush, draw_glass_capsule, draw_text, rect_f, rgba, rrect, HitAction, HitRect,
    };

    hits.clear();
    let count = dock.apps.len();
    let slot_stride = 56.0f32;
    let pad = 18.0f32;
    let capsule_len = count as f32 * slot_stride + pad * 2.0;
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
        if dock.cursor_axis.is_some() { 0.7 } else { 0.0 },
        dock.shimmer_phase,
        dock.shimmer_active,
    );

    let start_axis = match position {
        DockPosition::Bottom => capsule_x + pad,
        DockPosition::Left | DockPosition::Right => capsule_y + pad,
    };

    for (i, app) in dock.apps.iter().enumerate() {
        let scale = app.anim.scale.value;
        let offset = app.anim.lift_y.value + app.anim.bounce_y.value; // negative = outward
        let base_size = 42.0f32;
        let size = base_size * scale;

        let (cx, cy) = match position {
            DockPosition::Bottom => (
                start_axis + (i as f32 + 0.5) * slot_stride,
                capsule_y + capsule_thick * 0.5 - 2.0 + offset,
            ),
            DockPosition::Left => (
                capsule_x + capsule_thick * 0.5 + 2.0 - offset,
                start_axis + (i as f32 + 0.5) * slot_stride,
            ),
            DockPosition::Right => (
                capsule_x + capsule_thick * 0.5 - 2.0 + offset,
                start_axis + (i as f32 + 0.5) * slot_stride,
            ),
        };

        let ix = cx - size * 0.5;
        let iy = cy - size * 0.5;
        let tile_rect = rect_f(ix, iy, size, size);
        hits.push(HitRect {
            rect: tile_rect,
            action: HitAction::DockLaunch(i),
        });

        unsafe {
            if scale > 1.05 {
                let glow_a = ((scale - 1.0) * 0.45).clamp(0.0, 0.35);
                if let Some(gb) = brush(rt, rgba(app.color[0], app.color[1], app.color[2], glow_a)) {
                    rt.FillRoundedRectangle(
                        &rrect(ix - 3.0, iy - 3.0, size + 6.0, size + 6.0, 14.0),
                        &gb,
                    );
                }
            }

            if let Some(ib) = brush(rt, rgba(app.color[0], app.color[1], app.color[2], 0.24)) {
                rt.FillRoundedRectangle(&rrect(ix, iy, size, size, 12.0 * scale.min(1.2)), &ib);
            }
            if let Some(border) = brush(rt, rgba(app.color[0], app.color[1], app.color[2], 0.65)) {
                rt.DrawRoundedRectangle(
                    &rrect(ix + 0.5, iy + 0.5, size - 1.0, size - 1.0, 12.0 * scale.min(1.2)),
                    &border,
                    1.2,
                    None,
                );
            }

            draw_text(rt, &ctx.font_clock, &app.badge, tile_rect, rgba(245, 248, 255, 0.96));

            if app.running {
                if let Some(dot) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.95)) {
                    let dot_r = match position {
                        DockPosition::Bottom => rrect(cx - 2.5, capsule_y + capsule_h - 7.0, 5.0, 3.0, 1.5),
                        DockPosition::Left => rrect(capsule_x + 4.0, cy - 2.5, 3.0, 5.0, 1.5),
                        DockPosition::Right => rrect(capsule_x + capsule_w - 7.0, cy - 2.5, 3.0, 5.0, 1.5),
                    };
                    rt.FillRoundedRectangle(&dot_r, &dot);
                }
            }

            if dock.hovered_index == Some(i) {
                let tip_w = 88.0;
                let tip_h = 22.0;
                let (tip_x, tip_y) = match position {
                    DockPosition::Bottom => (cx - tip_w * 0.5, iy - tip_h - 8.0),
                    DockPosition::Left => (ix + size + 10.0, cy - tip_h * 0.5),
                    DockPosition::Right => (ix - tip_w - 10.0, cy - tip_h * 0.5),
                };
                if let Some(tb) = brush(rt, rgba(base_rgb[0], base_rgb[1], base_rgb[2], 0.94)) {
                    rt.FillRoundedRectangle(&rrect(tip_x, tip_y, tip_w, tip_h, 11.0), &tb);
                }
                if let Some(tr) = brush(rt, rgba(255, 255, 255, 0.18)) {
                    rt.DrawRoundedRectangle(&rrect(tip_x, tip_y, tip_w, tip_h, 11.0), &tr, 0.9, None);
                }
                draw_text(
                    rt,
                    &ctx.font_badge,
                    &app.label,
                    rect_f(tip_x, tip_y, tip_w, tip_h),
                    rgba(240, 244, 255, 0.95),
                );
            }
        }
    }
}
