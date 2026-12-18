use std::process::Command;
fn native(standalone: bool) {
    let out = std::env::var("OUT_DIR").unwrap();
    let mut pkg = Command::new("pkg-config");
    pkg.args([
        "--cflags",
        "--libs",
        "webkit2gtk-4.1",
        "ayatana-appindicator3-0.1",
        "json-glib-1.0",
        "sqlite3",
        "fftw3f",
        "libpipewire-0.3",
        "xcb",
    ]);
    let info = pkg.output().unwrap();
    assert!(
        info.status.success(),
        "{}",
        String::from_utf8_lossy(&info.stderr)
    );
    let mut cc = Command::new("cc");
    cc.args([
        "-std=gnu11",
        "-Wall",
        "-Wextra",
        "-Wno-unused-parameter",
        "-Werror=implicit-function-declaration",
        "-O2",
        "-fPIC",
        "-c",
        "../native/bridge.c",
        "-o",
        &format!("{out}/bridge.o"),
    ]);
    if standalone {
        cc.arg("-DSTANDALONE");
    }
    println!("cargo:rerun-if-changed=../native");
    println!("cargo:rustc-link-arg={out}/bridge.o");
    for flag in String::from_utf8(info.stdout).unwrap().split_whitespace() {
        if flag.starts_with("-l") || flag.starts_with("-L") {
            println!("cargo:rustc-link-arg={flag}");
        } else {
            cc.arg(flag);
        }
    }
    assert!(cc.status().unwrap().success());
}
