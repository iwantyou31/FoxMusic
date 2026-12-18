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
    let exe = path.to_str().ok_or("Недопустимый путь приложения")?;
    if exe.contains(['\n', '\r', '"', '`', '$']) {
        return Err("Недопустимое имя файла".into());
    }
    let exe = exe.replace('\\', "\\\\\\\\").replace('%', "%%");
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(
        file,
        format!(
            "[Desktop Entry]\nType=Application\nName=FoxMusic\nExec=\"{exe}\"\nTerminal=false\n"
        ),
    )
    .map_err(|e| e.to_string())
}
pub fn lock(dir: &Path) {
    let file = fs::File::create(dir.join("instance.lock")).expect("Не удалось открыть блокировку");
    if file.try_lock().is_err() {
        eprintln!("FoxMusic уже запущен");
        std::process::exit(0)
    }
    std::mem::forget(file);
}
