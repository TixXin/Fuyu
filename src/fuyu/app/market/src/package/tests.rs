use std::io::Write;

use flate2::{Compression, Crc, write::DeflateEncoder};

use super::*;
use crate::node::Failure;

#[derive(Clone)]
struct Piece {
    name: Vec<u8>,
    local_name: Option<Vec<u8>>,
    content: Vec<u8>,
    method: u16,
    flags: u16,
    mode: u32,
    size: Option<u32>,
}

fn piece(name: &str, content: &[u8]) -> Piece {
    let method = if content.is_empty() { 0 } else { 8 };
    Piece {
        name: name.into(),
        local_name: None,
        content: content.to_vec(),
        method,
        flags: 1 << 11,
        mode: 0,
        size: None,
    }
}

fn put(to: &mut Vec<u8>, numbers: &[(u32, usize)]) {
    for (number, size) in numbers {
        to.extend(&number.to_le_bytes()[..*size]);
    }
}

fn zip(pieces: &[Piece]) -> Vec<u8> {
    let (mut all, mut table) = (Vec::new(), Vec::new());
    for piece in pieces {
        let packed = if piece.method == 8 {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
            encoder.write_all(&piece.content).unwrap();
            encoder.finish().unwrap()
        } else {
            piece.content.clone()
        };
        let mut crc = Crc::new();
        crc.update(&piece.content);
        let size = piece.size.unwrap_or(piece.content.len() as u32);
        let sizes = [(crc.sum(), 4), (packed.len() as u32, 4), (size, 4)];
        let offset = all.len() as u32;
        let local = piece.local_name.as_ref().unwrap_or(&piece.name);
        put(
            &mut all,
            &[
                (0x0403_4b50, 4),
                (20, 2),
                (piece.flags.into(), 2),
                (piece.method.into(), 2),
                (0, 4),
            ],
        );
        put(&mut all, &sizes);
        put(&mut all, &[(local.len() as u32, 2), (0, 2)]);
        all.extend(local);
        all.extend(&packed);
        put(
            &mut table,
            &[
                (0x0201_4b50, 4),
                (0x0314, 2),
                (20, 2),
                (piece.flags.into(), 2),
                (piece.method.into(), 2),
                (0, 4),
            ],
        );
        put(&mut table, &sizes);
        put(
            &mut table,
            &[
                (piece.name.len() as u32, 2),
                (0, 2),
                (0, 2),
                (0, 2),
                (0, 2),
                (piece.mode << 16, 4),
                (offset, 4),
            ],
        );
        table.extend(&piece.name);
    }
    let start = all.len() as u32;
    let count = pieces.len() as u32;
    all.extend(&table);
    put(
        &mut all,
        &[
            (0x0605_4b50, 4),
            (0, 2),
            (0, 2),
            (count, 2),
            (count, 2),
            (table.len() as u32, 4),
            (start, 4),
            (0, 2),
        ],
    );
    all
}

fn open(bytes: &[u8]) -> (tempfile::TempDir, Result<(), Refused>) {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("a.fuyu");
    fs::write(&file, bytes).unwrap();
    let result = unpack(&file, &home.path().join("out"));
    (home, result)
}

fn refused(pieces: &[Piece]) -> Refused {
    let (_home, result) = open(&zip(pieces));
    result.unwrap_err()
}

#[test]
fn an_ordinary_package_comes_out_as_it_went_in() {
    let big = vec![7; 300_000];
    let pieces = [
        piece("plugin.toml", b"id"),
        piece("assets/", b""),
        piece("assets/图.svg", &big),
        piece("assets/empty", b""),
    ];
    let (home, result) = open(&zip(&pieces));
    result.unwrap();
    let out = home.path().join("out");
    assert_eq!(fs::read(out.join("plugin.toml")).unwrap(), b"id");
    assert_eq!(fs::read(out.join("assets/图.svg")).unwrap(), big);
    assert_eq!(fs::read(out.join("assets/empty")).unwrap(), b"");
}

