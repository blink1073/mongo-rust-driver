//! The synchronous socket fast path prototype (PYTHON-6301, FINDINGS F19).
//!
//! Measures the ceiling of a blocking-socket fast path in the driver
//! core: raw blocking sockets with steady-state OP_MSG framing, no
//! tokio on the request/reply cycle. Scope: noauth, no sessions, no
//! compression — the perf host's benchmark configuration. TLS is
//! supported (the prototype's extension): rustls StreamOwned over the
//! blocking socket, the same rustls stack the core uses, driven on the
//! calling thread; client certificates are not supported (a client
//! asking for them falls through to the core's path). Enabled per
//! client with `MONGODB_FFI_SYNC_FAST=1`; a client with auth, client
//! certificates, or load balancing never gets a pool.
//!
//! Two scope notes for the composed tree: command monitoring events do
//! not fire on the fast path (the ceiling deliberately omits the
//! monitoring tax — the monitoring test in the driver's suite must run
//! gate-off), and the module compiles only with the core's `rustls-tls`
//! feature (the perf-host and test builds all use it).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};

use crate::error::{Error, ErrorKind, Result};

/// The maximum reply accepted: the server's maxMessageSizeByte cap is
/// 48 MiB; this leaves headroom. A hostile or desynchronized peer
/// cannot make the prototype allocate beyond it.
const MAX_MESSAGE_LEN: usize = 64 * 1024 * 1024;

/// A pooled connection: plaintext TCP, or rustls StreamOwned over a
/// blocking socket. Both implement the blocking semantics the
/// prototype's ceiling measurement is built on; TLS's handshake and
/// record framing run on the calling thread, not on tokio.
pub(crate) enum FastStream {
    Plain(TcpStream),
    Tls(StreamOwned<ClientConnection, TcpStream>),
}

impl FastStream {
    /// Drive the rustls handshake to completion. The reads and writes
    /// below would complete it lazily; the explicit loop keeps the
    /// error surface at the connect site.
    fn finish_handshake(&mut self) -> std::io::Result<()> {
        if let FastStream::Tls(tls) = self {
            while tls.conn.is_handshaking() {
                tls.conn.complete_io(&mut tls.sock)?;
            }
        }
        Ok(())
    }
}

impl Read for FastStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            FastStream::Plain(s) => s.read(buf),
            FastStream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for FastStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            FastStream::Plain(s) => s.write(buf),
            FastStream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            FastStream::Plain(s) => s.flush(),
            FastStream::Tls(s) => s.flush(),
        }
    }
}

/// Idle checked-in sockets. One pool per client; the pool's lock is
/// taken once per operation (checkout/checkin), which the ceiling
/// measurement intends to include.
pub(crate) struct FastPool {
    seeds: Vec<String>,
    idle: Mutex<Vec<FastStream>>,
    request_id: AtomicU32,
    /// The rustls client config when the client asked for TLS. Built
    /// once per client (the CA parsing is the expensive part).
    tls_config: Option<Arc<rustls::ClientConfig>>,
}

impl FastPool {
    pub(crate) fn new(seeds: Vec<String>, tls_config: Option<Arc<rustls::ClientConfig>>) -> Self {
        Self {
            seeds,
            idle: Mutex::new(Vec::new()),
            request_id: AtomicU32::new(1),
            tls_config,
        }
    }

    /// Take an idle socket, or connect a fresh one to the first seed
    /// that answers hello as a primary. The client's seed list is the
    /// URI's — the primary may live elsewhere in the replica set (the
    /// perf host's runner elected the second node while the URI named
    /// only the first — 6b23d885's failed fast arm), so each rejected
    /// hello reply's `hosts` array feeds the queue (breadth-first over
    /// the seeds then the discovered members).
    fn checkout(&self) -> Result<FastStream> {
        if let Ok(mut idle) = self.idle.lock() {
            if let Some(sock) = idle.pop() {
                return Ok(sock);
            }
        }
        let mut last_error: Option<Error> = None;
        let mut queue = self.seeds.clone();
        let mut i = 0;
        while i < queue.len() {
            let seed = queue[i].clone();
            i += 1;
            match self.connect_seed(&seed) {
                Ok(stream) => match handshake(stream) {
                    Ok(stream) => return Ok(stream),
                    Err((_, e, discovered)) => {
                        for host in discovered {
                            if !queue.contains(&host) {
                                queue.push(host);
                            }
                        }
                        last_error = Some(e);
                    }
                },
                Err(e) => last_error = Some(e),
            }
        }
        Err(last_error.unwrap_or_else(|| {
            ErrorKind::Io(Arc::new(std::io::Error::other("no seeds configured"))).into()
        }))
    }

