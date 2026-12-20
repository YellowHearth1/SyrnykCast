//! Finds out which hardware exists and which encoders really work.
//!
//! Version numbers lie: legacy NVIDIA 580xx drivers stop at NVENC API 13.0 and a stock FFmpeg
//! built against 13.1 refuses them, while a patched build works fine. So every candidate encoder
//! is tested by encoding real frames, and the error text explains failures to the owner.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

/// Longest time one trial encode may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// Length of a benchmark run. Long enough for the speed reading to settle.
const BENCHMARK_SECONDS: u32 = 5;
/// Encoding speed needed to call a setup safe; below this frames get dropped under load.
pub const SAFE_SPEED: f64 = 1.15;

/// GPU maker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vendor {
    /// NVIDIA.
    Nvidia,
    /// AMD.
    Amd,
    /// Intel.
    Intel,
    /// Anything else.
    Other,
}

/// A graphics adapter found on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gpu {
    /// Maker.
    pub vendor: Vendor,
    /// Product name when known.
    pub name: String,
    /// Driver version when known.
    pub driver: Option<String>,
    /// Video memory in MiB when known.
    pub vram_mib: Option<u32>,
    /// The driver belongs to the NVIDIA 580xx legacy branch.
    pub legacy_nvenc: bool,
}

/// Video codec family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// H.264 / AVC.
    H264,
    /// H.265 / HEVC.
    Hevc,
    /// AV1.
    Av1,
    /// VP8.
    Vp8,
    /// VP9.
    Vp9,
}

/// Encoding method family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// NVIDIA NVENC.
    Nvenc,
    /// VA-API, used by AMD and Intel on Linux.
    Vaapi,
    /// Intel Quick Sync.
    Qsv,
    /// Vulkan Video: the open path on AMD (RADV) and on NVIDIA (requirement В-508).
    Vulkan,
    /// AMD's closed AMF; on Linux it needs the AMD Pro package (`amf-amdgpu-pro`).
    Amf,
    /// CPU encoders.
    Software,
}

/// An encoder and the result of testing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncoderResult {
    /// FFmpeg encoder name.
    pub name: String,
    /// Codec it produces.
    pub codec: Codec,
    /// Method family.
    pub backend: Backend,
    /// Real frames were encoded successfully.
    pub works: bool,
    /// Plain explanation when it failed.
    pub problem: Option<String>,
}

/// Everything learned about this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareReport {
    /// Graphics adapters.
    pub gpus: Vec<Gpu>,
    /// Logical CPU count.
    pub cpu_threads: u32,
    /// The program runs in a container that normally cannot see the graphics card.
    #[serde(default)]
    pub in_container: bool,
    /// FFmpeg version line, if FFmpeg is installed.
    pub ffmpeg: Option<String>,
    /// Tested encoders.
    pub encoders: Vec<EncoderResult>,
    /// The NVIDIA card can also scale (`scale_cuda`) with NVENC, so server-made layers may stay on
    /// the card from decoding to encoding (requirement В-515).
    #[serde(default)]
    pub gpu_scaling: bool,
}

const CANDIDATES: &[(&str, Codec, Backend)] = &[
    ("h264_nvenc", Codec::H264, Backend::Nvenc),
    ("hevc_nvenc", Codec::Hevc, Backend::Nvenc),
    ("av1_nvenc", Codec::Av1, Backend::Nvenc),
    ("h264_vaapi", Codec::H264, Backend::Vaapi),
    ("hevc_vaapi", Codec::Hevc, Backend::Vaapi),
    ("av1_vaapi", Codec::Av1, Backend::Vaapi),
    ("h264_qsv", Codec::H264, Backend::Qsv),
    ("hevc_qsv", Codec::Hevc, Backend::Qsv),
    ("av1_qsv", Codec::Av1, Backend::Qsv),
    // Requirements В-507 and В-508: every encoder that worked on a second test computer
    // (a newer NVIDIA card and AMD integrated graphics, FFmpeg 9.1, 21.11.2026).
    ("h264_vulkan", Codec::H264, Backend::Vulkan),
    ("hevc_vulkan", Codec::Hevc, Backend::Vulkan),
    ("av1_vulkan", Codec::Av1, Backend::Vulkan),
    // Listed by FFmpeg builds with AMF; not tested on a real card yet (requirement В-507).
    ("h264_amf", Codec::H264, Backend::Amf),
    ("hevc_amf", Codec::Hevc, Backend::Amf),
    ("av1_amf", Codec::Av1, Backend::Amf),
    ("libx264", Codec::H264, Backend::Software),
    ("libx265", Codec::Hevc, Backend::Software),
    ("libsvtav1", Codec::Av1, Backend::Software),
    ("libaom-av1", Codec::Av1, Backend::Software),
    ("libvpx", Codec::Vp8, Backend::Software),
    ("libvpx-vp9", Codec::Vp9, Backend::Software),
];

