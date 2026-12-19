use super::*;
use std::io::{BufRead, BufReader};

// Only examine the tray flag, never log profile names or the contents of the file.
// With multiple profiles the active account is unknown, so require all to agree.
fn tray_flag(reader: impl BufRead) -> bool {
    reader
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "ui.minimize_to_tray").then(|| value.trim() == "true")
        })
        .unwrap_or(false)
}

fn profiles_allow_close(users: &Path) -> bool {
    let Ok(entries) = fs::read_dir(users) else {
        return false;
    };
    let mut found = false;
    for entry in entries {
        let Ok(entry) = entry else { return false };
        if !entry.path().is_dir() {
            continue;
        }
        let Ok(file) = fs::File::open(entry.path().join("prefs")) else {
            return false;
        };
        if !tray_flag(BufReader::new(file)) {
            return false;
        }
        found = true;
    }
    found
}

pub fn close_to_tray() -> bool {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    config.is_some_and(|dir| profiles_allow_close(&dir.join("spotify/Users")))
}

pub struct Pending {
    pid: u32,
    expires: Instant,
    next_attempt: Option<Instant>,
}

impl Pending {
    pub fn new(pid: u32) -> Self {
        Self {
            pid,
            expires: Instant::now() + Duration::from_secs(25),
            next_attempt: None,
        }
    }

    // MPRIS can register before the window handles the close button. Wait for
    // startup to settle, without blocking playback commands or spawning a poller.
    pub fn advance(&mut self, player: &V, now: Instant) -> Option<Instant> {
        if now >= self.expires || BACKGROUND_PID.load(Ordering::Relaxed) != self.pid {
            return None;
        }
        if player["status"] != "online" {
            return self.next_attempt.is_none().then_some(self.expires);
        }
        let due = *self
            .next_attempt
            .get_or_insert_with(|| now + Duration::from_millis(650));
        if now < due {
            return Some(due);
        }
        let close = close_to_tray();
        match unsafe { background_spotify(self.pid, close as i32) } {
            -3 => {
                // KWin confirmed no unique target. Wait briefly for its initial mapping.
                self.expires = self.expires.min(now + Duration::from_secs(4));
                self.next_attempt = Some(now + Duration::from_millis(400));
                self.next_attempt
            }
            -1 => {
                // No KWin scripting support or ambiguous delivery: only minimize on X11.
                let pid = self.pid;
                thread::spawn(move || {
                    extern "C" {
                        fn minimize_spotify(pid: u32);
                    }
                    unsafe { minimize_spotify(pid) }
                });
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wait_for_mpris_and_cancel_on_disconnect() {
        let pid = std::process::id();
        BACKGROUND_PID.store(pid, Ordering::Relaxed);
        let mut pending = Pending::new(pid);
        let now = Instant::now();
        let absent = json!({"status":"absent"});
        let online = json!({"status":"online"});
        assert_eq!(pending.advance(&absent, now), Some(pending.expires));
        let due = now + Duration::from_millis(650);
        assert_eq!(pending.advance(&online, now), Some(due));
        assert_eq!(
            pending.advance(&online, now + Duration::from_millis(100)),
            Some(due)
        );
        assert_eq!(pending.advance(&absent, due), None);
        assert_eq!(pending.advance(&online, pending.expires), None);
        BACKGROUND_PID.store(0, Ordering::Relaxed);
        assert_eq!(pending.advance(&online, due), None);
    }

    #[test]
    fn only_explicit_tray_preference_allows_close() {
        assert!(tray_flag(
            "other=true\nui.minimize_to_tray=true\n".as_bytes()
        ));
        for value in [
            "",
            "ui.minimize_to_tray=false",
            "ui.minimize_to_tray=1",
            "other.ui.minimize_to_tray=true",
        ] {
            assert!(!tray_flag(value.as_bytes()));
        }
    }
    #[test]
    fn missing_or_conflicting_profiles_are_safe() {
        let dir = std::env::temp_dir().join(format!("foxmusic-tray-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        assert!(!profiles_allow_close(&dir));
        fs::create_dir(dir.join("a")).unwrap();
        fs::write(dir.join("a/prefs"), "ui.minimize_to_tray=true").unwrap();
        assert!(profiles_allow_close(&dir));
        fs::create_dir(dir.join("b")).unwrap();
        assert!(!profiles_allow_close(&dir));
        fs::write(dir.join("b/prefs"), "ui.minimize_to_tray=false").unwrap();
        assert!(!profiles_allow_close(&dir));
        fs::remove_dir_all(dir).unwrap();
    }
}
