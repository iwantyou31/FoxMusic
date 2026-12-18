use super::*;
use std::os::unix::process::CommandExt;
use std::process::Child;
type Result<T> = std::result::Result<T, String>;
const FREQ: [i32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
fn graph(gains: &[i64], name: &str, target: &str) -> String {
    let peak = *gains.iter().max().unwrap_or(&0);
    let pre = 10f64.powf(-((peak.max(0) + 3) as f64) / 20.);
    let mut nodes = vec![
        json!({"type":"builtin","name":"pre","label":"linear","control":{"Mult":pre,"Add":0.0}}),
    ];
    for (i, freq) in FREQ.iter().enumerate() {
        nodes.push(json!({"type":"builtin","name":format!("band{i}"),"label":"bq_peaking","control":{"Freq":freq,"Q":1.4,"Gain":gains[i]}}))
    }
    nodes.push(
        json!({"type":"builtin","name":"limit","label":"clamp","control":{"Min":-0.98,"Max":0.98}}),
    );
    let links:Vec<_>=nodes.windows(2).map(|p|json!({"output":format!("{}:Out",strval(&p[0]["name"])),"input":format!("{}:In",strval(&p[1]["name"]))})).collect();
    let module = json!({
    "name":"libpipewire-module-filter-chain","args":{
    "node.description":"FoxMusic EQ","media.name":"FoxMusic EQ","audio.channels":2,"audio.position":["FL","FR"],
    "filter.graph":{"nodes":nodes,"links":links},
    "capture.props":{"node.name":name,"media.class":"Audio/Sink","priority.session":1,"node.virtual":true,"node.pause-on-idle":true},
    "playback.props":{"node.name":format!("{name}.output"),"target.object":target,"node.passive":true,"node.dont-fallback":true,"node.dont-reconnect":true}
    }});
    format!(
        r#"context.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}
context.modules = [
 {{ name = libpipewire-module-protocol-native }}
 {{ name = libpipewire-module-client-node }}
 {{ name = libpipewire-module-adapter }}
 {module}
]
"#
    )
}
pub(super) fn list(kind: &str) -> Result<Vec<V>> {
    let out = Command::new("pactl")
        .args(["-f", "json", "list", kind])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Нет соединения с pipewire-pulse".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}
pub(super) fn spotify(v: &V) -> bool {
    let props = &v["properties"];
    strval(&props["application.process.binary"]) == "spotify"
        || strval(&props["application.name"]).eq_ignore_ascii_case("spotify")
}
fn route(index: i64, sink: &str) -> Result<()> {
    if Command::new("pactl")
        .args(["move-sink-input", &index.to_string(), sink])
        .status()
        .is_ok_and(|s| s.success())
    {
        Ok(())
    } else {
        Err("PipeWire отклонил изменение маршрута".into())
    }
}
pub struct Equalizer {
    child: Child,
    original: String,
    name: String,
    input: i64,
    serial: String,
    file: PathBuf,
}
impl Equalizer {
    pub fn start(dir: &Path, v: &V) -> Result<Self> {
        let gains: Vec<_> = v
            .as_array()
            .ok_or("Нет настроек")?
            .iter()
            .map(|n| num(n).clamp(-12, 12))
            .collect();
        if gains.len() != 10 {
            return Err("Нужно десять полос".into());
        }
        let streams = list("sink-inputs")?;
        let mut found = streams.iter().filter(|v| spotify(v));
        let stream = found
            .next()
            .ok_or("Сначала включите трек на этом компьютере")?;
        if found.next().is_some() {
            return Err("Найдено несколько потоков Spotify. Маршрут не изменён".into());
        }
        let input = stream["index"].as_i64().ok_or("Нет индекса потока")?;
        let serial = strval(&stream["properties"]["object.serial"]).to_owned();
        if serial.is_empty() || !stream["sink"].is_number() {
            return Err("Нет идентификатора PipeWire".into());
        }
        let original = list("sinks")?
            .into_iter()
            .find(|s| s["index"] == stream["sink"])
            .and_then(|s| s["name"].as_str().map(String::from))
            .ok_or("Не найден исходный выход")?;
        if original.starts_with("foxmusic.") {
            return Err("Поток уже направлен на фильтр".into());
        }
        let name = format!("foxmusic.eq.{}", std::process::id());
        let file = dir.join(format!("{name}.conf"));
        fs::write(&file, graph(&gains, &name, &original)).map_err(|e| e.to_string())?;
        let mut command = Command::new("pipewire");
        command.args(["-c", file.to_str().ok_or("Неверный путь")?]);
        unsafe {
            command.pre_exec(|| {
                extern "C" {
                    fn prctl(option: i32, ...) -> i32;
                }
                if prctl(1, 15usize, 0usize, 0usize, 0usize) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().map_err(|e| e.to_string())?;
        let mut eq = Self {
            original,
            child,
            name,
            input,
            serial,
            file,
        };
        for _ in 0..10 {
            thread::sleep(Duration::from_millis(100));
            if eq.child.try_wait().ok().flatten().is_some() {
                break;
            }
            if list("sinks")?.iter().any(|s| s["name"] == eq.name) {
                // Never move Spotify onto an unconnected sink.
                let output = format!("{}.output", eq.name);
                if !list("sink-inputs")?
                    .iter()
                    .any(|s| s["properties"]["node.name"] == output && s["sink"] == stream["sink"])
                {
                    continue;
                }
                if !eq.on(&eq.original)? {
                    return Err("Поток Spotify изменился".into());
                }
                route(input, &eq.name)?;
                for _ in 0..5 {
                    thread::sleep(Duration::from_millis(80));
                    if eq.on(&eq.name)? {
                        return Ok(eq);
                    }
                }
                break;
            }
        }
        Err("Не удалось подключить фильтр PipeWire".into())
    }
    fn on(&self, name: &str) -> Result<bool> {
        let sinks = list("sinks")?;
        let Some(sink) = sinks.iter().find(|s| s["name"] == name) else {
            return Ok(false);
        };
        Ok(list("sink-inputs")?.iter().any(|s| {
            spotify(s)
                && s["index"] == self.input
                && s["properties"]["object.serial"] == self.serial
                && s["sink"] == sink["index"]
        }))
    }
    pub fn active(&mut self) -> bool {
        self.child.try_wait().is_ok_and(|s| s.is_none()) && self.on(&self.name).unwrap_or(false)
    }
}
impl Drop for Equalizer {
    fn drop(&mut self) {
        if self.on(&self.name).unwrap_or(false) {
            if let Err(e) = route(self.input, &self.original) {
                error(e)
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.file);
    }
}
#[test]
fn filter() {
    let config = graph(&[6; 10], "foxmusic.eq", "alsa.output");
    let file = std::env::temp_dir().join(format!("foxmusic-test-{}.conf", std::process::id()));
    fs::write(&file, &config).unwrap();
    let result = Command::new("pw-config")
        .args(["-N", "-n"])
        .arg(&file)
        .args(["merge", "context.modules"])
        .output()
        .unwrap();
    fs::remove_file(file).unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout)
            .matches("bq_peaking")
            .count(),
        10
    );
    assert_eq!(config.matches("bq_peaking").count(), 10);
    assert!(config.contains("clamp"));
    assert!(config.contains("alsa.output"));
    assert!(!spotify(
        &json!({"properties":{"application.name":"Browser"}})
    ));
}
