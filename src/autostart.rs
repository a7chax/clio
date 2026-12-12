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
    let exe = exe.display().to_string().replace('"', "\\\"");
    let contents = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=clio\n\
         Comment=Local clipboard history\n\
         Exec=\"{exe}\" daemon\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    );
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
