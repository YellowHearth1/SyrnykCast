//! Turns the setup wizard's answers into web-server and firewall changes.
//!
//! Only `network-apply`, started explicitly with root rights, performs these changes. It accepts
//! one strictly validated plan and never receives text it would hand to a shell. The existing
//! Caddyfile is kept: SyrnykCast adds one `import` line and manages its own separate file.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use thiserror::Error;

/// Marks every firewall rule created here so it can be found and replaced.
pub const RULE_COMMENT: &str = "syrnykcast";
/// Main Caddy configuration.
pub const CADDYFILE: &str = "/etc/caddy/Caddyfile";
/// Site configuration owned by SyrnykCast.
pub const SITE_FILE: &str = "/etc/caddy/syrnykcast.caddy";
/// Copy made before the Caddyfile is first changed.
pub const CADDY_BACKUP: &str = "/etc/caddy/Caddyfile.before-syrnykcast";
/// Plan kept for re-applying firewall rules after a reboot.
pub const SAVED_PLAN: &str = "/etc/syrnykcast/network-plan.json";
const IMPORT_LINE: &str = "import /etc/caddy/syrnykcast.caddy";
/// Let's Encrypt validation and the redirect to HTTPS use this port.
const ACME_HTTP_PORT: u16 = 80;
/// Ports below this belong to well-known services and cannot be chosen for the media relay.
const MIN_MEDIA_PORT: u16 = 1024;

/// What the owner chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkPlan {
    /// Site address.
    pub domain: String,
    /// Old address that should redirect to the new one.
    #[serde(default)]
    pub previous_domain: Option<String>,
    /// Public HTTPS port.
    pub https_port: u16,
    /// Local port of the SyrnykCast server.
    pub app_port: u16,
    /// Public UDP port for video.
    pub media_port: u16,
}

/// A plan or a change was refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PlanError {
    /// The domain cannot be used.
    #[error("вкажіть домен на зразок stream.example.ua, без https:// і без шляху")]
    Domain,
    /// A port cannot be used.
    #[error("порт {0} не можна використати")]
    Port(u16),
    /// The same port was chosen twice.
    #[error(
        "порти не повинні збігатися: порт відео зайнятий і через UDP, і через TCP, а два номери після внутрішнього порту сервер бере для сторінок власника й тунелю"
    )]
    SamePort,
    /// The main Caddyfile already serves this domain.
    #[error("домен {0} уже описано у Caddyfile. Приберіть той блок або виберіть інший домен")]
    SiteExists(String),
}

/// Checks a host name. The result can safely appear in a configuration file.
///
/// # Errors
/// Returns [`PlanError::Domain`] for anything except a plain public DNS name.
pub fn validate_domain(domain: &str) -> Result<(), PlanError> {
    let valid_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    let labels: Vec<&str> = domain.split('.').collect();
    let top_is_name = labels.last().is_some_and(|top| {
        top.len() >= 2 && (top.bytes().all(|b| b.is_ascii_lowercase()) || top.starts_with("xn--"))
    });
    let ok = domain.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| valid_label(label))
        && top_is_name;
    if ok { Ok(()) } else { Err(PlanError::Domain) }
}

impl NetworkPlan {
    /// Validates every field.
    ///
    /// # Errors
    /// Returns the first problem found.
    pub fn validate(&self) -> Result<(), PlanError> {
        validate_domain(&self.domain)?;
        if let Some(previous) = &self.previous_domain {
            validate_domain(previous)?;
            if *previous == self.domain {
                return Err(PlanError::Domain);
            }
        }
        if self.https_port == 0 || self.https_port == ACME_HTTP_PORT {
            return Err(PlanError::Port(self.https_port));
        }
        if self.app_port < MIN_MEDIA_PORT {
            return Err(PlanError::Port(self.app_port));
        }
        if self.media_port < MIN_MEDIA_PORT {
            return Err(PlanError::Port(self.media_port));
        }
        if self.app_port == self.https_port {
            return Err(PlanError::SamePort);
        }
        Ok(())
    }

