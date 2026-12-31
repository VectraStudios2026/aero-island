use std::path::PathBuf;

/// Represents a live top-level Windows application window tracked on the daily taskbar.
#[derive(Debug, Clone)]
pub struct OpenWindow {
    pub hwnd_raw: isize,
    pub title: String,
    pub badge: String,
    pub is_active: bool,
    pub is_minimized: bool,
    pub color: [u8; 3],
}

/// An application shortcut discovered from the Windows Start Menu or built-in system tools.
#[derive(Debug, Clone)]
pub struct StartApp {
    pub name: String,
    pub badge: String,
    pub target: String,
    pub color: [u8; 3],
}

/// Live system power/battery readout for the taskbar status tray.
#[derive(Debug, Clone, Copy, Default)]
pub struct PowerStatus {
    pub has_battery: bool,
    pub percent: u8,
    pub charging: bool,
}

/// Generate a crisp 2-letter monogram badge and deterministic accent color from a window/app title.
pub fn make_badge_and_color(title: &str) -> (String, [u8; 3]) {
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let badge = if words.len() >= 2 {
        let a = words[0].chars().next().unwrap_or('A');
        let b = words[1].chars().next().unwrap_or('P');
        format!("{a}{b}").to_uppercase()
    } else if let Some(w) = words.first() {
        w.chars().take(2).collect::<String>().to_uppercase()
    } else {
        "AP".to_string()
    };

    let palette: [[u8; 3]; 7] = [
        [99, 179, 255],
        [167, 139, 250],
        [52, 211, 153],
        [251, 113, 133],
        [251, 191, 36],
        [56, 189, 248],
        [244, 114, 182],
    ];
    let hash: usize = title.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    (badge, palette[hash % palette.len()])
}

/// Built-in Windows 11 apps + dynamically scanned Start Menu `.lnk` shortcuts.
pub fn load_start_apps() -> Vec<StartApp> {
    let mut apps = vec![
        StartApp { name: "File Explorer".into(), badge: "EX".into(), target: "explorer.exe".into(), color: [245, 194, 66] },
        StartApp { name: "Microsoft Edge".into(), badge: "ED".into(), target: "msedge.exe".into(), color: [56, 189, 248] },
        StartApp { name: "Windows Terminal".into(), badge: ">_".into(), target: "wt.exe".into(), color: [52, 211, 153] },
        StartApp { name: "Settings".into(), badge: "ST".into(), target: "ms-settings:".into(), color: [148, 163, 184] },
        StartApp { name: "Task Manager".into(), badge: "TM".into(), target: "taskmgr.exe".into(), color: [251, 113, 133] },
        StartApp { name: "Notepad".into(), badge: "NP".into(), target: "notepad.exe".into(), color: [147, 197, 253] },
        StartApp { name: "Calculator".into(), badge: "+=".into(), target: "calc.exe".into(), color: [192, 132, 252] },
        StartApp { name: "Snipping Tool".into(), badge: "SN".into(), target: "ms-screenclip:".into(), color: [251, 191, 36] },
        StartApp { name: "Control Panel".into(), badge: "CP".into(), target: "control.exe".into(), color: [96, 165, 250] },
        StartApp { name: "Paint".into(), badge: "PT".into(), target: "mspaint.exe".into(), color: [244, 114, 182] },
        StartApp { name: "Device Manager".into(), badge: "DM".into(), target: "devmgmt.msc".into(), color: [45, 212, 191] },
        StartApp { name: "PowerShell".into(), badge: "PS".into(), target: "powershell.exe".into(), color: [59, 130, 246] },
    ];

    // Scan Windows Start Menu folders for installed user apps (.lnk)
    let mut dirs = Vec::new();
    if let Some(pd) = std::env::var_os("ProgramData") {
        dirs.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }

    let mut seen: std::collections::HashSet<String> =
        apps.iter().map(|a| a.name.to_lowercase()).collect();

    for root in dirs {
        scan_lnk_dir(&root, 0, &mut seen, &mut apps);
    }

    apps
}

fn scan_lnk_dir(
    dir: &PathBuf,
    depth: usize,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<StartApp>,
) {
    if depth > 2 || out.len() >= 48 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= 48 {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            scan_lnk_dir(&path, depth + 1, seen, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                let lower = stem.to_lowercase();
                if !lower.contains("uninstall") && !lower.contains("readme") && seen.insert(lower) {
                    let (badge, color) = make_badge_and_color(stem);
                    out.push(StartApp {
                        name: stem.to_string(),
                        badge,
                        target: path.to_string_lossy().to_string(),
                        color,
                    });
                }
            }
        }
    }
}

