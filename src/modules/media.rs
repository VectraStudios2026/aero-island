use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Live media state synchronized with Windows 11 SMTC (GlobalSystemMediaTransportControls).
#[derive(Debug, Clone)]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub has_session: bool,
    pub lyric_line: String,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            title: "Nothing Playing".to_string(),
            artist: "Play audio in Spotify, YouTube, or Edge".to_string(),
            is_playing: false,
            has_session: false,
            lyric_line: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
}

/// Spawns a lightweight background thread that polls Windows SMTC every 600ms
/// so the 120 FPS UI thread never blocks on WinRT COM calls.
#[cfg(windows)]
pub fn spawn_media_watcher(
    state: Arc<Mutex<MediaState>>,
    cmd_rx: std::sync::mpsc::Receiver<MediaCommand>,
) {
    std::thread::spawn(move || {
        use windows::Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus,
        };
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()
            .and_then(|op| op.get().ok());

        loop {
            // Drain any pending playback commands immediately
            while let Ok(cmd) = cmd_rx.try_recv() {
                if let Some(ref mgr) = manager {
                    if let Ok(session) = mgr.GetCurrentSession() {
                        let _ = match cmd {
                            MediaCommand::PlayPause => session.TryTogglePlayPauseAsync().map(|o| o.get()),
                            MediaCommand::Next => session.TrySkipNextAsync().map(|o| o.get()),
                            MediaCommand::Previous => session.TrySkipPreviousAsync().map(|o| o.get()),
                        };
                    }
                }
            }

            // Poll current track metadata
            let mut next_state = MediaState::default();
            if let Some(ref mgr) = manager {
                if let Ok(session) = mgr.GetCurrentSession() {
                    next_state.has_session = true;
                    if let Ok(info) = session.GetPlaybackInfo() {
                        if let Ok(status) = info.PlaybackStatus() {
                            next_state.is_playing = status
                                == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
                        }
                    }
                    if let Ok(op) = session.TryGetMediaPropertiesAsync() {
                        if let Ok(props) = op.get() {
                            if let Ok(t) = props.Title() {
                                let s = t.to_string_lossy();
                                if !s.is_empty() {
                                    next_state.title = s;
                                }
                            }
                            if let Ok(a) = props.Artist() {
                                let s = a.to_string_lossy();
                                if !s.is_empty() {
                                    next_state.artist = s;
                                }
                            }
                        }
                    }
                }
            }

            if let Ok(mut guard) = state.lock() {
                *guard = next_state;
            }

            std::thread::sleep(Duration::from_millis(550));
        }
    });
}
