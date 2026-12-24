use std::io::{self, Read, Write};

use crate::message::{MAX_BODY, Request};

const MAX_HEAD: usize = 64 * 1024;

pub(crate) fn write(out: &mut impl Write, head: &[u8], body: &[u8]) -> io::Result<()> {
    if head.len() > MAX_HEAD || body.len() > MAX_BODY {
        return Err(too_big());
    }
    let mut frame = Vec::with_capacity(8 + head.len() + body.len());
    frame.extend_from_slice(&(head.len() as u32).to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(head);
    frame.extend_from_slice(body);
    out.write_all(&frame)?;
    out.flush()
}

pub(crate) fn read(from: &mut impl Read) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut sizes = [0u8; 8];
    from.read_exact(&mut sizes)?;
    let (head_size, body_size) = sizes.split_at(4);
    let head_size = size_of_part(head_size, MAX_HEAD)?;
    let body_size = size_of_part(body_size, MAX_BODY)?;
    let mut head = vec![0; head_size];
    from.read_exact(&mut head)?;
    let mut body = vec![0; body_size];
    from.read_exact(&mut body)?;
    Ok((head, body))
}

pub(crate) fn write_request(out: &mut impl Write, request: &Request) -> io::Result<()> {
    write(out, &serde_json::to_vec(request)?, &request.body)
}

pub(crate) fn read_request(from: &mut impl Read) -> io::Result<Request> {
    let (head, body) = read(from)?;
    let mut request: Request = serde_json::from_slice(&head)?;
    request.body = body;
    Ok(request)
}

fn size_of_part(bytes: &[u8], most: usize) -> io::Result<usize> {
    let size = <[u8; 4]>::try_from(bytes).map(u32::from_le_bytes).map_err(|_| too_big())?;
    usize::try_from(size).ok().filter(|size| *size <= most).ok_or_else(too_big)
}

fn too_big() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "a relay message is too big")
}
