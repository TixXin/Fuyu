use std::{fs::File, io::Read as _};

use app_system_base::{
    Error, Result,
    path::{from_slash, to_slash},
    trace::{Touch, record_file},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_input::clipboard::{Content, Data, MAIN_PROGRAM, MAX_FIELD_BYTES, Write};

use super::{
    Shared,
    board::{Access, Items},
    capture::capture,
    content::{Outgoing, items_of},
    lock, picture,
};

pub fn write(shared: &Shared, writer: &str, request: Write) -> Result<()> {
    let outgoing = outgoing(shared, writer, request.content)?;
    let items = items_of(shared.board.dialect(), outgoing, request.unrecorded)?;
    let mut gate = lock(&shared.gate);
    let is_borrowed_by_another = gate
        .loan
        .as_ref()
        .and_then(|held| held.owner.as_deref())
        .is_some_and(|owner| owner != writer);
    if is_borrowed_by_another {
        return Err(Error::busy("the clipboard is borrowed"));
    }
    let _ = capture(shared, &mut gate, false);
    replace(shared, &items)?;
    let name = if writer.is_empty() {
        MAIN_PROGRAM
    } else {
        writer
    };
    let version = shared.board.version();
    gate.last_write = Some((version, name.to_owned()));
    if let Some(held) = gate.loan.as_mut() {
        held.written = Some(version);
    }
    let _ = capture(shared, &mut gate, false);
    Ok(())
}

fn replace(shared: &Shared, items: &Items) -> Result<()> {
    let mut replaced = Ok(());
    shared.board.with_open(Access::Write, &mut |session| {
        replaced = session.replace(items);
    })?;
    replaced
}

fn outgoing(shared: &Shared, writer: &str, content: Content) -> Result<Outgoing> {
    if content.kinds().is_empty() {
        return Err(Error::invalid("there is nothing to write"));
    }
    if content.html.is_some() && content.text.is_none() {
        return Err(Error::invalid("HTML needs plain text beside it"));
    }
    let text_of = |data: Data| -> Result<String> {
        let bytes = match data {
            Data::Inline(text) => text.into_bytes(),
            Data::Blob(blob) => shared.blobs.bytes(writer, blob)?.to_vec(),
            Data::Path(path) => file(shared, writer, &path)?,
        };
        fits(bytes.len())?;
        String::from_utf8(bytes).map_err(|_| Error::invalid("the text is not UTF-8"))
    };
    let png_of = |data: Data| -> Result<Vec<u8>> {
        let bytes = match data {
            Data::Inline(text) => STANDARD
                .decode(text)
                .map_err(|_| Error::invalid("the picture is not Base64"))?,
            Data::Blob(blob) => shared.blobs.bytes(writer, blob)?.to_vec(),
            Data::Path(path) => file(shared, writer, &path)?,
        };
        fits(bytes.len())?;
        if !picture::is_png(&bytes) {
            return Err(Error::invalid("the picture is not a PNG"));
        }
        Ok(bytes)
    };
    Ok(Outgoing {
        text: content.text.map(text_of).transpose()?,
        html: content.html.map(text_of).transpose()?,
        png: content.image.map(png_of).transpose()?,
        files: content
            .files
            .iter()
            .map(|path| existing(shared, writer, path))
            .collect::<Result<_>>()?,
    })
}

fn fits(length: usize) -> Result<()> {
    if length > MAX_FIELD_BYTES {
        return Err(Error::invalid("that is too large for the clipboard"));
    }
    Ok(())
}

fn existing(shared: &Shared, writer: &str, path: &str) -> Result<String> {
    let wanted = from_slash(path);
    if !wanted.is_absolute() {
        return Err(Error::invalid("a file needs its full path"));
    }
    let named = to_slash(&wanted);
    if !writer.is_empty() && shared.board.is_network(&named) {
        record_file(&shared.trace, writer, Touch::Read, &named);
    }
    if wanted.symlink_metadata().is_err() {
        return Err(Error::not_found("one of the files is not there"));
    }
    Ok(named)
}

fn file(shared: &Shared, writer: &str, path: &str) -> Result<Vec<u8>> {
    let wanted = from_slash(path);
    if !wanted.is_absolute() {
        return Err(Error::invalid("a file needs its full path"));
    }
    let missing =
        |error: std::io::Error| Error::not_found(format!("the file cannot be read: {error}"));
    if !writer.is_empty() {
        record_file(&shared.trace, writer, Touch::Read, &to_slash(&wanted));
    }
    let is_file = wanted.metadata().map_err(missing)?.is_file();
    if !is_file {
        return Err(Error::invalid("that is not a file"));
    }
    let mut bytes = Vec::new();
    File::open(&wanted)
        .map_err(missing)?
        .take(MAX_FIELD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(missing)?;
    Ok(bytes)
}
