#![allow(
    clippy::print_stdout,
    reason = "build-скрипт передаёт директивы Cargo через stdout"
)]

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let profile = detect_profile();
    println!("cargo:rustc-env=HARNESS_BUILD_PROFILE={profile}");

    let rustc_version = detect_rustc_version();
    println!("cargo:rustc-env=HARNESS_RUSTC_VERSION={rustc_version}");
}

fn detect_profile() -> String {
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let path = PathBuf::from(out_dir);
        for ancestor in path.ancestors() {
            if ancestor.file_name().and_then(|name| name.to_str()) == Some("build")
                && let Some(profile) = ancestor
                    .parent()
                    .and_then(|dir| dir.file_name())
                    .and_then(|name| name.to_str())
                && !profile.is_empty()
            {
                return profile.to_owned();
            }
        }
    }
    std::env::var("PROFILE").unwrap_or_else(|_| "unknown".to_owned())
}

fn detect_rustc_version() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    Command::new(rustc)
        .arg("-V")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}
