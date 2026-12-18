use super::*;
pub fn autostart(enable: bool) -> Result<(), String> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("autostart");
    let file = dir.join("io.foxmusic.desktop");
    if !enable {
        if file.is_file() {
            fs::remove_file(file).map_err(|e| e.to_string())?
        }
        return Ok(());
    }
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = desktop_exec(&path)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(
        file,
        format!(
            "[Desktop Entry]\nType=Application\nName=FoxMusic\nExec=\"{exe}\"\nTerminal=false\n"
        ),
    )
    .map_err(|e| e.to_string())
}
fn desktop_exec(path: &Path) -> Result<String, String> {
    let exe = path.to_str().ok_or("Недопустимый путь приложения")?;
    if exe.contains(['\n', '\r', '"', '`', '$']) {
        return Err("Недопустимое имя файла".into());
    }
    let exe = exe.replace('\\', "\\\\\\\\").replace('%', "%%");
    Ok(exe)
}

// The file name must match the Wayland app_id, even when launched from Dolphin.
pub fn register(data_home: &Path, icon: &Path, path: &Path) -> Result<(), String> {
    let apps = data_home.join("applications");
    let file = apps.join("io.foxmusic.FoxMusic.desktop");
    let exe = desktop_exec(path)?;
    let icon = icon.to_str().ok_or("Недопустимый путь значка")?;
    if icon.contains(['\n', '\r']) {
        return Err("Недопустимое имя файла".into());
    }
    let icon = icon.replace('\\', "\\\\");
    let entry = format!(
        "[Desktop Entry]
Type=Application
Name=FoxMusic
Comment=Музыкальный плеер для Spotify
Exec=\"{exe}\"
Icon={icon}
Terminal=false
StartupWMClass=io.foxmusic.FoxMusic
Categories=AudioVideo;Audio;Music;Player;
X-FoxMusic-Managed=true
"
    );
    if let Ok(existing) = fs::read_to_string(&file) {
        if existing == entry || !existing.lines().any(|l| l == "X-FoxMusic-Managed=true") {
            return Ok(());
        }
    }
    fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let temp = apps.join(format!(".foxmusic-{}.tmp", std::process::id()));
    fs::write(&temp, entry)
        .and_then(|_| fs::rename(temp, file))
        .map_err(|e| e.to_string())
}

pub fn lock(dir: &Path) {
    let file = fs::File::create(dir.join("instance.lock")).expect("Не удалось открыть блокировку");
    if file.try_lock().is_err() {
        extern "C" {
            fn present_existing();
        }
        unsafe { present_existing() };
        std::process::exit(0)
    }
    std::mem::forget(file);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_shortcut_matches_window_and_respects_user_changes() {
        let dir = std::env::temp_dir().join(format!("foxmusic-menu-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let icon = dir.join("foxmusic.png");
        let binary = dir.join("Music Players/foxmusic");
        register(&dir, &icon, &binary).unwrap();
        let entry = dir.join("applications/io.foxmusic.FoxMusic.desktop");
        let body = fs::read_to_string(&entry).unwrap();
        assert!(body.contains(&format!("Exec=\"{}\"", binary.display())));
        assert!(body.contains("Terminal=false"));
        assert!(body.contains("StartupWMClass=io.foxmusic.FoxMusic"));
        assert!(body.contains(&format!("Icon={}", icon.display())));
        fs::write(&entry, "user-defined").unwrap();
        register(&dir, &icon, &binary).unwrap();
        assert_eq!(fs::read_to_string(&entry).unwrap(), "user-defined");
        fs::remove_dir_all(dir).unwrap();
    }
}
