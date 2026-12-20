//! Quality presets and advice for streaming to several platforms at once.
//!
//! Load figures are estimates for choosing a starting point. The benchmark in
//! [`crate::probe::benchmark`] measures the real computer.

use crate::probe::{Backend, Codec, EncoderResult, Gpu, HardwareReport, Vendor};
use serde::{Deserialize, Serialize};

/// Share of the encoder's estimated capacity a recommendation may use.
const MAX_LOAD_PERCENT: u32 = 70;
/// Rough video memory one 1080p hardware encoder session occupies.
const SESSION_VRAM_MIB_1080P: u32 = 180;
/// Video memory left for the game and the desktop on a small card.
const RESERVED_VRAM_MIB: u32 = 2_200;

/// A named picture quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QualityPreset {
    /// Identifier.
    pub id: &'static str,
    /// Name shown to the owner.
    pub title: &'static str,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Frames per second.
    pub fps: u32,
    /// Bitrate for RTMP platforms, kbit/s.
    pub rtmp_kbps: u32,
    /// Top WebRTC layer bitrate for SyrnykCast, kbit/s.
    pub webrtc_kbps: u32,
}

/// Presets from strongest to weakest.
pub const QUALITY_PRESETS: &[QualityPreset] = &[
    QualityPreset {
        id: "1080p60",
        title: "1080p, 60 кадрів",
        width: 1920,
        height: 1080,
        fps: 60,
        rtmp_kbps: 6_000,
        webrtc_kbps: 6_000,
    },
    QualityPreset {
        id: "1080p30",
        title: "1080p, 30 кадрів",
        width: 1920,
        height: 1080,
        fps: 30,
        rtmp_kbps: 4_500,
        webrtc_kbps: 4_500,
    },
    QualityPreset {
        id: "720p60",
        title: "720p, 60 кадрів",
        width: 1280,
        height: 720,
        fps: 60,
        rtmp_kbps: 4_500,
        webrtc_kbps: 3_500,
    },
    QualityPreset {
        id: "720p30",
        title: "720p, 30 кадрів",
        width: 1280,
        height: 720,
        fps: 30,
        rtmp_kbps: 3_000,
        webrtc_kbps: 2_500,
    },
    QualityPreset {
        id: "480p30",
        title: "480p, 30 кадрів",
        width: 854,
        height: 480,
        fps: 30,
        rtmp_kbps: 1_500,
        webrtc_kbps: 1_200,
    },
];

/// Where the stream goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Targets {
    /// Own site over WHIP.
    pub syrnykcast: bool,
    /// Twitch over RTMP.
    pub twitch: bool,
    /// YouTube over RTMP.
    pub youtube: bool,
}

/// Settings for one destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlatformPlan {
    /// Destination name.
    pub platform: &'static str,
    /// Output protocol.
    pub protocol: &'static str,
    /// Video codec.
    pub codec: Codec,
    /// Video bitrate, kbit/s.
    pub video_kbps: u32,
    /// Audio codec.
    pub audio: &'static str,
    /// Audio bitrate, kbit/s.
    pub audio_kbps: u32,
    /// Seconds between keyframes.
    pub keyframe_seconds: u32,
    /// B-frames are allowed.
    pub b_frames: bool,
    /// Number of simulcast layers.
    pub layers: u32,
}

/// A complete recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recommendation {
    /// Encoder to select in OBS, as FFmpeg names it.
    pub encoder: String,
    /// Encoding method family.
    pub backend: Backend,
    /// Chosen picture quality.
    pub quality: QualityPreset,
    /// Number of encoders running at once.
    pub encoder_sessions: u32,
    /// Estimated encoder load, percent.
    pub estimated_load_percent: u32,
    /// Settings per destination.
    pub platforms: Vec<PlatformPlan>,
    /// Things the owner should know.
    pub notes: Vec<String>,
}

/// Estimated hardware encoder capacity in megapixels per second.
fn capacity_mpix(backend: Backend, gpu: Option<&Gpu>, cpu_threads: u32) -> u32 {
    match backend {
        Backend::Nvenc => {
            let name = gpu.map_or("", |gpu| gpu.name.as_str());
            let older = ["GTX 9", "GTX 10", "TITAN X", "TITAN V"]
                .iter()
                .any(|old| name.contains(old));
            if older { 420 } else { 800 }
        }
        Backend::Vaapi | Backend::Qsv | Backend::Vulkan | Backend::Amf => 360,
        Backend::Software => cpu_threads.saturating_mul(10).max(20),
    }
}