/// True for encoder names this program knows how to test.
#[must_use]
pub fn is_known_encoder(name: &str) -> bool {
    CANDIDATES
        .iter()
        .any(|(candidate, _, _)| *candidate == name)
}

/// Parses `nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv,noheader,nounits`.
#[must_use]
pub fn parse_nvidia_smi(output: &str) -> Vec<Gpu> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(',').map(str::trim);
            let name = fields.next().filter(|name| !name.is_empty())?.to_owned();
            let driver = fields.next().map(str::to_owned);
            let vram_mib = fields.next().and_then(|value| value.parse().ok());
            let legacy_nvenc = driver.as_deref().is_some_and(is_legacy_580);
            Some(Gpu {
                vendor: Vendor::Nvidia,
                name,
                driver,
                vram_mib,
                legacy_nvenc,
            })
        })
        .collect()
}

fn is_legacy_580(driver: &str) -> bool {
    driver.split('.').next() == Some("580")
}

/// Turns FFmpeg's error output into a sentence the owner can act on.
#[must_use]
pub fn explain_encoder_failure(name: &str, stderr: &str) -> String {
    let lower = stderr.to_lowercase();
    if lower.contains("required nvenc api version") || lower.contains("nvenc api version") {
        return "Драйвер старіший за NVENC API, з яким зібрано FFmpeg. Для драйверів 580xx потрібна збірка FFmpeg під NVENC 13.0, наприклад ffmpeg-legacy-580xx.".into();
    }
    if lower.contains("unknown encoder") || lower.contains("encoder not found") {
        return "Цю збірку FFmpeg зібрано без такого кодувальника.".into();
    }
    // FFmpeg follows a refused session with «No capable devices found», so this comes first.
    if lower.contains("incompatible client key") || lower.contains("too many concurrent") {
        return "Вичерпано кількість одночасних кодувань відеокарти (драйвер NVIDIA 580 дозволяє 8, драйвер 620 — 12). Закрийте інші програми, що кодують відео.".into();
    }
    if lower.contains("exceeds") && lower.contains("width") {
        return if name.starts_with("h264") {
            "H.264 через NVENC кодує картинку до 4096 точок завширшки. Для 8K виберіть HEVC.".into()
        } else {
            "Картинка ширша, ніж дозволяє цей кодувальник цієї відеокарти.".into()
        };
    }
    // On a computer with only an NVIDIA card VA-API goes to `libva-nvidia-driver`, which only
    // decodes, and FFmpeg says it found no encoding profile (checked 21.11.2026).
    if name.ends_with("_vaapi") && lower.contains("no usable encoding") {
        return "Відеокарта не кодує цей кодек через VA-API. VA-API на відеокарті NVIDIA лише декодує — для неї виберіть NVENC; AV1 через VA-API кодують лише Radeon RX 7000 і новіші та Intel Arc.".into();
    }
    if name.ends_with("_qsv") && lower.contains("mfx session") {
        return "Quick Sync є лише у відеокартах і процесорах Intel, а тут його не знайдено."
            .into();
    }
    // AMF fails the same way whether the card or the AMD Pro package is missing.
    if name.ends_with("_amf") {
        return "AMF — закритий кодувальник AMD. На Linux він працює лише з пакетом AMD Pro (amf-amdgpu-pro), якого зазвичай немає. Відеокарту AMD можна використати через VA-API або Vulkan Video.".into();
    }
    // Hardware AV1 encoders are named «av1_…»; the software ones are not.
    if name.starts_with("av1_") {
        return "Ця відеокарта не кодує AV1 апаратно. AV1 кодують відеокарти NVIDIA RTX 40xx і новіші, AMD Radeon RX 7000 і новіші та Intel Arc.".into();
    }
    if name.ends_with("_vaapi") && lower.contains("nvidia") {
        return "VA-API на відеокарті NVIDIA лише декодує відео. Для кодування виберіть NVENC."
            .into();
    }
    if lower.contains("no capable devices") || lower.contains("no nvenc capable") {
        return "Відеокарта не підтримує цей кодек апаратно.".into();
    }
    if lower.contains("cannot load libnvidia-encode") || lower.contains("cannot load nvencodeapi") {
        return "Не знайдено бібліотеку NVENC. Перевірте, чи встановлено пакет драйвера з підтримкою кодування.".into();
    }
    "Пробне кодування не вдалося. Це не помилка програми: цей спосіб кодування тут недоступний."
        .into()
}

