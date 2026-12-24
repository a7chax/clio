use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub max_items: usize,
    pub max_text_bytes: usize,
    pub max_image_bytes: usize,
    pub max_total_bytes: u64,
    pub retention_days: u64,
    /// Opens the menu from any app, on macOS only. Empty turns it off.
    #[serde(skip_serializing)]
    pub hotkey: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_items: 500,
            max_text_bytes: 1024 * 1024,
            max_image_bytes: 32 * 1024 * 1024,
            max_total_bytes: 256 * 1024 * 1024,
            retention_days: 7,
            hotkey: "shift+cmd+v".into(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> (Self, Vec<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Config>(&text) {
                Ok(cfg) => (cfg.sanitized(), Vec::new()),
                Err(err) => (
                    Config::default(),
                    vec![format!("config parse failed, using defaults: {err}")],
                ),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                (Config::default(), Vec::new())
            }
            Err(err) => (
                Config::default(),
                vec![format!("config read failed, using defaults: {err}")],
            ),
        }
    }

    pub fn sanitized(mut self) -> Self {
        if self.max_items == 0 {
            self.max_items = 500;
        }
        if self.max_text_bytes == 0 {
            self.max_text_bytes = 1024 * 1024;
        }
        if self.max_image_bytes == 0 {
            self.max_image_bytes = 32 * 1024 * 1024;
        }
        self
    }

    pub fn write_default(&self, path: &Path) -> std::io::Result<()> {
        if path.exists() {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    /// Adds the shortcut to a settings file that does not have it yet, so there is something to
    /// edit. Leaves a file that cannot be parsed alone.
    pub fn add_hotkey(path: &Path) -> std::io::Result<()> {
        let mut text = std::fs::read_to_string(path)?;
        let Ok(settings) = text.parse::<toml::Table>() else {
            return Ok(());
        };
        // Anything added after a [section] would belong to it.
        if settings.contains_key("hotkey") || settings.values().any(toml::Value::is_table) {
            return Ok(());
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!(
            "\n# Opens clio from any app. Combine cmd, shift, opt and ctrl with a letter, a digit,\n\
             # space or f1 to f12. Use \"\" to turn it off. Takes effect when you save.\n\
             # In the menu, opt+delete deletes the selected item and opt+p pins or unpins it.\n\
             hotkey = \"{}\"\n",
            Config::default().hotkey
        ));
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_bounded() {
        let cfg = Config::default();
        assert!(cfg.max_items > 0);
        assert!(cfg.max_text_bytes > 0);
        assert!(cfg.retention_days > 0);
    }

    #[test]
    fn invalid_values_are_repaired() {
        let cfg = Config {
            max_items: 0,
            max_text_bytes: 0,
            max_image_bytes: 0,
            ..Config::default()
        }
        .sanitized();
        assert_eq!(cfg.max_items, 500);
        assert_eq!(cfg.max_text_bytes, 1024 * 1024);
    }

    #[test]
    fn the_shortcut_is_added_once_and_keeps_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "max_items = 20 # mine").unwrap();
        Config::add_hotkey(&path).unwrap();
        let (cfg, warnings) = Config::load(&path);
        assert!(warnings.is_empty());
        assert_eq!((cfg.max_items, cfg.hotkey.as_str()), (20, "shift+cmd+v"));

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("max_items = 20 # mine\n"));
        std::fs::write(&path, text.replace("shift+cmd+v", "")).unwrap();
        Config::add_hotkey(&path).unwrap();
        assert_eq!(Config::load(&path).0.hotkey, "");

        for untouched in ["max_items = ", "[section]\nkey = 1\n"] {
            std::fs::write(&path, untouched).unwrap();
            Config::add_hotkey(&path).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), untouched);
        }
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let (cfg, warnings) = Config::load(Path::new("/nonexistent/clio.toml"));
        assert!(warnings.is_empty());
        assert_eq!(cfg.max_items, 500);
    }
}
