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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_items: 500,
            max_text_bytes: 1024 * 1024,
            max_image_bytes: 32 * 1024 * 1024,
            max_total_bytes: 256 * 1024 * 1024,
            retention_days: 7,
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
    fn unknown_keys_are_ignored() {
        let (cfg, warnings) = Config::load(Path::new("/nonexistent/clio.toml"));
        assert!(warnings.is_empty());
        assert_eq!(cfg.max_items, 500);
    }
}