#[test]
fn names_that_lead_elsewhere_are_refused() {
    let names = [
        "../x",
        "a/../../x",
        "/x",
        "a//b",
        "C:/x",
        "a\\b",
        "x:stream",
        "./x",
        "a/.",
        "nul",
        "a/CON.txt",
        "com1",
        "lpt¹.txt",
        "x.",
        "x ",
        "a\nb",
        "node_modules/x",
        "dist/Node_Modules/x",
        "aux /x",
        "a?",
    ];
    for name in names {
        let found = refused(&[piece(name, b"x")]);
        assert!(matches!(found, Refused::Name { .. }), "{name:?}: {found:?}");
    }
}

#[test]
fn two_files_never_land_in_one_place() {
    for names in [
        ["a.txt", "A.TXT"],
        ["a.txt", "a.txt"],
        ["a", "a/b"],
        ["a/b", "a"],
        ["X/one", "x/two"],
        ["É", "é"],
        ["ς.txt", "σ.txt"],
        ["\u{e9}.svg", "e\u{301}.svg"],
        ["\u{c9}/a", "e\u{301}/b"],
        ["\u{ac00}.md", "\u{1100}\u{1161}.md"],
    ] {
        let found = refused(&names.map(|name| piece(name, b"x")));
        assert!(
            matches!(found, Refused::Name { .. }),
            "{names:?}: {found:?}"
        );
    }
}

#[test]
fn programs_and_links_are_refused() {
    for (name, content) in [
        ("run.EXE", &b"x"[..]),
        ("a.dll", b"x"),
        ("innocent.txt", b"MZ\x90"),
        ("tool", b"\x7fELF"),
        ("x.svg", b"#!/bin/sh"),
        ("fat", b"\xca\xfe\xba\xbf"),
        ("tool.dmg", b"x"),
        ("Tool.app/Contents/Info.plist", b"x"),
    ] {
        assert_eq!(
            refused(&[piece(name, content)]),
            Refused::Program(name.into())
        );
    }
    let link = Piece {
        mode: 0o120_777,
        ..piece("link", b"/etc/passwd")
    };
    assert!(matches!(refused(&[link]), Refused::Name { .. }));
    let plain = Piece {
        mode: 0o100_644,
        ..piece("plain", b"x")
    };
    open(&zip(&[plain])).1.unwrap();
}

#[test]
fn what_the_format_can_do_but_a_package_may_not() {
    assert_eq!(
        refused(&[Piece {
            flags: 1,
            ..piece("a", b"x")
        }]),
        Refused::Unsupported("encryption")
    );
    assert!(matches!(
        refused(&[Piece {
            method: 12,
            ..piece("a", b"x")
        }]),
        Refused::Unsupported(_)
    ));
    assert_eq!(
        refused(&[Piece {
            size: Some(u32::MAX),
            ..piece("a", b"x")
        }]),
        Refused::Unsupported("zip64")
    );
    let foreign = Piece {
        name: vec![0xb0, 0xa1],
        flags: 0,
        ..piece("", b"x")
    };
    assert!(matches!(refused(&[foreign]), Refused::Unsupported(_)));
    let mut volumes = zip(&[piece("a", b"x")]);
    let end = volumes.len() - 22;
    volumes[end + 4] = 1;
    assert_eq!(
        open(&volumes).1,
        Err(Refused::Unsupported("more than one volume"))
    );
}

