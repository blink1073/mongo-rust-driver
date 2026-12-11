//! The synchronous socket fast path prototype (PYTHON-6301, FINDINGS F19).
//!
//! Measures the ceiling of a blocking-socket fast path in the driver
//! core: raw blocking TCP sockets with steady-state OP_MSG framing, no
//! tokio on the request/reply cycle. Scope: noauth, no TLS, no
//! sessions, no compression — the perf host's benchmark configuration.
//! Enabled per client with `MONGODB_FFI_SYNC_FAST=1`; a client with
//! auth, TLS, or load balancing never gets a pool.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use super::types::{AuthSettings, ConnectionSettings, TlsSettings};
use super::utils::parse_hosts;
use crate::error::{Error, ErrorKind, Result};

/// The maximum reply accepted: the server's maxMessageSizeByte cap is
/// 48 MiB; this leaves headroom. A hostile or desynchronized peer
/// cannot make the prototype allocate beyond it.
const MAX_MESSAGE_LEN: usize = 64 * 1024 * 1024;

/// Idle checked-in sockets. One pool per client; the pool's lock is
/// taken once per operation (checkout/checkin), which the ceiling
/// measurement intends to include.
pub(crate) struct FastPool {
    seeds: Vec<String>,
    idle: Mutex<Vec<TcpStream>>,
    request_id: AtomicU32,
}

impl FastPool {
    pub(crate) fn new(seeds: Vec<String>) -> Self {
        Self {
            seeds,
            idle: Mutex::new(Vec::new()),
            request_id: AtomicU32::new(1),
        }
    }

    /// Take an idle socket, or connect a fresh one to the first seed
    /// that answers hello as a primary.
    fn checkout(&self) -> Result<TcpStream> {
        if let Ok(mut idle) = self.idle.lock() {
            if let Some(sock) = idle.pop() {
                return Ok(sock);
            }
        }
        let mut last_error: Option<Error> = None;
        for seed in &self.seeds {
            match TcpStream::connect(seed) {
                Ok(sock) => match handshake(sock) {
                    Ok(sock) => return Ok(sock),
                    Err((_, e)) => last_error = Some(e),
                },
                Err(e) => {
                    last_error = Some(ErrorKind::Io(Arc::new(e)).into());
                }
            }
        }
        Err(last_error.unwrap_or_else(|| {
            ErrorKind::Io(Arc::new(std::io::Error::other("no seeds configured"))).into()
        }))
    }

    fn checkin(&self, sock: TcpStream) {
        if let Ok(mut idle) = self.idle.lock() {
            if idle.len() < 64 {
                idle.push(sock);
                return;
            }
        }
        drop(sock);
    }

    /// One OP_MSG round trip on a checked-out socket; returns the
    /// reply's BSON body. A socket that errors is dropped, not
    /// checked in.
    pub(crate) fn run_command(&self, db: &str, command: &[u8]) -> Result<Vec<u8>> {
        let mut sock = self.checkout()?;
        let request_id = self.request_id.fetch_add(1, Ordering::Relaxed);
        let frame = op_msg_frame(request_id, &with_db(command, db));
        let outcome: Result<Vec<u8>> = (|| -> Result<Vec<u8>> {
            sock.write_all(&frame)?;
            sock.flush()?;
            read_reply(&mut sock).map_err(|e| ErrorKind::Io(Arc::new(e)).into())
        })();
        match outcome {
            Ok(reply) => {
                self.checkin(sock);
                Ok(reply)
            }
            Err(e) => Err(e),
        }
    }
}

/// Append `$db` to a command document by raw-byte surgery: the
/// element is appended before the document's trailing byte and the
/// length prefix adjusted. The server reads `$db` regardless of
/// position.
fn with_db(command: &[u8], db: &str) -> Vec<u8> {
    let old_len = i32::from_le_bytes(command[0..4].try_into().expect("bson length")) as usize;
    // element: type 0x02, cstring "$db", i32 (len(str) + 1), bytes, NUL
    let elem_len = 1 + 4 + 4 + db.len() + 1;
    let mut out = Vec::with_capacity(old_len + elem_len);
    out.extend_from_slice(&((old_len + elem_len) as i32).to_le_bytes());
    out.extend_from_slice(&command[4..old_len - 1]);
    out.push(0x02);
    out.extend_from_slice(b"$db\0");
    out.extend_from_slice(&((db.len() + 1) as i32).to_le_bytes());
    out.extend_from_slice(db.as_bytes());
    out.push(0);
    out.push(0);
    out
}

fn op_msg_frame(request_id: u32, body: &[u8]) -> Vec<u8> {
    let total = (16 + 4 + 1 + body.len()) as i32;
    let mut frame = Vec::with_capacity(total as usize);
    frame.extend_from_slice(&total.to_le_bytes());
    frame.extend_from_slice(&request_id.to_le_bytes());
    frame.extend_from_slice(&0u32.to_le_bytes()); // responseTo
    frame.extend_from_slice(&2013u32.to_le_bytes()); // OP_MSG
    frame.extend_from_slice(&0u32.to_le_bytes()); // flags
    frame.push(0); // section kind 0: the body
    frame.extend_from_slice(body);
    frame
}

