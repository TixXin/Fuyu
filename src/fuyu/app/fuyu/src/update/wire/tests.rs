use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

use app_system_base::{place::DataDir, trace::Tracer};
use app_system_net::{DataFolder, Kept};

use super::*;

const WHOLE: &[u8] = b"0123456789abcdefghij";

fn server(cut: usize, answers: usize) -> (String, Arc<Mutex<Vec<Option<usize>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/pkg", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    std::thread::spawn(move || {
        for (turn, stream) in listener.incoming().take(answers).enumerate() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
            let head: Vec<String> = lines.by_ref().take_while(|line| !line.is_empty()).collect();
            let from = head.iter().find_map(|line| line.to_lowercase().strip_prefix("range: bytes=")?.trim_end_matches('-').parse().ok());
            seen.lock().unwrap().push(from);
            let start: usize = from.unwrap_or(0);
            if start >= WHOLE.len() {
                let _ = write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                continue;
            }
            let status = if from.is_some() { "206 Partial Content" } else { "200 OK" };
            let rest = &WHOLE[start..];
            let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", rest.len());
            let sent = if turn == 0 { cut.min(rest.len()) } else { rest.len() };
            let _ = stream.write_all(&rest[..sent]);
        }
    });
    (address, asked)
}

fn wire(folder: &Path) -> Wire {
    let folder = folder.to_owned();
    let data: DataDir = Arc::new(move |name: &str| folder.join(name));
    let kept = Kept { files: DataFolder(data), blobs: None, secrets: None };
    let trace: Tracer = Arc::new(|_| {});
    Wire(Net::new("test", Arc::new(kept), trace))
}

#[test]
fn a_broken_download_goes_on_from_where_it_stopped_over_a_real_connection() {
    let folder = tempfile::tempdir().unwrap();
    let (address, asked) = server(7, 3);
    let (wire, part) = (wire(folder.path()), folder.path().join("part"));
    assert!(wire.file(&address, &part, 0, 100).is_err());
    let held = std::fs::metadata(&part).unwrap().len();
    assert!(held <= 7);
    wire.file(&address, &part, held, 100).unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), WHOLE);
    wire.file(&address, &part, WHOLE.len() as u64 + 5, 100).unwrap_err();
    assert_eq!(asked.lock().unwrap()[1], (held > 0).then_some(held as usize));
}

#[test]
fn a_part_too_long_is_taken_again_and_a_package_too_large_is_cut_off() {
    let folder = tempfile::tempdir().unwrap();
    let (address, asked) = server(usize::MAX, 4);
    let (wire, part) = (wire(folder.path()), folder.path().join("part"));
    std::fs::write(&part, [0_u8; 30]).unwrap();
    wire.file(&address, &part, 30, 100).unwrap();
    assert_eq!(std::fs::read(&part).unwrap(), WHOLE);
    assert_eq!(*asked.lock().unwrap(), [Some(30), None]);
    assert!(wire.file(&address, &part, 0, 5).is_err());
}