#[test]
fn a_package_that_lies_or_was_cut_is_refused() {
    let whole = zip(&[
        piece("plugin.toml", b"hello hello hello"),
        piece("b", b"second"),
    ]);
    for end in 0..whole.len() {
        assert!(open(&whole[..end]).1.is_err(), "cut at {end}");
    }
    for size in [1, 16, 18] {
        assert!(matches!(
            refused(&[Piece {
                size: Some(size),
                ..piece("a", b"hello hello hello")
            }]),
            Refused::Damaged(_)
        ));
    }
    let other = Piece {
        local_name: Some(b"b".to_vec()),
        ..piece("a", b"x")
    };
    assert!(matches!(refused(&[other]), Refused::Damaged(_)));
    let stored = Piece {
        method: 0,
        ..piece("a", b"content")
    };
    let mut changed = zip(&[stored]);
    let at = changed
        .windows(7)
        .position(|part| part == b"content")
        .unwrap();
    changed[at] = b'C';
    assert!(matches!(open(&changed).1, Err(Refused::Damaged(_))));
}

struct FullDisk;

impl Write for FullDisk {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::StorageFull.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_disk_is_not_mistaken_for_a_damaged_package() {
    let bytes = zip(&[piece("a", b"content")]);
    let archive = Archive::read(&bytes).unwrap();
    let poured = archive.pour::<Failure>(&archive.entries[0], &mut FullDisk);
    assert_eq!(poured, Err(Failure::DiskFull));
}

fn with_sizes_after(content: &[u8], told: [u32; 3], marked: bool) -> Vec<u8> {
    let made = zip(&[Piece { method: 0, flags: 1 << 11 | 1 << 3, ..piece("a", content) }]);
    let table = made.windows(4).position(|part| part == b"PK\x01\x02").unwrap();
    let mut all = made[..table].to_vec();
    all[14..26].fill(0);
    if marked {
        all.extend(0x0807_4b50_u32.to_le_bytes());
    }
    all.extend(told.iter().flat_map(|number| number.to_le_bytes()));
    let start = all.len() as u32;
    all.extend(&made[table..]);
    let at = all.len() - 6;
    all[at..at + 4].copy_from_slice(&start.to_le_bytes());
    all
}

#[test]
fn both_places_that_describe_a_file_have_to_agree() {
    let whole = zip(&[Piece { method: 0, ..piece("a", b"content") }]);
    for at in 14..26 {
        let mut changed = whole.clone();
        changed[at] ^= 1;
        assert!(matches!(open(&changed).1, Err(Refused::Damaged(_))), "byte {at}");
    }
    for flag in [1 << 3, 1 << 11] {
        let mut changed = whole.clone();
        let flags = (u16::from_le_bytes([changed[6], changed[7]]) ^ flag).to_le_bytes();
        changed[6..8].copy_from_slice(&flags);
        assert!(matches!(open(&changed).1, Err(Refused::Damaged(_))), "flag {flag}");
    }
    let mut crc = Crc::new();
    crc.update(b"content");
    for marked in [true, false] {
        let truth = [crc.sum(), 7, 7];
        assert_eq!(open(&with_sizes_after(b"content", truth, marked)).1, Ok(()));
        for wrong in 0..3 {
            let mut told = truth;
            told[wrong] ^= 1;
            let changed = with_sizes_after(b"content", told, marked);
            assert!(matches!(open(&changed).1, Err(Refused::Damaged(_))), "number {wrong}");
        }
    }
}

#[test]
fn nothing_hides_between_the_files() {
    let hidden = zip(&[piece("hidden", b"x")]);
    let hidden = &hidden[..hidden.windows(4).position(|part| part == b"PK\x01\x02").unwrap()];
    let whole = zip(&[piece("a", b"x")]);
    let table = whole.windows(4).position(|part| part == b"PK\x01\x02").unwrap();
    let mut stuffed = [&whole[..table], hidden, &whole[table..]].concat();
    let at = stuffed.len() - 6;
    let start = (table + hidden.len()) as u32;
    stuffed[at..at + 4].copy_from_slice(&start.to_le_bytes());
    assert_eq!(open(&stuffed).1, Err(Refused::Damaged("some of it belongs to no file")));
}

#[test]
fn any_single_changed_byte_is_refused_or_harmless() {
    let whole = zip(&[
        piece("plugin.toml", b"hello hello hello"),
        piece("b", b"second"),
    ]);
    for at in 0..whole.len() {
        for flip in [0x01, 0x80, 0xff] {
            let mut changed = whole.clone();
            changed[at] ^= flip;
            let (home, result) = open(&changed);
            if result.is_ok() {
                let kept = fs::read_dir(home.path().join("out")).unwrap().count();
                assert_eq!(kept, 2, "byte {at}");
            }
            assert_eq!(
                fs::read_dir(home.path())
                    .unwrap()
                    .filter(|entry| entry.as_ref().unwrap().file_name() != "out")
                    .count(),
                1
            );
        }
    }
}

#[test]
fn too_much_is_refused_before_it_is_unpacked() {
    let claims = Piece {
        size: Some(60 << 20),
        ..piece("a", b"x")
    };
    let more = Piece {
        name: b"b".to_vec(),
        ..claims.clone()
    };
    assert!(matches!(refused(&[claims, more]), Refused::TooLarge(_)));
    let many: Vec<Piece> = (0..=FILES_LIMIT)
        .map(|number| piece(&number.to_string(), b""))
        .collect();
    assert!(matches!(refused(&many), Refused::TooLarge(_)));
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("a.fuyu");
    fs::File::create(&file)
        .unwrap()
        .set_len(FILE_LIMIT + 1)
        .unwrap();
    assert!(matches!(
        unpack(&file, home.path()),
        Err(Refused::TooLarge(_))
    ));
}

#[test]
fn a_file_that_grows_while_it_is_read_is_cut_off() {
    assert_eq!(
        whole(io::repeat(7)),
        Err(Refused::TooLarge("the file itself"))
    );
    let fits = whole(io::repeat(7).take(FILE_LIMIT)).unwrap();
    assert_eq!(fits.len() as u64, FILE_LIMIT);
}

fn link(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("cmd");
        command.args(["/c", "mklink", "/J"]).arg(at).arg(to);
        assert!(command.output().unwrap().status.success());
    }
}

