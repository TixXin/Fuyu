use icu_normalizer::DecomposingNormalizerBorrowed;

pub(super) fn folded(name: &str) -> String {
    let nfd = DecomposingNormalizerBorrowed::new_nfd();
    let upper = nfd.normalize(name).to_uppercase();
    nfd.normalize(&upper.to_lowercase()).into_owned()
}

pub(super) fn component(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name.ends_with([' ', '.'])
        || name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return Err("文件名不合法 / invalid file name");
    }
    let base = name.split_once('.').map_or(name, |(base, _)| base).trim_end().to_ascii_uppercase();
    let number = base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT"));
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || number.is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
    {
        return Err("Windows 保留名 / reserved Windows device name");
    }
    Ok(())
}

pub(super) fn asset(name: &str, directory: bool) -> Result<(), &'static str> {
    let lower = name.to_lowercase();
    if matches!(lower.as_str(), "node_modules" | "src" | "target" | ".git" | "fuyu-signature.json") {
        return Err("资源里不能夹带源码目录、依赖或签名 / remove source folders, dependencies and signatures");
    }
    if lower.ends_with(".app") {
        return Err("资源里不能放应用 / application bundle in assets");
    }
    if directory {
        return Ok(());
    }
    let (base, ending) = lower.rsplit_once('.').unwrap_or((&lower, ""));
    if matches!(base, "preinstall" | "install" | "postinstall" | "setup" | "uninstall")
        && matches!(ending, "" | "py" | "pl" | "rb" | "bash" | "zsh" | "fish")
    {
        return Err("资源里不能放安装脚本 / installation script in assets");
    }
    match ending {
        "bat" | "cmd" | "command" | "hta" | "ps1" | "psm1" | "reg" | "sh" | "vbe" | "vbs" | "wsf"
        | "appimage" | "class" | "com" | "cpl" | "deb" | "dll" | "dmg" | "dylib" | "elf" | "exe"
        | "jar" | "lnk" | "msi" | "msix" | "node" | "pkg" | "rpm" | "scr" | "so" | "sys"
        | "mjs" | "wasm" | "cjs" | "js" | "ts" | "mts" | "rs" => {
            Err("资源里不能放程序或脚本 / program or script in assets")
        }
        "sig" | "asc" => Err("本地包不带签名 / remove signatures from local packages"),
        _ => Ok(()),
    }
}

pub(super) fn program(head: &[u8]) -> bool {
    matches!(head,
        [b'M', b'Z', ..] | [b'#', b'!', ..] | [0x7f, b'E', b'L', b'F']
        | [0xfe, 0xed, 0xfa, 0xce | 0xcf] | [0xce | 0xcf, 0xfa, 0xed, 0xfe]
        | [0xca, 0xfe, 0xba, 0xbe | 0xbf] | [0xbe | 0xbf, 0xba, 0xfe, 0xca]
    )
}
