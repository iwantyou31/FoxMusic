// Lookup is only used on connection failure or an explicit diagnostic.
// Never use the default input, sink monitor or the "only playing app" heuristic.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Output {
    pub serial: u64,
    pub name: String,
    pub owner: Option<u32>,
    pub spotify: bool,
    pub running: bool,
    pub excluded: bool,
    pulse_paused: bool,
}
fn number(v: &V) -> Option<u64> {
    v.as_u64()
        .or_else(|| strval(v).parse().ok())
        .filter(|n| *n > 0)
}
fn pid_is_spotify(pid: u32) -> bool {
    let base = PathBuf::from(format!("/proc/{pid}"));
    // The executable may be hidden for sandboxed audio subprocesses.
    match fs::read_link(base.join("exe")) {
        Ok(p) => {
            p == Path::new("/opt/spotify/spotify")
                || p == Path::new("/opt/spotify/spotify (deleted)")
        }
        Err(_) => fs::read_to_string(base.join("comm")).is_ok_and(|s| s.trim() == "spotify"),
    }
}
impl Output {
    fn properties(&mut self, p: &V, check: impl Fn(u32) -> bool) {
        if p.is_null() {
            return;
        }
        let pid = ["application.process.id", "pipewire.sec.pid"]
            .iter()
            .filter_map(|k| number(&p[*k]))
            .filter_map(|n| u32::try_from(n).ok());
        for id in pid {
            self.owner.get_or_insert(id);
            if check(id) {
                self.spotify = true;
                self.owner = Some(id);
            }
        }
        let role = strval(&p["media.role"]).to_ascii_lowercase();
        if matches!(
            role.as_str(),
            "communication" | "filter" | "production" | "notification" | "event"
        ) || flag(&p["node.virtual"])
            || flag(&p["stream.capture.sink"])
        {
            self.excluded = true;
        }
        for key in [
            "application.name",
            "application.process.binary",
            "node.name",
            "application.id",
            "application.icon-name",
        ] {
            let value = strval(&p[key]).trim();
            if value.is_empty() {
                continue;
            }
            let lower = value.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "spotify" | "spotify-client" | "com.spotify.client" | "/opt/spotify/spotify"
            ) {
                self.spotify = true
            }
            if [
                "virtual_mic",
                "soundboard",
                "microphone",
                "webrtc voiceengine",
                "discord",
                "foxmusic.",
                "easyeffects",
                "loopback",
            ]
            .iter()
            .any(|s| lower.contains(s))
            {
                self.excluded = true;
            }
            if (self.name.is_empty() && key != "application.icon-name")
                || (key == "node.name" && lower == "audio-src")
            {
                self.name = value.chars().filter(|c| !c.is_control()).take(72).collect();
            }
        }
    }
    pub fn available(&self) -> bool {
        self.running && !self.pulse_paused && !self.excluded
    }
    pub fn label(&self) -> String {
        format!(
            "{} · #{}",
            if self.name.is_empty() {
                "Приложение"
            } else {
                &self.name
            },
            self.serial
        )
    }
}

