use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use zip::{CompressionMethod, DateTime, System, ZipWriter, write::SimpleFileOptions};

use super::{EXAMPLE, Failed, Files, MANIFEST, contents, names};

const LIMIT: u64 = 20 << 20;

fn output_error(out: &Path, why: impl std::fmt::Display) -> Failed {
    Failed(format!(
        "--out {}: 写入失败 / cannot write: {why}\n  检查目录、磁盘空间和文件占用 / check the folder, free space and file locks",
        out.display()
    ))
}

fn taken(out: &Path) -> Failed {
    Failed(format!("--out {}: 目标已存在 / already exists\n  请换一个文件名 / choose another file name", out.display()))
}

pub(super) fn destination(dir: &Path, out: &Path) -> Result<PathBuf, Failed> {
    let invalid = || Failed(format!("--out {}: 需要一个 .fuyu 文件 / expected a .fuyu file\n  {EXAMPLE}", out.display()));
    let name = out.file_name().and_then(|s| s.to_str()).ok_or_else(invalid)?;
    if out.extension().is_none_or(|ext| !ext.eq_ignore_ascii_case("fuyu"))
        || out.to_str().is_none_or(|s| !s.ends_with(name))
    {
        return Err(invalid());
    }
    names::component(name).map_err(|why| Failed(format!("--out {name:?}: {why}\n  {EXAMPLE}")))?;
    let source = contents::root(dir)?;
    let source_name = names::folded(&source.to_string_lossy());
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let resolved = parent.canonicalize();
    let closest = match &resolved {
        Ok(path) => Some(path.clone()),
        Err(_) => parent.ancestors().skip(1).find_map(|p| p.canonicalize().ok()),
    };
    if closest.as_deref().is_some_and(|p| p.ancestors().any(|part| names::folded(&part.to_string_lossy()) == source_name)) {
        return Err(Failed(format!("--out {}: 输出必须在构建目录外 / write outside the build directory\n  {EXAMPLE}", out.display())));
    }
    let parent = resolved.map_err(|e| Failed(format!(
        "--out {}: 无法打开输出目录 / cannot open output directory: {e}\n  请先建好可写的目录 / choose an existing writable directory\n  {EXAMPLE}",
        parent.display()
    )))?;
    let target = parent.join(name);
    match fs::symlink_metadata(&target) {
        Ok(_) => Err(taken(out)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(target),
        Err(e) => Err(output_error(out, e)),
    }
}

pub(super) fn write(dir: &Path, files: &Files, text: &[u8], target: &Path) -> Result<u64, Failed> {
    let parent = target.parent().ok_or_else(|| output_error(target, EXAMPLE))?;
    let io_error = |error| output_error(target, error);
    let mut temp = NamedTempFile::new_in(parent).map_err(io_error)?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let time = DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).map_err(|e| output_error(target, e))?;
    let options = SimpleFileOptions::default()
        .last_modified_time(time)
        .system(System::Unix)
        .unix_permissions(0o644)
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .large_file(false);
    for (name, &size) in files {
        zip.start_file(name.as_str(), options).map_err(|e| output_error(target, e))?;
        if name == MANIFEST {
            zip.write_all(text).map_err(io_error)?;
        } else {
            add(&mut zip, &dir.join(name), size)?;
        }
    }
    let file = zip.finish().map_err(|e| output_error(target, e))?;
    let bytes = file.metadata().map_err(io_error)?.len();
    if bytes > LIMIT {
        return Err(Failed(format!(
            "--out {}: 成包 {bytes} 字节超过 20 MiB / archive exceeds 20 MiB\n  压缩或删减资源 / compress or remove assets",
            target.display()
        )));
    }
    file.sync_all().map_err(io_error)?;
    temp.persist_noclobber(target).map_err(|e| match e.error.kind() {
        io::ErrorKind::AlreadyExists => taken(target),
        _ => io_error(e.error),
    })?;
    Ok(bytes)
}

fn add(zip: &mut ZipWriter<&mut File>, path: &Path, size: u64) -> Result<(), Failed> {
    let mut file = contents::open(path, size)?;
    let mut head = [0u8; 4];
    let first = &mut head[..size.min(4) as usize];
    let failed = |error: io::Error| Failed(format!(
        "{}: 打包失败 / cannot pack: {error}\n  检查文件是否可读和磁盘空间 / check read access and free space",
        path.display()
    ));
    file.read_exact(first).map_err(failed)?;
    contents::check_header(path, first)?;
    zip.write_all(first).map_err(failed)?;
    let rest = size - first.len() as u64;
    if io::copy(&mut file.take(rest + 1), zip).map_err(failed)? != rest {
        return Err(contents::changed(path));
    }
    Ok(())
}
