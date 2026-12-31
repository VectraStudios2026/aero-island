use crate::config::AppConfig;
use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reminder {
    pub id: u64,
    pub title: String,
    pub due: DateTime<Local>,
    pub done: bool,
    pub alerted: bool,
}

#[derive(Debug, Default)]
pub struct ReminderStore {
    pub items: Vec<Reminder>,
    next_id: u64,
}

impl ReminderStore {
    fn path() -> PathBuf {
        AppConfig::data_dir().join("reminders.json")
    }

    pub fn load() -> Self {
        let items: Vec<Reminder> = fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let next_id = items.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        Self { items, next_id }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.items) {
            let _ = fs::write(Self::path(), json);
        }
    }

    pub fn add_in_minutes(&mut self, title: impl Into<String>, minutes: i64) -> Reminder {
        let r = Reminder {
            id: self.next_id,
            title: title.into(),
            due: Local::now() + Duration::minutes(minutes.max(1)),
            done: false,
            alerted: false,
        };
        self.next_id += 1;
        self.items.push(r.clone());
        self.items.sort_by_key(|x| x.due);
        self.save();
        r
    }

    /// Parse natural quick reminders such as `"stretch in 15m"` or `"call mom in 2h"`.
    pub fn add_natural(&mut self, input: &str) -> Reminder {
        let trimmed = input.trim();
        let lower = trimmed.to_lowercase();
        if let Some(idx) = lower.rfind(" in ") {
            let title = trimmed[..idx].trim();
            let rest = lower[idx + 4..].trim();
            if let Some(mins) = parse_relative_minutes(rest) {
                return self.add_in_minutes(
                    if title.is_empty() { "Reminder" } else { title },
                    mins,
                );
            }
        }
        self.add_in_minutes(if trimmed.is_empty() { "Quick Reminder" } else { trimmed }, 15)
    }

    pub fn toggle_done(&mut self, idx: usize) {
        if let Some(r) = self.items.get_mut(idx) {
            r.done = !r.done;
            self.save();
        }
    }

    pub fn remove(&mut self, idx: usize) {
        if idx < self.items.len() {
            self.items.remove(idx);
            self.save();
        }
    }

    /// Check for any newly due reminders and return their titles for toast alerts.
    pub fn poll_due(&mut self) -> Vec<String> {
        let now = Local::now();
        let mut fired = Vec::new();
        for item in &mut self.items {
            if !item.done && !item.alerted && item.due <= now {
                item.alerted = true;
                fired.push(item.title.clone());
            }
        }
        if !fired.is_empty() {
            self.save();
        }
        fired
    }
}

fn parse_relative_minutes(s: &str) -> Option<i64> {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    let num: i64 = digits.parse().ok()?;
    let unit = s[digits.len()..].trim();
    if unit.starts_with('h') {
        Some(num * 60)
    } else if unit.starts_with('m') || unit.is_empty() {
        Some(num)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_natural_relative_time() {
        let mut store = ReminderStore::default();
        let r = store.add_natural("Take a break in 30m");
        assert_eq!(r.title, "Take a break");
        let delta = (r.due - Local::now()).num_minutes();
        assert!((29..=30).contains(&delta));
    }
}