fn device_args(backend: Backend, device: Option<&str>) -> Vec<String> {
    match (backend, device) {
        (Backend::Vaapi, Some(path)) => vec!["-vaapi_device".into(), path.into()],
        // The default Vulkan device; FFmpeg picks the first one that can encode.
        (Backend::Vulkan, _) => ["-init_hw_device", "vulkan=vk", "-filter_hw_device", "vk"]
            .map(String::from)
            .to_vec(),
        _ => Vec::new(),
    }
}

fn filter_args(backend: Backend) -> Vec<String> {
    match backend {
        Backend::Vaapi | Backend::Vulkan => vec!["-vf".into(), "format=nv12,hwupload".into()],
        Backend::Qsv => vec!["-vf".into(), "format=nv12".into()],
        Backend::Nvenc | Backend::Amf | Backend::Software => Vec::new(),
    }
}

/// Settings that make slow processor encoders run in real time, the way a broadcast would use
/// them; their defaults aim at files and take minutes per second of video.
fn speed_args(name: &str) -> &'static [&'static str] {
    match name {
        "libx264" => &["-preset", "veryfast"],
        "libx265" => &["-preset", "ultrafast"],
        "libsvtav1" => &["-preset", "10"],
        "libaom-av1" => &["-usage", "realtime", "-cpu-used", "8"],
        "libvpx" => &["-deadline", "realtime", "-cpu-used", "8"],
        "libvpx-vp9" => &["-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1"],
        _ => &[],
    }
}

/// The family of a known encoder.
fn backend_of(name: &str) -> Option<Backend> {
    CANDIDATES
        .iter()
        .find(|(candidate, _, _)| *candidate == name)
        .map(|&(_, _, backend)| backend)
}

async fn probe_encoder(
    ffmpeg: &str,
    name: &str,
    codec: Codec,
    backend: Backend,
    render_node: Option<&str>,
) -> EncoderResult {
    let mut command = Command::new(ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error"]);
    command.args(device_args(backend, render_node));
    command.args([
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=1280x720:r=30",
        "-frames:v",
        "10",
    ]);
    command.args(filter_args(backend));
    command.args(["-c:v", name]);
    command.args(speed_args(name));
    command.args(["-f", "null", "-"]);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let outcome = timeout(PROBE_TIMEOUT, command.output()).await;
    let (works, problem) = match outcome {
        Ok(Ok(output)) if output.status.success() => (true, None),
        Ok(Ok(output)) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            (false, Some(explain_encoder_failure(name, &stderr)))
        }
        Ok(Err(_)) => (false, Some("Не вдалося запустити FFmpeg.".to_owned())),
        Err(_) => (
            false,
            Some("Пробне кодування не завершилось вчасно.".to_owned()),
        ),
    };
    EncoderResult {
        name: name.to_owned(),
        codec,
        backend,
        works,
        problem,
    }
}

