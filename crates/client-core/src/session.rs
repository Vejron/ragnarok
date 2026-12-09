//! The WebTransport session to the game server (NETWORKING.md, "Session"): datagrams for inputs,
//! pings and snapshots, the one stream the server opens for its reliable messages, and one stream the
//! client opens for its own (the phone, voice signaling). Mirrors `client/src/net/transport.ts`.
//!
//! The session runs on a tokio runtime; what it reads arrives on a channel the frame loop drains
//! without waiting (`Session::poll`).

use crate::frames::{FrameReader, frame};
use crate::messages::{ServerMessage, decode_server, encode_bye};
use anyhow::{Context, Result, anyhow};
use shared::consts::MAX_PACKET;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use wtransport::tls::Sha256Digest;
use wtransport::tls::client::build_default_tls_config;
use wtransport::tls::rustls::RootCertStore;
use wtransport::{ClientConfig, Connection};

/// Times a `bye` is sent, as any one datagram can be lost.
const BYES: usize = 3;
/// How long `leave` lets its byes go out before it closes the session.
const BYE_GRACE: Duration = Duration::from_millis(100);
/// How long a connection attempt may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Where the server is, and how its certificate is trusted.
#[derive(Clone, Debug)]
pub struct Endpoint {
    /// `https://<host>:<port>/transport`.
    pub url: String,
    /// The SHA-256 of a development server's self-signed certificate, which is pinned in place of
    /// checking it against the roots built in. `None` for a server with a real certificate.
    pub certificate_hash: Option<[u8; 32]>,
}

impl Endpoint {
    /// A production server: its ACME certificate is checked against the roots built in.
    pub fn production(host: &str) -> Self {
        Self { url: format!("https://{host}/transport"), certificate_hash: None }
    }

    /// A development server on this machine, WebTransport on `port`.
    pub async fn local(port: u16) -> Result<Self> {
        Self::development("127.0.0.1", port).await
    }

    /// A development server at `host`, WebTransport on `port`: its certificate's hash is read from
    /// `port + 1`'s `/certificate-hash`, as Vite's proxy does for the browser, and trusted as it is,
    /// so this is for a server on one's own network.
    pub async fn development(host: &str, port: u16) -> Result<Self> {
        let hash = certificate_hash(host, port + 1).await?;
        Ok(Self { url: format!("https://{host}:{port}/transport"), certificate_hash: Some(hash) })
    }
}

/// Which server to join. A `Link` works out the endpoint from it each time it connects, since a
/// development server makes a new certificate every time it starts.
#[derive(Clone, Debug)]
pub enum Server {
    /// A server with a real certificate, by its host name.
    Production(String),
    /// A development server on one's own machine or network: its host and WebTransport port.
    Development(String, u16),
}

impl Server {
    /// # Errors
    ///
    /// Fails if a development server's certificate hash cannot be read.
    pub async fn endpoint(&self) -> Result<Endpoint> {
        match self {
            Server::Production(host) => Ok(Endpoint::production(host)),
            Server::Development(host, port) => Endpoint::development(host, *port).await,
        }
    }

    /// Where the server hands out the world's files, models and sounds (`files`), ending in `/`: a
    /// live server at its root over HTTPS, a development server over plain HTTP on the port after
    /// its WebTransport one, where its certificate hash is.
    pub fn files_base(&self) -> String {
        match self {
            Server::Production(host) => format!("https://{host}/"),
            Server::Development(host, port) => format!("http://{host}:{}/", port + 1),
        }
    }
}

