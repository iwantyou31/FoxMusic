use super::*;
use std::{
    io::{self, Read, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const LOGO: &str =
    "https://raw.githubusercontent.com/iwantyou31/FoxMusic/main/src-tauri/icons/icon.png";
const TIMEOUT: Duration = Duration::from_millis(1500);
const RETRY: Duration = Duration::from_secs(12);

fn sockets() -> impl Iterator<Item = PathBuf> {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    let uid = unsafe { geteuid() };
    let mut dirs = Vec::new();
    for var in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(dir) = std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            if var == "XDG_RUNTIME_DIR" {
                dirs.push(dir.join("app/com.discordapp.Discord"));
            }
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs.push(PathBuf::from("/tmp"));
    dirs.into_iter()
        .flat_map(|dir| (0..10).map(move |n| dir.join(format!("discord-ipc-{n}"))))
        .filter(move |p| {
            p.metadata()
                .is_ok_and(|m| m.file_type().is_socket() && m.uid() == uid)
        })
}
pub fn available() -> bool {
    sockets().next().is_some()
}

fn track_link(m: &V) -> Option<String> {
    let uri = spotify_uri(strval(&m["xesam:url"])).or_else(|| {
        let path = strval(&m["mpris:trackid"]);
        let (kind, id) = path.strip_prefix("/com/spotify/")?.split_once('/')?;
        spotify_uri(&format!("spotify:{kind}:{id}"))
    })?;
    let (kind, id) = uri.strip_prefix("spotify:")?.split_once(':')?;
    matches!(kind, "track" | "episode").then(|| format!("https://open.spotify.com/{kind}/{id}"))
}

fn line(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > 128 {
            break;
        }
        out.push(c);
    }
    // Discord requires at least two characters in the text fields.
    if out.chars().count() == 1 {
        out.push('♪');
    }
    out
}

fn activity(prefs: &V, p: &V, now: i64) -> V {
    let m = &p["Metadata"];
    let title = line(strval(&m["xesam:title"]));
    let paused = p["PlaybackStatus"] == "Paused";
    if p["status"] != "online"
        || title.is_empty()
        || !(p["PlaybackStatus"] == "Playing" || paused && prefs["discordHidePaused"] == false)
    {
        return V::Null;
    }
    let artist = m["xesam:artist"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(V::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let album = if prefs["discordAlbum"] == false {
        ""
    } else {
        strval(&m["xesam:album"])
    };
    let note = strval(&prefs["discordText"]).trim();
    let state = line(
        &[artist.as_str(), album, note]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
    );
    let details = if paused {
        line(&format!("Пауза · {title}"))
    } else {
        title
    };
    let mut a = json!({"type":2, "details":details});
    if !state.is_empty() {
        a["state"] = json!(state);
    }
    let cover = cover_id(strval(&m["mpris:artUrl"]));
    a["assets"] = match cover.filter(|_| prefs["discordCover"] != false) {
        Some(id) => json!({"large_image":format!("https://i.scdn.co/image/{id}"),
            "large_text": if album.is_empty() { "FoxMusic".to_owned() } else { line(album) },
            "small_image":LOGO,"small_text":"FoxMusic"}),
        None => json!({"large_image":LOGO, "large_text":"FoxMusic"}),
    };
    if prefs["discordLink"] != false {
        if let Some(url) = track_link(m) {
            a["buttons"] = json!([{"label":"Открыть в Spotify","url":url}]);
        }
    }
    if !paused && prefs["discordProgress"] != false {
        let length = num(&m["mpris:length"]);
        let rate = p["Rate"].as_f64().unwrap_or(1.0);
        if let Some(pos) = p["Position"].as_i64().filter(|n| (0..length).contains(n)) {
            if (0.1..=10.0).contains(&rate) {
                let start = now - (pos as f64 / rate / 1e6) as i64;
                let end = start + (length as f64 / rate / 1e6).ceil() as i64;
                a["timestamps"] = json!({"start":start,"end":end});
            }
        }
    }
    a
}

// IPC opcodes: handshake, JSON frame, close, ping and pong. Never expose
// the READY payload (which contains the Discord account) to the webview.
fn write_frame(sock: &mut UnixStream, op: u32, body: &[u8]) -> io::Result<()> {
    let mut packet = Vec::with_capacity(8 + body.len());
    packet.extend(op.to_le_bytes());
    packet.extend((body.len() as u32).to_le_bytes());
    packet.extend(body);
    sock.write_all(&packet)
}
fn read_frame(sock: &mut UnixStream, idle: bool) -> io::Result<Option<(u32, Vec<u8>)>> {
    let mut header = [0; 8];
    if idle {
        sock.set_nonblocking(true)?;
        let first = sock.read_exact(&mut header[..1]);
        sock.set_nonblocking(false)?;
        if first
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock)
        {
            return Ok(None);
        }
        first?;
    }
    sock.read_exact(&mut header[usize::from(idle)..])?;
    let op = u32::from_le_bytes(header[..4].try_into().unwrap());
    let size = u32::from_le_bytes(header[4..].try_into().unwrap());
    if size > 65536 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; size as usize];
    sock.read_exact(&mut data)?;
    Ok(Some((op, data)))
}

struct Client {
    socket: UnixStream,
    nonce: u64,
}
impl Client {
    fn open(socket: UnixStream, id: &str) -> io::Result<Self> {
        socket.set_read_timeout(Some(TIMEOUT))?;
        socket.set_write_timeout(Some(TIMEOUT))?;
        let mut client = Client { socket, nonce: 0 };
        write_frame(
            &mut client.socket,
            0,
            json!({"v":1,"client_id":id}).to_string().as_bytes(),
        )?;
        client.receive(false)?;
        Ok(client)
    }
    fn receive(&mut self, idle: bool) -> io::Result<()> {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            let Some((op, bytes)) = read_frame(&mut self.socket, idle)? else {
                return Ok(());
            };
            match op {
                3 => write_frame(&mut self.socket, 4, &bytes)?,
                4 => (),
                1 => {
                    let msg: V = serde_json::from_slice(&bytes)?;
                    if msg["evt"] == "ERROR" {
                        return Err(io::ErrorKind::InvalidInput.into());
                    }
                    if !idle
                        && (self.nonce == 0 && msg["evt"] == "READY"
                            || self.nonce > 0
                                && msg["cmd"] == "SET_ACTIVITY"
                                && strval(&msg["nonce"]).parse::<u64>() == Ok(self.nonce))
                    {
                        return Ok(());
                    }
                }
                _ => return Err(io::ErrorKind::ConnectionAborted.into()),
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
    fn publish(&mut self, value: &V) -> io::Result<()> {
        self.nonce += 1;
        let msg = json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":value},
            "nonce":self.nonce.to_string()});
        write_frame(&mut self.socket, 1, msg.to_string().as_bytes())?;
        self.receive(false)
    }
}

fn equivalent(a: &V, b: &V) -> bool {
    if a == b {
        return true;
    }
    // MPRIS samples and the wall clock can round to adjacent seconds.
    if !a["timestamps"].is_object() || !b["timestamps"].is_object() {
        return false;
    }
    let mut copy = a.clone();
    copy["timestamps"] = b["timestamps"].clone();
    copy == *b
        && ["start", "end"]
            .iter()
            .all(|k| num(&a["timestamps"][k]).abs_diff(num(&b["timestamps"][k])) <= 1)
}

enum Request {
    Update(String, V),
    Close(Sender<()>),
}
pub struct Presence(Sender<Request>);
impl Presence {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            run(
                rx,
                || sockets().find_map(|path| UnixStream::connect(path).ok()),
                |state| send("discordStatus", json!(state)),
            )
        });
        Self(tx)
    }
    pub fn update(&self, prefs: &V, player: &V, stamp: Instant) {
        let id = strval(&prefs["discordId"]);
        let valid = (17..=20).contains(&id.len())
            && id.bytes().all(|b| b.is_ascii_digit())
            && !id.starts_with('0')
            && id.parse::<u64>().is_ok();
        let enabled = flag(&prefs["discord"]) && valid;
        let (id, value) = if enabled {
            let time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .saturating_sub(stamp.elapsed());
            (
                id.to_owned(),
                activity(prefs, player, time.as_secs() as i64),
            )
        } else {
            (String::new(), V::Null)
        };
        let _ = self.0.send(Request::Update(id, value));
    }
    pub fn close(&self) {
        let (tx, rx) = mpsc::channel();
        if self.0.send(Request::Close(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_millis(400));
        }
    }
}