async fn command_stdout(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = timeout(PROBE_TIMEOUT, command.output()).await.ok()?.ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Reads PCI vendor ids of display adapters from sysfs.
fn drm_vendors(root: &Path) -> Vec<Vendor> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut vendors = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_card = name
            .strip_prefix("card")
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()));
        if !is_card {
            continue;
        }
        if let Ok(id) = std::fs::read_to_string(entry.path().join("device/vendor")) {
            vendors.push(match id.trim() {
                "0x10de" => Vendor::Nvidia,
                "0x1002" => Vendor::Amd,
                "0x8086" => Vendor::Intel,
                _ => Vendor::Other,
            });
        }
    }
    vendors
}

/// The first render node of a graphics card, which VA-API encoders need.
#[must_use]
pub fn render_node() -> Option<String> {
    let nodes: Vec<(String, Option<String>)> = std::fs::read_dir("/dev/dri")
        .ok()?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("renderD"))
        .map(|name| {
            // Readable in the encoder helper; the isolated server sees no `/sys` and keeps the first.
            let vendor = std::fs::read_to_string(format!("/sys/class/drm/{name}/device/vendor"))
                .ok()
                .map(|id| id.trim().to_owned());
            (name, vendor)
        })
        .collect();
    pick_render_node(nodes).map(|name| format!("/dev/dri/{name}"))
}

/// The render node for VA-API encoding (requirement В-514). On a computer with two graphics cards
/// the NVIDIA node may come first, but VA-API on NVIDIA (`libva-nvidia-driver`) only decodes, so
/// another card's node is preferred; with nothing else the first node is kept.
fn pick_render_node(mut nodes: Vec<(String, Option<String>)>) -> Option<String> {
    nodes.sort();
    let encodes = nodes
        .iter()
        .find(|(_, vendor)| vendor.as_deref() != Some("0x10de"));
    encodes.or(nodes.first()).map(|(name, _)| name.clone())
}

/// Inspects the computer and tests every encoder this FFmpeg offers.
pub async fn detect_hardware(ffmpeg: &str) -> HardwareReport {
    let smi = command_stdout(
        "nvidia-smi",
        &[
            "--query-gpu=name,driver_version,memory.total",
            "--format=csv,noheader,nounits",
        ],
    )
    .await;
    let mut gpus = smi.as_deref().map(parse_nvidia_smi).unwrap_or_default();
    for vendor in drm_vendors(Path::new("/sys/class/drm")) {
        if !gpus.iter().any(|gpu| gpu.vendor == vendor) {
            gpus.push(Gpu {
                vendor,
                name: String::new(),
                driver: None,
                vram_mib: None,
                legacy_nvenc: false,
            });
        }
    }
    let version = command_stdout(ffmpeg, &["-hide_banner", "-version"]).await;
    let listing = command_stdout(ffmpeg, &["-hide_banner", "-encoders"])
        .await
        .unwrap_or_default();
    let render_node = render_node();
    let mut encoders = Vec::new();
    for &(name, codec, backend) in CANDIDATES {
        if listing.split_whitespace().any(|word| word == name) {
            encoders
                .push(probe_encoder(ffmpeg, name, codec, backend, render_node.as_deref()).await);
        }
    }
    let nvenc_works = encoders
        .iter()
        .any(|encoder| encoder.works && encoder.name == "h264_nvenc");
    let gpu_scaling = nvenc_works && probe_gpu_scaling(ffmpeg).await;
    HardwareReport {
        gpu_scaling,
        gpus,
        cpu_threads: std::thread::available_parallelism()
            .map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX)),
        in_container: std::env::var_os("SYRNYKCAST_IN_CONTAINER").is_some(),
        ffmpeg: version.and_then(|text| text.lines().next().map(str::to_owned)),
        encoders,
    }
}

/// Tries `scale_cuda` between an upload and NVENC, the way server-made layers would use it. With
/// driver 580 it fails (`CUDA_ERROR_UNSUPPORTED_PTX_VERSION`), with driver 620 it
/// works, both checked 21.11.2026.
async fn probe_gpu_scaling(ffmpeg: &str) -> bool {
    let mut command = Command::new(ffmpeg);
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-init_hw_device",
            "cuda=cu",
            "-filter_hw_device",
            "cu",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=30",
            "-frames:v",
            "10",
            "-vf",
            "format=nv12,hwupload,scale_cuda=640:360:interp_algo=bilinear",
            "-c:v",
            "h264_nvenc",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    matches!(timeout(PROBE_TIMEOUT, command.status()).await, Ok(Ok(status)) if status.success())
}

