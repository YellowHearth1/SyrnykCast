//! WebRTC over TCP for networks that block UDP (ICE-TCP, RFC 6544).
//!
//! Some office, school and mobile networks let only TCP out, and a viewer there never receives
//! the UDP packets. The relay therefore also listens for TCP on the media port and offers a
//! passive TCP candidate next to the UDP one; the browser picks TCP only when UDP does not work.
//! Over TCP every packet goes with its length in two bytes in front (RFC 4571); this module does
//! that framing and nothing else, so the relay handles TCP packets exactly like UDP ones.
//!
//! Everything here is non-blocking and runs inside the relay's own thread: the relay looks at the
//! TCP side between UDP reads, more often while a TCP viewer is connected.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// Most TCP connections kept at once; more are closed right away.
const MAX_LINKS: usize = 1_024;
/// Most connections from one address, so one machine cannot take every place. A household or an
/// office behind one address still fits several viewers.
const MAX_LINKS_PER_ADDRESS: usize = 16;
/// Longest packet accepted from a browser. WebRTC packets stay near 1 200 bytes.
const MAX_FRAME: usize = 4_096;
/// Unsent bytes kept for one connection; packets beyond it are skipped whole, as UDP loses them.
const MAX_PENDING: usize = 1 << 20;
/// A connection that sends nothing for this long is closed: ICE checks come every few seconds.
const IDLE_LIMIT: Duration = Duration::from_secs(30);

struct Link {
    stream: TcpStream,
    peer: SocketAddr,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    heard: Instant,
}

/// The relay's TCP side: one listener and the connections it accepted.
pub struct TcpDoor {
    listener: TcpListener,
    links: Vec<Link>,
}

/// Cuts whole RFC 4571 frames off the front of `buffer`. Returns `false` when a frame announces
/// a length no WebRTC packet has, which means the connection is not WebRTC and must be closed.
fn take_frames(buffer: &mut Vec<u8>, frames: &mut Vec<Vec<u8>>) -> bool {
    let mut start = 0;
    while buffer.len() - start >= 2 {
        let length = usize::from(u16::from_be_bytes([buffer[start], buffer[start + 1]]));
        if length == 0 || length > MAX_FRAME {
            return false;
        }
        if buffer.len() - start - 2 < length {
            break;
        }
        frames.push(buffer[start + 2..start + 2 + length].to_vec());
        start += 2 + length;
    }
    buffer.drain(..start);
    true
}

/// Appends one packet with its length in front, or skips it when the connection is too far behind
/// or the packet cannot be framed.
fn frame_into(outgoing: &mut Vec<u8>, contents: &[u8]) -> bool {
    let Ok(length) = u16::try_from(contents.len()) else {
        return false;
    };
    if outgoing.len() + contents.len() + 2 > MAX_PENDING {
        return false;
    }
    outgoing.extend_from_slice(&length.to_be_bytes());
    outgoing.extend_from_slice(contents);
    true
}