fn read_exact_vec(sock: &mut TcpStream, n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    sock.read_exact(&mut buf)?;
    Ok(buf)
}

fn read_reply(sock: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let header = read_exact_vec(sock, 16)?;
    let msg_len = i32::from_le_bytes(header[0..4].try_into().unwrap()) as usize;
    if msg_len < 17 || msg_len > MAX_MESSAGE_LEN {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("implausible OP_MSG length {msg_len}"),
        ));
    }
    let rest = read_exact_vec(sock, msg_len - 16)?;
    // rest: flags(4), then sections. The body section is kind 0
    // followed by the BSON reply document.
    if rest[4] != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "first reply section is not kind 0",
        ));
    }
    let body_len = i32::from_le_bytes(rest[5..9].try_into().unwrap()) as usize;
    if body_len < 5 || 5 + body_len > rest.len() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("implausible reply body length {body_len}"),
        ));
    }
    Ok(rest[5..5 + body_len].to_vec())
}

/// hello handshake on a fresh socket: returns the socket when the peer
/// answered as a primary (a replica set primary, a mongos, or a
/// standalone), or the socket plus the reason it was rejected.
fn handshake(sock: TcpStream) -> std::result::Result<TcpStream, (TcpStream, Error)> {
    // {"hello": 1, "helloOk": true, "$db": "admin"}, hand-encoded:
    // int32 len(41) | 0x10 "hello\0" int32(1) | 0x08 "helloOk\0" 0x01 |
    // 0x02 "$db\0" int32(6) "admin\0" | 0x00
    let hello_bytes: Vec<u8> = [
        41, 0, 0, 0, 0x10, b'h', b'e', b'l', b'l', b'o', 0, 1, 0, 0, 0, 0x08, b'h', b'e', b'l',
        b'l', b'o', b'O', b'k', 0, 1, 0x02, b'$', b'd', b'b', 0, 6, 0, 0, 0, b'a', b'd', b'm',
        b'i', b'n', 0, 0,
    ]
    .to_vec();
    let mut sock = sock;
    let frame = op_msg_frame(0, &hello_bytes);
    if let Err(e) = (|| -> std::io::Result<()> {
        sock.write_all(&frame)?;
        sock.flush()?;
        Ok(())
    })() {
        return Err((sock, Error::from(ErrorKind::Io(Arc::new(e)))));
    }
    let reply = match read_reply(&mut sock) {
        Ok(reply) => reply,
        Err(e) => return Err((sock, Error::from(ErrorKind::Io(Arc::new(e))))),
    };
    let doc = match crate::bson::RawDocumentBuf::from_bytes(reply) {
        Ok(doc) => doc,
        Err(e) => return Err((sock, Error::from(ErrorKind::Io(Arc::new(std::io::Error::other(
            e.to_string(),
        )))))),
    };
    let is_primary = doc
        .get("isWritablePrimary")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let is_mongos = doc
        .get("msg")
        .ok()
        .flatten()
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == "isdbgrid");
    if is_primary || is_mongos {
        Ok(sock)
    } else {
        Err((
            sock,
            Error::from(ErrorKind::Io(Arc::new(std::io::Error::other(
                "seed is not a writable primary",
            )))),
        ))
    }
}

/// The entry point used by `mongo_run_command_sync`: one round trip on
/// a pool socket. The reply bytes are handed to the caller as an owned
/// raw document.
pub(crate) fn run_command(
    pool: &FastPool,
    db: &str,
    command: &[u8],
) -> Result<Vec<u8>> {
    pool.run_command(db, command)
}

/// The pool type's Arc alias used by the client struct.
pub(crate) type SharedFastPool = Arc<FastPool>;

impl FastPool {
    /// Build the client's fast pool when the prototype applies: the
    /// env gate, no auth, no TLS, not load-balanced, and seeds present.
    /// Anything else returns None and the client keeps the normal path.
    pub(crate) unsafe fn maybe_new(
        connection_settings: *const ConnectionSettings,
        auth_settings: *const AuthSettings,
        tls_settings: *const TlsSettings,
    ) -> Option<Arc<FastPool>> {
        if std::env::var("MONGODB_FFI_SYNC_FAST").is_err() {
            return None;
        }
        if connection_settings.is_null() {
            return None;
        }
        let auth_present = !auth_settings.is_null() && unsafe {
            let auth = &*auth_settings;
            !auth.mechanism.is_null() || !auth.username.is_null()
        };
        let tls_present = !tls_settings.is_null() && unsafe { (*tls_settings).enabled };
        if auth_present || tls_present {
            return None;
        }
        let settings = unsafe { &*connection_settings };
        if settings.load_balanced {
            return None;
        }
        let seeds = unsafe { parse_hosts(settings.hosts) }.ok()?;
        if seeds.is_empty() {
            return None;
        }
        Some(Arc::new(FastPool::new(seeds)))
    }
}