#[test]
fn a_folder_has_to_obey_the_rules_of_a_package() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("made");
    let made = |name: &str, content: &[u8]| {
        let place = folder.join(name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(&place, content).unwrap();
        place
    };
    made("plugin.toml", b"id");
    made("assets/\u{56fe}.svg", b"<svg/>");
    look_over(&folder).unwrap();

    let program = made("assets/tool.txt", b"MZ\x90");
    let found = look_over(&folder).unwrap_err();
    assert_eq!(found, Refused::Program("assets/tool.txt".into()));
    fs::remove_file(program).unwrap();

    let modules = made("node_modules/x", b"x");
    assert!(matches!(look_over(&folder), Err(Refused::Name { .. })));
    fs::remove_file(&modules).unwrap();
    fs::remove_dir(modules.parent().unwrap()).unwrap();

    let elsewhere = home.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("run.exe"), b"x").unwrap();
    let linked = folder.join("assets").join("linked");
    link(&elsewhere, &linked);
    let Err(Refused::Name { name, why }) = look_over(&folder) else {
        panic!("the link was followed or passed over")
    };
    assert_eq!(
        (name.as_str(), why),
        ("assets/linked", "it is a link or a special file")
    );
    let _ = fs::remove_dir(&linked).or_else(|_| fs::remove_file(&linked));

    for number in 0..6 {
        let large = made(&format!("large-{number}"), b"");
        let file = fs::File::options().write(true).open(large).unwrap();
        file.set_len(WHOLE_LIMIT / 5).unwrap();
    }
    assert!(matches!(look_over(&folder), Err(Refused::TooLarge(_))));
    for number in 0..6 {
        fs::remove_file(folder.join(format!("large-{number}"))).unwrap();
    }
    look_over(&folder).unwrap();
    for number in 0..FILES_LIMIT {
        fs::write(folder.join(number.to_string()), b"").unwrap();
    }
    assert!(matches!(look_over(&folder), Err(Refused::TooLarge(_))));
}