fn collect(pw: &[V], pulse: &[V], check: impl Fn(u32) -> bool) -> Vec<Output> {
    let clients: BTreeMap<_, _> = pw
        .iter()
        .filter(|v| v["type"] == "PipeWire:Interface:Client")
        .filter_map(|v| Some((number(&v["id"])?, &v["info"]["props"])))
        .collect();
    let mut streams = BTreeMap::new();
    for entry in pw.iter().filter(|v| v["type"] == "PipeWire:Interface:Node") {
        let p = &entry["info"]["props"];
        if p["media.class"] != "Stream/Output/Audio" {
            continue;
        }
        let Some(serial) = number(&p["object.serial"]) else {
            continue;
        };
        let mut candidate = Output {
            serial,
            running: entry["info"]["state"] == "running",
            ..Default::default()
        };
        candidate.properties(p, &check);
        if let Some(client) = number(&p["client.id"]).and_then(|id| clients.get(&id)) {
            candidate.properties(client, &check);
        }
        streams.insert(serial, candidate);
    }
    for entry in pulse {
        let p = &entry["properties"];
        let Some(serial) = number(&p["object.serial"]) else {
            continue;
        };
        if !p["media.class"].is_null() && p["media.class"] != "Stream/Output/Audio" {
            continue;
        }
        let paused = flag(&entry["corked"]) || matches!(strval(&entry["corked"]), "yes" | "true");
        let candidate = streams.entry(serial).or_insert_with(|| Output {
            serial,
            running: !paused,
            ..Default::default()
        });
        candidate.pulse_paused = paused;
        candidate.properties(p, &check);
    }
    streams.into_values().collect()
}
pub fn select(streams: &[Output]) -> Option<u64> {
    let mut choices = streams.iter().filter(|o| o.available() && o.spotify);
    let first = choices.next()?;
    choices.next().is_none().then_some(first.serial)
}
pub fn inspect(verbose: bool) -> Vec<Output> {
    let pw = Command::new("pw-dump")
        .args(["-N", "-i", "0"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<Vec<V>>(&o.stdout).ok());
    let pulse = eq::list("sink-inputs").ok();
    if verbose {
        println!(
            "Поиск потоков · pw-dump {} · pactl {}",
            if pw.is_some() {
                "доступен"
            } else {
                "недоступен"
            },
            if pulse.is_some() {
                "доступен"
            } else {
                "недоступен"
            }
        );
    }
    let streams = collect(
        pw.as_deref().unwrap_or_default(),
        pulse.as_deref().unwrap_or_default(),
        pid_is_spotify,
    );
    if verbose {
        println!("Выходные аудиопотоки · {}", streams.len());
        for s in &streams {
            println!(
                "  {} · PID {} · {} · {}",
                s.label(),
                s.owner
                    .map(|pid| pid.to_string())
                    .unwrap_or_else(|| "—".into()),
                if s.running && !s.pulse_paused {
                    "активен"
                } else {
                    "приостановлен"
                },
                if s.excluded {
                    "исключён"
                } else if s.spotify {
                    "Spotify"
                } else {
                    "не опознан как Spotify"
                }
            );
        }
    }
    streams
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reported_streams() {
        let pulse = json!([
            {"corked":false,"properties":{"node.name":"linuxsoundboard.local_playback","object.serial":"64"}},
            {"corked":false,"properties":{"node.name":"linuxsoundboard.virtual_mic_feeder","object.serial":"65"}},
            {"corked":true,"properties":{"node.name":"audio-src","object.serial":"667"}},
            {"corked":true,"properties":{"application.name":"Firefox","application.process.id":"2","object.serial":"5669"}},
            {"corked":false,"properties":{"application.name":"WEBRTC VoiceEngine","application.process.binary":"Discord","object.serial":"6849"}}
        ]);
        let streams = collect(&[], pulse.as_array().unwrap(), |_| false);
        assert!(streams.iter().all(|s| !s.available()));
        assert_eq!(select(&streams), None);
    }
    #[test]
    fn only_audio_src_resumes() {
        let pulse = json!([
            {"corked":false,"properties":{"node.name":"linuxsoundboard.local_playback","object.serial":"64"}},
            {"corked":false,"properties":{"node.name":"linuxsoundboard.virtual_mic_feeder","object.serial":"65"}},
            {"corked":false,"properties":{"node.name":"audio-src","object.serial":"667"}},
            {"corked":true,"properties":{"application.name":"Firefox","application.process.id":"2","object.serial":"5669"}},
            {"corked":false,"properties":{"application.name":"WEBRTC VoiceEngine","application.process.binary":"Discord","object.serial":"6849"}}
        ]);
        let streams = collect(&[], pulse.as_array().unwrap(), |_| false);
        let candidates: Vec<_> = streams
            .iter()
            .filter(|s| s.available())
            .map(Output::label)
            .collect();
        assert_eq!(candidates, ["audio-src · #667"]);
        assert_eq!(select(&streams), None);
    }
    #[test]
    fn only_active_spotify() {
        let app =
            json!({"properties":{"application.process.binary":"spotify","object.serial":"102"}});
        let browser = json!({"properties":{"application.name":"Browser","object.serial":"101"}});
        let mut stopped = app.clone();
        stopped["corked"] = json!(true);
        let choose = |entries: &[V]| select(&collect(&[], entries, |_| false));
        assert_eq!(choose(&[browser.clone(), stopped]), None);
        assert_eq!(choose(&[browser, app.clone()]), Some(102));
        let other = json!({"properties":{"application.name":"Spotify","object.serial":"103"}});
        assert_eq!(choose(&[app, other]), None);
    }
    #[test]
    fn native_client_pid() {
        let pw = json!([
            {"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"node.name":"Chromium","client.id":"53","media.class":"Stream/Output/Audio","object.serial":101}}},
            {"type":"PipeWire:Interface:Client","id":53,"info":{"props":{"pipewire.sec.pid":500}}},
            {"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"node.name":"Spotify","media.class":"Audio/Source","object.serial":102}}},
            {"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"node.name":"Spotify","media.class":"Audio/Sink","object.serial":103}}}
        ]);
        let nodes = pw.as_array().unwrap();
        assert_eq!(collect(nodes, &[], |_| false).len(), 1);
        assert_eq!(select(&collect(nodes, &[], |_| false)), None);
        assert_eq!(select(&collect(nodes, &[], |pid| pid == 500)), Some(101));
    }
    #[test]
    fn pulse_pid_and_duplicate_views() {
        let pulse = json!([{"properties":{"application.process.id":"345","object.serial":"234","node.name":"audio-src"}}]);
        let pw = json!([{"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Output/Audio","object.serial":234}}}]);
        let streams = collect(pw.as_array().unwrap(), pulse.as_array().unwrap(), |pid| {
            pid == 345
        });
        assert_eq!(streams.len(), 1);
        assert_eq!(select(&streams), Some(234));
    }
}
