#[path = "../../native/core.rs"]
mod engine;
use gtk::glib::object::ObjectType;
use std::{
    ffi::{c_char, CStr, CString},
    sync::OnceLock,
};
use tauri::Manager;
static MAIN: OnceLock<tauri::WebviewWindow> = OnceLock::new();
#[tauri::command]
fn dispatch(message: String) {
    engine::dispatch(&message)
}
extern "C" fn evaluate(script: *const c_char) {
    if let Some(window) = MAIN.get() {
        let _ = window.eval(unsafe { CStr::from_ptr(script) }.to_string_lossy());
    }
}
extern "C" fn finish() {
    if let Some(window) = MAIN.get() {
        window.app_handle().exit(0)
    }
}
extern "C" {
    fn setup_window(
        w: *mut gtk::ffi::GtkWindow,
        eval: extern "C" fn(*const c_char),
        quit: extern "C" fn(),
        icon: *const c_char,
    );
}
fn main() {
    if engine::diagnose() {
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![dispatch])
        .setup(|app| {
            let win = app.get_webview_window("main").unwrap();
            let native = win.gtk_window()?;
            gtk::prelude::WidgetExt::set_size_request(&native, 360, 136);
            let icon = CString::new(engine::start().as_os_str().as_encoded_bytes())?;
            MAIN.set(win).ok();
            unsafe { setup_window(native.as_ptr().cast(), evaluate, finish, icon.as_ptr()) }
            Ok(())
        })
        .on_window_event(|_, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                engine::dispatch("close")
            }
        })
        .run(tauri::generate_context!())
        .expect("Не удалось запустить FoxMusic");
}
