#[path = "../../native/core.rs"]
mod engine;
use std::ffi::{c_char, CString};
extern "C" {
    fn gui(html: *const c_char, icon: *const c_char);
}
fn main() {
    if engine::diagnose() {
        return;
    }
    let icon = engine::start();
    let html = CString::new(include_str!("../../dist/standalone.html")).unwrap();
    let path = CString::new(icon.as_os_str().as_encoded_bytes()).unwrap();
    unsafe { gui(html.as_ptr(), path.as_ptr()) }
}
