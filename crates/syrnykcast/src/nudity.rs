//! A filter that keeps exposed genitals out of emoji, stickers and GIFs
//! (requirement В-454): pornography on the streamer's own site is a legal risk in Ukraine.
//!
//! The detector is the NudeNet 320n model (<https://github.com/notAI-tech/NudeNet>, a YOLOv8n
//! network that finds exposed and covered body parts). Its repository is under AGPL-3.0, while
//! SyrnykCast is Apache-2.0, so the model is not part of SyrnykCast: the project's owner chose that the
//! server downloads it by itself from the official release and checks its SHA-256 before use. It
//! runs inside the server with `tract`, a pure Rust inference library, so no picture leaves the
//! site. Preparation follows NudeNet's own code: the picture is padded with black to a square on
//! the right and at the bottom, scaled to 320×320, RGB, divided by 255.
//!
//! No detector is perfect. A picture it flags is refused, and the owner may still add it after
//! looking at it; the panel says so in plain words.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tract_onnx::prelude::*;

/// Settings key of [`NudityFilter`].
const KEY: &str = "nudity_filter";
/// The model file inside the data folder.
const MODEL_FILE: &str = "models/nudenet-320n.onnx";
/// The release file `320n.onnx` of NudeNet v3.4 through the GitHub API, which serves it without
/// signing in (the plain release link asks for a GitHub account).
pub const MODEL_URL: &str =
    "https://api.github.com/repos/notAI-tech/NudeNet/releases/assets/176831997";
/// SHA-256 of that file, the same in the GitHub release and in the `nudenet` 3.4.2 package on PyPI
/// (checked on 20.11.2026).
const MODEL_SHA256: &str = "c15d8273adad2d0a92f014cc69ab2d6c311a06777a55545f2c4eb46f51911f0f";
/// Size of that file.
const MODEL_BYTES: usize = 12_150_158;
/// Side of the square the model looks at.
pub const SIDE: usize = 320;
/// Bytes of one prepared frame: RGB, one byte per channel.
pub const FRAME_BYTES: usize = SIDE * SIDE * 3;

/// The model's classes, in its output order (`nudenet.py`, NudeNet v3.4).
const LABELS: [&str; 18] = [
    "FEMALE_GENITALIA_COVERED",
    "FACE_FEMALE",
    "BUTTOCKS_EXPOSED",
    "FEMALE_BREAST_EXPOSED",
    "FEMALE_GENITALIA_EXPOSED",
    "MALE_BREAST_EXPOSED",
    "ANUS_EXPOSED",
    "FEET_EXPOSED",
    "BELLY_COVERED",
    "FEET_COVERED",
    "ARMPITS_COVERED",
    "ARMPITS_EXPOSED",
    "FACE_MALE",
    "BELLY_EXPOSED",
    "MALE_GENITALIA_EXPOSED",
    "ANUS_COVERED",
    "FEMALE_BREAST_COVERED",
    "BUTTOCKS_COVERED",
];

/// What the filter keeps out: exposed genitals and anus.
const ALWAYS_BLOCKED: [usize; 3] = [4, 14, 6];
/// Kept out too in the strict mode: exposed female breasts and buttocks.
const STRICT_BLOCKED: [usize; 2] = [3, 2];

/// The streamer's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NudityFilter {
    /// Pictures are checked when the model is there.
    pub enabled: bool,
    /// Also refuse exposed breasts and buttocks.
    pub strict: bool,
    /// A body part counts from this certainty, in percent.
    pub threshold_percent: u8,
}

impl Default for NudityFilter {
    /// On, genitals only, from 40 %: NudeNet itself reports parts from 20 % and keeps boxes from
    /// 25 %, so 40 % leaves out the faintest guesses without missing clear pictures.
    fn default() -> Self {
        Self {
            enabled: true,
            strict: false,
            threshold_percent: 40,
        }
    }
}

/// What the check found.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Nothing that is kept out.
    Clean,
    /// A part that is kept out, with the model's certainty from 0 to 1.
    Flagged {
        /// The part, in plain Ukrainian.
        part: &'static str,
        /// Certainty.
        score: f32,
    },
    /// The filter is off or its model is not downloaded.
    Unavailable,
}

