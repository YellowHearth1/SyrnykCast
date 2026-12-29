//! The RTMP door (`syrnyk_media::rtmp::ingest`): anybody who reaches the port talks to it
//! before a key is asked, and OBS after that sends pictures and sound that go on to the viewers. Under
//! any bytes the door never panics and always ends with the connection; what it takes for a message is
//! no longer than what came in. The first byte says how far a well-behaved broadcaster got before the
//! rest of the input arrives: the greeting only, or up to an accepted key. The same bytes are read as
//! each part on its own too, so short inputs reach every reader.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::sync::LazyLock;
use syrnyk_media::amf0::{self, Value};
use syrnyk_media::avc::{AvcConfig, VideoTag};
use syrnyk_media::flv::Reader;
use syrnyk_media::h264::{AccessUnits, picture_size};
use syrnyk_media::rtmp::ingest::{Media, accept};
use syrnyk_media::rtmp::sound::{AacConfig, opus_samples};
use tokio::io::{AsyncWriteExt, duplex};

const KEY: &str = "key";

static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
});

/// A command in one chunk; every one here is shorter than the 128 bytes a chunk has at first.
fn command(out: &mut Vec<u8>, name: &str, transaction: f64, rest: &[Value]) {
    let mut body = Vec::new();
    amf0::write(&mut body, &Value::text(name));
    amf0::write(&mut body, &Value::Number(transaction));
    for value in rest {
        amf0::write(&mut body, value);
    }
    assert!(body.len() <= 128);
    // Chunk stream 3, a full header: time 0, the length, a command in AMF0, message stream 0.
    out.extend([3, 0, 0, 0, 0, 0, body.len() as u8, 20, 0, 0, 0, 0]);
    out.extend(body);
}

/// What a broadcaster with the right key sends first.
static KNOCK: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut out = vec![3_u8];
    out.extend(vec![0_u8; 1536 * 2]);
    let app = Value::Object(vec![("app".into(), Value::text("live"))]);
    command(&mut out, "connect", 1.0, &[app]);
    command(&mut out, "createStream", 2.0, &[Value::Null]);
    let publish = [Value::Null, Value::text(KEY), Value::text("live")];
    command(&mut out, "publish", 3.0, &publish);
    out
});

fuzz_target!(|data: &[u8]| {
    parts(data);
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    RUNTIME.block_on(async {
        let (server, mut client) = duplex(1 << 20);
        if first & 1 == 0 {
            // A stranger: everything after the greeting is the fuzzer's.
            client.write_all(&KNOCK[..1 + 1536 * 2]).await.unwrap();
            client.write_all(rest).await.unwrap();
            client.shutdown().await.unwrap();
            let _ = accept(server, |key| key == KEY).await;
            return;
        }
        client.write_all(&KNOCK).await.unwrap();
        let Ok(mut session) = accept(server, |key| key == KEY).await else {
            panic!("the right key was refused");
        };
        client.write_all(rest).await.unwrap();
        // The broadcaster hangs up after its last byte but still takes the answers.
        client.shutdown().await.unwrap();
        let mut taken = 0;
        while let Ok(Some(media)) = session.next().await {
            let (Media::Audio { data, .. } | Media::Video { data, .. }) = media;
            taken += data.len();
            parts(&data);
        }
        assert!(taken <= rest.len(), "the door made up {taken} bytes");
    });
});

/// The readers behind the door, each on its own.
fn parts(data: &[u8]) {
    let values = amf0::read_all(data);
    let mut written = Vec::new();
    for value in &values {
        amf0::write(&mut written, value);
    }
    let mut again = Vec::new();
    for value in &amf0::read_all(&written) {
        amf0::write(&mut again, value);
    }
    assert_eq!(written, again, "the values read back differently");

    if let Some(config) = AacConfig::parse(data) {
        let _ = config.adts_header(data.len());
    }
    let _ = opus_samples(data);
    if let Some(tag) = VideoTag::parse(data) {
        assert!(tag.body.len() < data.len());
    }
    if let Some(config) = AvcConfig::parse(data) {
        for keyframe in [true, false] {
            if let Some(picture) = config.to_annex_b(data, keyframe) {
                // Lengths of one to four bytes become start codes of four, and the sets go first.
                assert!(picture.len() <= data.len() * 6 + 16);
                let _ = picture_size(&picture);
                let whole: usize = AccessUnits::default()
                    .push(&picture)
                    .iter()
                    .map(Vec::len)
                    .sum();
                assert!(whole <= picture.len() * 2);
            }
        }
    }
    let mut reader = Reader::default();
    let (one, two) = data.split_at(data.len() / 2);
    let mut taken = 0;
    for piece in [one, two] {
        let Ok(tags) = reader.push(piece) else { break };
        taken += tags.iter().map(|tag| tag.data.len()).sum::<usize>();
    }
    assert!(taken <= data.len());
}
