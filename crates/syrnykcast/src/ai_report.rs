//! «Скопіювати опис для ШІ» (В-758) on the server. The page assembles a description of a problem
//! in the interface language and sends it here; the server removes secrets, addresses and e-mail
//! addresses (`syrnyk_core::ai_report`), adds the versions of the program and the system, and
//! answers. The page shows the result before anything is copied. The server sends the text nowhere
//! and contacts no AI service.

use serde::Deserialize;
use serde_json::{Value, json};
use syrnyk_core::ai_report::{Labels, redact};

/// At most this many domains come from the page (the one typed in the setup wizard and the old one).
const PAGE_DOMAINS: usize = 4;

/// What the page sends.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// The description, with the problem, the checks and a short excerpt of the log.
    text: String,
    /// The person ticked «Прибрати й домен сайту».
    #[serde(default)]
    hide_domain: bool,
    /// Domains typed on the page that are not saved yet, such as in the setup wizard.
    #[serde(default)]
    domains: Vec<String>,
    /// The labels written in place of removed pieces, in the interface language.
    #[serde(default)]
    labels: Labels,
}

/// A domain as typed, if it is one: letters, digits, `-` and dots, with at least one dot.
fn domain_name(text: &str) -> Option<String> {
    let name = text.trim().trim_end_matches('.').to_lowercase();
    let valid = (3..=253).contains(&name.len())
        && name.contains('.')
        && !name.starts_with('.')
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '.' | '-'));
    valid.then_some(name)
}

/// The site's domain and, for `stream.example.ua`, its parent `example.ua`, which DNS panels show.
fn with_parent(domain: String, out: &mut Vec<String>) {
    let parent = domain
        .split_once('.')
        .map(|(_, rest)| rest.to_owned())
        .filter(|rest| rest.contains('.'));
    out.push(domain);
    out.extend(parent);
}

/// The redacted description and the versions to add to it. `site_domains` are the domains the
/// server knows; they are hidden only when the person asked.
#[must_use]
pub fn answer(request: Request, site_domains: &[String]) -> Value {
    let mut domains = Vec::new();
    if request.hide_domain {
        let typed = request.domains.iter().take(PAGE_DOMAINS);
        for domain in site_domains
            .iter()
            .chain(typed)
            .filter_map(|text| domain_name(text))
        {
            with_parent(domain, &mut domains);
        }
        // The longest first, so `www.stream.example.ua` is hidden before `example.ua`.
        domains.sort_by_key(|domain| std::cmp::Reverse(domain.len()));
        domains.dedup();
    }
    let hidden: Vec<&str> = domains.iter().map(String::as_str).collect();
    let redacted = redact(&request.text, &hidden, &request.labels);
    json!({ "text": redacted.text, "removed": redacted.removed, "versions": versions() })
}

/// `SyrnykCast 0.0.1; Arch Linux; Linux 6.12.8-arch1-1; x86_64`: what an assistant needs to
/// know about the program and the system. Nothing in it names the person.
#[must_use]
pub fn versions() -> String {
    let mut parts = vec![format!("SyrnykCast {}", env!("CARGO_PKG_VERSION"))];
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    if let Some(name) = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|name| name.trim_matches('"').chars().take(60).collect::<String>())
        .filter(|name| !name.is_empty())
    {
        parts.push(name);
    }
    if let Ok(kernel) = std::fs::read_to_string("/proc/sys/kernel/osrelease") {
        parts.push(format!("{} {}", std::env::consts::OS, kernel.trim()));
    } else {
        parts.push(std::env::consts::OS.to_owned());
    }
    parts.push(std::env::consts::ARCH.to_owned());
    parts.join("; ")
}

/// The language of a description printed in the terminal (`syrnykcast ai-report`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// Ukrainian, the default: the installation scripts speak it.
    Ukrainian,
    /// English.
    English,
}

