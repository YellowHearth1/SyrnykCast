//! How OBS sends lost packets again: its offer has no RTX, a payload type for resent packets, so the
//! very same packet goes out once more when the site asks for it. `str0m` does not do this, and the
//! tests and the test broadcaster stand in for OBS with it.

use std::collections::VecDeque;
use str0m::rtp::rtcp::Nack;

/// Whether a datagram is a packet of video or sound: its first byte is 128…191, and the reports about
/// them (RTCP) have 192…223 in the second.
pub fn is_rtp(packet: &[u8]) -> bool {
    packet.len() >= 12 && (128..192).contains(&packet[0]) && !(192..224).contains(&packet[1])
}

/// The packets sent last, by stream and number.
#[derive(Default)]
pub struct Sent(VecDeque<((u32, u16), Vec<u8>)>);

impl Sent {
    /// Keeps a datagram when it is RTP.
    pub fn keep(&mut self, packet: &[u8]) {
        if !is_rtp(packet) {
            return;
        }
        let number = u16::from_be_bytes([packet[2], packet[3]]);
        let stream = u32::from_be_bytes([packet[8], packet[9], packet[10], packet[11]]);
        self.0.push_back(((stream, number), packet.to_vec()));
        if self.0.len() > 1024 {
            self.0.pop_front();
        }
    }

    /// The packets the site asks for: one by number and up to 16 after it by a bit each.
    pub fn again(&self, nack: &Nack) -> Vec<Vec<u8>> {
        let missing = nack.reports.iter().flat_map(|entry| {
            let later = (0..16).filter(|bit| entry.blp & (1 << bit) != 0);
            std::iter::once(entry.pid).chain(later.map(|bit| entry.pid.wrapping_add(bit + 1)))
        });
        missing
            .filter_map(|number| self.0.iter().find(|(id, _)| *id == (*nack.ssrc, number)))
            .map(|(_, packet)| packet.clone())
            .collect()
    }
}

/// The offer as OBS writes it: with no second stream for resent packets next to the first.
pub fn without_second_streams(offer: &str) -> String {
    let second: Vec<String> = offer
        .lines()
        .filter_map(|line| line.strip_prefix("a=ssrc-group:FID ")?.split(' ').nth(1))
        .map(|stream| format!("a=ssrc:{stream} "))
        .collect();
    offer
        .lines()
        .filter(|line| !line.starts_with("a=ssrc-group:"))
        .filter(|line| !second.iter().any(|stream| line.starts_with(stream)))
        .fold(String::new(), |text, line| text + line + "\r\n")
}
