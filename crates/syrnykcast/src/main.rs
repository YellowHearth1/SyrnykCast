//! Command-line entry point.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use syrnykcast::config::Config;
use syrnykcast::sandbox::{self, SandboxState};
use syrnykcast::{probe_helper, server, wizard};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const USAGE: &str = "Використання:
  syrnykcast setup [--config ФАЙЛ] [--no-open]   відкрити майстер налаштування на цьому комп'ютері
  syrnykcast serve [--config ФАЙЛ | --env]   запустити сервер
  syrnykcast setup-link [--config ФАЙЛ | --env]   показати посилання на перше налаштування, у якому вже є код
  syrnykcast check [--config ФАЙЛ]   перевірити файл налаштувань і диск з текою даних
  syrnykcast probe [--ffmpeg ПРОГРАМА]   показати відеокарту й робочі кодувальники
  syrnykcast reset-2fa [--config ФАЙЛ | --env]   вимкнути 2FA, якщо втрачено телефон і коди відновлення
  syrnykcast reset-password [--config ФАЙЛ | --env]   замінити забутий пароль власника новим випадковим
  syrnykcast owner-session [--config ФАЙЛ | --env] [--minutes N]   короткий сеанс власника для скриптів scripts/login (типово 15 хв, до 60)
  syrnykcast import-emoji [--config ФАЙЛ | --env] [--replace] [--category НАЗВА] ТЕКА   додати емоджі з теки
  syrnykcast sandbox-check --config ФАЙЛ ШЛЯХ   перевірити, чи бачить ізольований сервер цей файл
  syrnykcast network-apply --plan ФАЙЛ [--firewall-only]   застосувати мережевий план (потрібен root)
  syrnykcast export [--config ФАЙЛ | --env] [--recordings] --out АРХІВ   зробити архів для перенесення сайту на інший комп'ютер (--recordings — разом із записами етерів)
  syrnykcast check-archive АРХІВ   перевірити архів байт у байт, нічого не змінюючи
  syrnykcast import [--config ФАЙЛ | --env] АРХІВ   перенести дані з архіву (сервер має бути зупинено)
  syrnykcast version   показати версію програми
  syrnykcast ai-report [--lang uk|en] [--hide-domain ДОМЕН]...   прибрати секрети й адреси з опису проблеми (стандартний вхід) для ШІ; нічого не надсилає
У контейнері --env діє й без вказівки, якщо не названо файл.";

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn config_path(args: &[String]) -> PathBuf {
    option(args, "--config").map_or_else(wizard::default_config_path, PathBuf::from)
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())
}

fn isolate(config: &Config) -> Result<SandboxState, String> {
    std::fs::create_dir_all(&config.data_dir).map_err(|error| error.to_string())?;
    // The model that ships with SyrnykCast is read before isolation hides its folder.
    match syrnykcast::nudity::install_bundled(&config.data_dir) {
        Ok(Some(from)) => {
            tracing::info!(from = %from.display(), "the nudity filter's model was installed")
        }
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(%error, "the nudity filter's model that ships with SyrnykCast was not installed")
        }
    }
    let others: Vec<&std::path::Path> = [&config.clips_dir, &config.backup_dir]
        .into_iter()
        .flatten()
        .map(PathBuf::as_path)
        .collect();
    for folder in &others {
        if syrnykcast::storage::missing_disk(folder).is_none()
            && let Err(error) = std::fs::create_dir_all(folder)
        {
            tracing::warn!(%error, folder = %folder.display(), "the folder could not be made");
        }
    }
    // The whole folder, because the file is replaced by a new one on every write.
    let inboxes: Vec<&Path> = config
        .monobank_file
        .iter()
        .filter_map(|file| file.parent())
        .collect();
    for folder in &inboxes {
        if !folder.is_dir() {
            tracing::warn!(
                "the folder of monobank_file is missing or closed; start the server again once it is there"
            );
        }
    }
    sandbox::restrict(&config.data_dir, &others, &inboxes)
        .map_err(|error| format!("не вдалося ввімкнути ізоляцію: {error}"))
}

/// True when settings come from `SYRNYKCAST_*` variables. Inside the image they do unless a file
/// is named, so a command run with `docker exec` needs no extra flag (requirement В-619).
fn uses_env(args: &[String], in_container: bool) -> bool {
    args.iter().any(|arg| arg == "--env") || (in_container && option(args, "--config").is_none())
}

