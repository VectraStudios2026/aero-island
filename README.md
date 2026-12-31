# AeroIsland — Blazing-Fast Dynamic Island & Glass Dock for Windows 11

Written in pure **Rust** using native **Win32**, **Direct2D**, **DirectWrite**, and **Windows Media SMTC** — zero Electron/WebView bloat, ~0% idle CPU, and a single standalone `.exe`.

## Highlights & Custom Animations

- **Spring-Physics Dynamic Island**: Sub-stepped damped harmonic oscillators (`Spring::snappy`, `Spring::bouncy`, `Spring::fluid`, `Spring::gentle`) power smooth width, height, corner-radius, and Y-offset morphing with organic overshoot between **Stealth**, **Collapsed**, **Peek**, and **Expanded** states.
- **Velocity-Stretched Tab Indicator**: The active tab highlight pill stretches elastically in proportion to its spring velocity as it glides across tabs.
- **Animated Specular Glass Shimmer**: Multi-layered frosted dark glass capsule with soft ambient shadow, top specular rim, hover accent glow, and a sweeping light shimmer on transitions.
- **Live 7-Bar Audio Waveform Visualizer**: Spring-smoothed harmonic equalizer synced to Windows 11 System Media Transport Controls (Spotify, YouTube, Edge, Apple Music, etc.) with Play/Pause, Next, and Previous controls.
- **Clipboard History**: Real-time `WM_CLIPBOARDUPDATE` listener with deduplication, pin-to-top, one-click recopy, and elastic confirmation toast.
- **Drag-and-Drop File Shelf**: Drop any files directly onto the Dynamic Island to stash them; click to open via Windows Shell.
- **Quick Reminders**: One-click `+5m`, `+15m`, `+30m`, `+1h` timers and natural relative time parser with Dynamic Island toast alerts.
- **Glass Dock + Safe Taskbar Replacement**: Off by default. Floating bottom frosted-glass dock with **macOS-style parabolic cursor magnification**, **elastic click-bounce launch animation**, and optional Windows taskbar hiding. Includes a panic hook and clean exit handler that **always restores the Windows taskbar** on exit.
- **Adaptive 120 FPS Pacing**: Renders at 120Hz (8ms) while springs or wave animations are active, and drops to low-power idle polling when settled.

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| Hover top pill / `Alt + Space` | Expand / Collapse Dynamic Island |
| `Ctrl + Alt + D` | Toggle bottom Glass Dock |
| Right-click Tray Icon or Dock | Quick menu (Dock, Replace Taskbar, OLED Stealth, Quit) |

## Building from Source

### On Windows 11 (MSVC)
```powershell
cargo build --release
.\target\release\aero-island.exe
```

### Cross-compiling from Linux (x64)
```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# Output: target/x86_64-pc-windows-gnu/release/aero-island.exe
```