// One worker owns the socket. Keep only the newest track during rapid seeks,
// but never delay clearing a presence for a pause, disconnect or opt-out.
fn run(
    rx: mpsc::Receiver<Request>,
    connect: impl Fn() -> Option<UnixStream>,
    report: impl Fn(&str),
) {
    let mut client: Option<Client> = None;
    let (mut id, mut desired, mut sent) = (String::new(), V::Null, V::Null);
    let mut last_status = "";
    let mut status = |s: &'static str| {
        if last_status != s {
            report(s);
            last_status = s;
        }
    };
    let mut next = Instant::now();
    loop {
        let wait = if id.is_empty() {
            Duration::from_secs(86400)
        } else if client.is_none() || !equivalent(&desired, &sent) {
            next.saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(4)
        };
        match rx.recv_timeout(wait) {
            Ok(Request::Close(done)) => {
                if let Some(mut c) = client {
                    if !sent.is_null() {
                        let _ = c.publish(&V::Null);
                    }
                }
                let _ = done.send(());
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Request::Update(new_id, value)) => {
                if id != new_id {
                    if let Some(mut c) = client.take() {
                        if !sent.is_null() {
                            let _ = c.publish(&V::Null);
                        }
                    }
                    id = new_id;
                    sent = V::Null;
                    next = Instant::now();
                }
                desired = value;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => (),
        }
        if id.is_empty() {
            status("off");
            continue;
        }
        if client.is_none() {
            if Instant::now() < next {
                continue;
            }
            next = Instant::now() + RETRY;
            let Some(socket) = connect() else {
                status("waiting");
                continue;
            };
            status("connecting");
            match Client::open(socket, &id) {
                Ok(c) => {
                    client = Some(c);
                    next = Instant::now();
                    sent = V::Null;
                    status("idle");
                    // Process changes queued while waiting for READY.
                    continue;
                }
                Err(_) => {
                    status("handshake");
                    continue;
                }
            }
        }
        let c = client.as_mut().unwrap();
        let result = if equivalent(&sent, &desired) {
            c.receive(true)
        } else if desired.is_null() || Instant::now() >= next {
            c.publish(&desired).map(|()| {
                sent = desired.clone();
                status(if sent.is_null() { "idle" } else { "sent" });
                next = Instant::now() + Duration::from_millis(2200);
            })
        } else {
            continue;
        };
        if let Err(e) = result {
            client = None;
            next = Instant::now() + RETRY;
            status(if e.kind() == io::ErrorKind::InvalidInput {
                "rejected"
            } else {
                "waiting"
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn player() -> V {
        json!({"status":"online","PlaybackStatus":"Playing","Position":15_000_000,
            "Metadata":{"xesam:title":"Трек","xesam:artist":["Лиса","Сова"],"xesam:album":"Закат",
            "mpris:length":120_000_000,"mpris:artUrl":"https://open.spotify.com/image/0123456789abcdef0123",
            "mpris:trackid":"/com/spotify/track/0123456789012345678901"}})
    }
    #[test]
    fn track_and_seek() {
        let mut p = player();
        let card = activity(&V::Null, &p, 100);
        assert_eq!(card["state"], "Лиса, Сова · Закат");
        assert_eq!(card["type"], 2);
        assert_eq!(
            card["buttons"][0]["url"],
            "https://open.spotify.com/track/0123456789012345678901"
        );
        assert_eq!(
            card["assets"]["large_image"],
            "https://i.scdn.co/image/0123456789abcdef0123"
        );
        assert_eq!(card["timestamps"], json!({"start":85,"end":205}));
        p["Position"] = json!(20_000_000);
        assert!(equivalent(&card, &activity(&V::Null, &p, 105)));
        assert!(!equivalent(&card, &activity(&V::Null, &p, 112)));
        p["PlaybackStatus"] = json!("Paused");
        assert!(activity(&V::Null, &p, 100).is_null());
        let paused = activity(&json!({"discordHidePaused":false}), &p, 100);
        assert!(paused["timestamps"].is_null());
        assert_eq!(paused["details"], "Пауза · Трек");
        p["status"] = json!("absent");
        assert!(activity(&json!({"discordHidePaused":false}), &p, 100).is_null());
    }
    #[test]
    fn privacy_and_links() {
        let mut p = player();
        let prefs = json!({"discordAlbum":false,"discordCover":false,"discordProgress":false,
            "discordText":"Мой текст","discordLink":false});
        let a = activity(&prefs, &p, 100);
        assert_eq!(a["state"], "Лиса, Сова · Мой текст");
        for s in ["Закат", "scdn", "spotify.com", "timestamps", "buttons"] {
            assert!(!a.to_string().contains(s));
        }
        p["Metadata"]["mpris:artUrl"] = json!("file:///private/cover");
        p["Metadata"]["mpris:trackid"] = json!("/com/spotify/local/private");
        p["Metadata"]["xesam:url"] = json!("https://example.com");
        let a = activity(&V::Null, &p, 100);
        assert!(a["buttons"].is_null());
        assert_eq!(a["assets"]["large_image"], LOGO);
        assert!(line(&"🦊".repeat(90)).len() <= 128);
        let (tx, rx) = mpsc::channel();
        Presence(tx).update(&prefs, &p, Instant::now());
        assert!(matches!(rx.recv().unwrap(),Request::Update(id,V::Null) if id.is_empty()));
    }

    fn packet(socket: &mut UnixStream, op: u32) -> V {
        let (code, data) = read_frame(socket, false).unwrap().unwrap();
        assert_eq!(code, op);
        serde_json::from_slice(&data).unwrap()
    }
    fn reply(socket: &mut UnixStream, body: V) {
        write_frame(socket, 1, body.to_string().as_bytes()).unwrap();
    }
    #[test]
    fn worker_handles_ping_and_clears_on_pause() {
        let (mut fake, app) = UnixStream::pair().unwrap();
        fake.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let (tx, rx) = mpsc::channel();
        let (st, states) = mpsc::channel();
        let thread = thread::spawn(move || {
            run(
                rx,
                || Some(app.try_clone().unwrap()),
                |s| st.send(s.to_string()).unwrap(),
            )
        });
        let rpc = Presence(tx);
        let prefs = json!({"discord":true,"discordId":"1234567890123456789"});
        let mut p = player();
        rpc.update(&prefs, &p, Instant::now());
        assert_eq!(
            packet(&mut fake, 0),
            json!({"client_id":"1234567890123456789","v":1})
        );
        write_frame(&mut fake, 3, b"ping").unwrap();
        assert_eq!(
            read_frame(&mut fake, false).unwrap().unwrap(),
            (4, b"ping".to_vec())
        );
        reply(&mut fake, json!({"evt":"READY"}));
        let set = packet(&mut fake, 1);
        assert_eq!(set["args"]["activity"]["details"], "Трек");
        reply(
            &mut fake,
            json!({"cmd":"SET_ACTIVITY","nonce":set["nonce"]}),
        );
        rpc.update(&prefs, &p, Instant::now());
        p["PlaybackStatus"] = json!("Paused");
        rpc.update(&prefs, &p, Instant::now());
        let clear = packet(&mut fake, 1);
        assert_eq!(
            clear["args"],
            json!({"pid":std::process::id(),"activity":null})
        );
        reply(
            &mut fake,
            json!({"cmd":"SET_ACTIVITY","nonce":clear["nonce"]}),
        );
        rpc.close();
        thread.join().unwrap();
        assert_eq!(
            states.try_iter().collect::<Vec<_>>(),
            ["connecting", "idle", "sent", "idle"]
        );
    }
    #[test]
    fn rejects_bad_handshake() {
        let (mut fake, app) = UnixStream::pair().unwrap();
        write_frame(&mut fake, 2, b"{}").unwrap();
        assert!(Client::open(app, "123456789012345678").is_err());
    }
}