/// The part names people read.
fn part_name(class: usize) -> &'static str {
    match class {
        4 => "відкриті жіночі геніталії",
        14 => "відкриті чоловічі геніталії",
        6 => "відкритий анус",
        3 => "відкриті жіночі груди",
        2 => "відкриті сідниці",
        _ => "відкрите тіло",
    }
}

type Plan = TypedRunnableModel;

/// The loaded model, shared by uploads; `None` until it is downloaded.
#[derive(Default)]
pub struct NudityState {
    model: Mutex<Option<Arc<Plan>>>,
}

/// Why the model could not be installed.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    /// GitHub did not give the file.
    #[error("GitHub не віддав файл моделі ({0}). Спробуйте пізніше.")]
    Download(String),
    /// The file is not the one checked when this version of SyrnykCast was written.
    #[error("Завантажений файл не збігається з перевіреною моделлю NudeNet. Його не встановлено.")]
    WrongFile,
    /// The model could not be read.
    #[error("Модель не вдалося прочитати: {0}")]
    Broken(String),
    /// Writing to the data folder failed.
    #[error("Не вдалося записати модель у теку даних: {0}")]
    Disk(String),
}

fn model_path(data_dir: &Path) -> PathBuf {
    data_dir.join(MODEL_FILE)
}

/// Where the model that ships with SyrnykCast may lie: a path the person
/// names, the system folder of the container and the Arch package, and the project folder for a
/// run from the source. It is a separate file under its own licence (AGPL-3.0), never built into
/// the program.
fn bundled_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = std::env::var_os("SYRNYKCAST_NUDENET_MODEL") {
        paths.push(PathBuf::from(path));
    }
    paths.push(PathBuf::from("/usr/share/syrnykcast/nudenet/320n.onnx"));
    paths.push(PathBuf::from("third_party/nudenet/320n.onnx"));
    paths
}

/// Puts the model that ships with SyrnykCast into the data folder when it is not there yet, so
/// the nudity filter works from the first start without a download. Only the checked release
/// file is taken. Returns where it came from, `None` when nothing was needed or found.
///
/// # Errors
/// Fails when the data folder cannot be written.
pub fn install_bundled(data_dir: &Path) -> Result<Option<PathBuf>, String> {
    install_bundled_from(data_dir, &bundled_candidates())
}

fn install_bundled_from(
    data_dir: &Path,
    candidates: &[PathBuf],
) -> Result<Option<PathBuf>, String> {
    let target = model_path(data_dir);
    if target.is_file() {
        return Ok(None);
    }
    for candidate in candidates {
        let Ok(bytes) = std::fs::read(candidate) else {
            continue;
        };
        if !is_the_model(&bytes) {
            continue;
        }
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        std::fs::write(&target, &bytes).map_err(|error| error.to_string())?;
        return Ok(Some(candidate.clone()));
    }
    Ok(None)
}

/// The streamer's choices.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<NudityFilter, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Stores the streamer's choices.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_settings(app: &App, value: NudityFilter) -> Result<(), AppError> {
    app.save_setting(KEY, &value).await
}

/// Whether the model file is in the data folder.
#[must_use]
pub fn installed(app: &App) -> bool {
    model_path(&app.config.data_dir).is_file()
}

/// True when the bytes are the checked NudeNet release file.
fn is_the_model(bytes: &[u8]) -> bool {
    bytes.len() == MODEL_BYTES && hex::encode(Sha256::digest(bytes)) == MODEL_SHA256
}

/// Builds the runnable model from the file's bytes.
fn load(bytes: &[u8]) -> Result<Arc<Plan>, ModelError> {
    let broken = |error: tract_onnx::prelude::TractError| ModelError::Broken(error.to_string());
    tract_onnx::onnx()
        // The file names symbolic sizes inside the network; the fixed input decides them.
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true)
        .model_for_read(&mut std::io::Cursor::new(bytes))
        .map_err(broken)?
        .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())
        .map_err(broken)?
        .with_output_fact(0, InferenceFact::default())
        .map_err(broken)?
        .into_optimized()
        .map_err(broken)?
        .into_runnable()
        .map_err(broken)
}