/// Simulcast layers scaled as OBS does for three layers: 100, 66 and 33 percent.
const LAYER_SCALES_PERCENT: [u32; 3] = [100, 66, 33];

fn megapixels_per_second(width: u32, height: u32, fps: u32, scale_percent: u32) -> u32 {
    let scaled = u64::from(width) * u64::from(height) * u64::from(scale_percent).pow(2) / 10_000;
    u32::try_from(scaled * u64::from(fps) / 1_000_000).unwrap_or(u32::MAX)
}

fn preference(result: &EncoderResult) -> u32 {
    let backend = match result.backend {
        Backend::Nvenc => 0,
        Backend::Qsv => 1,
        Backend::Vaapi => 2,
        Backend::Software => 3,
        // OBS for Linux has neither Vulkan Video nor AMF, so they are never the advice for OBS.
        Backend::Vulkan | Backend::Amf => 9,
    };
    backend * 10
}

fn plans(targets: Targets, quality: &QualityPreset, layers: u32) -> Vec<PlatformPlan> {
    let mut out = Vec::new();
    if targets.syrnykcast {
        out.push(PlatformPlan {
            platform: "SyrnykCast",
            protocol: "WHIP",
            codec: Codec::H264,
            video_kbps: quality.webrtc_kbps,
            audio: "Opus",
            audio_kbps: 128,
            keyframe_seconds: 1,
            b_frames: false,
            layers,
        });
    }
    for (wanted, platform) in [(targets.twitch, "Twitch"), (targets.youtube, "YouTube")] {
        if wanted {
            out.push(PlatformPlan {
                platform,
                protocol: "RTMPS",
                codec: Codec::H264,
                video_kbps: quality.rtmp_kbps,
                audio: "AAC",
                audio_kbps: 160,
                keyframe_seconds: 2,
                b_frames: true,
                layers: 1,
            });
        }
    }
    out
}

/// One candidate setup with its cost.
struct Cost {
    sessions: u32,
    mpix: u32,
}

fn cost_of(targets: Targets, quality: &QualityPreset, layers: u32) -> Cost {
    let mut sessions = 0;
    let mut mpix = 0;
    if targets.syrnykcast {
        for scale in LAYER_SCALES_PERCENT.iter().take(layers as usize) {
            sessions += 1;
            mpix += megapixels_per_second(quality.width, quality.height, quality.fps, *scale);
        }
    }
    if targets.twitch || targets.youtube {
        // obs-multi-rtmp can share one encoder between RTMP outputs with equal settings.
        sessions += 1;
        mpix += megapixels_per_second(quality.width, quality.height, quality.fps, 100);
    }
    Cost { sessions, mpix }
}

fn vram_allows(
    gpu: Option<&Gpu>,
    backend: Backend,
    sessions: u32,
    quality: &QualityPreset,
) -> bool {
    if backend != Backend::Nvenc {
        return true;
    }
    let Some(total) = gpu.and_then(|gpu| gpu.vram_mib) else {
        return true;
    };
    let pixels_percent = quality.width * quality.height * 100 / (1920 * 1080);
    let needed = sessions * SESSION_VRAM_MIB_1080P * pixels_percent / 100;
    total.saturating_sub(RESERVED_VRAM_MIB) >= needed
}

/// Speed a broadcast needs to keep up with room for the rest of the computer's work.
pub const SPEED_MARGIN: f64 = 1.2;

/// The best way to encode H.264 here from measured speeds (requirement В-507). Among the ways
/// that keep up with the margin, a graphics card comes first, in the usual order NVENC, Quick
/// Sync, VA-API, Vulkan Video, the fastest within the same kind; the processor only when no card
/// keeps up. Vulkan Video goes last although it may be the fastest (5.6× against NVENC's 3.7× on an
/// older NVIDIA card at 1080p60, 21.11.2026): on that driver it gives only the High profile, which a
/// browser that plays only Baseline cannot receive. H.264 because every browser plays it.
#[must_use]
pub fn best_by_speed(measured: &[(EncoderResult, Option<f64>)]) -> Option<&str> {
    let rank = |backend: Backend| match backend {
        Backend::Nvenc => 0,
        Backend::Qsv => 1,
        Backend::Vaapi => 2,
        Backend::Vulkan => 3,
        Backend::Software | Backend::Amf => 4,
    };
    // Only what can be chosen for the server's own qualities is advised.
    measured
        .iter()
        .filter(|(encoder, speed)| {
            crate::transcode::H264_ENCODERS.contains(&encoder.name.as_str())
                && speed.is_some_and(|speed| speed >= SPEED_MARGIN)
        })
        .min_by(|(a, a_speed), (b, b_speed)| {
            rank(a.backend)
                .cmp(&rank(b.backend))
                .then(b_speed.unwrap_or(0.0).total_cmp(&a_speed.unwrap_or(0.0)))
        })
        .map(|(encoder, _)| encoder.name.as_str())
}