impl TcpDoor {
    /// Listens on `address` without blocking.
    ///
    /// # Errors
    /// Fails when the port cannot be opened.
    pub fn bind(address: SocketAddr) -> std::io::Result<Self> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            links: Vec::new(),
        })
    }

    /// The address the listener is bound to.
    ///
    /// # Errors
    /// Fails when the system cannot tell.
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// True while any TCP connection is open, so the relay should look here often.
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.links.is_empty()
    }

    /// Accepts new connections, reads what arrived and hands every whole packet to `on_packet`
    /// with the address it came from. Closed, broken, idle and non-WebRTC connections go away.
    pub fn poll(&mut self, mut on_packet: impl FnMut(&[u8], SocketAddr)) {
        self.accept();
        if self.links.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut chunk = [0_u8; 16 * 1024];
        let mut frames = Vec::new();
        self.links.retain_mut(|link| {
            let mut open = true;
            loop {
                match link.stream.read(&mut chunk) {
                    Ok(0) => {
                        open = false;
                        break;
                    }
                    Ok(read) => {
                        link.heard = now;
                        link.incoming.extend_from_slice(&chunk[..read]);
                        if !take_frames(&mut link.incoming, &mut frames) {
                            open = false;
                            break;
                        }
                        for frame in frames.drain(..) {
                            on_packet(&frame, link.peer);
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(_) => {
                        open = false;
                        break;
                    }
                }
            }
            open && now.duration_since(link.heard) < IDLE_LIMIT && flush(link)
        });
    }

    /// Sends one packet to `peer` if a connection from it is open. Returns whether it was queued.
    pub fn send(&mut self, peer: SocketAddr, contents: &[u8]) -> bool {
        let Some(index) = self.links.iter().position(|link| link.peer == peer) else {
            return false;
        };
        let link = &mut self.links[index];
        let queued = frame_into(&mut link.outgoing, contents);
        if !flush(link) {
            self.links.swap_remove(index);
            return false;
        }
        queued
    }

    fn accept(&mut self) {
        loop {
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    let from_same = self
                        .links
                        .iter()
                        .filter(|link| {
                            crate::address_group(link.peer.ip()) == crate::address_group(peer.ip())
                        })
                        .count();
                    if self.links.len() >= MAX_LINKS
                        || from_same >= MAX_LINKS_PER_ADDRESS
                        || stream.set_nonblocking(true).is_err()
                        || stream.set_nodelay(true).is_err()
                    {
                        continue;
                    }
                    self.links.push(Link {
                        stream,
                        peer,
                        incoming: Vec::new(),
                        outgoing: Vec::new(),
                        heard: Instant::now(),
                    });
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }
}

/// Writes as much of the queue as the connection takes now. Returns `false` when it broke.
fn flush(link: &mut Link) -> bool {
    while !link.outgoing.is_empty() {
        match link.stream.write(&link.outgoing) {
            Ok(0) => return false,
            Ok(written) => {
                link.outgoing.drain(..written);
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => return true,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_cut_by_their_length_and_partial_ones_wait() {
        let mut buffer = vec![0, 3, b'a', b'b', b'c', 0, 2, b'x'];
        let mut frames = Vec::new();
        assert!(take_frames(&mut buffer, &mut frames));
        assert_eq!(frames, [b"abc".to_vec()]);
        assert_eq!(buffer, [0, 2, b'x']);
        buffer.push(b'y');
        assert!(take_frames(&mut buffer, &mut frames));
        assert_eq!(frames, [b"abc".to_vec(), b"xy".to_vec()]);
        assert!(buffer.is_empty());
    }

    #[test]
    fn a_stream_that_is_not_webrtc_is_refused() {
        let mut frames = Vec::new();
        assert!(!take_frames(&mut b"GET / HTTP/1.1".to_vec(), &mut frames));
        assert!(!take_frames(&mut vec![0, 0, 1], &mut frames));
        assert!(frames.is_empty());
    }

    #[test]
    fn a_slow_reader_loses_whole_packets_not_parts() {
        let mut outgoing = vec![0; MAX_PENDING - 4];
        assert!(!frame_into(&mut outgoing, b"abcd"));
        assert_eq!(outgoing.len(), MAX_PENDING - 4);
        let mut fresh = Vec::new();
        assert!(frame_into(&mut fresh, b"ab"));
        assert_eq!(fresh, [0, 2, b'a', b'b']);
    }

    /// Random streams cut at random places: whatever arrives, the parser never panics, never
    /// returns a packet longer than allowed, and gives the same packets however the bytes come.
    #[test]
    fn any_stream_cut_anywhere_gives_the_same_packets() {
        let mut seed: u64 = 0x5eed_cafe;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            seed >> 33
        };
        for _ in 0..2_000 {
            let mut stream = Vec::new();
            let mut expected = Vec::new();
            for _ in 0..(next() % 6) {
                let length = usize::try_from(next() % 40).unwrap() + 1;
                let packet: Vec<u8> = (0..length).map(|_| (next() & 0xff) as u8).collect();
                stream.extend_from_slice(&u16::try_from(length).unwrap().to_be_bytes());
                stream.extend_from_slice(&packet);
                expected.push(packet);
            }
            if next() % 4 == 0 {
                // Garbage at the end: either a bad length, which closes the stream, or a part.
                stream.extend((0..next() % 5).map(|_| (next() & 0xff) as u8));
            }
            let mut buffer = Vec::new();
            let mut frames = Vec::new();
            let mut open = true;
            let mut rest = stream.as_slice();
            while !rest.is_empty() && open {
                let cut = usize::try_from(next()).unwrap() % rest.len() + 1;
                buffer.extend_from_slice(&rest[..cut]);
                rest = &rest[cut..];
                open = take_frames(&mut buffer, &mut frames);
            }
            assert!(
                frames
                    .iter()
                    .all(|frame| !frame.is_empty() && frame.len() <= MAX_FRAME)
            );
            assert_eq!(
                frames[..expected.len().min(frames.len())],
                expected[..expected.len().min(frames.len())]
            );
            if open {
                assert!(
                    frames.len() >= expected.len(),
                    "every whole packet came out"
                );
            }
        }
    }

    #[test]
    fn one_address_cannot_take_every_place() {
        let mut door = TcpDoor::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let address = door.local_addr().unwrap();
        let clients: Vec<TcpStream> = (0..MAX_LINKS_PER_ADDRESS + 4)
            .map(|_| TcpStream::connect(address).unwrap())
            .collect();
        for _ in 0..50 {
            door.poll(|_, _| {});
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(door.links.len(), MAX_LINKS_PER_ADDRESS);
        drop(clients);
    }

    #[test]
    fn packets_travel_both_ways_over_a_real_connection() {
        let mut door = TcpDoor::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let mut client = TcpStream::connect(door.local_addr().unwrap()).unwrap();
        client
            .write_all(&[0, 5, b'h', b'e', b'l', b'l', b'o'])
            .unwrap();
        let mut got = Vec::new();
        for _ in 0..200 {
            door.poll(|packet, peer| got.push((packet.to_vec(), peer)));
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, b"hello");
        assert!(door.busy());
        assert!(door.send(got[0].1, b"hi"));
        let mut answer = [0_u8; 4];
        client.read_exact(&mut answer).unwrap();
        assert_eq!(answer, [0, 2, b'h', b'i']);
        drop(client);
        for _ in 0..200 {
            door.poll(|_, _| {});
            if !door.busy() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!door.busy(), "a closed connection is let go");
    }
}
