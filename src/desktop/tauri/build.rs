use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    link_common_controls();
    compile_macos_widgetkit_bridge();
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    if let Err(error) = tauri_build::try_build(attributes) {
        println!("{error:#}");
        std::process::exit(1);
    }
}

fn link_common_controls() {
    println!("cargo:rerun-if-changed=windows-app-manifest.xml");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("windows-app-manifest.xml");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    println!("cargo:rustc-link-arg=/DELAYLOAD:comctl32.dll");
    println!("cargo:rustc-link-arg=/DELAYLOAD:mfplat.dll");
    println!("cargo:rustc-link-arg=/DELAYLOAD:mfreadwrite.dll");
    println!("cargo:rustc-link-arg=delayimp.lib");
    println!("cargo:rustc-link-arg=/IGNORE:4199");
}

fn compile_macos_widgetkit_bridge() {
    println!("cargo:rerun-if-changed=macos/widgetkit_bridge.swift");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "macos" {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let swift_src = manifest_dir.join("macos/widgetkit_bridge.swift");
    let static_lib = out_dir.join("libfuyu_widgetkit_bridge.a");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "aarch64".to_string());
    let swift_arch = if target_arch == "x86_64" { "x86_64" } else { "arm64" };
    let swift_target = format!("{swift_arch}-apple-macosx15.0");

    let status = Command::new("xcrun")
        .args([
            "swiftc",
            "-parse-as-library",
            "-emit-library",
            "-static",
            "-O",
            "-target",
            &swift_target,
        ])
        .arg(&swift_src)
        .arg("-o")
        .arg(&static_lib)
        .status();

    match status {
        Ok(code) if code.success() => {}
        Ok(code) => {
            eprintln!("swiftc failed to compile widgetkit_bridge.swift with status {code}");
            std::process::exit(1);
        }
        Err(error) => {
            eprintln!("failed to run xcrun swiftc: {error}");
            std::process::exit(1);
        }
    }

    if let Ok(output) = Command::new("xcrun").args(["--find", "swiftc"]).output() {
        if output.status.success() {
            let swiftc_path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
            if let Some(toolchain_usr) = swiftc_path.parent().and_then(|bin| bin.parent()) {
                let swift_lib = toolchain_usr.join("lib/swift/macosx");
                if swift_lib.exists() {
                    println!("cargo:rustc-link-search=native={}", swift_lib.display());
                }
            }
        }
    }
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=fuyu_widgetkit_bridge");
    println!("cargo:rustc-link-lib=framework=WidgetKit");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=CoreFoundation");
}