    /// Checks that no two parts of the site want the same port. Asked when the owner chooses: a plan
    /// already in use still opens its ports after a reboot.
    ///
    /// # Errors
    /// Returns [`PlanError::SamePort`] when two of them do.
    pub fn ports_apart(&self) -> Result<(), PlanError> {
        // The site itself, the owner's door and the tunnel's (`Config::local_address`,
        // `Config::tunnel_address`). The video is served over TCP too, so its port has to be free
        // of the others: whoever starts second would stay without one.
        let servers_own = self.app_port..=self.app_port.saturating_add(2);
        if servers_own.contains(&self.https_port)
            || servers_own.contains(&self.media_port)
            || self.media_port == self.https_port
        {
            return Err(PlanError::SamePort);
        }
        Ok(())
    }

    /// Public address of the site.
    #[must_use]
    pub fn base_url(&self) -> String {
        if self.https_port == 443 {
            format!("https://{}", self.domain)
        } else {
            format!("https://{}:{}", self.domain, self.https_port)
        }
    }

    /// The media port is open over TCP too: viewers whose network blocks UDP get the video that
    /// way (ICE-TCP).
    fn tcp_ports(&self) -> Vec<u16> {
        vec![ACME_HTTP_PORT, self.https_port, self.media_port]
    }
}

fn site_address(domain: &str, port: u16) -> String {
    if port == 443 {
        domain.to_owned()
    } else {
        format!("{domain}:{port}")
    }
}

/// Builds the site file for Caddy.
#[must_use]
pub fn render_site(plan: &NetworkPlan) -> String {
    let address = site_address(&plan.domain, plan.https_port);
    let mut out = format!(
        "# Створено програмою SyrnykCast. Зміни вносьте командою «syrnykcast setup».\n\
         {address} {{\n\treverse_proxy 127.0.0.1:{} {{\n\t\tflush_interval -1\n\t}}\n\thandle_errors {{\n\t\trespond \"Сервер тимчасово недоступний\" {{err.status_code}}\n\t}}\n\theader -Server\n}}\n",
        plan.app_port
    );
    if let Some(previous) = &plan.previous_domain {
        let old = site_address(previous, plan.https_port);
        out.push_str(&format!(
            "\n{old} {{\n\tredir {}{{uri}} permanent\n}}\n",
            plan.base_url()
        ));
    }
    out
}

/// True when the Caddyfile already has a site block for this domain.
#[must_use]
pub fn site_exists(caddyfile: &str, domain: &str) -> bool {
    caddyfile
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .any(|line| {
            let Some(head) = line.strip_suffix('{') else {
                return false;
            };
            head.split([',', ' ', '\t'])
                .filter(|part| !part.is_empty())
                .any(|part| {
                    let part = part
                        .strip_prefix("https://")
                        .or_else(|| part.strip_prefix("http://"))
                        .unwrap_or(part);
                    part.split(':').next() == Some(domain)
                })
        })
}

/// Returns the Caddyfile with the import line added, or `None` if it is already there.
#[must_use]
pub fn with_import(caddyfile: &str) -> Option<String> {
    if caddyfile.lines().any(|line| line.trim() == IMPORT_LINE) {
        return None;
    }
    let separator = if caddyfile.ends_with('\n') { "" } else { "\n" };
    Some(format!(
        "{caddyfile}{separator}\n# Сайт SyrnykCast\n{IMPORT_LINE}\n"
    ))
}

fn port_set(ports: &[u16]) -> Vec<String> {
    let mut out = vec!["{".to_owned()];
    let last = ports.len().saturating_sub(1);
    out.extend(ports.iter().enumerate().map(|(index, port)| {
        if index == last {
            port.to_string()
        } else {
            format!("{port},")
        }
    }));
    out.push("}".to_owned());
    out
}

