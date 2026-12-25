//! The site's public listener with limits that `axum::serve` does not set by itself.
//!
//! Without them one address could open thousands of connections and keep each open by sending a
//! request's header one byte now and then, until the server had no file handles left for anyone
//! (a "slowloris"). Here one address keeps at most [`PER_ADDRESS`] connections at once, a whole
//! IPv6 /64 counting as one address, and a connection that sends nothing in its first
//! [`FIRST_BYTE`] is closed. Addresses of this computer and of home networks get no per-address
//! limit: behind a local reverse proxy or `cloudflared` every visitor arrives from one of them.
//!
//! A connection that got its answer and then sends nothing for [`IDLE_AFTER_ANSWER`] is closed
//! too: hyper keeps such a kept-alive connection open for ever, and a browser opens a new one when
//! it needs it. There is no limit while a request waits for its answer: nothing moves on the
//! connection then, and an export of a large site may think for minutes before its first byte.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::Sleep;

/// Connections open at once from one address outside home networks. A browser keeps six per
/// site, so this leaves room for a whole family, an office or a mobile network behind one
/// address, the chat and the player included.
pub const PER_ADDRESS: u32 = 256;
/// A new connection that sends nothing for this long is closed; a browser sends its request at
/// once.
pub const FIRST_BYTE: Duration = Duration::from_secs(30);
/// A connection whose last move was the server's answer is closed after this long without a new
/// request. Firefox gives up such a connection after 115 s by itself.
pub const IDLE_AFTER_ANSWER: Duration = Duration::from_secs(120);

type Counts = Arc<Mutex<HashMap<IpAddr, u32>>>;

/// The public listener.
pub struct Door {
    listener: TcpListener,
    open: Counts,
    wait: Duration,
    idle: Duration,
    /// Whether home-network addresses go without a limit; only tests turn this off.
    spare_home: bool,
}

impl Door {
    /// Wraps a bound listener.
    #[must_use]
    pub fn new(listener: TcpListener) -> Self {
        Self::with_wait(listener, FIRST_BYTE)
    }

    fn with_wait(listener: TcpListener, wait: Duration) -> Self {
        Self {
            listener,
            open: Arc::default(),
            wait,
            idle: IDLE_AFTER_ANSWER,
            spare_home: true,
        }
    }
}

impl axum::serve::Listener for Door {
    type Io = Guarded;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (stream, peer) = match self.listener.accept().await {
                Ok(accepted) => accepted,
                Err(_) => {
                    // Out of file handles or a similar passing trouble: wait instead of spinning.
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let group = syrnyk_media::address_group(peer.ip());
            let limited = !(self.spare_home && syrnyk_media::home_network(group));
            {
                let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
                let count = open.entry(group).or_default();
                if limited && *count >= PER_ADDRESS {
                    continue;
                }
                *count += 1;
            }
            let _ = stream.set_nodelay(true);
            return (
                Guarded {
                    stream,
                    _slot: Slot {
                        open: Arc::clone(&self.open),
                        group,
                    },
                    first: Some(Box::pin(tokio::time::sleep(self.wait))),
                    idle_wait: self.idle,
                    answered_at: None,
                    idle: None,
                    reader: None,
                },
                peer,
            );
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

/// A connection's place, given back when it closes.
struct Slot {
    open: Counts,
    group: IpAddr,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = open.get_mut(&self.group) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                open.remove(&self.group);
            }
        }
    }
}

/// One accepted connection: closed when its first byte does not come in [`FIRST_BYTE`].
pub struct Guarded {
    stream: TcpStream,
    /// Held only to give the place back when the connection is dropped.
    _slot: Slot,
    /// Until the first byte arrives.
    first: Option<Pin<Box<Sleep>>>,
    idle_wait: Duration,
    /// When the server last wrote, if it wrote after the last bytes it read.
    answered_at: Option<tokio::time::Instant>,
    /// The deadline after an answer, made once and moved.
    idle: Option<Pin<Box<Sleep>>>,
    /// Who waits to read: hyper looks at the reading side before it answers, so the first write
    /// after a request wakes it to start the deadline.
    reader: Option<std::task::Waker>,
}

impl Guarded {
    fn wrote(&mut self, written: &Poll<io::Result<usize>>) {
        if matches!(written, Poll::Ready(Ok(count)) if *count > 0) {
            let first = self.answered_at.is_none();
            self.answered_at = Some(tokio::time::Instant::now());
            if first && let Some(reader) = &self.reader {
                reader.wake_by_ref();
            }
        }
    }

    /// Whether the connection has said nothing for too long since it got its answer.
    fn idle_too_long(&mut self, context: &mut Context<'_>) -> bool {
        let Some(answered) = self.answered_at else {
            return false;
        };
        let deadline = answered + self.idle_wait;
        let timer = self
            .idle
            .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(deadline)));
        if timer.deadline() != deadline {
            timer.as_mut().reset(deadline);
        }
        timer.as_mut().poll(context).is_ready()
    }
}

fn silent_error() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "the connection sent nothing")
}

