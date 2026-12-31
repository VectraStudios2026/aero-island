#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod config;
mod dock;
mod modules;

#[cfg(windows)]
mod island_ui;
#[cfg(windows)]
mod render;
#[cfg(windows)]
mod tray;

#[cfg(not(windows))]
fn main() {
    println!("AeroIsland is a native Windows 11 application.");
    println!("Cross-compile for Windows 11 x64 with:");
    println!("  cargo build --release --target x86_64-pc-windows-gnu");
}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    win_app::run()
}

#[cfg(windows)]
mod win_app {
    use crate::anim::{IslandAnimator, IslandMode, IslandTab};
    use crate::config::AppConfig;
    use crate::dock::{render_dock, set_windows_taskbar_visible, DockState};
    use crate::island_ui::{render_island, ISLAND_SURFACE_H, ISLAND_SURFACE_W};
    use crate::modules::clipboard::{
        read_system_clipboard, write_system_clipboard, ClipboardHistory,
    };
    use crate::modules::media::{spawn_media_watcher, MediaCommand, MediaState};
    use crate::modules::reminders::ReminderStore;
    use crate::modules::shelf::{open_path, FileShelf};
    use crate::render::{D2DContext, HitAction, HitRect, LayeredSurface};
    use crate::tray::{
        add_tray_icon, is_fullscreen_active, remove_tray_icon, show_tray_menu, CMD_QUIT,
        CMD_TOGGLE_DOCK, CMD_TOGGLE_ISLAND, CMD_TOGGLE_STEALTH, CMD_TOGGLE_TASKBAR, WM_TRAY_ICON,
    };
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::DataExchange::AddClipboardFormatListener;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL,
    };
    use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW,
        GetSystemMetrics, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW, SetTimer,
        ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, IDC_ARROW, MSG, SM_CXSCREEN,
        SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLIPBOARDUPDATE, WM_COMMAND, WM_DESTROY,
        WM_DROPFILES, WM_HOTKEY, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    const TIMER_FRAME: usize = 1;
    const HOTKEY_ISLAND: i32 = 1;
    const HOTKEY_DOCK: i32 = 2;

    const DOCK_SURFACE_W: i32 = 520;
    const DOCK_SURFACE_H: i32 = 128;

    struct AppState {
        ctx: D2DContext,
        island_hwnd: HWND,
        dock_hwnd: HWND,
        island_surface: LayeredSurface,
        dock_surface: LayeredSurface,
        screen_w: i32,
        screen_h: i32,
        cfg: AppConfig,
        anim: IslandAnimator,
        active_tab: IslandTab,
        dock: DockState,
        media: Arc<Mutex<MediaState>>,
        media_tx: Sender<MediaCommand>,
        clips: ClipboardHistory,
        shelf: FileShelf,
        reminders: ReminderStore,
        island_hits: Vec<HitRect>,
        dock_hits: Vec<HitRect>,
        last_tick: Instant,
        fast_timer: bool,
        pinned_open: bool,
        fullscreen_hidden: bool,
    }

    thread_local! {
        static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    }

    pub fn run() -> windows::core::Result<()> {
        // Crash-safe guarantee: always restore Windows taskbar if the process panics
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            set_windows_taskbar_visible(true);
            prev_hook(info);
        }));

        unsafe {
            let hinst = GetModuleHandleW(None)?;
            let cursor = LoadCursorW(None, IDC_ARROW)?;

            let island_class = w!("AeroIslandWindowClass");
            RegisterClassW(&WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(island_wndproc),
                hInstance: hinst.into(),
                hCursor: cursor,
                lpszClassName: island_class,
                ..Default::default()
            });

            let dock_class = w!("AeroIslandDockClass");
            RegisterClassW(&WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(dock_wndproc),
                hInstance: hinst.into(),
                hCursor: cursor,
                lpszClassName: dock_class,
                ..Default::default()
            });

            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);

            let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

            let island_x = (screen_w - ISLAND_SURFACE_W) / 2;
            let island_hwnd = CreateWindowExW(
                ex_style,
                island_class,
                w!("AeroIsland"),
                WS_POPUP,
                island_x,
                0,
                ISLAND_SURFACE_W,
                ISLAND_SURFACE_H,
                None,
                None,
                hinst,
                None,
            )?;

            let dock_x = (screen_w - DOCK_SURFACE_W) / 2;
            let dock_y = screen_h - DOCK_SURFACE_H;
            let dock_hwnd = CreateWindowExW(
                ex_style,
                dock_class,
                w!("AeroIsland Dock"),
                WS_POPUP,
                dock_x,
                dock_y,
                DOCK_SURFACE_W,
                DOCK_SURFACE_H,
                None,
                None,
                hinst,
                None,
            )?;

            let ctx = D2DContext::new()?;
            let island_surface = LayeredSurface::new(&ctx, ISLAND_SURFACE_W, ISLAND_SURFACE_H)?;
            let dock_surface = LayeredSurface::new(&ctx, DOCK_SURFACE_W, DOCK_SURFACE_H)?;

            let cfg = AppConfig::load();
            let mut anim = IslandAnimator::new();
            if cfg.oled_stealth_mode {
                anim.set_mode(IslandMode::Stealth);
            }
            anim.show_toast("AeroIsland Ready • Hover or press Alt+Space", 3.0);

            let media = Arc::new(Mutex::new(MediaState::default()));
            let (media_tx, media_rx) = std::sync::mpsc::channel();
            spawn_media_watcher(Arc::clone(&media), media_rx);

            // Wire OS integrations
            DragAcceptFiles(island_hwnd, true);
            let _ = AddClipboardFormatListener(island_hwnd);
            add_tray_icon(island_hwnd);
            let _ = RegisterHotKey(island_hwnd, HOTKEY_ISLAND, MOD_ALT, 0x20); // Alt+Space
            let _ = RegisterHotKey(island_hwnd, HOTKEY_DOCK, MOD_CONTROL | MOD_ALT, 0x44); // Ctrl+Alt+D

            if cfg.dock_enabled {
                let _ = ShowWindow(dock_hwnd, SW_SHOWNOACTIVATE);
                if cfg.replace_taskbar {
                    set_windows_taskbar_visible(false);
                }
            }

            let state = AppState {
                ctx,
                island_hwnd,
                dock_hwnd,
                island_surface,
                dock_surface,
                screen_w,
                screen_h,
                cfg,
                anim,
                active_tab: IslandTab::Music,
                dock: DockState::new(),
                media,
                media_tx,
                clips: ClipboardHistory::load(),
                shelf: FileShelf::load(),
                reminders: ReminderStore::load(),
                island_hits: Vec::new(),
                dock_hits: Vec::new(),
                last_tick: Instant::now(),
                fast_timer: true,
                pinned_open: false,
                fullscreen_hidden: false,
            };

            APP.with(|cell| *cell.borrow_mut() = Some(state));

            let _ = ShowWindow(island_hwnd, SW_SHOWNOACTIVATE);
            SetTimer(island_hwnd, TIMER_FRAME, 8, None); // 120Hz adaptive pacing

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            // Guaranteed cleanup
            let _ = UnregisterHotKey(island_hwnd, HOTKEY_ISLAND);
            let _ = UnregisterHotKey(island_hwnd, HOTKEY_DOCK);
            remove_tray_icon(island_hwnd);
            set_windows_taskbar_visible(true);
            Ok(())
        }
    }

    fn tick_and_render(app: &mut AppState) {
        let now = Instant::now();
        let dt = now.duration_since(app.last_tick).as_secs_f32().clamp(0.001, 0.05);
        app.last_tick = now;

        // Check fullscreen auto-hide
        if app.cfg.hide_in_fullscreen {
            let fs = is_fullscreen_active();
            if fs != app.fullscreen_hidden {
                app.fullscreen_hidden = fs;
                unsafe {
                    let _ = ShowWindow(
                        app.island_hwnd,
                        if fs { SW_HIDE } else { SW_SHOWNOACTIVATE },
                    );
                }
            }
        }

        // Poll reminders for due alerts
        for title in app.reminders.poll_due() {
            app.anim.show_toast(format!("Reminder: {title}"), 6.0);
        }

        // Track cursor for smooth hover expansion / collapse & dock magnification
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }

        let island_origin_x = (app.screen_w - ISLAND_SURFACE_W) / 2;
        let local_ix = (pt.x - island_origin_x) as f32;
        let local_iy = pt.y as f32;

        let pill_x = (ISLAND_SURFACE_W as f32 - app.anim.width.value) * 0.5;
        let pill_y = app.anim.y_offset.value;
        let island_hovered = local_ix >= pill_x - 14.0
            && local_ix <= pill_x + app.anim.width.value + 14.0
            && local_iy >= 0.0
            && local_iy <= pill_y + app.anim.height.value + 16.0;

        if island_hovered && app.anim.mode != IslandMode::Expanded {
            app.anim.set_mode(IslandMode::Expanded);
        } else if !island_hovered && !app.pinned_open && app.anim.mode == IslandMode::Expanded {
            app.anim.set_mode(if app.cfg.oled_stealth_mode {
                IslandMode::Stealth
            } else {
                IslandMode::Collapsed
            });
        }

        let media_snapshot = app
            .media
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();

        let mut needs_fast = app.anim.update(dt, media_snapshot.is_playing, island_hovered);

        // Render Dynamic Island
        if !app.fullscreen_hidden {
            if let Ok(rt) = app.island_surface.begin() {
                render_island(
                    rt,
                    &app.ctx,
                    &app.anim,
                    app.active_tab,
                    &app.cfg,
                    &media_snapshot,
                    &app.clips,
                    &app.shelf,
                    &app.reminders,
                    &mut app.island_hits,
                );
                app.island_surface
                    .end_and_present(app.island_hwnd, island_origin_x, 0);
            }
        }

        // Update & Render Glass Dock if enabled
        if app.cfg.dock_enabled {
            let dock_origin_x = (app.screen_w - DOCK_SURFACE_W) / 2;
            let dock_origin_y = app.screen_h - DOCK_SURFACE_H;
            let local_dx = (pt.x - dock_origin_x) as f32;
            let local_dy = (pt.y - dock_origin_y) as f32;

            let in_dock = local_dx >= 0.0
                && local_dx <= DOCK_SURFACE_W as f32
                && local_dy >= 18.0
                && local_dy <= DOCK_SURFACE_H as f32;
            app.dock.cursor_x = if in_dock { Some(local_dx) } else { None };

            let slot_stride = 56.0f32;
            let capsule_w = app.dock.apps.len() as f32 * slot_stride + 36.0;
            let start_x = (DOCK_SURFACE_W as f32 - capsule_w) * 0.5 + 18.0;
            needs_fast |= app.dock.update(dt, start_x, slot_stride);

            if let Ok(rt) = app.dock_surface.begin() {
                render_dock(
                    rt,
                    &app.ctx,
                    &app.dock,
                    DOCK_SURFACE_W as f32,
                    DOCK_SURFACE_H as f32,
                    app.cfg.glass_opacity,
                    app.cfg.accent_rgb,
                    &mut app.dock_hits,
                );
                app.dock_surface
                    .end_and_present(app.dock_hwnd, dock_origin_x, dock_origin_y);
            }
        }

        // Adaptive frame pacing: 120Hz (8ms) while animating, 12Hz (80ms) while idle to keep hover snappy at ~0% CPU
        if needs_fast != app.fast_timer {
            app.fast_timer = needs_fast;
            unsafe {
                let _ = KillTimer(app.island_hwnd, TIMER_FRAME);
                SetTimer(app.island_hwnd, TIMER_FRAME, if needs_fast { 8 } else { 80 }, None);
            }
        }
    }

    fn handle_action(app: &mut AppState, action: HitAction) {
        match action {
            HitAction::SelectTab(i) => {
                if let Some(&tab) = IslandTab::ALL.get(i) {
                    app.active_tab = tab;
                    app.anim.set_tab(tab);
                    app.anim.trigger_shimmer();
                }
            }
            HitAction::MediaPrev => {
                let _ = app.media_tx.send(MediaCommand::Previous);
            }
            HitAction::MediaPlayPause => {
                let _ = app.media_tx.send(MediaCommand::PlayPause);
            }
            HitAction::MediaNext => {
                let _ = app.media_tx.send(MediaCommand::Next);
            }
            HitAction::CopyClip(i) => {
                if let Some(item) = app.clips.items.get(i) {
                    if write_system_clipboard(&item.text) {
                        app.anim.show_toast("Copied from Island Clipboard", 2.0);
                    }
                }
            }
            HitAction::PinClip(i) => {
                app.clips.toggle_pin(i);
            }
            HitAction::ClearClips => {
                app.clips.clear_unpinned();
                app.anim.show_toast("Cleared unpinned clipboard items", 2.0);
            }
            HitAction::OpenShelf(i) => {
                if let Some(f) = app.shelf.files.get(i) {
                    open_path(&f.path);
                }
            }
            HitAction::RemoveShelf(i) => {
                app.shelf.remove(i);
            }
            HitAction::ClearShelf => {
                app.shelf.clear();
            }
            HitAction::QuickRemind(mins) => {
                let r = app
                    .reminders
                    .add_in_minutes(format!("{mins}-min Timer"), mins);
                app.anim
                    .show_toast(format!("Scheduled: {} ({})", r.title, r.due.format("%H:%M")), 2.5);
            }
            HitAction::ToggleRemind(i) => {
                app.reminders.toggle_done(i);
            }
            HitAction::RemoveRemind(i) => {
                app.reminders.remove(i);
            }
            HitAction::ToggleDock => {
                toggle_dock(app);
            }
            HitAction::ToggleReplaceTaskbar => {
                toggle_replace_taskbar(app);
            }
            HitAction::ToggleFullscreenHide => {
                app.cfg.hide_in_fullscreen = !app.cfg.hide_in_fullscreen;
                app.cfg.save();
            }
            HitAction::ToggleOledStealth => {
                app.cfg.oled_stealth_mode = !app.cfg.oled_stealth_mode;
                app.cfg.save();
            }
            HitAction::DockLaunch(i) => {
                app.dock.launch(i);
            }
        }
    }

    fn toggle_dock(app: &mut AppState) {
        app.cfg.dock_enabled = !app.cfg.dock_enabled;
        unsafe {
            let _ = ShowWindow(
                app.dock_hwnd,
                if app.cfg.dock_enabled {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
        }
        if !app.cfg.dock_enabled && app.cfg.replace_taskbar {
            app.cfg.replace_taskbar = false;
            set_windows_taskbar_visible(true);
        }
        app.cfg.save();
        app.anim.show_toast(
            if app.cfg.dock_enabled {
                "Glass Dock Enabled"
            } else {
                "Glass Dock Hidden"
            },
            2.2,
        );
    }

    fn toggle_replace_taskbar(app: &mut AppState) {
        app.cfg.replace_taskbar = !app.cfg.replace_taskbar;
        if app.cfg.replace_taskbar && !app.cfg.dock_enabled {
            app.cfg.dock_enabled = true;
            unsafe {
                let _ = ShowWindow(app.dock_hwnd, SW_SHOWNOACTIVATE);
            }
        }
        set_windows_taskbar_visible(!app.cfg.replace_taskbar);
        app.cfg.save();
        app.anim.show_toast(
            if app.cfg.replace_taskbar {
                "Windows Taskbar Replaced by Glass Dock"
            } else {
                "Windows Taskbar Restored"
            },
            2.5,
        );
    }

    fn ensure_fast_timer(app: &mut AppState) {
        if !app.fast_timer {
            app.fast_timer = true;
            unsafe {
                let _ = KillTimer(app.island_hwnd, TIMER_FRAME);
                SetTimer(app.island_hwnd, TIMER_FRAME, 8, None);
            }
        }
    }

    extern "system" fn island_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TIMER => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        tick_and_render(app);
                    }
                });
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        ensure_fast_timer(app);
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        ensure_fast_timer(app);
                        let hit = app
                            .island_hits
                            .iter()
                            .find(|h| h.contains(x, y))
                            .map(|h| h.action.clone());
                        if let Some(action) = hit {
                            handle_action(app, action);
                        } else if app.anim.mode != IslandMode::Expanded {
                            app.pinned_open = true;
                            app.anim.set_mode(IslandMode::Expanded);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_CLIPBOARDUPDATE => {
                if let Some(text) = read_system_clipboard() {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow_mut().as_mut() {
                            if app.clips.push(text) {
                                ensure_fast_timer(app);
                                app.anim.show_toast("Saved to Island Clipboard", 1.8);
                            }
                        }
                    });
                }
                LRESULT(0)
            }
            WM_DROPFILES => {
                let hdrop = HDROP(wparam.0 as *mut _);
                let mut added = 0usize;
                unsafe {
                    let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
                    for i in 0..count {
                        let len = DragQueryFileW(hdrop, i, None);
                        if len > 0 {
                            let mut buf = vec![0u16; (len + 1) as usize];
                            DragQueryFileW(hdrop, i, Some(&mut buf));
                            let path_str = String::from_utf16_lossy(&buf[..len as usize]);
                            APP.with(|cell| {
                                if let Some(app) = cell.borrow_mut().as_mut() {
                                    if app.shelf.add_path(PathBuf::from(path_str)) {
                                        added += 1;
                                    }
                                }
                            });
                        }
                    }
                    DragFinish(hdrop);
                }
                if added > 0 {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow_mut().as_mut() {
                            ensure_fast_timer(app);
                            app.active_tab = IslandTab::Shelf;
                            app.anim.set_tab(IslandTab::Shelf);
                            app.anim
                                .show_toast(format!("Added {added} file(s) to Shelf"), 2.4);
                        }
                    });
                }
                LRESULT(0)
            }
            WM_HOTKEY => {
                let id = wparam.0 as i32;
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        ensure_fast_timer(app);
                        if id == HOTKEY_ISLAND {
                            if app.anim.mode == IslandMode::Expanded {
                                app.pinned_open = false;
                                app.anim.set_mode(if app.cfg.oled_stealth_mode {
                                    IslandMode::Stealth
                                } else {
                                    IslandMode::Collapsed
                                });
                            } else {
                                app.pinned_open = true;
                                app.anim.set_mode(IslandMode::Expanded);
                            }
                        } else if id == HOTKEY_DOCK {
                            toggle_dock(app);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_TRAY_ICON => {
                if lparam.0 as u32 == WM_RBUTTONUP {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow().as_ref() {
                            show_tray_menu(
                                hwnd,
                                app.cfg.dock_enabled,
                                app.cfg.replace_taskbar,
                                app.cfg.oled_stealth_mode,
                            );
                        }
                    });
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        ensure_fast_timer(app);
                        match cmd {
                            CMD_TOGGLE_ISLAND => {
                                app.pinned_open = app.anim.mode != IslandMode::Expanded;
                                app.anim.set_mode(if app.pinned_open {
                                    IslandMode::Expanded
                                } else {
                                    IslandMode::Collapsed
                                });
                            }
                            CMD_TOGGLE_DOCK => toggle_dock(app),
                            CMD_TOGGLE_TASKBAR => toggle_replace_taskbar(app),
                            CMD_TOGGLE_STEALTH => {
                                app.cfg.oled_stealth_mode = !app.cfg.oled_stealth_mode;
                                app.cfg.save();
                            }
                            CMD_QUIT => unsafe {
                                set_windows_taskbar_visible(true);
                                PostQuitMessage(0);
                            },
                            _ => {}
                        }
                    }
                });
                LRESULT(0)
            }
            WM_DESTROY => unsafe {
                set_windows_taskbar_visible(true);
                PostQuitMessage(0);
                LRESULT(0)
            },
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    extern "system" fn dock_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_MOUSEMOVE => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        ensure_fast_timer(app);
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        ensure_fast_timer(app);
                        let hit = app
                            .dock_hits
                            .iter()
                            .find(|h| h.contains(x, y))
                            .map(|h| h.action.clone());
                        if let Some(action) = hit {
                            handle_action(app, action);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        show_tray_menu(
                            app.island_hwnd,
                            app.cfg.dock_enabled,
                            app.cfg.replace_taskbar,
                            app.cfg.oled_stealth_mode,
                        );
                    }
                });
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}