    fn connect_seed(&self, seed: &str) -> std::result::Result<FastStream, Error> {
        let sock = TcpStream::connect(seed)
            .map_err(|e| Error::from(ErrorKind::Io(Arc::new(e))))?;
        match &self.tls_config {
            None => Ok(FastStream::Plain(sock)),
            Some(config) => {
                // The SNI name: the seed's host part (an IP or a
                // hostname; both are valid ServerNames).
                let host = seed.rsplit_once(':').map(|(h, _)| h).unwrap_or(seed);
                let name = ServerName::try_from(host.to_string()).map_err(|e| {
                    ErrorKind::InvalidTlsConfig {
                        message: format!("invalid TLS server name {host:?}: {e}"),
                    }
                })?;
                let conn = ClientConnection::new(config.clone(), name).map_err(|e| {
                    ErrorKind::InvalidTlsConfig {
                        message: format!("TLS connection setup: {e}"),
                    }
                })?;
                let stream = FastStream::Tls(StreamOwned::new(conn, sock));
                let mut stream = stream;
                stream.finish_handshake().map_err(|e| {
                    ErrorKind::Io(Arc::new(std::io::Error::other(format!(
                        "TLS handshake: {e}"
                    ))))
                })?;
                Ok(stream)
            }
        }
    }

    fn checkin(&self, sock: FastStream) {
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

fn read_exact_vec<S: Read + ?Sized>(sock: &mut S, n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    sock.read_exact(&mut buf)?;
    Ok(buf)
}

fn read_reply<S: Read + ?Sized>(sock: &mut S) -> std::io::Result<Vec<u8>> {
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
/// standalone), or the socket plus the reason it was rejected and the
/// replica set members the reply named (`hosts` — the queue's next
/// candidates when the seed was not the primary).
fn handshake(
    mut sock: FastStream,
) -> std::result::Result<FastStream, (FastStream, Error, Vec<String>)> {
    // {"hello": 1, "helloOk": true, "$db": "admin"}, hand-encoded:
    // int32 len(41) | 0x10 "hello\0" int32(1) | 0x08 "helloOk\0" 0x01 |
    // 0x02 "$db\0" int32(6) "admin\0" | 0x00
    let hello_bytes: Vec<u8> = [
        41, 0, 0, 0, 0x10, b'h', b'e', b'l', b'l', b'o', 0, 1, 0, 0, 0, 0x08, b'h', b'e', b'l',
        b'l', b'o', b'O', b'k', 0, 1, 0x02, b'$', b'd', b'b', 0, 6, 0, 0, 0, b'a', b'd', b'm',
        b'i', b'n', 0, 0,
    ]
    .to_vec();
    let frame = op_msg_frame(0, &hello_bytes);
    if let Err(e) = (|| -> std::io::Result<()> {
        sock.write_all(&frame)?;
        sock.flush()?;
        Ok(())
    })() {
        return Err((sock, Error::from(ErrorKind::Io(Arc::new(e))), Vec::new()));
    }
    let reply = match read_reply(&mut sock) {
        Ok(reply) => reply,
        Err(e) => return Err((sock, Error::from(ErrorKind::Io(Arc::new(e))), Vec::new())),
    };
    let doc = match crate::bson::RawDocumentBuf::from_bytes(reply) {
        Ok(doc) => doc,
        Err(e) => return Err((sock, Error::from(ErrorKind::Io(Arc::new(std::io::Error::other(
            e.to_string(),
        )))), Vec::new())),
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
        // The replica set's members as the SERVER knows them (a
        // non-primary hello carries the config); arbiters and passives
        // are filtered by the primary check itself.
        let discovered: Vec<String> = doc
            .get("hosts")
            .ok()
            .flatten()
            .and_then(|v| v.as_array())
            .map(|array| {
                array
                    .into_iter()
                    .filter_map(|e| e.ok().and_then(|v| v.as_str().map(str::to_string)))
                    .collect()
            })
            .unwrap_or_default();
        Err((
            sock,
            Error::from(ErrorKind::Io(Arc::new(std::io::Error::other(
                "seed is not a writable primary",
            )))),
            discovered,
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
    /// env gate, seeds present, and no client certificates (the
    /// prototype's TLS scope is server-only verification; a client
    /// presenting a certificate keeps the core's path). The caller
    /// refuses credential and load-balanced clients (the parsed
    /// options' `credential`/`load_balanced`, which cover the kwargs
    /// and the scheme'd-URI shapes alike). The seeds and TLS options
    /// come from the PARSED client options — a scheme'd URI's hosts
    /// and TLS live there post-delegation; the raw settings carry the
    /// URI string and the explicit kwargs only (a pool built from the
    /// raw settings misparses the URI as a host list and cannot see
    /// the URI's TLS — the same clobber class the delegation fix
    /// closed for the core's path).
    pub(crate) fn maybe_new(
        seeds: Vec<String>,
        tls_options: Option<crate::client::options::TlsOptions>,
    ) -> Option<Arc<FastPool>> {
        if std::env::var("MONGODB_FFI_SYNC_FAST").is_err() {
            return None;
        }
        if seeds.is_empty() {
            return None;
        }
        let tls_config = match tls_options {
            None => None,
            Some(opts) => {
                if opts.cert_key_file_path.is_some() {
                    // The client certificates are out of the
                    // prototype's scope: that client keeps the core's
                    // path.
                    return None;
                }
                Some(Arc::new(
                    crate::runtime::tls_rustls::make_rustls_config(opts).ok()?,
                ))
            }
        };
        Some(Arc::new(FastPool::new(seeds, tls_config)))
    }
}
