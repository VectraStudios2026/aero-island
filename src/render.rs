#![cfg(windows)]

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

/// Interactive hit-test rectangle produced during rendering.
#[derive(Debug, Clone)]
pub struct HitRect {
    pub rect: D2D_RECT_F,
    pub action: HitAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    SelectTab(usize),
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    CopyClip(usize),
    PinClip(usize),
    ClearClips,
    OpenShelf(usize),
    RemoveShelf(usize),
    ClearShelf,
    QuickRemind(i64),
    ToggleRemind(usize),
    RemoveRemind(usize),
    ToggleDock,
    ToggleReplaceTaskbar,
    ToggleFullscreenHide,
    ToggleOledStealth,
    SettingsSubPage(usize),
    CycleIslandPosition,
    CycleDockPosition,
    ToggleFollowMonitor,
    SelectAccent(usize),
    CycleGlassTheme,
    OpacityDown,
    OpacityUp,
    CycleAnimStyle,
    ToggleHoverExpand,
    ToggleClock24h,
    ToggleStartWithWindows,
    DockLaunch(usize),
    FocusWindow(isize),
    ToggleStartMenu,
    StartLaunch(usize),
    StartPagePrev,
    StartPageNext,
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
    ToggleMute,
    ShowDesktop,
    OpenIslandSettings,
}

impl HitRect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.rect.left && x <= self.rect.right && y >= self.rect.top && y <= self.rect.bottom
    }
}

/// Shared Direct2D & DirectWrite factories + cached typography styles.
pub struct D2DContext {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub font_clock: IDWriteTextFormat,
    pub font_title: IDWriteTextFormat,
    pub font_body: IDWriteTextFormat,
    pub font_small: IDWriteTextFormat,
    pub font_badge: IDWriteTextFormat,
}

