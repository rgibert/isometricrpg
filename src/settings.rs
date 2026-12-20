//! Player preferences, stored as `key=value` lines in the app's data folder.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub music: bool,
    pub sound: bool,
    /// Save the game automatically at checkpoints and once a minute.
    pub autosave: bool,
    /// Send crash and error reports to Sentry.
    pub crash_reports: bool,
    /// Send performance traces to Sentry.
    pub performance: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            music: true,
            sound: true,
            autosave: true,
            crash_reports: true,
            performance: true,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let on = matches!(value.trim(), "1" | "true" | "on");
            match key.trim() {
                "music" => s.music = on,
                "sound" => s.sound = on,
                "autosave" => s.autosave = on,
                "crash_reports" => s.crash_reports = on,
                "performance" => s.performance = on,
                _ => {}
            }
        }
        s
    }

    pub fn serialize(&self) -> String {
        format!(
            "music={}\nsound={}\nautosave={}\ncrash_reports={}\nperformance={}\n",
            self.music, self.sound, self.autosave, self.crash_reports, self.performance
        )
    }

    pub fn load() -> Settings {
        settings_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Settings::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = settings_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(err) = std::fs::write(&path, self.serialize()) {
            eprintln!("could not save settings to {}: {err}", path.display());
        }
    }
}

/// Where the game keeps its files.
pub fn data_dir() -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        // The app's private internal storage.
        return Some(PathBuf::from(concat!(
            "/data/data/",
            "ca.gibert.thornvale",
            "/files"
        )));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library/Application Support/Thornvale"));
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Thornvale"));
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".config")))
        .map(|c| c.join("thornvale"))
}

fn settings_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let s = Settings {
            music: false,
            sound: true,
            autosave: false,
            crash_reports: false,
            performance: true,
        };
        assert_eq!(Settings::parse(&s.serialize()), s);
    }

    #[test]
    fn missing_or_junk_lines_use_defaults() {
        let s = Settings::parse("music=false\ngarbage\nunknown=1\n");
        assert!(!s.music);
        assert!(s.sound && s.autosave && s.crash_reports && s.performance);
        assert_eq!(Settings::parse(""), Settings::default());
    }
}
