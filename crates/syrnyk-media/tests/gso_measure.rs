//! How much processor sending in batches (UDP GSO through `quinn-udp`) would save the relay
//! (owner's decision of 25 December 2026: take it only with a measured gain). The relay sends each
//! packet with its own `sendto`; with GSO it would hand all packets of one frame for one viewer to
//! the system in one call. This measures only that sending, on the loopback interface, with the
//! relay's load: viewers, 30 frames a second, frames cut into packets as str0m cuts them. Run by
//! hand: `cargo test -p syrnyk-media --release --test gso_measure -- --ignored --nocapture`
//! (`SYRNYK_LOAD_VIEWERS`, `SYRNYK_LOAD_FRAME_BYTES`).
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

/// Payload of one RTP packet as str0m cuts a frame, near the usual 1200-byte limit.
const PACKET: usize = 1150;

/// Processor seconds this thread used, from `/proc/thread-self/stat` (user and system time).
fn thread_cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").unwrap();
    let rest = stat.rsplit_once(')').unwrap().1;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // After the name: state is field 3, utime 14 and stime 15 (1-based in the whole line).
    let ticks: u64 = fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap();
    ticks as f64 / 100.0
}

fn env(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Sends `seconds` of frames to every viewer, one way or the other, and gives back the
/// processor seconds of the sending thread.
fn run(sender: &UdpSocket, viewers: &[SocketAddr], frame_bytes: usize, batched: bool) -> f64 {
    let state = batched.then(|| quinn_udp::UdpSocketState::new(sender.into()).unwrap());
    let frame = vec![0x5a_u8; frame_bytes];
    let packets: Vec<&[u8]> = frame.chunks(PACKET).collect();
    let frames = 30 * 5;
    let started = Instant::now();
    let before = thread_cpu_seconds();
    for index in 0..frames {
        for viewer in viewers {
            if let Some(state) = &state {
                let segments = state.max_gso_segments().max(1);
                for group in frame.chunks(PACKET * segments) {
                    let transmit = quinn_udp::Transmit {
                        destination: *viewer,
                        ecn: None,
                        contents: group,
                        segment_size: (group.len() > PACKET).then_some(PACKET),
                        src_ip: None,
                    };
                    let _ = state.try_send(sender.into(), &transmit);
                }
            } else {
                for packet in &packets {
                    let _ = sender.send_to(packet, viewer);
                }
            }
        }
        let next = Duration::from_secs_f64(f64::from(index + 1) / 30.0);
        if let Some(wait) = next.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
    }
    thread_cpu_seconds() - before
}

#[test]
#[ignore = "a measurement; run by hand"]
fn sending_in_batches_against_one_by_one() {
    let viewer_count = env("SYRNYK_LOAD_VIEWERS", 200);
    let frame_bytes = env("SYRNYK_LOAD_FRAME_BYTES", 10_000);
    // Viewers that read and throw away, so the system has somewhere to deliver.
    let mut sockets = Vec::new();
    for _ in 0..viewer_count {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        sockets.push(socket);
    }
    let viewers: Vec<SocketAddr> = sockets.iter().map(|s| s.local_addr().unwrap()).collect();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let drain = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut buffer = vec![0_u8; 65_536];
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let mut any = false;
                for socket in &sockets {
                    while socket.recv(&mut buffer).is_ok() {
                        any = true;
                    }
                }
                if !any {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        })
    };
    let packets = frame_bytes.div_ceil(PACKET);
    for round in 1..=2 {
        let plain = UdpSocket::bind("127.0.0.1:0").unwrap();
        let one_by_one = run(&plain, &viewers, frame_bytes, false);
        let batched_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let batched = run(&batched_socket, &viewers, frame_bytes, true);
        println!(
            "round {round}: {viewer_count} viewers, 30 frames a second of {frame_bytes} bytes ({packets} packets) for 5 s: \
             one by one {one_by_one:.2} s of processor ({:.1} % of a core), in batches {batched:.2} s ({:.1} %)",
            one_by_one / 5.0 * 100.0,
            batched / 5.0 * 100.0
        );
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    drain.join().unwrap();
}
