//! App preferences, saved as JSON in Application Support.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Run `container system stop` when the app quits.
    pub stop_services_on_quit: bool,
    /// Start again the containers that were running when services were
    /// stopped on quit.
    pub restart_containers: bool,
    /// Ask before deleting, pruning, killing or stopping services.
    pub confirm_destructive: bool,
    /// How often lists refresh on their own, in seconds. 0 turns it off.
    pub refresh_seconds: u64,
    /// Add `--debug` to every command.
    pub debug: bool,
    /// The `container` binary; empty means the one on `PATH`.
    pub program: String,
    /// Look for new releases of the container tool.
    pub check_for_updates: bool,
    /// Light, dark, or follow the system.
    pub appearance: Appearance,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            stop_services_on_quit: true,
            restart_containers: true,
            confirm_destructive: true,
            refresh_seconds: 5,
            debug: false,
            program: String::new(),
            check_for_updates: true,
            appearance: Appearance::System,
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        Some(support_dir()?.join("settings.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if Self::is_mock() {
            return;
        }
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    /// Saves nothing when running against the mock CLI, so development
    /// never touches real preferences.
    fn is_mock() -> bool {
        std::env::var_os("CONTAINERIZE_CLI").is_some()
    }

    /// The binary to run: `CONTAINERIZE_CLI` if set (for development
    /// against `tools/mock-cli`), else the setting, else `container`.
    pub fn program(&self) -> String {
        if let Ok(path) = std::env::var("CONTAINERIZE_CLI")
            && !path.is_empty()
        {
            return path;
        }
        if self.program.trim().is_empty() {
            "container".to_owned()
        } else {
            self.program.trim().to_owned()
        }
    }
}

fn support_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Containerize"))
}

/// What the app remembers between launches that isn't a preference.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Containers that were running when the services were stopped on quit.
    pub running_at_quit: Vec<String>,
}

impl Session {
    fn path() -> Option<PathBuf> {
        if std::env::var_os("CONTAINERIZE_CLI").is_some() {
            return None;
        }
        Some(support_dir()?.join("session.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
