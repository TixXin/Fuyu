use std::path::PathBuf;

const NAME: &str = "Fuyu Next";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for library in ["mfplat.dll", "mfreadwrite.dll"] {
            println!("cargo::rustc-link-arg-bins=/DELAYLOAD:{library}");
        }
        println!("cargo::rustc-link-arg-bins=delayimp.lib");
    }
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).expect("cargo sets it"));
    let icon = folder("CARGO_MANIFEST_DIR").join("icons").join("icon.ico").to_string_lossy().replace('\\', "/");
    let version = env!("CARGO_PKG_VERSION");
    let part = |name: &str| std::env::var(name).unwrap_or_else(|_| "0".to_owned());
    let numbers = format!(
        "{},{},{},0",
        part("CARGO_PKG_VERSION_MAJOR"),
        part("CARGO_PKG_VERSION_MINOR"),
        part("CARGO_PKG_VERSION_PATCH")
    );
    let strings = [
        ("CompanyName", "TixXin"),
        ("FileDescription", NAME),
        ("FileVersion", version),
        ("InternalName", "fuyu"),
        ("LegalCopyright", "AGPL-3.0-only"),
        ("ProductName", NAME),
        ("ProductVersion", version),
    ]
    .map(|(key, value)| format!("      VALUE \"{key}\", \"{value}\"\n"))
    .concat();
    let resources = format!(
        "1 ICON \"{icon}\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nFILEOS 0x40004\nFILETYPE 0x1\n{{\n  BLOCK \"StringFileInfo\"\n  {{\n    BLOCK \"040904b0\"\n    {{\n{strings}    }}\n  }}\n  BLOCK \"VarFileInfo\"\n  {{\n    VALUE \"Translation\", 0x409, 1200\n  }}\n}}\n"
    );
    let script = folder("OUT_DIR").join("fuyu.rc");
    std::fs::write(&script, resources).expect("the resource script is written");
    embed_resource::compile(&script, embed_resource::NONE).manifest_required().expect("the resources are compiled");
}
