use std::path::Path;

pub fn is_enabled(path: &Path) -> bool {
    path.exists()
}

pub fn set_enabled(path: &Path, exe: &Path, enabled: bool) -> std::io::Result<()> {
    if std::env::var_os("FLATPAK_ID").is_some() {
        return Err(std::io::Error::other(
            "autostart is managed by the desktop inside Flatpak; add \"flatpak run io.github.a7chax.clio\" to Startup Applications",
        ));
    }
    if !enabled {
        match std::fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // The CLI may be a symlink to the binary inside Clio.app; the login item needs the real one.
    #[cfg(target_os = "macos")]
    let exe = &exe.canonicalize()?;
    let contents = entry(&exe.display().to_string());
    std::fs::write(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o644);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn entry(exe: &str) -> String {
    let exe = exe.replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=clio\n\
         Comment=Local clipboard history\n\
         Exec=\"{exe}\" daemon\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

#[cfg(target_os = "macos")]
fn entry(exe: &str) -> String {
    let exe = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let memory_setting = crate::macos::MEMORY_SETTING;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>io.github.a7chax.clio</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
        <string>daemon</string>
    </array>
    <key>EnvironmentVariables</key>
    <dict>
        <key>{memory_setting}</key>
        <string>1</string>
    </dict>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
</dict>
</plist>
"#
    )
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn login_item_is_a_valid_plist_and_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("a & <b>");
        std::fs::write(&exe, "").unwrap();
        let plist = dir.path().join("agents/clio.plist");

        set_enabled(&plist, &exe, true).unwrap();
        assert!(is_enabled(&plist));
        let value = |key: &str| {
            let output = std::process::Command::new("plutil")
                .args(["-extract", key, "raw"])
                .arg(&plist)
                .output()
                .unwrap();
            String::from_utf8(output.stdout).unwrap().trim().to_string()
        };
        assert_eq!(
            value("ProgramArguments.0"),
            exe.canonicalize().unwrap().to_str().unwrap()
        );
        assert_eq!(value("EnvironmentVariables.MallocSpaceEfficient"), "1");

        set_enabled(&plist, &exe, false).unwrap();
        set_enabled(&plist, &exe, false).unwrap();
        assert!(!is_enabled(&plist));
    }
}