/// Enumerate all visible, non-cloaked top-level application windows on Windows 11.
#[cfg(windows)]
pub fn enumerate_open_windows(exclude_hwnds: &[isize]) -> Vec<OpenWindow> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    struct Ctx<'a> {
        exclude: &'a [isize],
        fg: isize,
        out: Vec<OpenWindow>,
    }

    extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            let raw = hwnd.0 as isize;
            if ctx.exclude.contains(&raw) {
                return BOOL(1);
            }
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex & WS_EX_TOOLWINDOW.0) != 0 {
                return BOOL(1);
            }
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                return BOOL(1);
            }

            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return BOOL(1);
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut buf);
            if copied <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&buf[..copied as usize]);
            if title == "Program Manager" || title == "Windows Input Experience" {
                return BOOL(1);
            }
            let (badge, color) = make_badge_and_color(&title);
            ctx.out.push(OpenWindow {
                hwnd_raw: raw,
                title,
                badge,
                is_active: raw == ctx.fg,
                is_minimized: IsIconic(hwnd).as_bool(),
                color,
            });
            BOOL(1)
        }
    }

    unsafe {
        let fg = GetForegroundWindow().0 as isize;
        let mut ctx = Ctx {
            exclude: exclude_hwnds,
            fg,
            out: Vec::new(),
        };
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut Ctx as isize));
        ctx.out
    }
}

/// Focus/restore a window, or minimize it if it's already the active foreground window.
#[cfg(windows)]
pub fn toggle_or_focus_window(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, IsIconic, SetForegroundWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
    };

    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        if GetForegroundWindow() == hwnd && !IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        } else {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Power & system utility commands invoked from the Glass Start Menu.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

#[cfg(windows)]
pub fn run_power_action(action: PowerAction) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut cmd = match action {
        PowerAction::Lock => {
            let mut c = std::process::Command::new("rundll32.exe");
            c.args(["user32.dll,LockWorkStation"]);
            c
        }
        PowerAction::Sleep => {
            let mut c = std::process::Command::new("rundll32.exe");
            c.args(["powrprof.dll,SetSuspendState", "0,1,0"]);
            c
        }
        PowerAction::Restart => {
            let mut c = std::process::Command::new("shutdown.exe");
            c.args(["/r", "/t", "0"]);
            c
        }
        PowerAction::Shutdown => {
            let mut c = std::process::Command::new("shutdown.exe");
            c.args(["/s", "/t", "0"]);
            c
        }
    };
    let _ = cmd.creation_flags(CREATE_NO_WINDOW).spawn();
}

/// Toggle system audio mute via synthetic media key press.
#[cfg(windows)]
pub fn toggle_volume_mute() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_VOLUME_MUTE,
    };

    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_VOLUME_MUTE,
                ..Default::default()
            },
        },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_VOLUME_MUTE,
                dwFlags: KEYEVENTF_KEYUP,
                ..Default::default()
            },
        },
    };
    unsafe {
        SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Show desktop (minimize all open windows).
#[cfg(windows)]
pub fn show_desktop() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_D, VK_LWIN,
    };

    let mk = |vk, up| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                ..Default::default()
            },
        },
    };
    unsafe {
        SendInput(
            &[mk(VK_LWIN, false), mk(VK_D, false), mk(VK_D, true), mk(VK_LWIN, true)],
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

/// Read laptop battery percentage and charging state.
#[cfg(windows)]
pub fn query_power_status() -> PowerStatus {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut st = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut st).is_ok() {
            let has_battery = st.BatteryFlag != 128 && st.BatteryLifePercent <= 100;
            return PowerStatus {
                has_battery,
                percent: st.BatteryLifePercent.min(100),
                charging: st.ACLineStatus == 1,
            };
        }
    }
    PowerStatus::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_two_letter_badge_and_color() {
        let (b, _) = make_badge_and_color("Visual Studio Code");
        assert_eq!(b, "VS");
        let (b2, _) = make_badge_and_color("Firefox");
        assert_eq!(b2, "FI");
    }
}