fn in_container() -> bool {
    std::env::var_os("SYRNYKCAST_IN_CONTAINER").is_some()
}

/// Settings come from the environment in containers and from the file elsewhere.
fn load_config(args: &[String]) -> Result<(Config, PathBuf), String> {
    let path = config_path(args);
    let config = if uses_env(args, in_container()) {
        Config::from_env()
    } else {
        Config::load(&path)
    };
    config
        .map(|config| (config, path))
        .map_err(|error| error.to_string())
}

/// Answers the container health check without extra programs in the image.
fn health() -> Result<(), String> {
    use std::io::{Read, Write};
    let bind = std::env::var("SYRNYKCAST_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let port: u16 = bind
        .rsplit(':')
        .next()
        .ok_or("invalid SYRNYKCAST_BIND")?
        .parse()
        .map_err(|_| "invalid SYRNYKCAST_BIND")?;
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .map_err(|error| error.to_string())?;
    stream
        .write_all(
            b"GET /healthz HTTP/1.0
Host: localhost

",
        )
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    if answer.starts_with("HTTP/1.1 200") || answer.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err("the server is not healthy".into())
    }
}

/// The disk part of `check` (requirement В-506): the disk is mounted, how much room is left and,
/// when the folder exists, how fast it writes. Nothing is created.
fn check_data_folder(data_dir: &Path) -> Result<(), String> {
    syrnykcast::storage::check_data_disk(data_dir)?;
    if !data_dir.is_dir() {
        println!(
            "Тека даних {} ще не існує: сервер створить її під час першого запуску.",
            data_dir.display()
        );
        return Ok(());
    }
    let gigabytes = |bytes: u64| format!("{:.1}", bytes as f64 / 1e9).replace('.', ",");
    if let (Some(free), Some(total)) = (
        syrnykcast::disk::free_bytes(data_dir),
        syrnykcast::disk::total_bytes(data_dir),
    ) {
        println!(
            "Тека даних {}: вільно {} ГБ з {} ГБ.",
            data_dir.display(),
            gigabytes(free),
            gigabytes(total)
        );
    }
    let speed = syrnykcast::disk::write_speed(data_dir)
        .map_err(|error| format!("Не вдалося записати пробний файл у теку даних: {error}"))?;
    let shown = format!("{speed:.1}").replace('.', ",");
    if speed < syrnykcast::disk::SLOW_MB_PER_S {
        println!(
            "Диск записує {shown} МБ/с — це повільно: емоджі, наліпки, кліпи й база гальмуватимуть. Для теки даних краще SSD, жорсткий диск або флешка USB 3."
        );
    } else {
        println!("Диск записує {shown} МБ/с — цього досить для сайту.");
    }
    Ok(())
}

fn serve(args: &[String]) -> Result<(), String> {
    let (mut config, path) = load_config(args)?;
    // Before anything creates or opens the data folder: a disk that is not mounted would leave
    // an empty folder on the system disk in its place (requirement В-506).
    syrnykcast::storage::check_data_disk(&config.data_dir)?;
    // Read now: the isolated server cannot see this file later.
    config.local_gateway = syrnykcast::http::local::container_gateway();
    // The helper must start first: the isolated server may not run this program's file later.
    let helper = match probe_helper::spawn(&path, uses_env(args, in_container())) {
        Ok(helper) => Some(helper),
        Err(error) => {
            tracing::warn!(%error, "encoder tests are unavailable");
            None
        }
    };
    // An archive uploaded through the panel takes the place of the data before anything opens it.
    match syrnykcast::moving::apply_pending(&config.data_dir) {
        Ok(Some(imported)) => {
            tracing::info!(
                files = imported.manifest.files.len(),
                "the site's data was moved in from an archive"
            );
        }
        Ok(None) => {}
        // Starting now would open an empty site while the real data lies aside.
        Err(error @ syrnykcast::moving::MoveError::HalfDone { .. }) => {
            return Err(error.to_string());
        }
        Err(error) => {
            tracing::error!(%error, "the uploaded archive could not be applied; the old data stays")
        }
    }
    // Landlock covers only threads created afterwards, so it comes before the async runtime.
    let state = isolate(&config)?;
    match state {
        SandboxState::Full => tracing::info!("filesystem isolation is active"),
        SandboxState::Partial => {
            tracing::warn!("filesystem isolation is only partly supported by this kernel")
        }
        SandboxState::Unavailable => {
            tracing::warn!("this kernel has no Landlock: filesystem isolation is off")
        }
    }
    // After an archive has taken its place and before anything writes into the database.
    if let Some(newer) = syrnykcast::backups::newer_database(&config) {
        if !std::env::var(syrnykcast::backups::NEWER_DATABASE).is_ok_and(|value| value == "1") {
            let settings = (!uses_env(args, in_container())).then_some(path.as_path());
            return Err(newer.explain(&config, settings));
        }
        tracing::warn!(
            stored = newer.stored,
            known = newer.known,
            "a newer version changed this database; starting anyway, as asked"
        );
    }
    syrnykcast::backups::before_update(&config);
    let started = runtime()?.block_on(server::serve(config.clone(), helper));
    started.map_err(|error| {
        // The check reads the whole database, so it waits until the start has failed.
        let settings = (!uses_env(args, in_container())).then_some(path.as_path());
        match syrnykcast::backups::explain_damage(&config, settings) {
            Some(damage) => format!("{damage}\n({error})"),
            None => error.to_string(),
        }
    })
}

