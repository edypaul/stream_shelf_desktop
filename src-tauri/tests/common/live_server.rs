//! 010 T003 (research.md R12): an endless local HTTP server for live-stream tests.
//!
//! A tokio TCP listener on 127.0.0.1 answers every request with a chosen status and headers,
//! then sends a generated body in timed chunks with no length, like a live transport-stream
//! server. It can stall or close after some bytes, or redirect. It counts connections and
//! bytes sent, records request heads, and notices when the client goes away.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// Makes one body generator per connection; each call of the generator returns the next chunk.
pub type BodyFactory = Arc<dyn Fn() -> Box<dyn FnMut() -> Vec<u8> + Send> + Send + Sync>;

/// What happens after the headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Chunks forever, until the client closes.
    Never,
    /// Stops sending after this many body bytes but keeps the connection open (a stall).
    StallAfter(u64),
    /// Closes the connection after this many body bytes (the stream ends).
    CloseAfter(u64),
}

/// How the server answers.
#[derive(Clone)]
pub struct LiveConfig {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: BodyFactory,
    /// Time between chunks.
    pub interval: Duration,
    pub ending: Ending,
    /// When set, every request gets `302` to this address and no body.
    pub redirect_to: Option<String>,
}

impl LiveConfig {
    /// `200` with `content_type`, the generator's chunks every `interval`, forever.
    pub fn endless<G>(
        content_type: &str,
        interval: Duration,
        make: impl Fn() -> G + Send + Sync + 'static,
    ) -> Self
    where
        G: FnMut() -> Vec<u8> + Send + 'static,
    {
        Self {
            status: 200,
            headers: vec![("content-type".into(), content_type.into())],
            body: Arc::new(move || Box::new(make())),
            interval,
            ending: Ending::Never,
            redirect_to: None,
        }
    }

    /// An endless H.264 + AAC transport stream in real time (0.2 s of stream every 0.2 s).
    pub fn ts(content_type: &str) -> Self {
        Self::ts_with(content_type, super::ts::TsStream::h264_aac)
    }

    /// An endless transport stream from `make`, in real time.
    pub fn ts_with(
        content_type: &str,
        make: impl Fn() -> super::ts::TsStream + Send + Sync + 'static,
    ) -> Self {
        Self::endless(content_type, Duration::from_millis(200), move || {
            let mut stream = make();
            move || stream.seconds(0.2)
        })
    }

    /// Every request is redirected to `location`.
    pub fn redirect(location: &str) -> Self {
        let mut c = Self::endless("text/plain", Duration::from_millis(200), || Vec::new);
        c.status = 302;
        c.redirect_to = Some(location.into());
        c
    }

    pub fn with_ending(mut self, ending: Ending) -> Self {
        self.ending = ending;
        self
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

/// What the server saw.
#[derive(Debug, Default)]
pub struct LiveStats {
    /// Connections accepted.
    pub connections: AtomicUsize,
    /// Connections still sending (or stalled) whose client has not gone away.
    pub open: AtomicUsize,
    /// Body bytes written, over all connections.
    pub bytes_sent: AtomicU64,
    /// Request heads (request line and headers), in arrival order.
    pub requests: Mutex<Vec<String>>,
}

impl LiveStats {
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    pub fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }

    pub fn bytes_sent(&self) -> u64 {
        self.bytes_sent.load(Ordering::SeqCst)
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// A running server; stops when dropped.
pub struct LiveServer {
    pub addr: SocketAddr,
    pub stats: Arc<LiveStats>,
    task: JoinHandle<()>,
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl LiveServer {
    pub async fn start(config: LiveConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let stats = Arc::new(LiveStats::default());
        let task_stats = stats.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                task_stats.connections.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(serve_one(socket, config.clone(), task_stats.clone()));
            }
        });
        Self { addr, stats, task }
    }

    /// The address of `path` on this server under `host` (a `*.test` name from
    /// `common::host_map`, which resolves to 127.0.0.1).
    pub fn url(&self, host: &str, path: &str) -> String {
        format!("http://{host}:{}{path}", self.addr.port())
    }

    /// Waits up to `limit` for every connection to be closed by the client. True if they were.
    pub async fn wait_closed(&self, limit: Duration) -> bool {
        let end = tokio::time::Instant::now() + limit;
        while tokio::time::Instant::now() < end {
            if self.stats.open() == 0 && self.stats.connections() > 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.stats.open() == 0 && self.stats.connections() > 0
    }
}

/// Reads the request head (up to the blank line, at most 16 KB).
async fn read_head(socket: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = socket.read(&mut buf).await.ok()?;
        if n == 0 || head.len() > 16 * 1024 {
            return None;
        }
        head.extend_from_slice(&buf[..n]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        404 => "Not Found",
        _ => "Status",
    }
}

async fn serve_one(mut socket: TcpStream, config: LiveConfig, stats: Arc<LiveStats>) {
    let Some(head) = read_head(&mut socket).await else {
        return;
    };
    stats.requests.lock().unwrap().push(head);

    let mut response = format!("HTTP/1.1 {} {}\r\n", config.status, reason(config.status));
    if let Some(location) = &config.redirect_to {
        response.push_str(&format!("location: {location}\r\ncontent-length: 0\r\n"));
    }
    for (name, value) in &config.headers {
        response.push_str(&format!("{name}: {value}\r\n"));
    }
    response.push_str("connection: close\r\n\r\n");
    if socket.write_all(response.as_bytes()).await.is_err() || config.redirect_to.is_some() {
        return;
    }

    stats.open.fetch_add(1, Ordering::SeqCst);
    let (mut reader, mut writer) = socket.into_split();
    let mut next = (config.body)();
    let mut sent: u64 = 0;
    let mut ticker = tokio::time::interval(config.interval);
    let mut scratch = [0u8; 256];
    loop {
        tokio::select! {
            // The client closing its side (or resetting) ends the connection.
            read = reader.read(&mut scratch) => {
                if matches!(read, Ok(0) | Err(_)) {
                    break;
                }
            }
            _ = ticker.tick() => {
                let limit = match config.ending {
                    Ending::Never => u64::MAX,
                    Ending::StallAfter(n) | Ending::CloseAfter(n) => n,
                };
                if sent >= limit {
                    if config.ending == Ending::CloseAfter(limit) {
                        let _ = writer.shutdown().await;
                        break;
                    }
                    continue; // stalled: keep the connection, send nothing
                }
                let mut chunk = next();
                chunk.truncate((limit - sent).min(chunk.len() as u64) as usize);
                if writer.write_all(&chunk).await.is_err() {
                    break;
                }
                sent += chunk.len() as u64;
                stats.bytes_sent.fetch_add(chunk.len() as u64, Ordering::SeqCst);
            }
        }
    }
    stats.open.fetch_sub(1, Ordering::SeqCst);
}
