//! Listens on the local socket for messages from the bridge helper.
//!
//! Each connection gets its own small thread: it reads one line, hands the
//! message to the app, and (when the bridge is waiting for an answer) keeps
//! watching the connection so the app learns at once if the agent stopped
//! waiting, for example because the person answered in the terminal.

use crate::proto::{Envelope, Reply};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

pub enum Incoming {
    Message { conn: u64, envelope: Box<Envelope> },
    /// A waiting bridge went away before it was answered.
    Closed { conn: u64 },
}

pub struct Server {
    pub rx: Receiver<Incoming>,
    waiting: Arc<Mutex<HashMap<u64, UnixStream>>>,
    path: PathBuf,
}

/// Largest message accepted from a bridge (4 MB).
const MAX_LINE: u64 = 4 * 1024 * 1024;

fn handle(stream: UnixStream, conn: u64, tx: Sender<Incoming>, waiting: Arc<Mutex<HashMap<u64, UnixStream>>>, wake: Arc<dyn Fn() + Send + Sync>) {
    let Ok(reader_stream) = stream.try_clone() else { return };
    let mut reader = BufReader::new(reader_stream.take(MAX_LINE));
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let Ok(envelope) = serde_json::from_str::<Envelope>(line.trim()) else { return };
    let wait = envelope.wait;
    if wait {
        if let Ok(mut map) = waiting.lock() {
            map.insert(conn, stream);
        }
    }
    if tx.send(Incoming::Message { conn, envelope: Box::new(envelope) }).is_err() {
        return;
    }
    wake();
    if !wait {
        return;
    }
    // Block until the other side closes. A reply from the app also ends this,
    // because replying shuts the connection down.
    let mut sink = [0u8; 64];
    let mut inner = reader.into_inner().into_inner();
    loop {
        match inner.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
    let was_waiting = waiting.lock().map(|mut m| m.remove(&conn).is_some()).unwrap_or(false);
    if was_waiting {
        let _ = tx.send(Incoming::Closed { conn });
        wake();
    }
}

impl Server {
    /// Starts listening. Fails if another copy of the app already owns the socket.
    pub fn start(path: &Path, wake: Arc<dyn Fn() + Send + Sync>) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if path.exists() {
            if UnixStream::connect(path).is_ok() {
                return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "Code Alert is already running"));
            }
            // Left behind by a copy that is no longer running.
            let _ = std::fs::remove_file(path);
        }
        let listener = UnixListener::bind(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let waiting: Arc<Mutex<HashMap<u64, UnixStream>>> = Arc::new(Mutex::new(HashMap::new()));
        let next = Arc::new(AtomicU64::new(1));
        {
            let waiting = waiting.clone();
            std::thread::Builder::new()
                .name("code-alert-listener".into())
                .spawn(move || {
                    for stream in listener.incoming() {
                        let Ok(stream) = stream else { continue };
                        let conn = next.fetch_add(1, Ordering::Relaxed);
                        let tx = tx.clone();
                        let waiting = waiting.clone();
                        let wake = wake.clone();
                        let _ = std::thread::Builder::new()
                            .name("code-alert-conn".into())
                            .stack_size(256 * 1024)
                            .spawn(move || handle(stream, conn, tx, waiting, wake));
                    }
                })?;
        }
        Ok(Self { rx, waiting, path: path.to_path_buf() })
    }

    /// Sends the answer to a waiting bridge and closes its connection.
    pub fn reply(&self, conn: u64, reply: &Reply) -> bool {
        let stream = self.waiting.lock().ok().and_then(|mut m| m.remove(&conn));
        let Some(mut stream) = stream else { return false };
        let mut line = serde_json::to_string(reply).unwrap_or_else(|_| "{}".into());
        line.push('\n');
        let ok = stream.write_all(line.as_bytes()).is_ok();
        let _ = stream.flush();
        let _ = stream.shutdown(std::net::Shutdown::Both);
        ok
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