impl D2DContext {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let make_fmt = |size: f32, weight, align| -> windows::core::Result<IDWriteTextFormat> {
                let fmt = dwrite.CreateTextFormat(
                    w!("Segoe UI Variable"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                let _ = fmt.SetTextAlignment(align);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                Ok(fmt)
            };

            let font_clock = make_fmt(13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let font_title = make_fmt(14.5, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let font_body = make_fmt(12.5, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let font_small = make_fmt(11.0, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let font_badge = make_fmt(10.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;

            Ok(Self {
                d2d,
                dwrite,
                font_clock,
                font_title,
                font_body,
                font_small,
                font_badge,
            })
        }
    }
}

/// Premultiplied 32-bit BGRA layered offscreen surface backed by Direct2D.
/// Renders crisp anti-aliased rounded glass without any Win32 border or flicker.
pub struct LayeredSurface {
    mem_dc: HDC,
    bitmap: HBITMAP,
    rt: ID2D1DCRenderTarget,
    pub width: i32,
    pub height: i32,
}

impl LayeredSurface {
    pub fn new(ctx: &D2DContext, width: i32, height: i32) -> windows::core::Result<Self> {
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);
            ReleaseDC(None, screen_dc);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            SelectObject(mem_dc, bitmap);

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };

            let rt = ctx.d2d.CreateDCRenderTarget(&props)?;
            Ok(Self {
                mem_dc,
                bitmap,
                rt,
                width,
                height,
            })
        }
    }

    pub fn begin(&self) -> windows::core::Result<&ID2D1DCRenderTarget> {
        unsafe {
            let rc = RECT {
                left: 0,
                top: 0,
                right: self.width,
                bottom: self.height,
            };
            self.rt.BindDC(self.mem_dc, &rc)?;
            self.rt.BeginDraw();
            self.rt.Clear(Some(&rgba(0, 0, 0, 0.0)));
            Ok(&self.rt)
        }
    }

    pub fn end_and_present(&self, hwnd: HWND, screen_x: i32, screen_y: i32) {
        unsafe {
            let _ = self.rt.EndDraw(None, None);
            let dst = POINT {
                x: screen_x,
                y: screen_y,
            };
            let size = SIZE {
                cx: self.width,
                cy: self.height,
            };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&dst),
                Some(&size),
                self.mem_dc,
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

pub fn brush(rt: &ID2D1DCRenderTarget, color: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(&color, None).ok() }
}

pub fn rect_f(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect_f(x, y, w, h),
        radiusX: r,
        radiusY: r,
    }
}

pub fn draw_text(
    rt: &ID2D1DCRenderTarget,
    fmt: &IDWriteTextFormat,
    text: &str,
    rect: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    if let Some(b) = brush(rt, color) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            rt.DrawText(
                &wide,
                fmt,
                &rect,
                &b,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

pub fn draw_text_right(
    rt: &ID2D1DCRenderTarget,
    ctx: &D2DContext,
    text: &str,
    rect: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    unsafe {
        let _ = ctx.font_small.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
        draw_text(rt, &ctx.font_small, text, rect, color);
        let _ = ctx.font_small.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
    }
}

/// Draws our signature multi-layer frosted dark glass capsule with soft shadow,
/// top specular highlight, accent rim glow, and animated shimmer sweep.
pub fn draw_glass_capsule(
    rt: &ID2D1DCRenderTarget,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    base_rgb: [u8; 3],
    opacity: f32,
    accent: [u8; 3],
    hover_glow: f32,
    shimmer_phase: f32,
    shimmer_active: bool,
) {
    unsafe {
        // 1. Soft multi-pass ambient drop shadow
        for (i, spread) in [10.0f32, 5.0, 2.0].iter().enumerate() {
            let alpha = match i {
                0 => 0.14,
                1 => 0.22,
                _ => 0.30,
            };
            if let Some(sb) = brush(rt, rgba(0, 0, 0, alpha)) {
                rt.FillRoundedRectangle(
                    &rrect(
                        x - spread * 0.5,
                        y + spread * 0.65,
                        w + spread,
                        h + spread * 0.5,
                        radius + spread * 0.4,
                    ),
                    &sb,
                );
            }
        }

        // 2. Deep frosted glass core using selected GlassTheme tint
        if let Some(bg) = brush(rt, rgba(base_rgb[0], base_rgb[1], base_rgb[2], opacity)) {
            rt.FillRoundedRectangle(&rrect(x, y, w, h, radius), &bg);
        }

        // 3. Subtle upper inner glass sheen
        if let Some(sheen) = brush(rt, rgba(255, 255, 255, 0.045 + hover_glow * 0.03)) {
            let sheen_h = (h * 0.45).min(38.0);
            rt.FillRoundedRectangle(&rrect(x + 1.0, y + 1.0, w - 2.0, sheen_h, radius), &sheen);
        }

        // 4. Animated specular shimmer wave sweeping across the glass on transitions
        if shimmer_active && shimmer_phase > 0.0 && shimmer_phase < 1.2 {
            let band_w = (w * 0.32).max(60.0);
            let cx = x + (shimmer_phase - 0.15) * (w + band_w) - band_w * 0.5;
            let left = cx.max(x + 4.0);
            let right = (cx + band_w).min(x + w - 4.0);
            if right > left {
                let fade = (1.0 - (shimmer_phase - 0.55).abs() * 1.6).clamp(0.0, 1.0);
                if let Some(sb) = brush(rt, rgba(accent[0], accent[1], accent[2], 0.12 * fade)) {
                    rt.FillRoundedRectangle(
                        &rrect(left, y + 1.5, right - left, h - 3.0, (radius - 2.0).max(4.0)),
                        &sb,
                    );
                }
            }
        }

        // 5. Crisp 1px glass rim border (brightens with accent on hover)
        let border_alpha = 0.16 + hover_glow * 0.24;
        let br = ((180.0 * (1.0 - hover_glow)) + (accent[0] as f32 * hover_glow)) as u8;
        let bg = ((195.0 * (1.0 - hover_glow)) + (accent[1] as f32 * hover_glow)) as u8;
        let bb = ((220.0 * (1.0 - hover_glow)) + (accent[2] as f32 * hover_glow)) as u8;
        if let Some(rim) = brush(rt, rgba(br, bg, bb, border_alpha)) {
            rt.DrawRoundedRectangle(&rrect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, radius), &rim, 1.1, None);
        }

        // 6. Top specular edge highlight
        if let Some(top_hl) = brush(rt, rgba(255, 255, 255, 0.18)) {
            let inset = radius.min(w * 0.25);
            rt.DrawLine(
                D2D_POINT_2F { x: x + inset, y: y + 1.0 },
                D2D_POINT_2F { x: x + w - inset, y: y + 1.0 },
                &top_hl,
                0.8,
                None,
            );
        }
    }
}

pub fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    let clean: String = s
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    let count = clean.chars().count();
    if count <= max_chars {
        clean
    } else {
        let cut: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

#[allow(dead_code)]
pub fn to_hstring(s: &str) -> HSTRING {
    HSTRING::from(s)
}
