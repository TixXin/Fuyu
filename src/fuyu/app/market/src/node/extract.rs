use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use app_system_base::replace::reach_disk;

use super::{Failure, Package, store::inspect};
use crate::{Refused, backup::{files, names}};

mod entries {
    include!("../package/entries.rs");
}

const FILES_LIMIT: usize = 65_534;
pub(super) const PROGRAM_LIMIT: u64 = 256 << 20;

fn zip(package: &Package, archive: &Path, into: &mut File) -> Result<(), Failure> {
    let mut bytes = Vec::new();
    File::open(archive)?.take(package.size + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != package.size || files::sum_of(&bytes) != package.sha256 {
        return Err(Failure::ArchiveHash);
    }
    let zip = entries::Archive::read(&bytes).map_err(|_| Failure::Archive)?;
    let mut wanted = None;
    let member = package.member();
    for entry in &zip.entries {
        let name = entry.name.strip_suffix('/').unwrap_or(&entry.name);
        if !names::is_sound(name) {
            return Err(Failure::BadPath);
        }
        if entry.name == member {
            if entry.folder || wanted.is_some() || u64::from(entry.size) > PROGRAM_LIMIT {
                return Err(Failure::Archive);
            }
            wanted = Some(entry);
        }
    }
    let data = zip.content(wanted.ok_or(Failure::Archive)?).map_err(|_| Failure::Archive)?;
    into.write_all(&data)?;
    Ok(())
}

pub(super) fn unpack(package: &Package, archive: &Path, path: &Path) -> Result<(), Failure> {
    let mut file = File::create_new(path)?;
    if package.windows() {
        zip(package, archive, &mut file)?;
    } else {
        #[cfg(target_os = "macos")]
        super::mac::unpack(package, archive, &mut file)?;
        #[cfg(not(target_os = "macos"))]
        return Err(Failure::Unsupported);
    }
    reach_disk(&file)?;
    Ok(())
}

fn machine(file: &mut File, package: &Package) -> Result<bool, Failure> {
    let mut head = [0; 64];
    file.read_exact(&mut head)?;
    let arm = package.target.ends_with("arm64");
    if !package.windows() {
        let cpu = if arm { 0x0100_000c_u32 } else { 0x0100_0007 };
        return Ok(head[..4] == [0xcf, 0xfa, 0xed, 0xfe] && head[4..8] == cpu.to_le_bytes());
    }
    let offset = u32::from_le_bytes([head[60], head[61], head[62], head[63]]);
    if &head[..2] != b"MZ" || u64::from(offset) + 6 > file.metadata()?.len() {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(offset.into()))?;
    file.read_exact(&mut head[..6])?;
    let cpu = if arm { 0xaa64_u16 } else { 0x8664 };
    Ok(&head[..4] == b"PE\0\0" && head[4..6] == cpu.to_le_bytes())
}

pub(super) fn verify(package: &Package, path: &Path) -> Result<(), Failure> {
    if !matches!(inspect(path, false)?, Some(64..=PROGRAM_LIMIT))
        || !machine(&mut File::open(path)?, package)?
        || files::look(path)?.sum != package.program_sha256
    {
        return Err(Failure::Program);
    }
    #[cfg(target_os = "macos")]
    if !package.windows() {
        super::mac::signature(path)?;
    }
    Ok(())
}
