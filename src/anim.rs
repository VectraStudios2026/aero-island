use std::f32::consts::PI;

/// A physically-based damped harmonic oscillator (spring) for fluid UI motion.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub epsilon: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
            epsilon: 0.01,
        }
    }

    /// Snappy spring with subtle Apple-like overshoot for Dynamic Island morphing.
    pub fn snappy(initial: f32) -> Self {
        Self::new(initial, 420.0, 27.0)
    }

    /// Bouncy spring for click impulses, toast popups, and elastic highlights.
    pub fn bouncy(initial: f32) -> Self {
        Self::new(initial, 340.0, 17.5)
    }

    /// Fluid critically-damped-ish spring for tab pill sliding and dock magnification.
    pub fn fluid(initial: f32) -> Self {
        Self::new(initial, 260.0, 25.0)
    }

    /// Gentle spring for ambient glow and alpha fades.
    pub fn gentle(initial: f32) -> Self {
        Self::new(initial, 140.0, 21.0)
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Inject an instantaneous velocity impulse (e.g., for dock icon launch bounce).
    pub fn impulse(&mut self, vel: f32) {
        self.velocity += vel;
    }

    /// Advance the spring by `dt` seconds using sub-stepped semi-implicit Euler integration
    /// so it remains unconditionally stable even after frame spikes.
    pub fn step(&mut self, dt: f32) -> bool {
        let clamped_dt = dt.clamp(0.0, 0.05);
        let substeps = 4;
        let h = clamped_dt / substeps as f32;

        for _ in 0..substeps {
            let displacement = self.value - self.target;
            let accel = -self.stiffness * displacement - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < self.epsilon && self.velocity.abs() < self.epsilon * 5.0
    }
}

/// Visual state of the Dynamic Island pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandMode {
    /// Thin OLED-friendly line at top edge.
    Stealth,
    /// Compact resting pill showing time + subtle status/waveform.
    Collapsed,
    /// Medium pill triggered by a toast/alert or active hover preview.
    Peek,
    /// Full interactive tabbed dashboard.
    Expanded,
}

/// Active tab inside the expanded Dynamic Island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandTab {
    Music = 0,
    Clipboard = 1,
    Shelf = 2,
    Reminders = 3,
    Settings = 4,
}