/// Picks the best setup this computer should handle for the chosen destinations.
#[must_use]
pub fn recommend(report: &HardwareReport, targets: Targets) -> Option<Recommendation> {
    let encoder = report
        .encoders
        .iter()
        .filter(|encoder| {
            encoder.works
                && encoder.codec == Codec::H264
                && !matches!(encoder.backend, Backend::Vulkan | Backend::Amf)
        })
        .min_by_key(|encoder| preference(encoder))?;
    let vendor = match encoder.backend {
        Backend::Nvenc => Some(Vendor::Nvidia),
        Backend::Software => None,
        Backend::Vaapi | Backend::Qsv | Backend::Vulkan | Backend::Amf => None,
    };
    let gpu = vendor.and_then(|wanted| report.gpus.iter().find(|gpu| gpu.vendor == wanted));
    let capacity = capacity_mpix(encoder.backend, gpu, report.cpu_threads);
    let layer_options: &[u32] = if targets.syrnykcast { &[3, 2, 1] } else { &[1] };
    for quality in QUALITY_PRESETS {
        for &layers in layer_options {
            let cost = cost_of(targets, quality, layers);
            let load = cost.mpix * 100 / capacity.max(1);
            if load <= MAX_LOAD_PERCENT && vram_allows(gpu, encoder.backend, cost.sessions, quality)
            {
                return Some(Recommendation {
                    encoder: encoder.name.clone(),
                    backend: encoder.backend,
                    quality: *quality,
                    encoder_sessions: cost.sessions,
                    estimated_load_percent: load,
                    platforms: plans(targets, quality, layers),
                    notes: notes_for(report, gpu, encoder, layers, targets),
                });
            }
        }
    }
    None
}

