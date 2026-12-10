//! Link a small Apple SDK adapter into the existing single-file plugin package.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=native/eventkit.m");
    println!("cargo:rerun-if-changed=native/Info.plist");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    if !matches!(env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("macos")) {
        return;
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => panic!("Unsupported macOS architecture for EventKit"),
    };
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    let object = out.join("agenda_eventkit.o");
    let archive = out.join("libagenda_eventkit.a");
    let status = Command::new("xcrun")
        .args(["--sdk", "macosx", "clang", "-arch", arch, "-fobjc-arc", "-fblocks", "-Wall", "-Wextra", "-c"])
        .arg(root.join("native/eventkit.m"))
        .arg("-o")
        .arg(&object)
        .status()
        .expect("Xcode Command Line Tools are required to build Agenda on macOS");
    assert!(status.success(), "EventKit adapter compilation failed");
    let status = Command::new("xcrun")
        .args(["--sdk", "macosx", "ar", "crs"])
        .arg(&archive)
        .arg(&object)
        .status()
        .expect("Could not archive EventKit adapter");
    assert!(status.success(), "EventKit adapter archive failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=agenda_eventkit");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=EventKit");
    println!("cargo:rustc-link-lib=objc");
    // Pass linker arguments separately to preserve paths containing spaces.
    for arg in ["-sectcreate", "__TEXT", "__info_plist"] {
        println!("cargo:rustc-link-arg-bin=oml-plugin-agenda=-Xlinker");
        println!("cargo:rustc-link-arg-bin=oml-plugin-agenda={arg}");
    }
    println!("cargo:rustc-link-arg-bin=oml-plugin-agenda=-Xlinker");
    println!("cargo:rustc-link-arg-bin=oml-plugin-agenda={}", root.join("native/Info.plist").display());
}
