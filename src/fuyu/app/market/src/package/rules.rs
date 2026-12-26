use std::collections::BTreeMap;

use icu_normalizer::DecomposingNormalizerBorrowed;

use super::Refused;

const PROGRAMS: [&str; 32] = [
    "exe", "dll", "sys", "com", "scr", "cpl", "msi", "msix", "bat", "cmd", "ps1", "psm1", "vbs",
    "vbe", "wsf", "hta", "lnk", "reg", "jar", "so", "dylib", "node", "sh", "command", "app", "pkg",
    "dmg", "appimage", "deb", "rpm", "elf", "class",
];
const BUNDLE: &str = ".app";
const HEADS: [&[u8]; 11] = [
    b"MZ",
    b"\x7fELF",
    b"\xfe\xed\xfa\xce",
    b"\xfe\xed\xfa\xcf",
    b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
    b"\xca\xfe\xba\xbf",
    b"\xbf\xba\xfe\xca",
    b"#!",
];
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
const LONGEST: usize = 200;

fn refuse(name: &str, why: &'static str) -> Refused {
    Refused::Name {
        name: name.to_owned(),
        why,
    }
}

pub fn name(whole: &str) -> Result<(), Refused> {
    let path = whole.strip_suffix('/').unwrap_or(whole);
    if path.len() > LONGEST {
        return Err(refuse(whole, "it is too long"));
    }
    if whole
        .chars()
        .any(|letter| letter.is_control() || "\\:*?\"<>|".contains(letter))
    {
        return Err(refuse(whole, "it has a character file names may not have"));
    }
    for part in path.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_lowercase();
        let port = stem.chars().count() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.ends_with(|last: char| last.is_ascii_digit() || "¹²³".contains(last));
        match part {
            "" => return Err(refuse(whole, "it starts at the root or has an empty part")),
            "." | ".." => return Err(refuse(whole, "it leads somewhere else")),
            _ if part.eq_ignore_ascii_case("node_modules") => {
                return Err(refuse(whole, "node_modules has no use here"));
            }
            _ if part.ends_with(['.', ' ']) => {
                return Err(refuse(whole, "it ends in a dot or a space"));
            }
            _ if port || DEVICES.contains(&stem.as_str()) => {
                return Err(refuse(whole, "Windows keeps that name for a device"));
            }
            _ => {}
        }
    }
    Ok(())
}

fn folded(path: &str) -> String {
    let apart = DecomposingNormalizerBorrowed::new_nfd();
    let one_case = apart.normalize(path).to_uppercase().to_lowercase();
    apart.normalize(&one_case).into_owned()
}

#[derive(Default)]
pub struct Taken(BTreeMap<String, (String, bool)>);

impl Taken {
    pub fn add(&mut self, name: &str) -> Result<(), Refused> {
        let folder = name.ends_with('/');
        let path = name.trim_end_matches('/');
        for (at, _) in path.match_indices('/') {
            self.take(name, &path[..at], true, false)?;
        }
        self.take(name, path, folder, true)
    }

    fn take(&mut self, name: &str, path: &str, folder: bool, listed: bool) -> Result<(), Refused> {
        let Some((known, known_folder)) = self
            .0
            .insert(folded(path), (path.to_owned(), folder))
        else {
            return Ok(());
        };
        if known != path || !known_folder || !folder {
            let why = if listed && known == path {
                "it is there twice"
            } else {
                "it clashes with another name"
            };
            return Err(refuse(name, why));
        }
        Ok(())
    }
}

pub fn is_program(name: &str, content: &[u8]) -> bool {
    let ending = name
        .rsplit('/')
        .next()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, ending)| ending.to_lowercase());
    ending.is_some_and(|ending| PROGRAMS.contains(&ending.as_str()))
        || name
            .split('/')
            .any(|part| part.to_lowercase().ends_with(BUNDLE))
        || HEADS.iter().any(|head| content.starts_with(head))
}