impl IslandTab {
    pub const ALL: [IslandTab; 5] = [
        IslandTab::Music,
        IslandTab::Clipboard,
        IslandTab::Shelf,
        IslandTab::Reminders,
        IslandTab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IslandTab::Music => "Music",
            IslandTab::Clipboard => "Clipboard",
            IslandTab::Shelf => "Shelf",
            IslandTab::Reminders => "Reminders",
            IslandTab::Settings => "Settings",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Coordinates all Dynamic Island morphing, shimmer, glow, and tab-pill springs.
#[derive(Debug, Clone)]
pub struct IslandAnimator {
    pub mode: IslandMode,
    pub width: Spring,
    pub height: Spring,
    pub radius: Spring,
    pub y_offset: Spring,
    pub content_alpha: Spring,
    pub hover_glow: Spring,
    pub tab_pill_x: Spring,
    pub shimmer_phase: f32,
    pub shimmer_active: bool,
    pub pulse_time: f32,
    pub waveform: WaveformAnimator,
    pub toast: ToastAnimator,
}

impl IslandAnimator {
    pub fn new() -> Self {
        Self {
            mode: IslandMode::Collapsed,
            width: Spring::snappy(210.0),
            height: Spring::snappy(36.0),
            radius: Spring::snappy(18.0),
            y_offset: Spring::snappy(10.0),
            content_alpha: Spring::gentle(0.0),
            hover_glow: Spring::gentle(0.0),
            tab_pill_x: Spring::fluid(0.0),
            shimmer_phase: 0.0,
            shimmer_active: false,
            pulse_time: 0.0,
            waveform: WaveformAnimator::new(7),
            toast: ToastAnimator::new(),
        }
    }

    pub fn set_mode(&mut self, mode: IslandMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        match mode {
            IslandMode::Stealth => {
                self.width.set_target(120.0);
                self.height.set_target(6.0);
                self.radius.set_target(3.0);
                self.y_offset.set_target(2.0);
                self.content_alpha.set_target(0.0);
            }
            IslandMode::Collapsed => {
                self.width.set_target(214.0);
                self.height.set_target(36.0);
                self.radius.set_target(18.0);
                self.y_offset.set_target(10.0);
                self.content_alpha.set_target(0.0);
            }
            IslandMode::Peek => {
                self.width.set_target(340.0);
                self.height.set_target(54.0);
                self.radius.set_target(26.0);
                self.y_offset.set_target(10.0);
                self.content_alpha.set_target(0.0);
                self.trigger_shimmer();
            }
            IslandMode::Expanded => {
                self.width.set_target(520.0);
                self.height.set_target(268.0);
                self.radius.set_target(28.0);
                self.y_offset.set_target(12.0);
                self.content_alpha.set_target(1.0);
                self.trigger_shimmer();
            }
        }
    }

    pub fn set_tab(&mut self, tab: IslandTab) {
        self.tab_pill_x.set_target(tab.index() as f32);
    }

    pub fn apply_style(&mut self, stiffness: f32, damping: f32) {
        for s in [
            &mut self.width,
            &mut self.height,
            &mut self.radius,
            &mut self.y_offset,
        ] {
            s.stiffness = stiffness;
            s.damping = damping;
        }
    }

    pub fn trigger_shimmer(&mut self) {
        self.shimmer_phase = 0.0;
        self.shimmer_active = true;
    }

    pub fn show_toast(&mut self, message: impl Into<String>, duration_sec: f32) {
        self.toast.show(message.into(), duration_sec);
        if self.mode == IslandMode::Collapsed || self.mode == IslandMode::Stealth {
            self.set_mode(IslandMode::Peek);
        }
        self.trigger_shimmer();
    }

    /// Returns `true` if any animation is still active and needs high-refresh (120Hz) redraws.
    pub fn update(&mut self, dt: f32, is_playing_music: bool, is_hovered: bool) -> bool {
        self.pulse_time += dt;
        self.hover_glow.set_target(if is_hovered { 1.0 } else { 0.0 });

        let mut active = false;
        active |= self.width.step(dt);
        active |= self.height.step(dt);
        active |= self.radius.step(dt);
        active |= self.y_offset.step(dt);
        active |= self.content_alpha.step(dt);
        active |= self.hover_glow.step(dt);
        active |= self.tab_pill_x.step(dt);

        if self.shimmer_active {
            self.shimmer_phase += dt * 1.45;
            if self.shimmer_phase >= 1.25 {
                self.shimmer_active = false;
                self.shimmer_phase = 0.0;
            } else {
                active = true;
            }
        }

        active |= self.waveform.update(dt, is_playing_music);

        let toast_was_visible = self.toast.is_visible();
        active |= self.toast.update(dt);
        if toast_was_visible && !self.toast.is_visible() && self.mode == IslandMode::Peek {
            self.set_mode(IslandMode::Collapsed);
            active = true;
        }

        active
    }

    /// Elastic horizontal stretch factor for the sliding tab pill based on velocity.
    pub fn tab_pill_stretch(&self) -> f32 {
        1.0 + (self.tab_pill_x.velocity.abs() * 0.035).min(0.28)
    }
}

/// Multi-bar spring-smoothed audio waveform visualizer.
#[derive(Debug, Clone)]
pub struct WaveformAnimator {
    pub bars: Vec<Spring>,
    phase: f32,
}

impl WaveformAnimator {
    pub fn new(count: usize) -> Self {
        let bars = (0..count).map(|_| Spring::new(0.18, 280.0, 18.0)).collect();
        Self { bars, phase: 0.0 }
    }

    pub fn update(&mut self, dt: f32, playing: bool) -> bool {
        let mut active = false;
        if playing {
            self.phase += dt * 6.5;
            let n = self.bars.len() as f32;
            for (i, bar) in self.bars.iter_mut().enumerate() {
                let f = i as f32 / n;
                let wave = (self.phase + f * PI * 2.3).sin() * 0.35
                    + (self.phase * 1.7 - f * PI * 3.7).cos() * 0.25
                    + 0.55;
                bar.set_target(wave.clamp(0.18, 1.0));
                bar.step(dt);
            }
            active = true;
        } else {
            for bar in &mut self.bars {
                bar.set_target(0.18);
                active |= bar.step(dt);
            }
        }
        active
    }
}

/// Elastic toast alert animation with smooth fade & progress ring.
#[derive(Debug, Clone)]
pub struct ToastAnimator {
    pub message: String,
    pub scale: Spring,
    pub remaining: f32,
    pub total: f32,
}

impl ToastAnimator {
    pub fn new() -> Self {
        Self {
            message: String::new(),
            scale: Spring::bouncy(0.0),
            remaining: 0.0,
            total: 1.0,
        }
    }

    pub fn show(&mut self, msg: String, duration: f32) {
        self.message = msg;
        self.total = duration.max(0.5);
        self.remaining = self.total;
        self.scale.set_target(1.0);
        self.scale.impulse(3.2);
    }

    pub fn is_visible(&self) -> bool {
        self.remaining > 0.0 || self.scale.value > 0.04
    }

    pub fn progress(&self) -> f32 {
        (self.remaining / self.total).clamp(0.0, 1.0)
    }

    pub fn update(&mut self, dt: f32) -> bool {
        if self.remaining > 0.0 {
            self.remaining = (self.remaining - dt).max(0.0);
            if self.remaining <= 0.0 {
                self.scale.set_target(0.0);
            }
        }
        let moving = self.scale.step(dt);
        moving || self.remaining > 0.0
    }
}

/// Per-item spring animator for the bottom Glass Dock (macOS-style magnification + launch bounce).
#[derive(Debug, Clone)]
pub struct DockItemAnimator {
    pub scale: Spring,
    pub lift_y: Spring,
    pub bounce_y: Spring,
}

impl DockItemAnimator {
    pub fn new() -> Self {
        Self {
            scale: Spring::fluid(1.0),
            lift_y: Spring::fluid(0.0),
            bounce_y: Spring::bouncy(0.0),
        }
    }

    /// Parabolic magnification wave based on horizontal pixel distance from cursor.
    pub fn update_proximity(&mut self, cursor_dist_px: Option<f32>, dt: f32) -> bool {
        let influence_radius = 115.0;
        let (target_scale, target_lift) = match cursor_dist_px {
            Some(d) if d < influence_radius => {
                let t = 1.0 - (d / influence_radius);
                let curve = (t * PI * 0.5).sin().powi(2);
                (1.0 + curve * 0.48, -curve * 14.0)
            }
            _ => (1.0, 0.0),
        };

        self.scale.set_target(target_scale);
        self.lift_y.set_target(target_lift);
        self.bounce_y.set_target(0.0);

        let mut active = false;
        active |= self.scale.step(dt);
        active |= self.lift_y.step(dt);
        active |= self.bounce_y.step(dt);
        active
    }

    /// Trigger an elastic upward bounce when launching an app.
    pub fn trigger_bounce(&mut self) {
        self.bounce_y.impulse(-260.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring::snappy(0.0);
        s.set_target(100.0);
        for _ in 0..240 {
            s.step(1.0 / 120.0);
        }
        assert!((s.value - 100.0).abs() < 0.05);
        assert!(s.is_settled());
    }

    #[test]
    fn island_morph_transitions_smoothly() {
        let mut anim = IslandAnimator::new();
        anim.set_mode(IslandMode::Expanded);
        let mut max_w = 0.0f32;
        for _ in 0..180 {
            anim.update(1.0 / 120.0, true, true);
            max_w = max_w.max(anim.width.value);
        }
        // Snappy spring should slightly overshoot 520.0 before settling
        assert!(max_w > 520.0);
        assert!((anim.width.value - 520.0).abs() < 1.0);
    }

    #[test]
    fn dock_magnification_peaks_under_cursor() {
        let mut item = DockItemAnimator::new();
        for _ in 0..120 {
            item.update_proximity(Some(0.0), 1.0 / 120.0);
        }
        assert!(item.scale.value > 1.45);
        assert!(item.lift_y.value < -12.0);
    }
}
