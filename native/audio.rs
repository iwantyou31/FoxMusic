use super::*;
use std::ffi::c_void;
extern "C" {
    fn capture_start() -> *mut c_void;
    fn capture_close(a: *mut c_void);
    fn capture_read(a: *mut c_void, buf: *mut f32) -> i32;
    fn spectrum(buf: *const f32, rate: i32, bands: i32, result: *mut f32);
}
pub fn worker() -> Sender<Option<V>> {
    let (tx, rx) = mpsc::channel::<Option<V>>();
    thread::spawn(move || {
        let mut cap: *mut c_void = std::ptr::null_mut();
        let mut cfg = V::Null;
        let mut pcm = [0f32; 4096];
        let mut last = Instant::now();
        let mut state = false;
        loop {
            let fps = if flag(&cfg["eco"]) {
                12
            } else {
                num(&cfg["fps"]).clamp(10, 60)
            };
            match rx.recv_timeout(Duration::from_micros(if cap.is_null() {
                5000000
            } else {
                1000000 / fps as u64
            })) {
                Ok(Some(v)) => cfg = v,
                Ok(None) => {
                    unsafe { capture_close(cap) };
                    cap = std::ptr::null_mut();
                    cfg = V::Null;
                    state = false;
                    send("audio", json!(false));
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
            if cfg.is_null() {
                continue;
            }
            if cap.is_null() {
                cap = unsafe { capture_start() };
                last = Instant::now();
                if cap.is_null() {
                    send("audio", json!(false));
                    continue;
                }
            }
            let rate = unsafe { capture_read(cap, pcm.as_mut_ptr()) };
            if rate <= 0 {
                if last.elapsed().as_secs() >= 1 && state {
                    state = false;
                    send("audio", json!(false))
                }
                if last.elapsed().as_secs() > 12 {
                    unsafe { capture_close(cap) };
                    cap = std::ptr::null_mut();
                }
                continue;
            }
            last = Instant::now();
            if !state {
                state = true;
                send("audio", json!(true))
            }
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
        unsafe { capture_close(cap) }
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
    unsafe {
        let cap = capture_start();
        if cap.is_null() {
            return "нет подключения";
        }
        thread::sleep(Duration::from_millis(650));
        let mut pcm = [0.; 4096];
        let rate = capture_read(cap, pcm.as_mut_ptr());
        capture_close(cap);
        if rate > 0 {
            "поступают данные Spotify"
        } else {
            "порт Spotify не передаёт данные"
        }
    }
}