/// The model, loading it from the data folder the first time.
fn model(app: &App) -> Option<Arc<Plan>> {
    let mut slot = app
        .nudity
        .model
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if slot.is_none() {
        let bytes = std::fs::read(model_path(&app.config.data_dir)).ok()?;
        // A file changed on disk is not trusted.
        if !is_the_model(&bytes) {
            return None;
        }
        *slot = load(&bytes).ok();
    }
    slot.clone()
}

/// The address to download from; tests point it at a local imitation.
fn download_client(app: &App) -> &reqwest::Client {
    if app.endpoints.allow_local_instances {
        &app.http
    } else {
        // GitHub answers with a redirect to its file storage; the guarded client follows it to
        // public addresses only.
        app.guarded.inner()
    }
}

/// Downloads the model from the official release, checks it and puts it into the data folder.
///
/// # Errors
/// Fails when GitHub does not answer, the file is not the checked one, or the disk fails.
pub async fn install(app: &App) -> Result<(), ModelError> {
    let response = download_client(app)
        .get(&app.endpoints.nudenet_model)
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .send()
        .await
        .map_err(|error| ModelError::Download(error.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(ModelError::Download(format!(
            "код {}",
            response.status().as_u16()
        )));
    }
    let bytes = crate::netguard::read_capped(response, MODEL_BYTES + 1)
        .await
        .map_err(|_| ModelError::WrongFile)?;
    if !is_the_model(&bytes) {
        return Err(ModelError::WrongFile);
    }
    let plan = tokio::task::spawn_blocking({
        let bytes = bytes.clone();
        move || load(&bytes)
    })
    .await
    .map_err(|error| ModelError::Broken(error.to_string()))??;
    let path = model_path(&app.config.data_dir);
    let partial = path.with_extension("part");
    let write = async {
        if let Some(folder) = path.parent() {
            tokio::fs::create_dir_all(folder).await?;
        }
        tokio::fs::write(&partial, &bytes).await?;
        tokio::fs::rename(&partial, &path).await
    };
    write
        .await
        .map_err(|error| ModelError::Disk(error.to_string()))?;
    *app.nudity
        .model
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(plan);
    Ok(())
}

/// The highest score of each class over all the model's guesses for one frame.
fn class_scores(plan: &Arc<Plan>, frame: &[u8]) -> Option<[f32; 18]> {
    let input: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, SIDE, SIDE), |(_, c, y, x)| {
        f32::from(frame[(y * SIDE + x) * 3 + c]) / 255.0
    })
    .into();
    let outputs = plan.run(tvec!(input.into())).ok()?;
    let output = outputs.first()?.to_plain_array_view::<f32>().ok()?;
    // [1, 4 box values + 18 classes, guesses]
    if output.shape().len() != 3 || output.shape()[1] != 4 + LABELS.len() {
        return None;
    }
    let mut best = [0.0_f32; 18];
    for guess in 0..output.shape()[2] {
        for (class, slot) in best.iter_mut().enumerate() {
            *slot = slot.max(output[[0, 4 + class, guess]]);
        }
    }
    Some(best)
}

