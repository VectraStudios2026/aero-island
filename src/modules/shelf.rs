use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShelfFile {
    pub path: PathBuf,
    pub name: String,
    pub ext: String,
}

#[derive(Debug, Default)]
pub struct FileShelf {
    pub files: Vec<ShelfFile>,
}

impl FileShelf {
    fn path() -> PathBuf {
        AppConfig::data_dir().join("shelf.json")
    }

    pub fn load() -> Self {
        let files: Vec<ShelfFile> = fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { files }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.files) {
            let _ = fs::write(Self::path(), json);
        }
    }

    pub fn add_path(&mut self, p: PathBuf) -> bool {
        if self.files.iter().any(|f| f.path == p) {
            return false;
        }
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("File")
            .to_string();
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("FILE")
            .to_uppercase();
        self.files.insert(0, ShelfFile { path: p, name, ext });
        if self.files.len() > 24 {
            self.files.truncate(24);
        }
        self.save();
        true
    }

    pub fn remove(&mut self, idx: usize) {
        if idx < self.files.len() {
            self.files.remove(idx);
            self.save();
        }
    }

    pub fn clear(&mut self) {
        self.files.clear();
        self.save();
    }
}

/// Open a file or folder using the Windows Shell (`ShellExecuteW`).
#[cfg(windows)]
pub fn open_path(path: &Path) {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = HSTRING::from(path.as_os_str());
    unsafe {
        ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL);
    }
}
