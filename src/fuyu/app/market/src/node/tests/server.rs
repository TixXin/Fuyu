use std::{
    collections::VecDeque,
    io::{self, BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use app_system_net::{DataFolder, Net, OsProxy, PacSource, SystemSource};

struct Local(Option<String>);

impl SystemSource for Local {
    fn environment(&self, _: &str) -> Option<String> {
        None
    }

    fn detect(&self) -> OsProxy {
        OsProxy { server: self.0.clone(), ..OsProxy::default() }
    }

    fn evaluate(&self, _: &PacSource, _: &str) -> Option<String> {
        None
    }

    fn resolve(&self, _: &str) -> io::Result<Vec<SocketAddr>> {
        Err(io::Error::other("only the local server is available"))
    }
}

pub(super) fn net(proxy: Option<String>) -> Net {
    let sources = Arc::new(DataFolder(Arc::new(|_: &str| PathBuf::new())));
    Net::with_system("fuyu-test", sources, Arc::new(|_| {}), Arc::new(Local(proxy)))
}

pub(super) struct Reply {
    status: u16,
    headers: String,
    body: Vec<u8>,
    wait: Option<Receiver<()>>,
}

impl Reply {
    pub(super) fn body(bytes: &[u8]) -> Self {
        Self { status: 200, headers: String::new(), body: bytes.to_vec(), wait: None }
    }

    pub(super) fn status(status: u16) -> Self {
        Self { status, ..Self::body(&[]) }
    }

    pub(super) fn header(mut self, line: &str) -> Self {
        self.headers.push_str(line);
        self.headers.push_str("\r\n");
        self
    }

    pub(super) fn range(bytes: &[u8], start: usize) -> Self {
        let range = format!("Content-Range: bytes {start}-{}/{}", bytes.len() - 1, bytes.len());
        Self { status: 206, ..Self::body(&bytes[start..]).header(&range) }
    }

    pub(super) fn paused(bytes: &[u8]) -> (Self, Sender<()>) {
        let (send, wait) = mpsc::channel();
        (Self { wait: Some(wait), ..Self::body(bytes) }, send)
    }
}

#[derive(Default)]
struct Answers {
    requests: Vec<String>,
    replies: VecDeque<Reply>,
}

pub(super) struct Server {
    at: SocketAddr,
    answers: Arc<Mutex<Answers>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

fn answer(mut socket: TcpStream, answers: &Mutex<Answers>) -> io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut request = String::new();
    let mut reader = BufReader::new(&socket);
    while !request.ends_with("\r\n\r\n") {
        if reader.read_line(&mut request)? == 0 {
            return Ok(());
        }
    }
    let reply = {
        let mut answers = answers.lock().unwrap();
        answers.requests.push(request.to_ascii_lowercase());
        answers.replies.pop_front().unwrap_or_else(|| Reply::status(503))
    };
    write!(socket, "HTTP/1.1 {} Reply\r\n{}Connection: close\r\n\r\n", reply.status, reply.headers)?;
    if let Some(wait) = reply.wait {
        socket.write_all(&reply.body[..9])?;
        socket.flush()?;
        let _ = wait.recv_timeout(Duration::from_secs(10));
        return socket.write_all(&reply.body[9..]);
    }
    socket.write_all(&reply.body)
}

impl Server {
    pub(super) fn new(replies: impl IntoIterator<Item = Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let answers = Arc::new(Mutex::new(Answers { replies: replies.into_iter().collect(), ..Answers::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        let closed = Arc::clone(&stop);
        let shared = Arc::clone(&answers);
        let worker = thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                if closed.load(Ordering::Acquire) {
                    break;
                }
                let _ = answer(socket, &shared);
            }
        });
        Self { at, answers, stop, worker: Some(worker) }
    }

    pub(super) fn url(&self) -> String {
        format!("http://{}", self.at)
    }

    pub(super) fn requests(&self) -> Vec<String> {
        self.answers.lock().unwrap().requests.clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.at);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
