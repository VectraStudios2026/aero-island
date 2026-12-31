use crate::config::AppConfig;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const MAX_ITEMS: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipEntry {
    pub text: String,
    pub pinned: bool,
    pub timestamp: DateTime<Local>,
}

#[derive(Debug, Default)]
pub struct ClipboardHistory {
    pub items: Vec<ClipEntry>,
}

impl ClipboardHistory {
    fn path() -> PathBuf {
        AppConfig::data_dir().join("clipboard.json")
    }

    pub fn load() -> Self {
        let items = fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { items }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.items) {
            let _ = fs::write(Self::path(), json);
        }
    }

    /// Push a new clipboard string, deduplicating and keeping pinned items at the top.
    pub fn push(&mut self, text: String) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        // Ignore if already at top of unpinned or pinned
        if let Some(first) = self.items.first() {
            if first.text == text {
                return false;
            }
        }
        let was_pinned = self
            .items
            .iter()
            .find(|e| e.text == text)
            .map(|e| e.pinned)
            .unwrap_or(false);
        self.items.retain(|e| e.text != text);
        self.items.insert(
            0,
            ClipEntry {
                text,
                pinned: was_pinned,
                timestamp: Local::now(),
            },
        );
        self.sort_pinned();
        if self.items.len() > MAX_ITEMS {
            self.items.truncate(MAX_ITEMS);
        }
        self.save();
        true
    }

    pub fn toggle_pin(&mut self, idx: usize) {
        if let Some(item) = self.items.get_mut(idx) {
            item.pinned = !item.pinned;
            self.sort_pinned();
            self.save();
        }
    }

    pub fn clear_unpinned(&mut self) {
        self.items.retain(|e| e.pinned);
        self.save();
    }

    fn sort_pinned(&mut self) {
        self.items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.timestamp.cmp(&a.timestamp))
        });
    }
}

/// Read UTF-16 text from the Windows clipboard.
#[cfg(windows)]
pub fn read_system_clipboard() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return None;
        }
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let ptr = GlobalLock(hglobal) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 65_536 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Write UTF-16 text to the Windows clipboard.
#[cfg(windows)]
pub fn write_system_clipboard(text: &str) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_and_keeps_pinned_first() {
        let mut hist = ClipboardHistory::default();
        hist.push("alpha".into());
        hist.push("beta".into());
        hist.toggle_pin(1); // pin alpha
        hist.push("gamma".into());
        assert_eq!(hist.items[0].text, "alpha");
        assert!(hist.items[0].pinned);
        assert_eq!(hist.items[1].text, "gamma");
    }
}