/// The worst kept-out part among the scores, if it reaches the threshold.
fn judge(scores: &[f32; 18], settings: NudityFilter) -> Option<(usize, f32)> {
    let threshold = f32::from(settings.threshold_percent) / 100.0;
    let strict: &[usize] = if settings.strict {
        &STRICT_BLOCKED
    } else {
        &[]
    };
    ALWAYS_BLOCKED
        .iter()
        .chain(strict)
        .map(|&class| (class, scores[class]))
        .filter(|&(_, score)| score >= threshold)
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Checks prepared frames (see [`FRAME_BYTES`]).
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn check(app: &App, frames: Vec<u8>) -> Result<Verdict, AppError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Ok(Verdict::Unavailable);
    }
    let Some(plan) = model(app) else {
        return Ok(Verdict::Unavailable);
    };
    // A core for a second or more per picture: the broadcast goes first.
    let verdict = crate::aside::thread(move || {
        let mut worst: Option<(usize, f32)> = None;
        for frame in frames.as_chunks::<FRAME_BYTES>().0 {
            // A frame the model cannot read is treated as suspicious, never as clean.
            let Some(scores) = class_scores(&plan, frame) else {
                return Verdict::Flagged {
                    part: "картинка, яку фільтр не зміг прочитати",
                    score: 1.0,
                };
            };
            if let Some(found) = judge(&scores, settings)
                && worst.is_none_or(|(_, score)| found.1 > score)
            {
                worst = Some(found);
            }
        }
        match worst {
            Some((class, score)) => Verdict::Flagged {
                part: part_name(class),
                score,
            },
            None => Verdict::Clean,
        }
    })
    .await
    .unwrap_or(Verdict::Flagged {
        part: "картинка, яку фільтр не зміг перевірити",
        score: 1.0,
    });
    Ok(verdict)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scores(pairs: &[(usize, f32)]) -> [f32; 18] {
        let mut scores = [0.0; 18];
        for &(class, score) in pairs {
            scores[class] = score;
        }
        scores
    }

    #[test]
    fn genitals_are_kept_out_and_breasts_only_in_the_strict_mode() {
        let normal = NudityFilter::default();
        assert_eq!(LABELS[4], "FEMALE_GENITALIA_EXPOSED");
        assert_eq!(LABELS[14], "MALE_GENITALIA_EXPOSED");
        assert_eq!(LABELS[6], "ANUS_EXPOSED");
        assert_eq!(judge(&scores(&[(14, 0.9)]), normal), Some((14, 0.9)));
        assert_eq!(judge(&scores(&[(14, 0.39)]), normal), None);
        // Covered parts and faces never count.
        assert_eq!(
            judge(&scores(&[(0, 0.99), (1, 0.99), (16, 0.99)]), normal),
            None
        );
        let breasts = scores(&[(3, 0.8)]);
        assert_eq!(judge(&breasts, normal), None);
        let strict = NudityFilter {
            strict: true,
            ..normal
        };
        assert_eq!(judge(&breasts, strict), Some((3, 0.8)));
        assert_eq!(
            judge(&scores(&[(3, 0.8), (4, 0.95)]), strict),
            Some((4, 0.95)),
            "the worst part is named"
        );
    }

    #[test]
    fn only_the_checked_release_file_is_accepted() {
        assert!(!is_the_model(b"not a model"));
        assert!(!is_the_model(&vec![0_u8; MODEL_BYTES]));
    }

    /// Runs the real model when its file is given; it is not in the repository (AGPL-3.0).
    #[test]
    fn the_real_model_sees_nothing_to_keep_out_on_a_blank_frame() {
        let Ok(path) = std::env::var("SYRNYK_NUDENET_MODEL") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        assert!(is_the_model(&bytes));
        let plan = load(&bytes).unwrap();
        let blank = vec![128_u8; FRAME_BYTES];
        let scores = class_scores(&plan, &blank).unwrap();
        assert_eq!(judge(&scores, NudityFilter::default()), None, "{scores:?}");
    }
    #[test]
    fn the_model_that_ships_with_syrnykcast_is_installed_once_and_only_when_it_is_the_real_one() {
        let shipped =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/nudenet/320n.onnx");
        let dir = std::env::temp_dir().join(format!("syrnyk-nudenet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let fake = dir.join("fake.onnx");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&fake, b"not the model").unwrap();
        let data = dir.join("data");
        // A file that is not the checked release is never taken.
        assert_eq!(
            install_bundled_from(&data, std::slice::from_ref(&fake)).unwrap(),
            None
        );
        assert!(!model_path(&data).is_file());
        assert_eq!(
            install_bundled_from(&data, &[fake, shipped.clone()]).unwrap(),
            Some(shipped.clone())
        );
        assert!(is_the_model(&std::fs::read(model_path(&data)).unwrap()));
        // Once installed, nothing is copied again.
        assert_eq!(install_bundled_from(&data, &[shipped]).unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
