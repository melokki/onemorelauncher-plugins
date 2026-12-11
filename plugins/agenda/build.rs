//! Link the platform calendar adapter into the existing single-file plugin package.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(agenda_eds)");
    println!("cargo:rustc-check-cfg=cfg(agenda_local_date)");
    println!("cargo:rerun-if-changed=native/local_date.c");
    build_local_date();
    println!("cargo:rerun-if-changed=native/eds.c");
    println!("cargo:rerun-if-env-changed=AGENDA_REQUIRE_EDS");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_LIBDIR");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_SYSROOT_DIR");
    println!("cargo:rerun-if-changed=native/eventkit.m");
    println!("cargo:rerun-if-changed=native/Info.plist");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    if matches!(env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("linux")) {
        build_eds();
        return;
    }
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
    println!("cargo:rustc-link-lib=framework=AppKit");
    println!("cargo:rustc-link-lib=objc");
    // Pass linker arguments separately to preserve paths containing spaces.
    for arg in ["-sectcreate", "__TEXT", "__info_plist"] {
        println!("cargo:rustc-link-arg-bin=oml-plugin-agenda=-Xlinker");
        println!("cargo:rustc-link-arg-bin=oml-plugin-agenda={arg}");
    }
    println!("cargo:rustc-link-arg-bin=oml-plugin-agenda=-Xlinker");
    println!("cargo:rustc-link-arg-bin=oml-plugin-agenda={}", root.join("native/Info.plist").display());
}

// Optional native build: an unsupported build still installs and explains setup.
// Avoid accidentally linking host libraries during cross-compilation.
fn build_eds() {
    let required = env::var_os("AGENDA_REQUIRE_EDS").is_some_and(|v| v == "1");
    let packages = ["libecal-2.0 >= 3.34", "libedataserver-1.2", "json-glib-1.0", "glib-2.0 >= 2.68"];
    let flags = |kind: &str| -> Option<Vec<String>> {
        let output = Command::new("pkg-config").arg(kind).args(packages).output().ok()?;
        if !output.status.success() { return None; }
        // Distribution package paths are conventional whitespace-free paths.
        let text = String::from_utf8(output.stdout).ok()?;
        if text.contains('\\') || text.contains('"') || text.contains('\'') { return None; }
        Some(text.split_whitespace().map(str::to_owned).collect())
    };
    let available = env::var_os("HOST") == env::var_os("TARGET");
    let (Some(cflags), Some(libs)) = (available.then(|| flags("--cflags")).flatten(), available.then(|| flags("--libs")).flatten()) else {
        assert!(!required, "Agenda requires native libecal-2.0, libedataserver-1.2 and json-glib development packages");
        println!("cargo:warning=Agenda Linux calendar adapter disabled: install EDS development packages and rebuild");
        return;
    };
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    let object = out.join("agenda_eds.o");
    let archive = out.join("libagenda_eds.a");
    let status = Command::new("cc").args(["-std=gnu11", "-O2", "-fPIC", "-Wall", "-Wextra", "-Werror=implicit-function-declaration"])
        .args(cflags).arg("-c").arg(root.join("native/eds.c")).arg("-o").arg(&object)
        .status().expect("C compiler required for Linux calendar adapter");
    assert!(status.success(), "EDS adapter compilation failed");
    let status = Command::new("ar").arg("crs").arg(&archive).arg(&object).status().expect("ar required");
    assert!(status.success(), "EDS adapter archive failed");
    println!("cargo:rustc-cfg=agenda_eds");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=agenda_eds");
    for flag in libs {
        if let Some(path) = flag.strip_prefix("-L") { println!("cargo:rustc-link-search=native={path}"); }
        else if let Some(lib) = flag.strip_prefix("-l") { println!("cargo:rustc-link-lib={lib}"); }
        else { println!("cargo:rustc-link-arg={flag}"); }
    }
}

// Independent of optional EDS and EventKit authorization. Native Linux builds
// and the existing macOS target architectures use the platform C compiler.
fn build_local_date() {
    let os = env::var("CARGO_CFG_TARGET_OS").expect("target OS");
    let (mut cc, mut ar) = match os.as_str() {
        "macos" => {
            let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
                Ok("aarch64") => "arm64",
                Ok("x86_64") => "x86_64",
                _ => panic!("Unsupported macOS architecture for local date"),
            };
            let mut cc = Command::new("xcrun");
            cc.args(["--sdk", "macosx", "clang", "-arch", arch]);
            let mut ar = Command::new("xcrun");
            ar.args(["--sdk", "macosx", "ar"]);
            (cc, ar)
        }
        "linux" if env::var_os("HOST") == env::var_os("TARGET") => (Command::new("cc"), Command::new("ar")),
        _ => return,
    };
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    let object = out.join("agenda_local_date.o");
    let archive = out.join("libagenda_local_date.a");
    assert!(cc.args(["-std=c11", "-O2", "-fPIC", "-Wall", "-Wextra", "-Werror", "-c"])
        .arg(root.join("native/local_date.c")).arg("-o").arg(&object).status().expect("C compiler required for local date").success(),
        "Local date adapter compilation failed");
    assert!(ar.arg("crs").arg(&archive).arg(&object).status().expect("ar required").success(),
        "Local date adapter archive failed");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=agenda_local_date");
    println!("cargo:rustc-cfg=agenda_local_date");
}