/// «1 файл», «3 файли», «5 файлів».
fn files_text(count: usize) -> String {
    let number = i64::try_from(count).unwrap_or(i64::MAX);
    format!(
        "{count} {}",
        syrnyk_core::rewards::ukrainian_plural(number, "файл", "файли", "файлів")
    )
}

/// Makes an archive of the site for another computer (В-471).
fn export(args: &[String]) -> Result<(), String> {
    let (config, _) = load_config(args)?;
    let out = PathBuf::from(option(args, "--out").ok_or(USAGE)?);
    let copy = config.data_dir.join("export-snapshot.db");
    let result = syrnykcast::moving::snapshot(&config.data_dir.join("syrnykcast.db"), &copy)
        .and_then(|()| {
            let contents = syrnykcast::moving::Contents {
                clips_dir: config.clips_dir.clone(),
                recordings: args.iter().any(|arg| arg == "--recordings"),
            };
            syrnykcast::moving::write_archive(
                &config.data_dir,
                &copy,
                &config.origin(),
                &contents,
                &out,
            )
        });
    let _ = std::fs::remove_file(&copy);
    let manifest = result.map_err(|error| error.to_string())?;
    println!(
        "Архів готовий і перевірений байт у байт: {} ({}, {} МБ).",
        out.display(),
        files_text(manifest.files.len()),
        manifest.total_bytes().div_ceil(1024 * 1024)
    );
    println!(
        "У ньому ключ шифрування й усі дані сайту: зберігайте його так само обережно, як пароль."
    );
    Ok(())
}

/// Checks an archive without changing anything.
fn check_archive(args: &[String]) -> Result<(), String> {
    let archive = args.get(1).ok_or(USAGE)?;
    let manifest =
        syrnykcast::moving::verify(Path::new(archive)).map_err(|error| error.to_string())?;
    println!(
        "Архів цілий: {} збігаються з описом байт у байт.",
        files_text(manifest.files.len())
    );
    println!(
        "Зроблено версією {} для сайту {}.",
        manifest.app_version, manifest.site
    );
    Ok(())
}

/// Moves the data from an archive into this computer's data folder.
fn import(args: &[String]) -> Result<(), String> {
    let (config, _) = load_config(args)?;
    let archive = args
        .iter()
        .skip(1)
        .rfind(|arg| {
            !arg.starts_with("--") && option(args, "--config").as_deref() != Some(arg.as_str())
        })
        .ok_or(USAGE)?;
    if syrnykcast::moving::server_running(config.bind) {
        return Err(syrnykcast::moving::MoveError::Running.to_string());
    }
    syrnykcast::storage::check_data_disk(&config.data_dir)?;
    let imported = syrnykcast::moving::import(&config.data_dir, Path::new(archive))
        .map_err(|error| error.to_string())?;
    println!(
        "Перенесено й перевірено байт у байт: {} з сайту {}.",
        files_text(imported.manifest.files.len()),
        imported.manifest.site
    );
    if let Some(kept) = imported.kept {
        println!(
            "Попередні дані цього комп'ютера збережено в {}. Видаліть цю теку, коли переконаєтеся, що все працює.",
            kept.display()
        );
    }
    if imported.manifest.site != config.origin() {
        println!(
            "Адреса сайту змінилася: було {}, тепер {}. Оновіть адреси повернення (callback) у застосунках Twitch, Google та інших сервісів входу — див. docs/guide/moving.md.",
            imported.manifest.site,
            config.origin()
        );
    }
    println!("Запустіть сервер.");
    Ok(())
}