fn notes_for(
    report: &HardwareReport,
    gpu: Option<&Gpu>,
    encoder: &EncoderResult,
    layers: u32,
    targets: Targets,
) -> Vec<String> {
    let mut notes = Vec::new();
    if report.in_container && encoder.backend == Backend::Software {
        notes.push("Сервер працює в контейнері й не бачить відеокарту. Кодує OBS на самому комп'ютері, тому для роботи сайту вона не потрібна. Для точної поради запустіть «syrnykcast probe» поза контейнером.".to_owned());
    }
    if gpu.is_some_and(|gpu| gpu.legacy_nvenc) {
        notes.push("Драйвер 580xx: використовуйте збірку OBS із підтримкою NVENC 13.0, наприклад OBS-Legacy.".to_owned());
    }
    if encoder.backend == Backend::Software {
        notes.push(
            "Апаратного кодувальника не знайдено, кодування навантажить процесор.".to_owned(),
        );
    }
    if targets.syrnykcast && layers > 1 {
        notes.push("Кілька якостей кодує OBS (симулкаст WHIP, версія 32.1 або новіша), сервер нічого не перекодовує.".to_owned());
    }
    if targets.twitch && targets.youtube {
        notes.push("У obs-multi-rtmp виберіть для другої платформи той самий кодувальник, щоб не запускати зайвий сеанс.".to_owned());
    }
    notes.push("Навантаження є оцінкою. Запустіть вимірювання, щоб перевірити його на цьому комп'ютері під час гри.".to_owned());
    notes
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_fastest_card_that_keeps_up_is_advised_before_the_processor() {
        let encoder = |name: &str, codec: Codec, backend: Backend| EncoderResult {
            name: name.into(),
            codec,
            backend,
            works: true,
            problem: None,
        };
        let measured = vec![
            (
                encoder("libx264", Codec::H264, Backend::Software),
                Some(4.1),
            ),
            (
                encoder("h264_vaapi", Codec::H264, Backend::Vaapi),
                Some(1.1),
            ),
            (
                encoder("h264_nvenc", Codec::H264, Backend::Nvenc),
                Some(2.5),
            ),
            (
                encoder("h264_vulkan", Codec::H264, Backend::Vulkan),
                Some(2.9),
            ),
            (
                encoder("hevc_nvenc", Codec::Hevc, Backend::Nvenc),
                Some(3.3),
            ),
        ];
        // HEVC is faster but not for every browser; VA-API does not keep up; Vulkan Video is
        // faster than NVENC but goes after it.
        assert_eq!(best_by_speed(&measured), Some("h264_nvenc"));
        assert_eq!(best_by_speed(&measured[3..]), Some("h264_vulkan"));
        let slow_cards = vec![
            (
                encoder("h264_vaapi", Codec::H264, Backend::Vaapi),
                Some(0.7),
            ),
            (
                encoder("libx264", Codec::H264, Backend::Software),
                Some(1.5),
            ),
            (encoder("h264_qsv", Codec::H264, Backend::Qsv), None),
        ];
        assert_eq!(best_by_speed(&slow_cards), Some("libx264"));
        // AMF cannot be chosen for the server's qualities, however fast it is.
        let amf = vec![
            (encoder("h264_amf", Codec::H264, Backend::Amf), Some(6.0)),
            (
                encoder("libx264", Codec::H264, Backend::Software),
                Some(1.3),
            ),
        ];
        assert_eq!(best_by_speed(&amf), Some("libx264"));
        let nothing = vec![(
            encoder("libx264", Codec::H264, Backend::Software),
            Some(0.9),
        )];
        assert_eq!(best_by_speed(&nothing), None);
    }
    use super::*;

    fn encoder(name: &str, backend: Backend, works: bool) -> EncoderResult {
        EncoderResult {
            name: name.into(),
            codec: Codec::H264,
            backend,
            works,
            problem: None,
        }
    }

    fn small_legacy_card() -> HardwareReport {
        HardwareReport {
            gpus: vec![Gpu {
                vendor: Vendor::Nvidia,
                name: "NVIDIA GeForce 3GB".into(),
                driver: Some("580.95.05".into()),
                vram_mib: Some(3072),
                legacy_nvenc: true,
            }],
            cpu_threads: 12,
            gpu_scaling: false,
            in_container: false,
            ffmpeg: None,
            encoders: vec![
                encoder("libx264", Backend::Software, true),
                encoder("h264_nvenc", Backend::Nvenc, true),
            ],
        }
    }

    const ALL: Targets = Targets {
        syrnykcast: true,
        twitch: true,
        youtube: true,
    };

    #[test]
    fn small_legacy_card_gets_a_setup_that_fits_three_platforms() {
        let plan = recommend(&small_legacy_card(), ALL).unwrap_or_else(|| panic!("no plan"));
        assert_eq!(plan.encoder, "h264_nvenc");
        assert!(plan.estimated_load_percent <= MAX_LOAD_PERCENT);
        assert_eq!(plan.platforms.len(), 3);
        assert!(plan.notes.iter().any(|note| note.contains("580xx")));
        let session_memory = plan.encoder_sessions * SESSION_VRAM_MIB_1080P;
        assert!(session_memory <= 3072 - RESERVED_VRAM_MIB + SESSION_VRAM_MIB_1080P);
    }

    #[test]
    fn webrtc_output_has_no_b_frames_and_short_keyframes() {
        let plan = recommend(&small_legacy_card(), ALL).unwrap_or_else(|| panic!("no plan"));
        let own = plan
            .platforms
            .iter()
            .find(|p| p.platform == "SyrnykCast")
            .unwrap_or_else(|| panic!("missing"));
        assert!(!own.b_frames);
        assert_eq!(own.keyframe_seconds, 1);
        assert_eq!(own.audio, "Opus");
    }

    #[test]
    fn broken_encoders_are_never_recommended() {
        let mut report = small_legacy_card();
        report.encoders[1].works = false;
        let plan = recommend(&report, ALL).unwrap_or_else(|| panic!("no plan"));
        assert_eq!(plan.backend, Backend::Software);
        report.encoders.clear();
        assert_eq!(recommend(&report, ALL), None);
    }

    #[test]
    fn a_container_explains_why_the_card_is_not_visible() {
        let report = HardwareReport {
            gpus: vec![],
            in_container: true,
            encoders: vec![encoder("libx264", Backend::Software, true)],
            ..small_legacy_card()
        };
        let plan = recommend(&report, ALL).unwrap_or_else(|| panic!("no plan"));
        assert!(plan.notes[0].contains("контейнері"));
    }

    #[test]
    fn a_single_platform_can_use_higher_quality_than_three() {
        let single = Targets {
            twitch: true,
            ..Targets::default()
        };
        let one = recommend(&small_legacy_card(), single).unwrap_or_else(|| panic!("no plan"));
        let three = recommend(&small_legacy_card(), ALL).unwrap_or_else(|| panic!("no plan"));
        assert!(one.quality.height * one.quality.fps >= three.quality.height * three.quality.fps);
    }
}
