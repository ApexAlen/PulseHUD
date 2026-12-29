use std::{env, path::PathBuf, process::Command};
fn main() {
    if env::var_os("CARGO_FEATURE_INSTALLER").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=assets");
    let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("pulse.o");
    assert!(Command::new("windres.exe")
        .args(["-i", "assets/pulse.rc", "-O", "coff", "-o"])
        .arg(&obj)
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg-bin=PulseHUD={}", obj.display());
}