/// Reads the last `speed=1.23x` value from FFmpeg progress output.
#[must_use]
pub fn parse_speed(progress: &str) -> Option<f64> {
    progress
        .lines()
        .rev()
        .filter_map(|line| line.strip_prefix("speed="))
        .find_map(|value| value.trim().trim_end_matches('x').parse().ok())
}

/// Seconds of test pictures one speed measurement encodes.
const SPEED_SECONDS: u32 = 3;
/// A slow processor encoder at 4K may need this long for those pictures.
const SPEED_TIMEOUT: Duration = Duration::from_secs(60);

/// How many times faster than real time one encoder makes pictures of this size (requirement
/// В-507): `2.6` means 2.6 seconds of video per second, so a broadcast keeps up with room to
/// spare. Unlike [`benchmark`] the pictures are not paced, so the answer shows the margin and
/// not only «keeps up». The test picture itself is drawn by the processor, which caps very fast
/// encoders near the speed of drawing it. `None` when the encoder failed.
pub async fn measure_speed(
    ffmpeg: &str,
    encoder: &str,
    width: u32,
    height: u32,
    fps: u32,
) -> Option<f64> {
    let backend = backend_of(encoder)?;
    let node = matches!(backend, Backend::Vaapi)
        .then(render_node)
        .flatten();
    let mut command = Command::new(ffmpeg);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
    ]);
    command.args(device_args(backend, node.as_deref()));
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("testsrc2=s={width}x{height}:r={fps}"));
    command
        .arg("-frames:v")
        .arg((fps * SPEED_SECONDS).to_string());
    command.args(filter_args(backend));
    command.args(["-c:v", encoder]);
    command.args(speed_args(encoder));
    command.args(["-f", "null", "-"]);
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = timeout(SPEED_TIMEOUT, command.output()).await.ok()?.ok()?;
    if !output.status.success() {
        return None;
    }
    parse_speed(&String::from_utf8_lossy(&output.stdout))
}

/// One live measurement of parallel encoders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkResult {
    /// Slowest speed among the parallel encoders; 1.0 is exactly real time.
    pub slowest_speed: f64,
    /// The setup keeps up with a safety margin.
    pub safe: bool,
}

