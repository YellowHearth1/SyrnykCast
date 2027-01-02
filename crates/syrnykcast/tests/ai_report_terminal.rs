//! «Опис для ШІ» in the terminal (В-758): `syrnykcast ai-report` and the scripts' library
//! `scripts/lib/ai-report.sh`, which prints a description only after the program has cleaned it.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const PROGRAM: &str = env!("CARGO_BIN_EXE_syrnykcast");

/// Runs `syrnykcast ai-report` with `args`, feeding `input` on standard input.
fn ai_report(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(PROGRAM)
        .arg("ai-report")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let written = child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes());
    // A program that refuses its options ends without reading, sometimes before this is written.
    if let Err(error) = written {
        assert_eq!(error.kind(), ErrorKind::BrokenPipe, "input written");
    }
    child.wait_with_output().expect("the program ends")
}

/// Runs `script` in bash after loading `library`, with `program` as SYRNYKCAST_BIN (or none) and
/// a PATH on which no `syrnykcast` can be found.
fn with_library(library: &Path, program: Option<&str>, script: &str) -> String {
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(format!(
            "set -euo pipefail; source '{}'; {script}",
            library.display()
        ))
        .env("PATH", "/usr/bin:/bin")
        .env_remove("SYRNYKCAST_BIN")
        .env_remove("AI_REPORT_IMAGE");
    if let Some(program) = program {
        command.env("SYRNYKCAST_BIN", program);
    }
    let output = command.output().expect("bash runs");
    assert!(
        output.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8")
}

const OFFER: &str = r#"ai_report_offer 'deploy/container/start.sh, крок «Збирання й запуск»' 'встановити SyrnykCast' 'сервер запущено' 'Сервер не запустився.' '- [Потрібна дія] Домен stream.example.ua вказує на 203.0.113.7' "$(for i in $(seq 1 30); do echo "рядок $i"; done; echo 'token=testtokentesttoken email olena@example.org')""#;

#[test]
fn the_program_cleans_a_description_from_standard_input() {
    let input = "Де: майстер\nКлюч трансляції: live_abc123def456ghi789\nDNS: stream.example.ua -> 203.0.113.7, пошта olena@example.org, тека /home/olena/syrnyk\n";
    let output = ai_report(&[], input);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("UTF-8");
    assert!(
        text.starts_with("Де: майстер\nКлюч трансляції: [прибрано: секрет]\nDNS: stream.example.ua -> [прибрано: адреса], пошта [прибрано: пошта], тека ~/syrnyk\n\nВерсії: SyrnykCast "),
        "{text}"
    );
    assert!(
        text.ends_with("\n\nПоясни, у чому найімовірніше проблема і що зробити першим.\n"),
        "{text}"
    );

    let english = ai_report(
        &["--lang", "en", "--hide-domain", "stream.example.ua"],
        input,
    );
    let text = String::from_utf8(english.stdout).expect("UTF-8");
    assert!(
        text.contains("DNS: [domain removed] -> [address removed]"),
        "{text}"
    );
    assert!(text.contains("\nVersions: SyrnykCast "), "{text}");

    let wrong = ai_report(&["--lang", "ru"], input);
    assert!(!wrong.status.success(), "only uk and en are offered");
    assert!(
        wrong.stdout.is_empty(),
        "nothing is printed on a wrong option"
    );
}

#[test]
fn a_script_prints_the_description_only_after_the_program_cleaned_it() {
    let library = repository().join("scripts/lib/ai-report.sh");
    let text = with_library(&library, Some(PROGRAM), OFFER);
    let start = text.find("----- Опис для ШІ").expect("the opening line");
    let end = text
        .find("----- Кінець опису для ШІ -----")
        .expect("the closing line");
    let body = &text[start..end];
    assert!(
        body.contains("Де: deploy/container/start.sh, крок «Збирання й запуск»"),
        "{body}"
    );
    assert!(
        body.contains("Що відбувається натомість: Сервер не запустився."),
        "{body}"
    );
    assert!(
        body.contains("Результати перевірок:\n- [Потрібна дія] Домен stream.example.ua вказує на [прибрано: адреса]"),
        "{body}"
    );
    assert!(
        body.contains("token=[прибрано: секрет] email [прибрано: пошта]"),
        "{body}"
    );
    for gone in ["203.0.113.7", "testtokentesttoken", "olena@example.org"] {
        assert!(!body.contains(gone), "{gone} stays hidden: {body}");
    }
    assert!(
        !body.contains("рядок 11\n"),
        "only the last lines of the log: {body}"
    );
    assert!(body.contains("рядок 12\n"), "{body}");
    assert!(body.contains("\n\nВерсії: SyrnykCast "), "{body}");
}

#[test]
fn without_the_program_no_uncleaned_text_is_shown() {
    // A copy of the library outside the repository finds no build in a target folder.
    let folder = std::env::temp_dir().join(format!("syrnyk-ai-report-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("scripts/lib")).expect("folder");
    let library = folder.join("scripts/lib/ai-report.sh");
    std::fs::copy(repository().join("scripts/lib/ai-report.sh"), &library).expect("copy");
    let text = with_library(&library, None, OFFER);
    std::fs::remove_dir_all(&folder).expect("cleaned up");
    assert!(!text.contains("Опис для ШІ:"), "{text}");
    assert!(!text.contains("203.0.113.7"), "{text}");
    assert!(
        text.contains("з'явиться тут, коли SyrnykCast уже зібрано"),
        "{text}"
    );

    // An older program without `ai-report` counts as none.
    // `SYRNYKCAST_BIN` comes first, so it is tried before any build in target/.
    let library = repository().join("scripts/lib/ai-report.sh");
    let old = with_library(&library, Some("/bin/false"), OFFER);
    assert!(!old.contains("Опис для ШІ:"), "{old}");
}

#[test]
fn check_host_ends_with_a_description_when_a_check_fails() {
    // A domain under the reserved `.invalid` zone never resolves, so at least that check warns.
    let output = Command::new("bash")
        .arg(repository().join("scripts/check-host.sh"))
        .args(["--domain", "stream.example.invalid"])
        .env("SYRNYKCAST_BIN", PROGRAM)
        .output()
        .expect("bash runs");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("----- Опис для ШІ"), "{text}");
    assert!(
        text.contains("- [Увага] Домен stream.example.invalid ще не вказує на жодну адресу."),
        "{text}"
    );
    assert!(text.contains("----- Кінець опису для ШІ -----"), "{text}");
}