impl AsyncRead for Guarded {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        match Pin::new(&mut self.stream).poll_read(context, buffer) {
            Poll::Ready(result) => {
                if buffer.filled().len() > before {
                    self.first = None;
                    self.answered_at = None;
                }
                Poll::Ready(result)
            }
            Poll::Pending => {
                let silent = self
                    .first
                    .as_mut()
                    .is_some_and(|deadline| deadline.as_mut().poll(context).is_ready());
                if !self
                    .reader
                    .as_ref()
                    .is_some_and(|reader| reader.will_wake(context.waker()))
                {
                    self.reader = Some(context.waker().clone());
                }
                if silent || self.idle_too_long(context) {
                    Poll::Ready(Err(silent_error()))
                } else {
                    Poll::Pending
                }
            }
        }
    }
}

impl AsyncWrite for Guarded {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(context, data);
        self.wrote(&written);
        written
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write_vectored(context, parts);
        self.wrote(&written);
        written
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use axum::serve::Listener;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn a_silent_connection_is_closed_and_gives_its_place_back() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut door = Door::with_wait(listener, Duration::from_millis(200));
        let _silent = TcpStream::connect(address).await.unwrap();
        let (mut accepted, _) = door.accept().await;
        assert_eq!(door.open.lock().unwrap()[&IpAddr::from([127, 0, 0, 1])], 1);
        let started = std::time::Instant::now();
        let mut byte = [0; 1];
        let error = accepted.read(&mut byte).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() >= Duration::from_millis(150));
        drop(accepted);
        assert!(door.open.lock().unwrap().is_empty());
        // A connection that spoke once may then stay quiet, as one waiting for an answer does.
        let mut client = TcpStream::connect(address).await.unwrap();
        let (mut accepted, _) = door.accept().await;
        client.write_all(b"G").await.unwrap();
        accepted.read_exact(&mut byte).await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(500), accepted.read(&mut byte))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn one_address_keeps_a_limited_number_of_connections() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut door = Door::with_wait(listener, FIRST_BYTE);
        door.spare_home = false;
        let mut clients = Vec::new();
        let mut accepted = Vec::new();
        for _ in 0..PER_ADDRESS {
            clients.push(TcpStream::connect(address).await.unwrap());
            accepted.push(door.accept().await.0);
        }
        // One more: the door closes it at once and waits for the next.
        let mut extra = TcpStream::connect(address).await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(300), door.accept())
                .await
                .is_err()
        );
        let mut byte = [0; 1];
        assert_eq!(extra.read(&mut byte).await.unwrap(), 0);
        // A closed connection frees its place.
        drop(accepted.pop());
        let _again = TcpStream::connect(address).await.unwrap();
        tokio::time::timeout(Duration::from_secs(2), door.accept())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_slow_answer_is_not_cut_off() {
        // A handler that thinks longer than the first-byte wait, as an export of a large site does:
        // nothing moves on the connection meanwhile, yet the answer must arrive.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let door = Door::with_wait(listener, Duration::from_millis(200));
        let router = axum::Router::new().route(
            "/slow",
            axum::routing::get(|| async {
                tokio::time::sleep(Duration::from_millis(800)).await;
                "done"
            }),
        );
        tokio::spawn(async move { axum::serve(door, router).await });
        let mut client = TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET /slow HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut answer = String::new();
        client.read_to_string(&mut answer).await.unwrap();
        assert!(answer.ends_with("done"), "{answer}");
    }

    #[tokio::test]
    async fn a_kept_alive_connection_is_closed_some_time_after_its_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut door = Door::with_wait(listener, FIRST_BYTE);
        door.idle = Duration::from_millis(300);
        let router = axum::Router::new()
            .route("/", axum::routing::get(|| async { "hello" }))
            .route(
                "/slow",
                axum::routing::get(|| async {
                    // Longer than the idle limit: a request waiting for its answer is not idle.
                    tokio::time::sleep(Duration::from_millis(700)).await;
                    "done"
                }),
            );
        tokio::spawn(async move { axum::serve(door, router).await });
        let mut client = TcpStream::connect(address).await.unwrap();
        let mut answer = vec![0_u8; 4096];
        for path in ["/", "/slow", "/"] {
            client
                .write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let read = client.read(&mut answer).await.unwrap();
            assert!(String::from_utf8_lossy(&answer[..read]).starts_with("HTTP/1.1 200"));
            // A new request within the limit keeps the connection.
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let started = std::time::Instant::now();
        let closed = tokio::time::timeout(Duration::from_secs(3), client.read(&mut answer))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(closed, 0);
        assert!(started.elapsed() >= Duration::from_millis(150));
    }

    #[test]
    fn a_public_address_has_a_limit_and_a_home_one_none() {
        // The rule as `accept` applies it.
        for (address, limited) in [
            ("203.0.113.7", true),
            ("2001:db8:1:2::5", true),
            ("127.0.0.1", false),
            ("192.168.1.10", false),
            ("::1", false),
        ] {
            let group = syrnyk_media::address_group(address.parse().unwrap());
            assert_eq!(!syrnyk_media::home_network(group), limited, "{address}");
        }
    }
}
