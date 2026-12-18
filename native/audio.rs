use super::*;
use std::ffi::c_void;
extern "C" {
    fn capture_start(serial: u64) -> *mut c_void;
    fn capture_close(a: *mut c_void);
    fn capture_read(a: *mut c_void, buf: *mut f32) -> i32;
    fn capture_status(a: *mut c_void) -> i32;
    fn spectrum(buf: *const f32, rate: i32, bands: i32, result: *mut f32);
}

// PipeWire's registry omits some client properties. When direct discovery
// fails, query pipewire-pulse once for the exact object serial, never a sink.
fn choose_serial(entries: &[V]) -> Option<u64> {
    let mut found = entries
        .iter()
        .filter(|v| eq::spotify(v) && v["corked"] != true);
    let id = &found.next()?["properties"]["object.serial"];
    if found.next().is_some() {
        return None;
    }
    id.as_u64()
        .or_else(|| strval(id).parse().ok())
        .filter(|n| *n != 0)
}
fn pulse_serial() -> Option<u64> {
    choose_serial(&eq::list("sink-inputs").ok()?)
}
fn reason(status: i32) -> &'static str {
    match status {
        0 => "Нет подключения к PipeWire",
        1 => "Поток Spotify не найден. Выберите этот компьютер в Spotify.",
        2 => "У Spotify нет выходного аудиопорта",
        3 => "PipeWire не открыл порт визуализатора",
        4 => "PipeWire не соединил аудиопорты",
        _ => "Порты найдены, но звук от Spotify не поступает",
    }
}

struct Capture(*mut c_void);
impl Capture {
    fn new(serial: u64) -> Self {
        Self(unsafe { capture_start(serial) })
    }
    fn status(&self) -> i32 {
        unsafe { capture_status(self.0) }
    }
    fn read(&self, pcm: &mut [f32; 4096]) -> i32 {
        if self.0.is_null() {
            return 0;
        }
        unsafe { capture_read(self.0, pcm.as_mut_ptr()) }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        unsafe { capture_close(self.0) }
    }
}

pub fn worker() -> Sender<Option<V>> {
    let (tx, rx) = mpsc::channel::<Option<V>>();
    thread::spawn(move || {
        let mut cap = None;
        let mut cfg = V::Null;
        let mut pcm = [0f32; 4096];
        let mut last = Instant::now();
        let mut sound = last;
        let mut tried_serial = false;
        let mut state = "";
        let mut update = |next: &'static str| {
            if next != state {
                state = next;
                send("audio", json!(next));
            }
        };
        loop {
            let fps = if flag(&cfg["eco"]) {
                12
            } else {
                num(&cfg["fps"]).clamp(10, 60)
            };
            let timeout = if cap.is_none() {
                Duration::from_secs(5)
            } else if last.elapsed().as_secs() >= 1 {
                Duration::from_millis(150)
            } else {
                Duration::from_micros(1000000 / fps as u64)
            };
            match rx.recv_timeout(timeout) {
                Ok(Some(v)) => cfg = v,
                Ok(None) => {
                    cap = None;
                    cfg = V::Null;
                    update("idle");
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
            if cfg.is_null() {
                continue;
            }
            if cap.is_none() {
                let next = Capture::new(0);
                if next.0.is_null() {
                    update(reason(0));
                    continue;
                }
                cap = Some(next);
                tried_serial = false;
                last = Instant::now();
                sound = last;
                update("connecting");
            }
            let capture = cap.as_ref().unwrap();
            let rate = capture.read(&mut pcm);
            if rate <= 0 {
                if last.elapsed().as_secs() < 1 {
                    continue;
                }
                let status = capture.status();
                if !tried_serial {
                    tried_serial = true;
                    if let Some(serial) = pulse_serial() {
                        drop(cap.take());
                        cap = Some(Capture::new(serial));
                        last = Instant::now();
                        continue;
                    }
                }
                update(reason(status));
                if last.elapsed().as_secs() >= 15 {
                    cap = None;
                }
                continue;
            }
            last = Instant::now();
            if pcm.iter().any(|v| v.abs() > 0.00001) {
                sound = last
            }
            if sound.elapsed().as_secs() >= 1 {
                update("Поток подключён, но в нём тишина");
                continue;
            }
            update("active");
            let data: Vec<f32> = if cfg["mode"] == 1 {
                pcm[3072..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p.iter().sum::<f32>() * 0.25)
                    .collect()
            } else {
                let mut result = vec![0.; num(&cfg["bands"]).clamp(12, 96) as usize];
                unsafe { spectrum(pcm.as_ptr(), rate, result.len() as i32, result.as_mut_ptr()) }
                result
            };
            send(
                "frame",
                json!(data
                    .into_iter()
                    .map(|n| (n * 1000.) as i32)
                    .collect::<Vec<_>>()),
            );
        }
    });
    tx
}
#[test]
fn frequency() {
    let mut samples = [0f32; 4096];
    let mut bins = [0f32; 48];
    for (i, s) in samples.iter_mut().enumerate() {
        *s = (2. * std::f32::consts::PI * 1000. * i as f32 / 48000.).sin();
    }
    unsafe { spectrum(samples.as_ptr(), 48000, 48, bins.as_mut_ptr()) };
    let peak = (0..48)
        .max_by(|a, b| bins[*a].total_cmp(&bins[*b]))
        .unwrap();
    assert_eq!(peak, 26);
    assert!(bins[peak] > 0.95);
    unsafe { spectrum([0.; 4096].as_ptr(), 48000, 48, bins.as_mut_ptr()) };
    assert_eq!(bins, [0.; 48]);
}
pub fn probe() -> &'static str {
    let mut cap = Capture::new(0);
    if cap.0.is_null() {
        return reason(0);
    }
    let mut pcm = [0.; 4096];
    for pass in 0..2 {
        thread::sleep(Duration::from_millis(850));
        if cap.read(&mut pcm) > 0 {
            if pcm.iter().any(|v| v.abs() > 0.00001) {
                return "поступает звук Spotify";
            }
            return "поток подключён, но в нём тишина";
        }
        if pass == 0 {
            let Some(serial) = pulse_serial() else { break };
            drop(cap);
            cap = Capture::new(serial);
        }
    }
    reason(cap.status())
}
#[test]
fn only_active_spotify() {
    let app = json!({"properties":{"application.process.binary":"spotify","object.serial":"102"}});
    let browser = json!({"properties":{"application.name":"Browser","object.serial":"101"}});
    let mut stopped = app.clone();
    stopped["corked"] = json!(true);
    assert_eq!(choose_serial(&[browser.clone(), stopped]), None);
    assert_eq!(choose_serial(&[browser, app.clone()]), Some(102));
    assert_eq!(choose_serial(&[app.clone(), app]), None);
}
