mod audio;
mod discord;
mod eq;
mod session;
mod startup;
mod store;
mod streams;
use serde_json::{json, Value as V};
use std::{
    ffi::{c_char, CStr, CString},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Sender},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
extern "C" {
    fn snapshot() -> *mut c_char;
    fn control(action: *const c_char, text: *const c_char, value: f64) -> *mut c_char;
    fn forget_interface();
    fn request_pin(desired: i32) -> i32;
    fn mini_position(entering: i32);
    fn background_spotify(pid: u32, close_to_tray: i32) -> i32;
    fn show_spotify(pid: u32) -> i32;
    fn g_free(p: *mut c_char);
}
unsafe fn take(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let value = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    g_free(ptr);
    value
}
fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}
fn strval(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn flag(v: &V) -> bool {
    v.as_bool().unwrap_or(false)
}
fn num(v: &V) -> i64 {
    v.as_i64().unwrap_or(0)
}
static TX: OnceLock<Sender<V>> = OnceLock::new();
pub fn dispatch(msg: &str) {
    let v = serde_json::from_str(msg).unwrap_or_else(|_| json!({"cmd":msg}));
    // Wayland must receive the move request while the pointer grab is still live.
    if v["cmd"] == "mini-drag" {
        window("mini-drag");
        return;
    }
    if let Some(tx) = TX.get() {
        let _ = tx.send(v);
    }
}
#[no_mangle]
pub unsafe extern "C" fn fox_dispatch(p: *const c_char) {
    dispatch(&CStr::from_ptr(p).to_string_lossy());
}
fn running() -> bool {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name().to_string_lossy().parse::<u32>().is_ok()
                && fs::read_link(e.path().join("exe"))
                    .is_ok_and(|p| p == Path::new("/opt/spotify/spotify"))
        })
}
// A sign-in window can appear before Spotify publishes its MPRIS service.
static BACKGROUND_PID: AtomicU32 = AtomicU32::new(0);
fn launch(background: bool) -> Result<Option<startup::Pending>, String> {
    if !running() {
        let mut command = Command::new("/opt/spotify/spotify");
        if background {
            command
                .env_remove("XDG_ACTIVATION_TOKEN")
                .env_remove("DESKTOP_STARTUP_ID");
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("Не удалось запустить Spotify · {e}"))?;
        let pid = child.id();
        if background {
            BACKGROUND_PID.store(pid, Ordering::Relaxed);
        }
        thread::spawn(move || {
            let _ = child.wait();
            if background {
                let _ =
                    BACKGROUND_PID.compare_exchange(pid, 0, Ordering::Relaxed, Ordering::Relaxed);
                dispatch("refresh");
            }
        });
        return Ok(background.then(|| startup::Pending::new(pid)));
    }
    Ok(None)
}
fn spotify_uri(input: &str) -> Option<String> {
    let s = input.trim().split(['?', '#']).next()?.trim_end_matches('/');
    let (kind, id) = if let Some(part) = s.strip_prefix("spotify:") {
        part.split_once(':')?
    } else {
        let path = s.strip_prefix("https://open.spotify.com/")?;
        let path = if path.starts_with("intl-") {
            path.split_once('/')?.1
        } else {
            path
        };
        path.split_once('/')?
    };
    (matches!(
        kind,
        "track" | "album" | "playlist" | "artist" | "episode" | "show"
    ) && id.len() == 22
        && id.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then(|| format!("spotify:{kind}:{id}"))
}
fn query(s: &str) -> String {
    let escaped: String = s
        .trim()
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("spotify:search:{escaped}")
}
fn allowed(p: &V, key: &str) -> bool {
    if !flag(&p[key]) {
        return false;
    }
    if matches!(key, "Quit" | "Raise") {
        return true;
    }
    if !flag(&p["CanControl"]) {
        return false;
    }
    let playing = p["PlaybackStatus"] == "Playing";
    match key {
        "Next" => flag(&p["CanGoNext"]),
        "Previous" => flag(&p["CanGoPrevious"]),
        "Play" | "Pause" | "PlayPause" => flag(&p[if playing { "CanPause" } else { "CanPlay" }]),
        "SetPosition" | "Seek" => flag(&p["CanSeek"]),
        _ => true,
    }
}
// Isolate AT-SPI from GTK and the MPRIS worker. Only invoked by an explicit click.
fn smart_shuffle() {
    use std::{
        process::Stdio,
        sync::atomic::{AtomicBool, Ordering},
    };
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    thread::spawn(|| {
        let result = Command::new("/usr/bin/python3")
            .args(["-I", "-B", "-c", include_str!("smart_shuffle.py")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let state = match result.ok().and_then(|status| status.code()) {
            Some(21) => "requested",
            Some(20) => "already",
            _ => "manual",
        };
        BUSY.store(false, Ordering::Release);
        send("smartShuffle", json!(state));
    });
}
fn action(p: &V, v: &V) -> Result<(), String> {
    let cmd = strval(&v["cmd"]);
    let mut arg = String::new();
    let mut n = v["value"].as_f64().unwrap_or_default();
    let action = match cmd {
        "toggle" => {
            if flag(&p["PlayPause"]) {
                "PlayPause"
            } else if p["PlaybackStatus"] == "Playing" {
                "Pause"
            } else {
                "Play"
            }
        }
        "Next" | "Previous" | "Stop" | "Raise" | "Quit" => cmd,
        "position" => {
            n = n.clamp(0., num(&p["Metadata"]["mpris:length"]).max(0) as f64);
            arg = strval(&p["Metadata"]["mpris:trackid"]).to_owned();
            if arg.starts_with('/') && flag(&p["SetPosition"]) {
                "SetPosition"
            } else {
                n -= num(&p["Position"]) as f64;
                "Seek"
            }
        }
        "Volume" | "Shuffle" | "LoopStatus" => {
            if p[cmd].is_null() || !flag(&p["CanControl"]) {
                return Err("Параметр недоступен".into());
            }
            if cmd == "LoopStatus" {
                arg = match strval(&p[cmd]) {
                    "None" => "Playlist",
                    "Playlist" => "Track",
                    _ => "None",
                }
                .into();
            }
            if cmd == "Shuffle" {
                n = if flag(&p[cmd]) { 0. } else { 1. };
            }
            cmd
        }
        "open" | "search" => {
            let text = strval(&v["text"]).trim();
            if text.is_empty() || text.len() > 2048 {
                return Err("Проверьте ссылку или запрос".into());
            }
            arg = if cmd == "search" {
                query(text)
            } else {
                spotify_uri(text).ok_or("Нужна ссылка open.spotify.com или Spotify URI")?
            };
            "OpenUri"
        }
        _ => return Err("Неизвестная команда".into()),
    };
    if !matches!(action, "Volume" | "Shuffle" | "LoopStatus") && !allowed(p, action) {
        return Err("Spotify не объявляет поддержку этой команды".into());
    }
    let error = unsafe { take(control(c(action).as_ptr(), c(&arg).as_ptr(), n)) };
    if error.is_empty() {
        Ok(())
    } else {
        Err(format!("Spotify отклонил команду · {error}"))
    }
}
fn read_player() -> V {
    let raw = unsafe { take(snapshot()) };
    serde_json::from_str(&raw).unwrap_or_else(|_| json!({"status":"waiting"}))
}
extern "C" {
    fn post(script: *const c_char);
    fn g_base64_encode(data: *const u8, len: usize) -> *mut c_char;
}
fn window(cmd: &str) {
    unsafe { post(c(cmd).as_ptr()) }
}
fn event(key: &str, data: V) -> String {
    format!("window.receive?.({})", json!({key:data}))
}
fn send(key: &str, data: V) {
    window(&event(key, data));
}
fn error(msg: impl ToString) {
    send("error", json!(msg.to_string()));
}
fn cover_id(url: &str) -> Option<&str> {
    let id = url
        .strip_prefix("https://i.scdn.co/image/")
        .or_else(|| url.strip_prefix("https://open.spotify.com/image/"))?;
    if !(20..=80).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(id)
}

// Keep the user's typeface outside the executable and the frequently updated preferences.
fn valid_font(font: &V) -> bool {
    let data = strval(&font["data"]);
    let name = strval(&font["name"]);
    !name.is_empty()
        && name.len() <= 255
        && (8..=2_800_000).contains(&data.len())
        && ["AAEA", "T1RU", "d09G", "d09S"]
            .iter()
            .any(|prefix| data.starts_with(prefix))
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
}

fn save_font(path: &Path, font: &V) -> Result<(), String> {
    if font.is_null() {
        if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
    } else {
        if !valid_font(font) {
            return Err("Проверьте формат шрифта и размер файла".into());
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, font.to_string())
            .and_then(|_| fs::rename(tmp, path))
            .map_err(|e| format!("Не удалось сохранить шрифт · {e}"))?;
    }
    Ok(())
}
fn cover(dir: &Path, url: &str) -> Option<String> {
    let id = cover_id(url)?;
    let path = dir.join(id);
    if !path.is_file() {
        let output = Command::new("curl")
            .args([
                "-q",
                "--silent",
                "--fail",
                "--max-filesize",
                "5242880",
                "--max-time",
                "8",
                &format!("https://i.scdn.co/image/{id}"),
            ])
            .output()
            .ok()?;
        if !output.status.success() || !output.stdout.starts_with(&[255, 216]) {
            return None;
        }
        fs::write(&path, output.stdout).ok()?;
        let mut files: Vec<_> = fs::read_dir(dir).ok()?.flatten().collect();
        files.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
        for f in files.iter().rev().skip(100) {
            let _ = fs::remove_file(f.path());
        }
    }
    let data = fs::read(path).ok()?;
    Some(format!("data:image/jpeg;base64,{}", unsafe {
        take(g_base64_encode(data.as_ptr(), data.len()))
    }))
}
pub fn start() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let dir = data_home.join("io.foxmusic.desktop");
    let art = dir.join("covers");
    fs::create_dir_all(&art).expect("Не удалось создать каталог FoxMusic");
    session::lock(&dir);
    let icon = dir.join("foxmusic.png");
    fs::write(&icon, include_bytes!("../src-tauri/icons/icon.png"))
        .expect("Не удалось сохранить значок");
    let registration = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|exe| session::register(&data_home, &icon, &exe));
    let (tx, rx) = mpsc::channel();
    TX.set(tx).unwrap();
    let (atx, arx) = mpsc::channel::<String>();
    thread::spawn(move || {
        while let Ok(mut url) = arx.recv() {
            for next in arx.try_iter() {
                url = next
            }
            send("art", json!({"url":url,"data":cover(&art,&url)}));
        }
    });
    thread::spawn(move || {
        let db = store::Store::open(&dir.join("foxmusic.sqlite3"));
        let mut counter = store::Counter::new();
        let mut prefs = db
            .as_ref()
            .ok()
            .and_then(|d| d.prefs().ok())
            .unwrap_or(V::Null);
        let mut period = 2;
        let mut seek = false;
        let audio = audio::worker();
        let discord = discord::Presence::new();
        let font_path = dir.join("heading-font.json");
        let mut visual = false;
        let mut hidden = false;
        let mut eq: Option<eq::Equalizer> = None;
        let mut check_eq = Instant::now();
        let mut tray = false;
        let mut ready = false;
        let mut first = true;
        let mut player = V::Null;
        let mut stamp = Instant::now();
        let mut last_launch: Option<Instant> = None;
        let mut startup: Option<startup::Pending> = None;
        let mut url = String::new();
        let mut next = Instant::now();
        let mut pending = false;
        loop {
            let v = rx
                .recv_timeout(next.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|_| json!({"cmd":"tick"}));
            let cmd = strval(&v["cmd"]);
            if cmd == "Raise" || (cmd == "prefs" && v["prefs"]["spotifyBackground"] == false) {
                startup = None;
            }
            if cmd == "ready" {
                ready = true;
            } else if !ready && cmd == "tick" {
                next = Instant::now() + Duration::from_secs(2);
                continue;
            }
            match cmd {
                "tray-up" | "tray-down" => {
                    tray = cmd == "tray-up";
                    if !tray {
                        window("show")
                    }
                    send("trayAvailable", json!(tray));
                    continue;
                }
                "hidden" | "visible" => {
                    hidden = cmd == "hidden";
                    if hidden {
                        let _ = audio.send(audio::Request::Configure(None));
                    } else if visual {
                        let _ = audio.send(audio::Request::Configure(Some(if prefs.is_null() {
                            json!({"fps":30,"bands":48})
                        } else {
                            prefs.clone()
                        })));
                    }
                    send("hidden", json!(hidden));
                    continue;
                }
                "ready" => {
                    send("trayAvailable", json!(tray));
                    if let Some(font) = fs::read(&font_path)
                        .ok()
                        .and_then(|data| serde_json::from_slice(&data).ok())
                        .filter(valid_font)
                    {
                        send("headingFont", font);
                    }
                    if let Err(ref msg) = registration {
                        error(format!("Не удалось создать ярлык в меню KDE · {msg}"))
                    }
                }
                "heading-font" => {
                    if let Err(e) = save_font(&font_path, &v["font"]) {
                        error(e);
                    } else {
                        send("headingFont", v["font"].clone());
                    }
                    continue;
                }
                "hide" if !tray => continue,
                "close" if tray && prefs["tray"] != false => {
                    window("hide");
                    continue;
                }
                _ => {}
            }
            if cmd == "eq" {
                drop(eq.take());
                if let Some(gains) = v.get("gains") {
                    match eq::Equalizer::start(&dir, gains) {
                        Ok(filter) => eq = Some(filter),
                        Err(e) => error(e),
                    }
                }
                send("eq", json!(eq.is_some()));
                check_eq = Instant::now();
                continue;
            }
            if check_eq.elapsed().as_secs() >= 12 {
                check_eq = Instant::now();
                if eq.as_mut().is_some_and(|e| !e.active()) {
                    drop(eq.take());
                    send("eq", json!(false));
                    error("Поток изменился. Эквалайзер отключён")
                }
            }
            if cmd == "audio-source" {
                if visual && !hidden {
                    let _ = audio.send(audio::Request::Source(
                        strval(&v["serial"]).parse().unwrap_or(0),
                    ));
                }
                continue;
            }
            if matches!(cmd, "visual" | "retry-audio") {
                if cmd == "retry-audio" {
                    let _ = audio.send(audio::Request::Configure(None));
                } else {
                    visual = flag(&v["enabled"]);
                }
                let _ = audio.send(audio::Request::Configure((visual && !hidden).then(|| {
                    if prefs.is_null() {
                        json!({"fps":30,"bands":48})
                    } else {
                        prefs.clone()
                    }
                })));
                continue;
            }
            if matches!(cmd, "ready" | "prefs" | "load" | "delete" | "add") {
                let result = (|| -> Result<(), String> {
                    let db = db.as_ref().map_err(Clone::clone)?;
                    if cmd == "prefs" {
                        let mut value = v["prefs"].clone();
                        if flag(&prefs["auto"]) != flag(&value["auto"]) {
                            if let Err(e) = session::autostart(flag(&value["auto"])) {
                                value["auto"] = json!(flag(&prefs["auto"]));
                                send("prefs", value.clone());
                                error(e);
                            }
                        }
                        prefs = value;
                        discord.update(&prefs, &player, stamp);
                        if visual && !hidden {
                            let _ = audio.send(audio::Request::Configure(Some(prefs.clone())));
                        }
                        db.save(&prefs)?;
                        return Ok(());
                    }
                    if cmd == "ready" && !prefs.is_null() {
                        send("prefs", prefs.clone());
                    }
                    if cmd == "add" || cmd == "delete" {
                        let count = db.edit(&v)?;
                        if cmd == "add" {
                            error(if count == 0 {
                                "Нет новых записей. Проверьте формат и дубликаты".to_owned()
                            } else {
                                format!("Добавлено в подборку · {count}")
                            })
                        }
                    }
                    send("library", db.library()?);
                    if cmd == "load" {
                        period = num(&v["period"]);
                        send("history", db.history()?);
                        send("stats", db.stats(period)?);
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    error(e)
                }
                if cmd != "ready" {
                    continue;
                }
            }
            match cmd {
                "exit" | "close" | "both" => {
                    if cmd == "both" {
                        drop(eq.take());
                        send("eq", json!(false));
                        if let Err(e) = action(&player, &json!({"cmd":"Quit"})) {
                            error(e);
                            continue;
                        }
                    }
                    if let Ok(ref d) = db {
                        let _ = counter.update(d, &V::Null, Instant::now(), false);
                    }
                    drop(eq.take());
                    discord.close();
                    window("exit");
                    break;
                }
                "pin" | "unpin" | "pinned" | "unpinned" | "pin-failed" => {
                    let desired = matches!(cmd, "pin" | "pinned");
                    let actual = match cmd {
                        "pinned" => 1,
                        "unpinned" => 0,
                        "pin-failed" => -1,
                        _ => unsafe { request_pin(desired as i32) },
                    };
                    if actual == 2 {
                        window(cmd);
                        continue;
                    }
                    send(
                        "pin",
                        if actual < 0 {
                            V::Null
                        } else {
                            json!(actual == 1)
                        },
                    );
                    if actual != desired as i32 {
                        error("KWin не подтвердил режим. Проверьте «Поверх других окон» в Alt+F3.");
                    }
                    continue;
                }
                "mini" | "large" => {
                    unsafe { mini_position((cmd == "mini") as i32) };
                    window(cmd);
                    continue;
                }
                "hide" | "show" | "full" | "normal" => {
                    window(cmd);
                    continue;
                }
                "smart-shuffle" => {
                    if player["status"] == "online" {
                        smart_shuffle();
                    } else {
                        send("smartShuffle", json!("manual"));
                    }
                    continue;
                }
                "Raise"
                    if {
                        let pid = BACKGROUND_PID.load(Ordering::Relaxed);
                        !flag(&player["Raise"]) && pid != 0 && unsafe { show_spotify(pid) } != 0
                    } =>
                {
                    continue
                }
                "launch" => {
                    if player["status"] == "absent"
                        && last_launch.is_none_or(|t| t.elapsed().as_secs() > 12)
                    {
                        last_launch = Some(Instant::now());
                        if let Err(e) = launch(false) {
                            error(e)
                        }
                    }
                }
                "discord-portal" => {
                    thread::spawn(|| {
                        if !Command::new("xdg-open")
                            .arg("https://discord.com/developers/applications")
                            .status()
                            .is_ok_and(|s| s.success())
                        {
                            error("Откройте discord.com/developers/applications в браузере");
                        }
                    });
                    continue;
                }
                "owner" => unsafe { forget_interface() },
                "refresh" | "seeked" => {
                    seek |= cmd == "seeked";
                    if !pending {
                        next = Instant::now() + Duration::from_millis(45);
                        pending = true;
                    }
                    continue;
                }
                "tick" | "ready" => {}
                _ => {
                    if cmd == "position"
                        && player["PlaybackStatus"] == "Playing"
                        && player["Position"].is_number()
                    {
                        player["Position"] =
                            json!(num(&player["Position"]) + stamp.elapsed().as_micros() as i64);
                        stamp = Instant::now();
                    }
                    if let Err(e) = action(&player, &v) {
                        error(e);
                        continue;
                    }
                }
            }
            pending = false;
            let before = player;
            player = read_player();
            stamp = Instant::now();
            discord.update(&prefs, &player, stamp);
            if matches!(cmd, "Shuffle" | "LoopStatus") && player[cmd] == before[cmd] {
                error("Spotify пока не подтвердил изменение режима")
            }
            if let Ok(ref d) = db {
                if let Err(e) =
                    counter.update(d, &player, Instant::now(), seek || cmd == "position")
                {
                    error(e)
                }
            }
            seek = false;
            if player["status"] != "bus" && first {
                first = false;
                if player["status"] == "absent" {
                    last_launch = Some(Instant::now());
                    match launch(prefs["spotifyBackground"] != false) {
                        Ok(request) => startup = request,
                        Err(e) => error(e),
                    }
                }
            }
            let new_url = strval(&player["Metadata"]["mpris:artUrl"]);
            if new_url != url || cmd == "ready" {
                url = new_url.into();
                let _ = atx.send(url.clone());
            }
            let toggle = if flag(&player["PlayPause"]) {
                "PlayPause"
            } else if player["PlaybackStatus"] == "Playing" {
                "Pause"
            } else {
                "Play"
            };
            window(&format!(
                "menu:1{}{}{}1{}",
                allowed(&player, "Previous") as u8,
                allowed(&player, toggle) as u8,
                allowed(&player, "Next") as u8,
                allowed(&player, "Quit") as u8
            ));
            player["managedSpotify"] = json!(BACKGROUND_PID.load(Ordering::Relaxed) != 0);
            send("player", player.clone());
            next = Instant::now()
                + Duration::from_secs(if player["PlaybackStatus"] == "Playing" {
                    if flag(&prefs["eco"]) || hidden {
                        6
                    } else {
                        5
                    }
                } else if player["status"] == "online" {
                    25
                } else {
                    3
                });
            if let Some(request) = startup.as_mut() {
                if let Some(wake) = request.advance(&player, Instant::now()) {
                    next = next.min(wake);
                } else {
                    startup = None;
                }
            }
        }
    });
    icon
}
pub fn diagnose() -> bool {
    if !std::env::args().any(|a| a == "--diagnose") {
        return false;
    }
    let mut p = read_player();
    if let Some(obj) = p.as_object_mut() {
        obj.remove("Metadata");
        obj.remove("Position");
    }
    println!("FoxMusic {} · диагностика", env!("CARGO_PKG_VERSION"));
    println!(
        "Spotify установлен · {}",
        Path::new("/opt/spotify/spotify").is_file()
    );
    println!("Spotify в списке процессов · {}", running());
    println!(
        "Spotify · сворачивание при закрытии подтверждено · {}",
        startup::close_to_tray()
    );
    println!("MPRIS · {}", p);
    println!(
        "Discord · локальный сокет найден · {}",
        discord::available()
    );
    println!("PipeWire · {}", audio::probe());
    match store::Store::open(Path::new(":memory:")).and_then(|d| d.stats(0)) {
        Ok(_) => println!("SQLite · работает"),
        Err(e) => println!("SQLite · {e}"),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dbus_json() {
        extern "C" {
            fn sample_dict() -> *mut c_char;
        }
        let raw = unsafe { take(sample_dict()) };
        let v: V = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["Metadata"]["mpris:length"], 125000000);
        assert_eq!(v["Metadata"]["xesam:artist"][1], "B");
        assert!(flag(&v["CanPlay"]));
    }
    #[test]
    fn ipc() {
        assert_eq!(
            event("audio", json!(true)),
            "window.receive?.({\"audio\":true})"
        );
    }
    #[test]
    fn checks() {
        assert_eq!(
            spotify_uri("https://open.spotify.com/intl-ru/track/0123456789012345678901?si=test")
                .unwrap(),
            "spotify:track:0123456789012345678901"
        );
        assert!(spotify_uri("https://other.invalid/track/0123456789012345678901").is_none());
        assert!(!allowed(
            &json!({"Next":true,"CanControl":true,"CanGoNext":false}),
            "Next"
        ));
        assert_eq!(query("x &"), "spotify:search:x%20%26");
    }
}