fn sandbox_check(args: &[String]) -> Result<(), String> {
    let config = Config::load(&config_path(args)).map_err(|error| error.to_string())?;
    let target = args.last().ok_or(USAGE)?;
    let state = isolate(&config)?;
    let readable = std::fs::read(target).is_ok();
    println!(
        "{state:?} {}",
        if readable { "readable" } else { "blocked" }
    );
    Ok(())
}

/// Imports a folder of emoji and prints what happened to every file.
fn import_emoji(args: &[String]) -> Result<(), String> {
    use syrnykcast::emoji_import::{Outcome, import_folder};
    let folder = args
        .last()
        .filter(|last| !last.starts_with("--") && args.len() > 1)
        .ok_or(USAGE)?;
    let (config, _) = load_config(args)?;
    let replace = args.iter().any(|arg| arg == "--replace");
    let category = option(args, "--category").unwrap_or_default();
    let results = runtime()?.block_on(import_folder(
        &config.data_dir,
        &config.media.ffmpeg,
        Path::new(folder),
        replace,
        category.trim(),
    ))?;
    let (mut added, mut kept, mut skipped) = (0, 0, 0);
    for (file, outcome) in &results {
        let file = file.file_name().unwrap_or_default().to_string_lossy();
        match outcome {
            Outcome::Added(name) => {
                added += 1;
                println!("+ :{name}:  ← {file}");
            }
            Outcome::Kept(name) => {
                kept += 1;
                println!("= :{name}: уже є, залишено  ← {file}");
            }
            Outcome::Skipped(reason) => {
                skipped += 1;
                println!("! {file}: {reason}");
            }
        }
    }
    println!("Додано {added}, залишено наявних {kept}, пропущено {skipped}.");
    Ok(())
}

/// Prints the address the owner opens next: the first-run page with the setup code in it, or the
/// settings once the owner exists. Only the address goes to standard output, so a script can
/// take it; the explanation goes to standard error.
fn setup_link(args: &[String]) -> Result<(), String> {
    use syrnykcast::owner_link::{OwnerLink, owner_link};
    let (config, _) = load_config(args)?;
    // compose.yaml passes the port it publishes the local door on; it may not be 8081.
    let published = std::env::var("SYRNYKCAST_PUBLISHED_LOCAL_PORT")
        .ok()
        .and_then(|port| port.parse().ok());
    let link = owner_link(&config, published).map_err(|error| error.to_string())?;
    match &link {
        OwnerLink::Setup(_) => eprintln!(
            "Відкрийте це посилання в браузері на комп'ютері сервера: код налаштування вже в ньому, лишиться вписати ім'я й пароль."
        ),
        OwnerLink::Settings(_) => eprintln!("Власника вже створено. Налаштування сайту:"),
    }
    println!("{}", link.address());
    Ok(())
}

/// Prints only the session cookie, so a script can read it from the output and nothing else.
fn owner_session(args: &[String]) -> Result<(), String> {
    let (config, _) = load_config(args)?;
    let minutes = match option(args, "--minutes") {
        Some(value) => value
            .parse::<i64>()
            .map_err(|_| format!("--minutes: потрібне ціле число хвилин, а не «{value}»"))?,
        None => syrnykcast::security::SCRIPT_SESSION_MINUTES,
    };
    let token = syrnykcast::security::owner_session_offline(&config.data_dir, minutes)
        .map_err(|error| error.to_string())?;
    println!("{token}");
    Ok(())
}