/// Runs `sessions` encoders in parallel for a few seconds and reports whether they keep up.
pub async fn benchmark(
    ffmpeg: &str,
    encoder: &str,
    width: u32,
    height: u32,
    fps: u32,
    sessions: u32,
) -> Option<BenchmarkResult> {
    let mut tasks = Vec::new();
    let backend = backend_of(encoder).unwrap_or(Backend::Software);
    // Without the device and the upload a VA-API or Vulkan measurement could never succeed.
    let node = matches!(backend, Backend::Vaapi)
        .then(render_node)
        .flatten();
    for _ in 0..sessions.clamp(1, 8) {
        let mut command = Command::new(ffmpeg);
        command.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostats",
            "-progress",
            "pipe:1",
        ]);
        command.args(device_args(backend, node.as_deref()));
        command.args(["-f", "lavfi", "-re", "-i"]);
        command.arg(format!("testsrc2=s={width}x{height}:r={fps}"));
        command.arg("-t").arg(BENCHMARK_SECONDS.to_string());
        command.args(filter_args(backend));
        command.args(["-c:v", encoder]);
        command.args(speed_args(encoder));
        command.args(["-f", "null", "-"]);
        command
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        tasks.push(tokio::spawn(async move { command.output().await }));
    }
    let mut slowest = f64::MAX;
    for task in tasks {
        let output = task.await.ok()?.ok()?;
        if !output.status.success() {
            return None;
        }
        slowest = slowest.min(parse_speed(&String::from_utf8_lossy(&output.stdout))?);
    }
    // With -re the input is paced at real time, so the reading tops out near 1.0.
    let safe = slowest >= 0.98;
    Some(BenchmarkResult {
        slowest_speed: slowest,
        safe,
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn vaapi_prefers_a_card_that_can_encode() {
        let node = |name: &str, vendor: Option<&str>| (name.to_owned(), vendor.map(str::to_owned));
        // NVIDIA first, Radeon second: VA-API on NVIDIA only decodes.
        assert_eq!(
            pick_render_node(vec![
                node("renderD129", Some("0x1002")),
                node("renderD128", Some("0x10de"))
            ]),
            Some("renderD129".to_owned())
        );
        assert_eq!(
            pick_render_node(vec![node("renderD128", Some("0x10de"))]),
            Some("renderD128".to_owned())
        );
        // Without `/sys` nothing is known, so the first node stays.
        assert_eq!(
            pick_render_node(vec![node("renderD129", None), node("renderD128", None)]),
            Some("renderD128".to_owned())
        );
        assert_eq!(pick_render_node(Vec::new()), None);
    }

    #[test]
    fn new_encoders_are_known_with_their_family_and_speed() {
        for name in [
            "h264_vulkan",
            "hevc_vulkan",
            "av1_vulkan",
            "libx265",
            "libaom-av1",
            "libvpx",
            "libvpx-vp9",
        ] {
            assert!(is_known_encoder(name), "{name}");
        }
        assert_eq!(backend_of("h264_vulkan"), Some(Backend::Vulkan));
        assert_eq!(backend_of("libvpx-vp9"), Some(Backend::Software));
        assert_eq!(backend_of("-i /home/x"), None);
        assert!(device_args(Backend::Vulkan, None).contains(&"vulkan=vk".to_owned()));
        assert_eq!(filter_args(Backend::Vulkan), filter_args(Backend::Vaapi));
        assert!(speed_args("libaom-av1").contains(&"realtime"));
        assert!(speed_args("h264_nvenc").is_empty());
        assert_eq!(backend_of("h264_amf"), Some(Backend::Amf));
        // Without an AMD or Intel card these are not about AV1 at all.
        let vaapi =
            explain_encoder_failure("av1_vaapi", "[av1_vaapi] No usable encoding profile found.");
        assert!(vaapi.contains("NVENC"), "{vaapi}");
        let qsv = explain_encoder_failure("av1_qsv", "[av1_qsv] Error creating a MFX session: -9.");
        assert!(qsv.contains("Intel") && !qsv.contains("AV1"), "{qsv}");
        assert!(
            explain_encoder_failure("av1_amf", "No capable devices found")
                .contains("amf-amdgpu-pro")
        );
    }

    #[test]
    fn failures_name_the_real_limits() {
        let av1 = explain_encoder_failure("av1_nvenc", "[av1_nvenc] No capable devices found");
        assert!(av1.contains("RTX 40xx"), "{av1}");
        // Software AV1 is not blamed on the graphics card.
        assert!(!explain_encoder_failure("libsvtav1", "Conversion failed!").contains("RTX"));
        let sessions = explain_encoder_failure(
            "h264_nvenc",
            "OpenEncodeSessionEx failed: incompatible client key (21)\nNo capable devices found",
        );
        assert!(
            sessions.contains("580") && sessions.contains("620"),
            "{sessions}"
        );
        let wide = explain_encoder_failure("h264_nvenc", "Width 7680 exceeds 4096");
        assert!(wide.contains("4096") && wide.contains("HEVC"), "{wide}");
    }
    use super::*;

    #[test]
    fn legacy_driver_is_recognised_from_real_output() {
        let gpus = parse_nvidia_smi("NVIDIA GeForce 3GB, 580.95.05, 3072\n");
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].vram_mib, Some(3072));
        assert!(gpus[0].legacy_nvenc);
        assert!(!parse_nvidia_smi("RTX 4070, 595.10, 12288")[0].legacy_nvenc);
    }

    #[test]
    fn nvenc_version_mismatch_gets_a_useful_explanation() {
        let text = explain_encoder_failure(
            "h264_nvenc",
            "Driver does not support the required nvenc API version. Required: 13.1 Found: 13.0",
        );
        assert!(text.contains("580xx"));
    }

    #[test]
    fn speed_is_read_from_the_last_progress_block() {
        assert_eq!(
            parse_speed("speed=0.5x\nprogress=continue\nspeed=1.25x\n"),
            Some(1.25)
        );
        assert_eq!(parse_speed("speed=N/A\n"), None);
    }
}