/// Builds `nft` commands from `nft -j list ruleset`.
///
/// A separate table cannot open a port: a drop in any other input chain still applies. So the
/// rules go to the top of each input chain that would refuse the traffic.
#[must_use]
pub fn nft_commands(ruleset: &Value, plan: &NetworkPlan) -> Vec<Vec<String>> {
    let items = ruleset["nftables"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut commands = Vec::new();
    let mut strict_chains: Vec<(String, String, String)> = Vec::new();
    for chain in items
        .iter()
        .map(|item| &item["chain"])
        .filter(|chain| chain.is_object())
    {
        if chain["hook"] == "input" && chain["type"] == "filter" {
            let id = (
                text(&chain["family"]),
                text(&chain["table"]),
                text(&chain["name"]),
            );
            let drops_by_rule = items.iter().map(|item| &item["rule"]).any(|rule| {
                rule["family"] == chain["family"]
                    && rule["table"] == chain["table"]
                    && rule["chain"] == chain["name"]
                    && rule["expr"].as_array().is_some_and(|expr| {
                        expr.iter()
                            .any(|part| part.get("drop").is_some() || part.get("reject").is_some())
                    })
            });
            if chain["policy"] == "drop" || drops_by_rule {
                strict_chains.push(id);
            }
        }
    }
    for rule in items
        .iter()
        .map(|item| &item["rule"])
        .filter(|rule| rule["comment"] == RULE_COMMENT)
    {
        if let Some(handle) = rule["handle"].as_u64() {
            commands.push(vec![
                "delete".into(),
                "rule".into(),
                text(&rule["family"]),
                text(&rule["table"]),
                text(&rule["chain"]),
                "handle".into(),
                handle.to_string(),
            ]);
        }
    }
    for (family, table, chain) in strict_chains {
        for (protocol, ports) in [("tcp", plan.tcp_ports()), ("udp", vec![plan.media_port])] {
            let mut command = vec![
                "insert".into(),
                "rule".into(),
                family.clone(),
                table.clone(),
                chain.clone(),
                protocol.into(),
                "dport".into(),
            ];
            command.extend(port_set(&ports));
            command.extend([
                "accept".into(),
                "comment".into(),
                format!("\"{RULE_COMMENT}\""),
            ]);
            commands.push(command);
        }
    }
    commands
}

fn iptables_rule(action: &str, protocol: &str, port: u16) -> Vec<String> {
    [
        action,
        "INPUT",
        "-p",
        protocol,
        "--dport",
        &port.to_string(),
        "-m",
        "comment",
        "--comment",
        RULE_COMMENT,
        "-j",
        "ACCEPT",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Builds commands for one of `iptables` or `ip6tables` from the output of `-S INPUT`.
#[must_use]
pub fn iptables_commands(listing: &str, plan: &NetworkPlan) -> Vec<Vec<String>> {
    let mut commands: Vec<Vec<String>> = listing
        .lines()
        .filter(|line| {
            line.starts_with("-A INPUT") && line.contains(&format!("--comment {RULE_COMMENT}"))
        })
        .map(|line| {
            let mut parts: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
            parts[0] = "-D".into();
            parts
        })
        .collect();
    for port in plan.tcp_ports() {
        commands.push(iptables_rule("-I", "tcp", port));
    }
    commands.push(iptables_rule("-I", "udp", plan.media_port));
    commands
}

/// Result of running a program.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandResult {
    /// It exited successfully.
    pub ok: bool,
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
}

/// The parts of the operating system the applier touches.
pub trait System {
    /// Reads a file; a missing file gives `None`.
    fn read(&self, path: &str) -> Option<String>;
    /// Replaces a file.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    fn write(&mut self, path: &str, content: &str) -> std::io::Result<()>;
    /// Runs a program with arguments. `None` means it is not installed.
    fn run(&mut self, program: &str, args: &[String]) -> Option<CommandResult>;
}

/// One completed step, for the wizard's report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// What happened.
    pub title: String,
    /// It worked.
    pub ok: bool,
    /// Details.
    pub detail: String,
}

fn step(title: &str, ok: bool, detail: impl Into<String>) -> Step {
    Step {
        title: title.to_owned(),
        ok,
        detail: detail.into(),
    }
}

fn caddy_args(command: &str) -> Vec<String> {
    [command, "--config", CADDYFILE, "--adapter", "caddyfile"]
        .map(str::to_owned)
        .to_vec()
}

/// Installs the site into Caddy, restoring the old files if the result is invalid.
pub fn apply_caddy(system: &mut impl System, plan: &NetworkPlan) -> Vec<Step> {
    let mut steps = Vec::new();
    let original = system.read(CADDYFILE).unwrap_or_default();
    let previous_site = system.read(SITE_FILE);
    if site_exists(&original, &plan.domain) {
        steps.push(step(
            "Caddy",
            false,
            PlanError::SiteExists(plan.domain.clone()).to_string(),
        ));
        return steps;
    }
    if system.read(CADDY_BACKUP).is_none()
        && !original.is_empty()
        && system.write(CADDY_BACKUP, &original).is_err()
    {
        steps.push(step(
            "Резервна копія",
            false,
            "не вдалося зберегти копію Caddyfile",
        ));
        return steps;
    }
    let updated = with_import(&original);
    let written = system.write(SITE_FILE, &render_site(plan)).is_ok()
        && updated
            .as_ref()
            .is_none_or(|text| system.write(CADDYFILE, text).is_ok());
    let valid = written.then(|| system.run("caddy", &caddy_args("validate")));
    match valid {
        Some(Some(result)) if result.ok => {
            steps.push(step("Налаштування Caddy", true, "записано й перевірено"))
        }
        outcome => {
            // Best effort: both writes target files that were just readable.
            let _ = system.write(CADDYFILE, &original);
            let _ = system.write(SITE_FILE, previous_site.as_deref().unwrap_or(""));
            let detail = match outcome {
                Some(Some(result)) => result.stderr,
                Some(None) => "програму caddy не знайдено".to_owned(),
                _ => "не вдалося записати файли".to_owned(),
            };
            steps.push(step("Налаштування Caddy", false, detail));
            return steps;
        }
    }
    let reloaded = system
        .run("caddy", &caddy_args("reload"))
        .is_some_and(|result| result.ok);
    let started = reloaded || start_caddy_service(system);
    steps.push(step(
        "Запуск Caddy",
        started,
        if started {
            "Caddy отримає сертифікат HTTPS сам"
        } else {
            "запустіть службу caddy вручну"
        },
    ));
    steps
}

fn start_caddy_service(system: &mut impl System) -> bool {
    let attempts: [(&str, &[&str]); 4] = [
        ("dinitctl", &["start", "caddy"]),
        ("rc-service", &["caddy", "start"]),
        ("sv", &["up", "caddy"]),
        ("systemctl", &["start", "caddy"]),
    ];
    attempts.iter().any(|(program, args)| {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        system.run(program, &args).is_some_and(|result| result.ok)
    })
}

fn run_all(
    system: &mut impl System,
    program: &str,
    commands: &[Vec<String>],
) -> Result<(), String> {
    for command in commands {
        match system.run(program, command) {
            Some(result) if result.ok => {}
            Some(result) => return Err(result.stderr),
            None => return Err(format!("{program} не знайдено")),
        }
    }
    Ok(())
}

/// Opens the needed ports in whichever firewall is active.
pub fn apply_firewall(system: &mut impl System, plan: &NetworkPlan) -> Step {
    let title = "Брандмауер";
    let status = system.run("ufw", &["status".to_owned()]);
    if status.is_some_and(|result| result.stdout.contains("Status: active")) {
        let mut commands: Vec<Vec<String>> = plan
            .tcp_ports()
            .iter()
            .map(|port| vec!["allow".into(), format!("{port}/tcp")])
            .collect();
        commands.push(vec!["allow".into(), format!("{}/udp", plan.media_port)]);
        return match run_all(system, "ufw", &commands) {
            Ok(()) => step(title, true, "порти відкрито в ufw"),
            Err(error) => step(title, false, error),
        };
    }
    if system
        .run("firewall-cmd", &["--state".to_owned()])
        .is_some_and(|result| result.ok)
    {
        let mut commands: Vec<Vec<String>> = plan
            .tcp_ports()
            .iter()
            .map(|port| vec!["--permanent".into(), format!("--add-port={port}/tcp")])
            .collect();
        commands.push(vec![
            "--permanent".into(),
            format!("--add-port={}/udp", plan.media_port),
        ]);
        commands.push(vec!["--reload".into()]);
        return match run_all(system, "firewall-cmd", &commands) {
            Ok(()) => step(title, true, "порти відкрито у firewalld"),
            Err(error) => step(title, false, error),
        };
    }
    let list = ["-j", "list", "ruleset"].map(str::to_owned);
    if let Some(result) = system.run("nft", &list).filter(|result| result.ok) {
        let ruleset: Value = serde_json::from_str(&result.stdout).unwrap_or_default();
        let commands = nft_commands(&ruleset, plan);
        if commands.is_empty() {
            return step(title, true, "nftables не блокує вхідні з'єднання");
        }
        return match run_all(system, "nft", &commands) {
            Ok(()) => step(title, true, "правила додано в nftables"),
            Err(error) => step(title, false, error),
        };
    }
    let listing = ["-S", "INPUT"].map(str::to_owned);
    let mut applied = false;
    for program in ["iptables", "ip6tables"] {
        let Some(result) = system.run(program, &listing).filter(|result| result.ok) else {
            continue;
        };
        if let Err(error) = run_all(system, program, &iptables_commands(&result.stdout, plan)) {
            return step(title, false, error);
        }
        applied = true;
    }
    if applied {
        step(title, true, "правила додано в iptables")
    } else {
        step(title, true, "брандмауер не знайдено")
    }
}

/// Real operating system, using fixed program locations and an empty environment.
pub struct RealSystem;

const PROGRAM_DIRS: [&str; 4] = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];

