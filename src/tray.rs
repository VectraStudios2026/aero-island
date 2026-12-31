#![cfg(windows)]

use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NOTIFYICONDATAW, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, SetForegroundWindow,
    TrackPopupMenu, IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, WM_APP,
};

pub const WM_TRAY_ICON: u32 = WM_APP + 1;
pub const CMD_TOGGLE_ISLAND: usize = 1001;
pub const CMD_TOGGLE_DOCK: usize = 1002;
pub const CMD_TOGGLE_TASKBAR: usize = 1003;
pub const CMD_TOGGLE_STEALTH: usize = 1004;
pub const CMD_QUIT: usize = 1099;

pub fn add_tray_icon(hwnd: HWND) {
    unsafe {
        let icon = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
        let mut tip = [0u16; 128];
        let text: Vec<u16> = "AeroIsland — Dynamic Island & Glass Dock"
            .encode_utf16()
            .collect();
        let len = text.len().min(tip.len() - 1);
        tip[..len].copy_from_slice(&text[..len]);

        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            szTip: tip,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
    }
}

pub fn remove_tray_icon(hwnd: HWND) {
    unsafe {
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

pub fn show_tray_menu(hwnd: HWND, dock_on: bool, replace_tb: bool, stealth: bool) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_ISLAND, w!("Expand / Collapse Island (Alt+Space)"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(
            menu,
            MF_STRING | if dock_on { MF_CHECKED } else { Default::default() },
            CMD_TOGGLE_DOCK,
            w!("Glass Dock (Ctrl+Alt+D)"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if replace_tb { MF_CHECKED } else { Default::default() },
            CMD_TOGGLE_TASKBAR,
            w!("Replace Windows Taskbar"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if stealth { MF_CHECKED } else { Default::default() },
            CMD_TOGGLE_STEALTH,
            w!("OLED Stealth Line"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, w!("Quit AeroIsland (Restores Taskbar)"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
    }
}

/// Returns `true` when a fullscreen game or exclusive video player is active.
pub fn is_fullscreen_active() -> bool {
    unsafe {
        matches!(
            SHQueryUserNotificationState(),
            Ok(QUNS_BUSY) | Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
        )
    }
}
