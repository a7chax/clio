use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub db_file: PathBuf,
    pub blobs_dir: PathBuf,
    pub thumbs_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub socket: PathBuf,
    pub log_file: PathBuf,
    pub autostart_file: PathBuf,
}

fn env_path(key: &str) -> Option<PathBuf> {
    // A Mac login item does not see variables set in the shell, so honoring them would give the
    // app and the command line different histories.
    if cfg!(target_os = "macos") {
        return None;
    }
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl Paths {
    pub fn resolve() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let config_dir = env_path("XDG_CONFIG_HOME")
            .unwrap_or_else(|| home.join(".config"))
            .join("clio");
        let data_dir = env_path("XDG_DATA_HOME")
            .unwrap_or_else(|| home.join(".local/share"))
            .join("clio");
        let state_dir = env_path("XDG_STATE_HOME")
            .unwrap_or_else(|| home.join(".local/state"))
            .join("clio");
        let runtime_dir = env_path("XDG_RUNTIME_DIR")
            .map(|p| p.join("clio"))
            .unwrap_or_else(|| {
                if cfg!(target_os = "macos") {
                    // macOS purges its temp directory, which would orphan a running process.
                    state_dir.join("run")
                } else {
                    std::env::temp_dir().join("clio-runtime")
                }
            });
        let autostart_file = if cfg!(target_os = "macos") {
            home.join("Library/LaunchAgents/io.github.a7chax.clio.plist")
        } else {
            env_path("XDG_CONFIG_HOME")
                .unwrap_or_else(|| home.join(".config"))
                .join("autostart/clio.desktop")
        };

        Self {
            config_file: config_dir.join("config.toml"),
            db_file: data_dir.join("history.db"),
            blobs_dir: data_dir.join("blobs"),
            thumbs_dir: data_dir.join("thumbs"),
            socket: runtime_dir.join("sock"),
            log_file: state_dir.join("clio.log"),
            autostart_file,
            config_dir,
            data_dir,
            runtime_dir,
        }
    }

    pub fn for_root(root: &Path) -> Self {
        let data_dir = root.join("data");
        Self {
            config_dir: root.join("config"),
            config_file: root.join("config").join("config.toml"),
            db_file: data_dir.join("history.db"),
            blobs_dir: data_dir.join("blobs"),
            thumbs_dir: data_dir.join("thumbs"),
            runtime_dir: root.join("run"),
            socket: root.join("run").join("sock"),
            log_file: root.join("state").join("clio.log"),
            autostart_file: root.join("config").join("autostart").join("clio.desktop"),
            data_dir,
        }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [
            &self.config_dir,
            &self.data_dir,
            &self.blobs_dir,
            &self.thumbs_dir,
            &self.runtime_dir,
            self.log_file.parent().unwrap_or(&self.runtime_dir),
            self.autostart_file.parent().unwrap_or(&self.config_dir),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for dir in [&self.data_dir, &self.config_dir, &self.runtime_dir] {
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        Ok(())
    }
}
