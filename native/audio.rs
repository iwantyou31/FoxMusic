use super::*;
use std::ffi::c_void;
extern "C" {
    fn capture_start(serial: u64) -> *mut c_void;
    fn capture_close(a: *mut c_void);
    fn capture_read(a: *mut c_void, buf: *mut f32) -> i32;
    fn capture_status(a: *mut c_void) -> i32;
    fn spectrum(buf: *const f32, rate: i32, bands: i32, result: *mut f32);
}

pub enum Request {
    Configure(Option<V>),
    Source(u64),
}
fn report_choices(outputs: &[streams::Output]) {
    let choices: Vec<V> = outputs
        .iter()
        .filter(|s| s.available())
        .map(|s| json!({"serial":s.serial.to_string(),"label":s.label()}))
        .collect();
    send("audioChoices", json!(choices));
}
fn reason(status: i32) -> &'static str {
    match status {
        0 => "Нет подключения к PipeWire",
        1 => "Не удалось определить поток Spotify",
        2 => "У Spotify нет выходного аудиопорта",
        3 => "PipeWire не открыл порт визуализатора",
        4 => "PipeWire не соединил аудиопорты",
        _ => "Порты найдены, но звук не поступает",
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

pub fn worker() -> Sender<Request> {
    let (tx, rx) = mpsc::channel::<Request>();
    thread::spawn(move || {
        let mut cap = None;
        let mut manual = 0;
        let mut selected_name = String::new();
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
                Ok(Request::Source(id)) => {
                    if cfg.is_null() {
                        continue;
                    }
                    if id != 0 {
                        let outputs = streams::inspect(false);
                        report_choices(&outputs);
                        let Some(selected) =
                            outputs.iter().find(|s| s.serial == id && s.available())
                        else {
                            error("Этот поток уже недоступен. Включите музыку и выберите источник снова.");
                            continue;
                        };
                        selected_name = selected.label();
                        send("audioSelected", json!(selected_name));
                    } else {
                        send("audioSelected", V::Null);
                    }
                    manual = id;
                    drop(cap.take());
                    let chosen = Capture::new(manual);
                    if chosen.0.is_null() {
                        update(reason(0));
                        continue;
                    }
                    cap = Some(chosen);
                    last = Instant::now();
                    sound = last;
                    tried_serial = false;
                    update("connecting");
                }
                Ok(Request::Configure(Some(v))) => cfg = v,
                Ok(Request::Configure(None)) => {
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
                // PipeWire can reuse a serial after a server restart. Revalidate any
                // previous choice before resuming after pause or a reconnect.
                if manual != 0
                    && !streams::inspect(false)
                        .iter()
                        .any(|s| s.serial == manual && s.label() == selected_name && !s.excluded)
                {
                    manual = 0;
                    send("audioSelected", V::Null);
                }
                let next = Capture::new(manual);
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
                    let outputs = streams::inspect(false);
                    report_choices(&outputs);
                    if manual != 0 && !outputs.iter().any(|s| s.serial == manual && s.available()) {
                        manual = 0;
                        send("audioSelected", V::Null);
                        cap = None;
                        continue;
                    }
                    if manual == 0 {
                        if let Some(serial) = streams::select(&outputs) {
                            drop(cap.take());
                            let discovered = Capture::new(serial);
                            if discovered.0.is_null() {
                                update(reason(0));
                                continue;
                            }
                            cap = Some(discovered);
                            last = Instant::now();
                            continue;
                        }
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
    let outputs = streams::inspect(true);
    let explicit = std::env::args().skip_while(|v| v != "--stream").nth(1);
    let serial = if let Some(ref id) = explicit {
        let Some(chosen) = outputs
            .iter()
            .find(|s| s.available() && s.serial.to_string() == *id)
        else {
            return "Запрошенный поток недоступен или приостановлен";
        };
        println!("Проверка выбранного выхода · {}", chosen.label());
        chosen.serial
    } else {
        streams::select(&outputs).unwrap_or_default()
    };
    let cap = Capture::new(serial);
    if cap.0.is_null() {
        return reason(0);
    }
    let mut pcm = [0.; 4096];
    let mut silence = false;
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(120));
        if cap.read(&mut pcm) > 0 {
            if pcm.iter().any(|v| v.abs() > 0.00001) {
                return if explicit.is_some() {
                    "поступает звук выбранного приложения"
                } else {
                    "поступает звук Spotify"
                };
            }
            silence = true;
        }
    }
    if silence {
        return "поток подключён, но в нём тишина";
    }
    let status = cap.status();
    if status == 1 && outputs.iter().any(|s| s.available()) {
        return "Выберите выход приложения в визуализаторе или проверьте его через --diagnose --stream НОМЕР";
    }
    reason(status)
}