/// «Скопіювати опис для ШІ» for scripts (В-758): reads the description a script wrote from
/// standard input and prints it cleaned, with the versions and the request at the end. Nothing is
/// sent anywhere; the person reads the text in the terminal and copies it.
fn ai_report(args: &[String]) -> Result<(), String> {
    use std::io::Read;
    use syrnykcast::ai_report::{Language, terminal_report};
    let language = match option(args, "--lang") {
        Some(code) => Language::parse(&code)
            .ok_or_else(|| format!("--lang: можна uk або en, а не «{code}»"))?,
        None => Language::Ukrainian,
    };
    let domains: Vec<String> = args
        .windows(2)
        .filter(|pair| pair[0] == "--hide-domain")
        .map(|pair| pair[1].clone())
        .collect();
    // Four times the longest text in bytes covers it in any script; the rest is never read.
    let limit = u64::try_from(syrnyk_core::ai_report::TEXT_LIMIT * 4).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Не вдалося прочитати опис: {error}"))?;
    print!(
        "{}",
        terminal_report(&String::from_utf8_lossy(&bytes), &domains, language)
    );
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("setup") => runtime()?.block_on(wizard::run(
            config_path(args),
            !args.iter().any(|arg| arg == "--no-open"),
        )),
        Some("serve") => serve(args),
        Some("setup-link") => setup_link(args),
        Some("version" | "--version") => {
            println!("SyrnykCast {}", syrnykcast::releases::CURRENT);
            Ok(())
        }
        Some("health") => health(),
        Some("check") => {
            let config = Config::load(&config_path(args)).map_err(|error| error.to_string())?;
            println!("Налаштування правильні. Адреса сайту: {}", config.origin());
            check_data_folder(&config.data_dir)
        }
        Some("sandbox-check") => sandbox_check(args),
        Some("reset-2fa") => {
            let (config, _) = load_config(args)?;
            syrnykcast::security::reset_offline(&config.data_dir)
                .map_err(|error| error.to_string())?;
            println!(
                "Двофакторний вхід вимкнено, усі сеанси власника завершено. Увійдіть за паролем і ввімкніть його знову."
            );
            Ok(())
        }
        Some("reset-password") => {
            let (config, _) = load_config(args)?;
            let password = syrnykcast::security::reset_password_offline(&config.data_dir)
                .map_err(|error| error.to_string())?;
            println!("Новий пароль власника: {password}");
            println!(
                "Усі сеанси власника завершено. Увійдіть із цим паролем на комп'ютері сервера й змініть його в розділі «Безпека»."
            );
            Ok(())
        }
        Some("owner-session") => owner_session(args),
        Some("ai-report") => ai_report(args),
        Some("export") => export(args),
        Some("check-archive") => check_archive(args),
        Some("import") => import(args),
        Some("import-emoji") => import_emoji(args),
        Some("probe-helper") => {
            let (config, _) = load_config(args)?;
            probe_helper::run(&config.media.ffmpeg, &config.data_dir)
        }
        Some("probe") => {
            let ffmpeg = option(args, "--ffmpeg").unwrap_or_else(|| "ffmpeg".into());
            let report = runtime()?.block_on(syrnyk_media::probe::detect_hardware(&ffmpeg));
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
            );
            Ok(())
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    tracing_subscriber::registry()
        .with(syrnykcast::privacy::log_filter())
        .with(tracing_subscriber::fmt::layer())
        .with(syrnykcast::server_health::Journal)
        .init();
    syrnykcast::one_request::guard_process();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("network-apply") {
        let Some(plan) = option(&args, "--plan") else {
            eprintln!("{USAGE}");
            return ExitCode::from(64);
        };
        return ExitCode::from(wizard::network_apply(
            Path::new(&plan),
            args.iter().any(|arg| arg == "--firewall-only"),
        ));
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::uses_env;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn inside_the_image_settings_come_from_the_environment_unless_a_file_is_named() {
        assert!(uses_env(&args(&["setup-link"]), true));
        assert!(uses_env(&args(&["reset-2fa", "--env"]), true));
        assert!(!uses_env(
            &args(&["setup-link", "--config", "/data/other.toml"]),
            true
        ));
    }

    #[test]
    fn outside_the_image_only_the_flag_chooses_the_environment() {
        assert!(!uses_env(&args(&["setup-link"]), false));
        assert!(uses_env(&args(&["serve", "--env"]), false));
    }
}