impl System for RealSystem {
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn write(&mut self, path: &str, content: &str) -> std::io::Result<()> {
        let target = Path::new(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = target.with_extension("syrnykcast-new");
        std::fs::write(&temporary, content)?;
        std::fs::rename(temporary, target)
    }

    fn run(&mut self, program: &str, args: &[String]) -> Option<CommandResult> {
        let path = PROGRAM_DIRS
            .iter()
            .map(|dir| Path::new(dir).join(program))
            .find(|path| path.exists())?;
        let output = std::process::Command::new(path)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/usr/sbin:/bin:/sbin")
            .output()
            .ok()?;
        Some(CommandResult {
            ok: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    fn plan() -> NetworkPlan {
        NetworkPlan {
            domain: "stream.example.ua".into(),
            previous_domain: None,
            https_port: 443,
            app_port: 8080,
            media_port: 3478,
        }
    }

    #[test]
    fn hostile_domains_cannot_reach_the_configuration() {
        for bad in [
            "stream.example.ua {\n}\nevil.example",
            "a b.example",
            "*.example.ua",
            "localhost",
            "../etc/passwd",
            "https://a.ua",
            "a.ua/path",
            "-a.example.ua",
            "1.2.3.4",
            "STREAM.example.ua",
            "a.ua:443",
            "",
        ] {
            assert_eq!(validate_domain(bad), Err(PlanError::Domain), "{bad:?}");
        }
        validate_domain("stream.example.ua").unwrap();
        validate_domain("xn--80aaf.xn--j1amh").unwrap();
    }

    #[test]
    fn invalid_ports_are_refused() {
        assert_eq!(
            NetworkPlan {
                media_port: 53,
                ..plan()
            }
            .validate(),
            Err(PlanError::Port(53))
        );
        assert_eq!(
            NetworkPlan {
                https_port: 80,
                ..plan()
            }
            .validate(),
            Err(PlanError::Port(80))
        );
        assert_eq!(
            NetworkPlan {
                app_port: 443,
                ..plan()
            }
            .validate(),
            Err(PlanError::Port(443))
        );
        plan().validate().unwrap();
        plan().ports_apart().unwrap();
        // Caddy over TCP and the video over TCP; the owner's door next to the site.
        for (https_port, media_port) in [(8443, 8443), (443, 8081), (443, 8082), (8080, 3478)] {
            let clash = NetworkPlan {
                https_port,
                media_port,
                ..plan()
            };
            assert_eq!(clash.ports_apart(), Err(PlanError::SamePort), "{clash:?}");
        }
    }

    #[test]
    fn moving_to_a_new_domain_redirects_the_old_one() {
        let moved = NetworkPlan {
            previous_domain: Some("old.example.ua".into()),
            ..plan()
        };
        let site = render_site(&moved);
        assert!(site.contains("stream.example.ua {"));
        assert!(site.contains("reverse_proxy 127.0.0.1:8080"));
        assert!(
            site.contains("handle_errors {") && !site.contains("\tlog"),
            "failed requests must not put visitors' addresses into Caddy's log: {site}"
        );
        assert!(
            site.contains("old.example.ua {\n\tredir https://stream.example.ua{uri} permanent")
        );
    }

    #[test]
    fn existing_sites_are_detected_without_matching_comments_or_other_domains() {
        let file = "# stream.example.ua {\nother.example.ua {\n}\nhttps://stream.example.ua:443, x.ua {\n}\n";
        assert!(site_exists(file, "stream.example.ua"));
        assert!(!site_exists(
            "# stream.example.ua {\nother.example.ua {\n}\n",
            "stream.example.ua"
        ));
    }

    #[test]
    fn import_is_added_once() {
        let updated = with_import("{\n}\nsite.ua {\n}").unwrap();
        assert!(updated.starts_with("{\n}\nsite.ua {\n}\n"));
        assert_eq!(with_import(&updated), None);
    }

    fn ruleset() -> Value {
        json!({"nftables": [
            {"metainfo": {}},
            {"table": {"family": "inet", "name": "filter"}},
            {"chain": {"family": "inet", "table": "filter", "name": "input", "type": "filter", "hook": "input", "policy": "drop"}},
            {"chain": {"family": "inet", "table": "other", "name": "out", "type": "filter", "hook": "output", "policy": "drop"}},
            {"rule": {"family": "inet", "table": "filter", "chain": "input", "handle": 7, "comment": "syrnykcast", "expr": []}},
        ]})
    }

    #[test]
    fn nft_rules_replace_old_ones_in_the_chain_that_drops_traffic() {
        let commands = nft_commands(&ruleset(), &plan());
        assert_eq!(
            commands[0].join(" "),
            "delete rule inet filter input handle 7"
        );
        assert_eq!(
            commands[1].join(" "),
            "insert rule inet filter input tcp dport { 80, 443, 3478 } accept comment \"syrnykcast\""
        );
        assert_eq!(
            commands[2].join(" "),
            "insert rule inet filter input udp dport { 3478 } accept comment \"syrnykcast\""
        );
        assert_eq!(commands.len(), 3);
    }

    #[test]
    fn an_open_nft_firewall_is_left_alone() {
        let open = json!({"nftables": [{"chain": {"family": "inet", "table": "f", "name": "input", "type": "filter", "hook": "input", "policy": "accept"}}]});
        assert!(nft_commands(&open, &plan()).is_empty());
    }

    #[test]
    fn iptables_rules_can_be_replaced() {
        let listing = "-P INPUT DROP\n-A INPUT -p udp -m udp --dport 8189 -m comment --comment syrnykcast -j ACCEPT\n";
        let commands = iptables_commands(listing, &plan());
        assert_eq!(commands[0][0], "-D");
        assert!(commands[0].contains(&"8189".to_owned()));
        assert!(
            commands
                .iter()
                .any(|command| command[0] == "-I" && command.contains(&"3478".to_owned()))
        );
    }

    #[derive(Default)]
    struct FakeSystem {
        files: HashMap<String, String>,
        caddy_valid: bool,
        calls: Vec<String>,
    }

    impl System for FakeSystem {
        fn read(&self, path: &str) -> Option<String> {
            self.files.get(path).cloned()
        }
        fn write(&mut self, path: &str, content: &str) -> std::io::Result<()> {
            self.files.insert(path.into(), content.into());
            Ok(())
        }
        fn run(&mut self, program: &str, args: &[String]) -> Option<CommandResult> {
            self.calls.push(format!("{program} {}", args.join(" ")));
            match program {
                "caddy" => Some(CommandResult {
                    ok: self.caddy_valid,
                    stdout: String::new(),
                    stderr: "bad config".into(),
                }),
                "nft" if args[0] == "-j" => Some(CommandResult {
                    ok: true,
                    stdout: ruleset().to_string(),
                    stderr: String::new(),
                }),
                "nft" => Some(CommandResult {
                    ok: true,
                    ..CommandResult::default()
                }),
                _ => None,
            }
        }
    }

    #[test]
    fn a_valid_site_is_installed_and_the_original_is_backed_up() {
        let mut system = FakeSystem {
            caddy_valid: true,
            ..FakeSystem::default()
        };
        system
            .files
            .insert(CADDYFILE.into(), "old.site {\n}\n".into());
        let steps = apply_caddy(&mut system, &plan());
        assert!(steps.iter().all(|item| item.ok), "{steps:?}");
        assert_eq!(system.files[CADDY_BACKUP], "old.site {\n}\n");
        assert!(
            system.files[CADDYFILE].starts_with("old.site {\n}\n"),
            "the owner's sites stay"
        );
        assert!(system.files[CADDYFILE].contains(IMPORT_LINE));
        assert!(system.files[SITE_FILE].contains("stream.example.ua"));
    }

    #[test]
    fn an_invalid_result_restores_the_previous_files() {
        let mut system = FakeSystem {
            caddy_valid: false,
            ..FakeSystem::default()
        };
        system
            .files
            .insert(CADDYFILE.into(), "old.site {\n}\n".into());
        let steps = apply_caddy(&mut system, &plan());
        assert!(!steps[0].ok);
        assert_eq!(system.files[CADDYFILE], "old.site {\n}\n");
        assert!(!system.calls.iter().any(|call| call.contains("reload")));
    }

    #[test]
    fn a_domain_already_in_caddy_is_never_overwritten() {
        let mut system = FakeSystem {
            caddy_valid: true,
            ..FakeSystem::default()
        };
        system.files.insert(
            CADDYFILE.into(),
            "stream.example.ua {\n\trespond hi\n}\n".into(),
        );
        let steps = apply_caddy(&mut system, &plan());
        assert!(steps[0].detail.contains("вже") || steps[0].detail.contains("уже"));
        assert_eq!(system.files.len(), 1);
    }

    #[test]
    fn firewall_step_uses_nftables_when_it_is_active() {
        let mut system = FakeSystem::default();
        assert!(apply_firewall(&mut system, &plan()).ok);
        assert!(
            system
                .calls
                .iter()
                .any(|call| call.starts_with("nft insert rule inet filter input udp"))
        );
    }
}
