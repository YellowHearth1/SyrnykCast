//! Video side of SyrnykCast: finding working encoders, choosing settings and relaying WebRTC.

pub mod amf0;
pub mod avc;
pub mod clip;
pub mod clip_buffer;
mod dtls;
mod first_path;
pub mod flv;
pub mod gives_way;
pub mod h264;
pub mod live_window;
pub mod mpegts;
pub mod one_session;
pub mod presets;
pub mod probe;
pub mod record;
pub mod relay;
mod repeat_sound;
pub mod restream;
pub mod rtmp;
pub mod tcp;
pub mod timeline;
pub mod transcode;

pub use relay::{
    MediaRelay, QualityChoice, RelayConfig, RelayError, RelayStatus, VIEWERS_PER_ADDRESS,
    address_group, home_network,
};
