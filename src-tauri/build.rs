include!("../native/build.rs");
fn main() {
    native(false);
    tauri_build::build()
}