impl Language {
    /// `uk` or `en`, as `--lang` takes it.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "uk" => Some(Self::Ukrainian),
            "en" => Some(Self::English),
            _ => None,
        }
    }

    /// The labels in place of removed pieces, the same words the site uses.
    fn labels(self) -> Labels {
        match self {
            Self::Ukrainian => Labels {
                secret: "[прибрано: секрет]".to_owned(),
                address: "[прибрано: адреса]".to_owned(),
                email: "[прибрано: пошта]".to_owned(),
                domain: "[прибрано: домен]".to_owned(),
            },
            Self::English => Labels::default(),
        }
    }

    /// The name of the versions line and the request at the end, as on the site.
    const fn closing(self) -> (&'static str, &'static str) {
        match self {
            Self::Ukrainian => (
                "Версії",
                "Поясни, у чому найімовірніше проблема і що зробити першим.",
            ),
            Self::English => (
                "Versions",
                "Explain what the problem most likely is and what to do first.",
            ),
        }
    }
}

/// «Скопіювати опис для ШІ» in a terminal (В-758): a script writes the description, and this
/// returns what the person reads and copies, with the same cleaning as on the site, the versions
/// and the request at the end. `domains` are hidden with their parent zones; a script passes them
/// only when the person asked.
#[must_use]
pub fn terminal_report(text: &str, domains: &[String], language: Language) -> String {
    let mut hidden = Vec::new();
    for domain in domains.iter().filter_map(|text| domain_name(text)) {
        with_parent(domain, &mut hidden);
    }
    hidden.sort_by_key(|domain| std::cmp::Reverse(domain.len()));
    hidden.dedup();
    let hidden: Vec<&str> = hidden.iter().map(String::as_str).collect();
    let redacted = redact(text.trim_end(), &hidden, &language.labels());
    let (versions_name, ask) = language.closing();
    format!(
        "{}\n\n{versions_name}: {}\n\n{ask}\n",
        redacted.text,
        versions()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str, hide_domain: bool, domains: &[&str]) -> Request {
        Request {
            text: text.to_owned(),
            hide_domain,
            domains: domains.iter().map(|domain| (*domain).to_owned()).collect(),
            labels: Labels::default(),
        }
    }

    #[test]
    fn the_domain_and_its_zone_go_only_when_ticked() {
        let text = "Запис A для stream.example.ua у зоні example.ua; старий old.example.org";
        let site = ["stream.example.ua".to_owned()];
        let kept = answer(request(text, false, &["old.example.org"]), &site);
        assert_eq!(kept["text"], text);
        let hidden = answer(
            request(text, true, &["old.example.org", "not a domain"]),
            &site,
        );
        assert_eq!(
            hidden["text"],
            "Запис A для [domain removed] у зоні [domain removed]; старий [domain removed]"
        );
        assert_eq!(hidden["removed"]["domains"], 3);
    }

    #[test]
    fn secrets_go_and_versions_come_along() {
        let result = answer(request("token=abc 192.0.2.1", false, &[]), &[]);
        assert_eq!(result["text"], "token=[secret removed] [address removed]");
        let versions = result["versions"].as_str().unwrap_or_default();
        assert!(versions.starts_with("SyrnykCast "), "{versions}");
        assert!(versions.ends_with(std::env::consts::ARCH), "{versions}");
    }

    #[test]
    fn the_terminal_text_is_cleaned_in_the_chosen_language() {
        let text =
            "Ключ трансляції: live_abc123def456ghi789\nDNS: stream.example.ua -> 203.0.113.7\n";
        let kept = terminal_report(text, &[], Language::Ukrainian);
        assert!(kept.starts_with("Ключ трансляції: [прибрано: секрет]\nDNS: stream.example.ua -> [прибрано: адреса]\n\nВерсії: SyrnykCast "), "{kept}");
        assert!(
            kept.ends_with("\n\nПоясни, у чому найімовірніше проблема і що зробити першим.\n"),
            "{kept}"
        );
        let hidden = terminal_report(
            text,
            &["stream.example.ua".to_owned(), "not a domain".to_owned()],
            Language::English,
        );
        assert!(
            hidden.contains("DNS: [domain removed] -> [address removed]\n\nVersions: SyrnykCast "),
            "{hidden}"
        );
        assert!(hidden.ends_with("what to do first.\n"), "{hidden}");
    }

    #[test]
    fn only_uk_and_en_are_languages() {
        assert_eq!(Language::parse("uk"), Some(Language::Ukrainian));
        assert_eq!(Language::parse("en"), Some(Language::English));
        assert_eq!(Language::parse("ru"), None);
        assert_eq!(Language::parse(""), None);
    }
}