/// Reads a development server's certificate hash, a JSON array of 32 numbers, over plain HTTP.
async fn certificate_hash(host: &str, port: u16) -> Result<[u8; 32]> {
    let connecting = TcpStream::connect((host, port));
    let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, connecting).await.context("the certificate hash timed out")?.with_context(|| format!("connecting to the certificate hash on {host}:{port}"))?;
    stream.write_all(format!("GET /certificate-hash HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    let body = response.split_once("\r\n\r\n").map(|(_, body)| body).ok_or_else(|| anyhow!("no body in the certificate hash's response"))?;
    let start = body.find('[').ok_or_else(|| anyhow!("no hash in {body:?}"))?;
    let end = body.find(']').ok_or_else(|| anyhow!("no hash in {body:?}"))?;
    let bytes: Vec<u8> = body[start + 1..end].split(',').map(|n| n.trim().parse::<u8>()).collect::<Result<_, _>>()?;
    bytes.try_into().map_err(|bytes: Vec<u8>| anyhow!("a certificate hash of {} bytes", bytes.len()))
}

/// What the session's reading tasks pass to the frame loop.
#[derive(Debug)]
pub enum Incoming {
    Message(ServerMessage),
    /// The session has ended, and why.
    Closed(String),
}

/// An open session.
pub struct Session {
    connection: Connection,
    incoming: mpsc::UnboundedReceiver<Incoming>,
    /// Messages for the client's own reliable stream, which a task opens on first use.
    reliable: mpsc::UnboundedSender<Vec<u8>>,
    closed: bool,
}

impl Session {
    /// Opens a session to `endpoint`, with the player's profile `query` on the URL (`name=…&color=…`).
    /// Must be called within a tokio runtime, which then carries the session.
    pub async fn connect(endpoint: &Endpoint, query: &str) -> Result<Self> {
        let builder = ClientConfig::builder().with_bind_default();
        let config = match endpoint.certificate_hash {
            Some(hash) => builder.with_server_certificate_hashes([Sha256Digest::new(hash)]),
            // The roots are Mozilla's, carried in the build: a headset's own are not where rustls looks.
            None => {
                let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
                builder.with_custom_tls(build_default_tls_config(Arc::new(roots), None))
            }
        }
        .keep_alive_interval(Some(Duration::from_secs(3)))
        .build();
        let url = if query.is_empty() { endpoint.url.clone() } else { format!("{}?{query}", endpoint.url) };
        let endpoint = wtransport::Endpoint::client(config)?;
        let connection = tokio::time::timeout(CONNECT_TIMEOUT, endpoint.connect(url)).await.context("connecting timed out")?.context("connecting")?;

        let (sender, incoming) = mpsc::unbounded_channel();
        tokio::spawn(read_datagrams(connection.clone(), sender.clone()));
        tokio::spawn(read_streams(connection.clone(), sender));
        let (reliable, outgoing) = mpsc::unbounded_channel();
        tokio::spawn(write_reliable(connection.clone(), outgoing));
        Ok(Self { connection, incoming, reliable, closed: false })
    }

    /// Everything that has arrived, without waiting.
    pub fn poll(&mut self) -> Vec<Incoming> {
        let mut out = Vec::new();
        while let Ok(incoming) = self.incoming.try_recv() {
            if matches!(incoming, Incoming::Closed(_)) {
                self.closed = true;
            }
            out.push(incoming);
        }
        out
    }

    /// Waits for the next thing to arrive, for tests and tools without a frame loop.
    pub async fn next(&mut self) -> Option<Incoming> {
        let incoming = self.incoming.recv().await;
        if matches!(incoming, Some(Incoming::Closed(_)) | None) {
            self.closed = true;
        }
        incoming
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Sends a datagram. One too big or lost is fine: every datagram message tolerates loss.
    pub fn send(&self, bytes: &[u8]) {
        if bytes.len() <= MAX_PACKET {
            let _ = self.connection.send_datagram(bytes);
        }
    }

    /// Sends a message reliably and in order, down the client's own stream.
    pub fn send_reliable(&self, bytes: Vec<u8>) {
        let _ = self.reliable.send(bytes);
    }

    /// Tells the server this client is closing its session, for `reason` (`BYE_*`), having found `why`
    /// (`WHY_*`) wrong with it.
    pub fn bye(&self, reason: u8, why: u8) {
        let bytes = encode_bye(reason, why);
        for _ in 0..BYES {
            self.send(&bytes);
        }
    }

    /// Says `bye`, gives it a moment to go out, and closes the session.
    pub async fn leave(mut self, reason: u8, why: u8) {
        self.bye(reason, why);
        tokio::time::sleep(BYE_GRACE).await;
        self.close();
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.connection.close(0u32.into(), b"");
    }
}

async fn read_datagrams(connection: Connection, sender: mpsc::UnboundedSender<Incoming>) {
    let reason = loop {
        let datagram = match connection.receive_datagram().await {
            Ok(datagram) => datagram,
            Err(error) => break format!("datagrams ended: {error}"),
        };
        // The server never sends a datagram over a packet; reliable messages come by stream.
        if datagram.payload().len() > MAX_PACKET {
            continue;
        }
        if let Some(message) = decode_server(&datagram.payload())
            && sender.send(Incoming::Message(message)).is_err()
        {
            return;
        }
    };
    let _ = sender.send(Incoming::Closed(reason));
}

/// The server writes every reliable message down one stream it opens, length-prefixed, so they
/// arrive in order.
async fn read_streams(connection: Connection, sender: mpsc::UnboundedSender<Incoming>) {
    loop {
        let Ok(stream) = connection.accept_uni().await else { return };
        tokio::spawn(read_framed(stream, sender.clone()));
    }
}

async fn read_framed(mut stream: wtransport::RecvStream, sender: mpsc::UnboundedSender<Incoming>) {
    let mut frames = FrameReader::default();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let read = match stream.read(&mut chunk).await {
            Ok(Some(read)) => read,
            Ok(None) => return,
            Err(error) => {
                let _ = sender.send(Incoming::Closed(format!("reliable stream failed: {error}")));
                return;
            }
        };
        let messages = match frames.push(&chunk[..read]) {
            Ok(messages) => messages,
            Err(error) => {
                // A malformed stream cannot be resynchronised: the session is dropped and rejoined.
                let _ = sender.send(Incoming::Closed(error.to_string()));
                return;
            }
        };
        for bytes in messages {
            if let Some(message) = decode_server(&bytes)
                && sender.send(Incoming::Message(message)).is_err()
            {
                return;
            }
        }
    }
}

async fn write_reliable(connection: Connection, mut outgoing: mpsc::UnboundedReceiver<Vec<u8>>) {
    let mut stream = None;
    while let Some(bytes) = outgoing.recv().await {
        if stream.is_none() {
            let Ok(opening) = connection.open_uni().await else { return };
            let Ok(opened) = opening.await else { return };
            stream = Some(opened);
        }
        let Some(writer) = stream.as_mut() else { return };
        if writer.write_all(&frame(&bytes)).await.is_err() {
            return;
        }
    }
}
